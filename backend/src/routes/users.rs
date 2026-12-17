//! Quản lý tài khoản của cửa hàng (Chủ quán): GET/POST /api/users, PATCH /api/users/{id},
//! POST /api/users/{id}/reset-password.
//! Không xoá hẳn tài khoản: khoá (`disabled_at`) để giữ lịch sử (hoá đơn, chấm công… sau này trỏ tới người làm).
//! Mọi truy vấn chạy trong `db::tenant_tx`: id của cửa hàng khác trả 404 (RLS), không cần tự lọc `tenant_id`.
use crate::audit::{self, Entry};
use crate::auth::{self, CurrentUser, OWNER};
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::validate::{self, bad, OwnerChange};
use axum::extract::{Path, State};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub role: String,
    pub disabled_at: Option<DateTime<Utc>>,
    pub must_change_password: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    /// Quán được gán (Chủ quán thấy mọi quán, danh sách này bỏ qua).
    pub shop_ids: Vec<Uuid>,
}

/// Mật khẩu tạm trả đúng một lần (DB chỉ lưu bcrypt).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WithTemporaryPassword {
    pub user: UserDto,
    pub temporary_password: String,
}

// Chỉ ghép với hằng số và literal (tham số luôn đi qua `bind`), nên bọc `AssertSqlSafe` an toàn.
const SELECT_USER: &str = "SELECT u.id, u.username, u.display_name, u.email, u.phone, u.role, u.disabled_at, \
     u.must_change_password, u.last_login_at, u.created_at, \
     COALESCE((SELECT array_agg(us.shop_id ORDER BY us.shop_id) FROM user_shops us WHERE us.user_id = u.id), '{}') \
       AS shop_ids \
     FROM users u";

/// Trường tự cập nhật: không phải thay đổi của Chủ quán.
const AUDIT_IGNORED: [&str; 1] = ["lastLoginAt"];

fn not_found() -> AppError {
    AppError::NotFound("Không tìm thấy người dùng.".to_owned())
}

pub async fn fetch_one(tx: &mut Tx, id: Uuid) -> AppResult<UserDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_USER} WHERE u.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(not_found)
}

pub async fn fetch_all(tx: &mut Tx) -> AppResult<Vec<UserDto>> {
    Ok(sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_USER} ORDER BY u.disabled_at IS NOT NULL, u.username"
    )))
    .fetch_all(&mut **tx)
    .await?)
}

pub async fn list(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<UserDto>>> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = fetch_all(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateUser {
    username: String,
    display_name: String,
    email: Option<String>,
    phone: Option<String>,
    role: String,
    #[serde(default)]
    shop_ids: Vec<Uuid>,
}

pub struct NewUser {
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub role: String,
}

/// Thêm tài khoản với mật khẩu tạm (bắt đổi ở lần đăng nhập đầu). Trả id và mật khẩu tạm.
/// `tx` phải đã đặt tenant (`tenant_id` khớp RLS).
pub async fn insert_user(tx: &mut Tx, tenant_id: Uuid, user: &NewUser) -> AppResult<(Uuid, String)> {
    let password = validate::generate_temporary_password();
    let hash = auth::hash_password(password.clone()).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO users (id, tenant_id, username, display_name, email, phone, password_hash, role, \
           must_change_password) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, true)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&user.username)
    .bind(&user.display_name)
    .bind(&user.email)
    .bind(&user.phone)
    .bind(hash)
    .bind(&user.role)
    .execute(&mut **tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("Tên đăng nhập đã tồn tại trong cửa hàng.".to_owned())
        }
        _ => e.into(),
    })?;
    Ok((id, password))
}

