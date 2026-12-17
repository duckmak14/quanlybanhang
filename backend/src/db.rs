//! Kết nối Postgres, transaction theo tenant (RLS), tạo tài khoản nền tảng đầu tiên.
use anyhow::{bail, Context, Result};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Postgres, Transaction};
use std::time::Duration;
use uuid::Uuid;

pub type Tx = Transaction<'static, Postgres>;

pub async fn connect(url: &str) -> Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect(url)
        .await
        .context("kết nối Postgres")
}

/// RLS không áp dụng cho superuser / role có BYPASSRLS: chạy bằng role đó là mất cách ly giữa các cửa hàng.
pub async fn ensure_rls_enforced(pool: &PgPool) -> Result<()> {
    let (role, bypass): (String, bool) =
        sqlx::query_as("SELECT rolname::text, rolsuper OR rolbypassrls FROM pg_roles WHERE rolname = current_user")
            .fetch_one(pool)
            .await?;
    if bypass {
        bail!(
            "role Postgres `{role}` là superuser hoặc có BYPASSRLS: RLS sẽ không có tác dụng. \
             Dùng role thường (xem backend/scripts/dev-db.sql)"
        );
    }
    Ok(())
}

/// Transaction trong phạm vi một tenant: mọi truy vấn bảng có `tenant_id` chỉ thấy / ghi được dòng của tenant này
/// (RLS đọc `app.tenant_id`). Đây là cách **duy nhất** để truy cập dữ liệu tenant.
pub async fn tenant_tx(pool: &PgPool, tenant_id: Uuid) -> sqlx::Result<Tx> {
    let mut tx = pool.begin().await?;
    set_tenant(&mut tx, tenant_id).await?;
    Ok(tx)
}

/// Đổi tenant của transaction đang mở (trang nền tảng thao tác hộ một tenant).
pub async fn set_tenant(tx: &mut Tx, tenant_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant_id.to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Tạo tài khoản nền tảng đầu tiên (Platform:Username / Platform:Password) khi chưa có ai.
pub async fn seed_platform_admin(pool: &PgPool, username: Option<&str>, password: Option<&str>) -> Result<()> {
    let (Some(username), Some(password)) = (username, password) else {
        return Ok(());
    };

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM platform_users")
        .fetch_one(pool)
        .await?;
    if count > 0 {
        return Ok(());
    }

    let username = username.trim().to_lowercase();
    let hash = bcrypt::hash(password, bcrypt::DEFAULT_COST)?;
    sqlx::query("INSERT INTO platform_users (id, username, display_name, password_hash) VALUES ($1, $2, $3, $4)")
        .bind(Uuid::new_v4())
        .bind(&username)
        .bind("Quản trị nền tảng")
        .bind(hash)
        .execute(pool)
        .await?;

    tracing::info!(username, "đã tạo tài khoản nền tảng đầu tiên");
    Ok(())
}