/// Gán lại quán cho người dùng. Quán không thuộc cửa hàng này (RLS không thấy) → lỗi.
async fn set_shops(tx: &mut Tx, tenant_id: Uuid, user_id: Uuid, shop_ids: &[Uuid]) -> AppResult<()> {
    let shop_ids = validate::dedup_ids(shop_ids);
    let found: i64 = sqlx::query_scalar("SELECT count(*) FROM shops WHERE id = ANY($1)")
        .bind(&shop_ids)
        .fetch_one(&mut **tx)
        .await?;
    if found != shop_ids.len() as i64 {
        return Err(bad("Có quán không tồn tại."));
    }
    sqlx::query("DELETE FROM user_shops WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("INSERT INTO user_shops (tenant_id, user_id, shop_id) SELECT $1, $2, unnest($3::uuid[])")
        .bind(tenant_id)
        .bind(user_id)
        .bind(&shop_ids)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn normalize_optional(value: Option<&str>, f: fn(&str) -> Result<String, &'static str>) -> AppResult<Option<String>> {
    validate::optional(value).map(f).transpose().map_err(bad)
}

pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<CreateUser>,
) -> AppResult<Json<WithTemporaryPassword>> {
    current.require_owner()?;
    let user = NewUser {
        username: validate::normalize_username(&body.username).map_err(bad)?,
        display_name: validate::normalize_name(&body.display_name).map_err(bad)?,
        email: normalize_optional(body.email.as_deref(), validate::normalize_email)?,
        phone: normalize_optional(body.phone.as_deref(), validate::normalize_phone)?,
        role: validate::normalize_role(&body.role).map_err(bad)?,
    };

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (id, password) = insert_user(&mut tx, current.tenant_id, &user).await?;
    set_shops(&mut tx, current.tenant_id, id, &body.shop_ids).await?;
    let created = fetch_one(&mut tx, id).await?;
    let entry = Entry::user(&current, "user.create", "user", id, &created.username).changes(audit::diff(
        None,
        Some(&audit::json_of(&created)),
        &AUDIT_IGNORED,
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    tracing::info!(actor = %current.id, user = %id, role = %user.role, "Chủ quán tạo tài khoản");
    Ok(Json(WithTemporaryPassword {
        user: created,
        temporary_password: password,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUser {
    display_name: Option<String>,
    /// Chuỗi rỗng: xoá.
    email: Option<String>,
    /// Chuỗi rỗng: xoá.
    phone: Option<String>,
    role: Option<String>,
    disabled: Option<bool>,
    shop_ids: Option<Vec<Uuid>>,
}

#[derive(FromRow)]
struct Target {
    role: String,
    disabled: bool,
}

pub async fn update(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateUser>,
) -> AppResult<Json<UserDto>> {
    current.require_owner()?;
    let display_name = body
        .display_name
        .as_deref()
        .map(validate::normalize_name)
        .transpose()
        .map_err(bad)?;
    let email = body
        .email
        .as_deref()
        .map(|e| normalize_optional(Some(e), validate::normalize_email))
        .transpose()?;
    let phone = body
        .phone
        .as_deref()
        .map(|p| normalize_optional(Some(p), validate::normalize_phone))
        .transpose()?;
    let role = body
        .role
        .as_deref()
        .map(validate::normalize_role)
        .transpose()
        .map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    // Khoá các Chủ quán đang hoạt động: hai Chủ quán hạ quyền nhau cùng lúc không làm cửa hàng mất Chủ quán cuối.
    let active_owners: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE role = $1 AND disabled_at IS NULL ORDER BY id FOR UPDATE")
            .bind(OWNER)
            .fetch_all(&mut *tx)
            .await?;
    let target: Target =
        sqlx::query_as("SELECT role, disabled_at IS NOT NULL AS disabled FROM users WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(not_found)?;
    let before = audit::json_of(&fetch_one(&mut tx, id).await?);

    let change = OwnerChange {
        self_change: current.id == id,
        is_active_owner: target.role == OWNER && !target.disabled,
        stays_owner: role.as_deref().unwrap_or(&target.role) == OWNER,
        stays_enabled: !body.disabled.unwrap_or(target.disabled),
        active_owners: active_owners.len(),
    };
    validate::check_owner_change(&change).map_err(bad)?;

    sqlx::query(
        "UPDATE users SET display_name = COALESCE($2, display_name), \
           email = CASE WHEN $3 THEN $4 ELSE email END, \
           phone = CASE WHEN $5 THEN $6 ELSE phone END, \
           role = COALESCE($7, role), \
           disabled_at = CASE WHEN $8 IS NULL THEN disabled_at WHEN $8 THEN COALESCE(disabled_at, now()) END, \
           tokens_valid_after = CASE WHEN $8 AND disabled_at IS NULL \
             THEN date_trunc('second', now()) + interval '1 second' ELSE tokens_valid_after END, \
           updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(&display_name)
    .bind(email.is_some())
    .bind(email.flatten())
    .bind(phone.is_some())
    .bind(phone.flatten())
    .bind(&role)
    .bind(body.disabled)
    .execute(&mut *tx)
    .await?;
    if let Some(shop_ids) = &body.shop_ids {
        set_shops(&mut tx, current.tenant_id, id, shop_ids).await?;
    }
    let user = fetch_one(&mut tx, id).await?;
    let entry = Entry::user(&current, "user.update", "user", id, &user.username).changes(audit::diff(
        Some(&before),
        Some(&audit::json_of(&user)),
        &AUDIT_IGNORED,
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    tracing::info!(actor = %current.id, user = %id, ?role, disabled = ?body.disabled, "Chủ quán sửa tài khoản");
    Ok(Json(user))
}

/// Đặt mật khẩu tạm mới (trong transaction đã đặt tenant): bắt đổi ở lần đăng nhập sau, đăng xuất mọi phiên.
pub async fn reset_password_in(tx: &mut Tx, id: Uuid) -> AppResult<(UserDto, String)> {
    let password = validate::generate_temporary_password();
    let hash = auth::hash_password(password.clone()).await?;
    let updated = sqlx::query(
        // Thu hồi cả token cấp trong giây hiện tại (xem `auth::session_revoked`).
        "UPDATE users SET password_hash = $2, must_change_password = true, \
           tokens_valid_after = date_trunc('second', now()) + interval '1 second', \
           updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(hash)
    .execute(&mut **tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(not_found());
    }
    Ok((fetch_one(tx, id).await?, password))
}

pub async fn reset_password(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<WithTemporaryPassword>> {
    current.require_owner()?;
    if current.id == id {
        return Err(bad("Đổi mật khẩu của chính mình ở menu tài khoản → Đổi mật khẩu."));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (user, password) = reset_password_in(&mut tx, id).await?;
    // Chỉ ghi là đã đặt lại, không ghi mật khẩu tạm.
    let entry = Entry::user(&current, "user.reset_password", "user", id, &user.username);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    tracing::info!(actor = %current.id, user = %id, "Chủ quán đặt lại mật khẩu");
    Ok(Json(WithTemporaryPassword {
        user,
        temporary_password: password,
    }))
}
