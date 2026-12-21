//! Trang quản trị nền tảng (SuperAdmin), dưới /api/platform:
//! - POST auth/login, GET auth/me, POST me/password
//! - GET/POST tenants, PATCH tenants/{id}
//! - GET tenants/{id}/users, POST tenants/{id}/users/{userId}/reset-password (bắt buộc `reason`)
//!
//! Đọc / sửa dữ liệu của một cửa hàng: mở transaction, `db::set_tenant` sang cửa hàng đó, ghi nhật ký vào cửa hàng đó
//! (Chủ quán thấy được trong nhật ký của mình).
use crate::audit::{self, Entry};
use crate::auth::{self, PlatformSession, PlatformUser, OWNER};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::routes::{shops, stations, users};
use crate::state::AppState;
use crate::throttle::{self, ClientIp, LoginKeys};
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, FromRow};
use std::time::Instant;
use uuid::Uuid;

// ----------------------------------------------------------------------
// Đăng nhập.

#[derive(Deserialize)]
pub struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PlatformMeDto {
    id: Uuid,
    username: String,
    display_name: String,
    must_change_password: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponse {
    access_token: String,
    user: PlatformMeDto,
}

#[derive(FromRow)]
struct LoginRow {
    id: Uuid,
    username: String,
    password_hash: String,
    disabled: bool,
}

const SELECT_ME: &str = "SELECT id, username, display_name, must_change_password FROM platform_users WHERE id = $1";

/// Nhật ký riêng của nền tảng (`tenant_id` NULL), ghi trong transaction chưa đặt tenant.
fn platform_entry(actor_id: Option<Uuid>, username: &str, action: &'static str, reason: Option<&str>) -> Entry {
    Entry {
        tenant_id: None,
        actor_id,
        actor_label: username.to_owned(),
        source: "platform",
        action,
        target_type: "platform_user",
        target_id: actor_id.map(|id| id.to_string()),
        target_label: Some(username.to_owned()),
        changes: reason.map_or_else(|| json!({}), |r| json!({ "reason": r })),
    }
}

/// Ghi lần sai vào bộ đếm; khoá nào vừa bắt đầu bị chặn thì ghi `platform.login_throttled` (không chứa mật khẩu).
async fn record_failure(
    state: &AppState,
    tx: &mut sqlx::PgConnection,
    actor_id: Option<Uuid>,
    username: &str,
    keys: &LoginKeys,
    ip: &str,
) -> AppResult<()> {
    for scope in keys.fail(&state.throttle, Instant::now()) {
        tracing::warn!(%ip, %username, scope, "đăng nhập nền tảng: bắt đầu chặn vì sai quá nhiều lần");
        let mut entry = platform_entry(actor_id, username, "platform.login_throttled", None);
        entry.changes = json!({ "scope": scope, "ip": ip });
        audit::record(tx, &entry).await?;
    }
    Ok(())
}

pub async fn login(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> AppResult<Json<LoginResponse>> {
    let invalid = || AppError::Unauthorized("Tên đăng nhập hoặc mật khẩu không đúng.".to_owned());
    let username: String = body.username.trim().to_lowercase().chars().take(100).collect();
    // Kiểm chặn trước khi tra DB / bcrypt; tên không tồn tại bị chặn y như có thật.
    let keys = LoginKeys::new("platform:", &username, &ip);
    if let Some(left) = state.throttle.blocked_for(&keys.all(), Instant::now()) {
        tracing::warn!(%ip, %username, "đăng nhập nền tảng: đang bị chặn vì sai quá nhiều lần");
        return Err(throttle::too_many(left));
    }
    let mut tx = state.pool.begin().await?;
    let row: Option<LoginRow> = sqlx::query_as(
        "SELECT id, username, password_hash, disabled_at IS NOT NULL AS disabled FROM platform_users \
         WHERE username = $1",
    )
    .bind(&username)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        audit::record(
            &mut tx,
            &platform_entry(None, &username, "platform.login_failed", Some("unknown_user")),
        )
        .await?;
        record_failure(&state, &mut tx, None, &username, &keys, &ip).await?;
        tx.commit().await?;
        return Err(invalid());
    };
    if !auth::verify_password(body.password, row.password_hash.clone()).await? {
        let entry = platform_entry(
            Some(row.id),
            &row.username,
            "platform.login_failed",
            Some("wrong_password"),
        );
        audit::record(&mut tx, &entry).await?;
        record_failure(&state, &mut tx, Some(row.id), &row.username, &keys, &ip).await?;
        tx.commit().await?;
        return Err(invalid());
    }
    state.throttle.clear(&keys.acct_ip);
    if row.disabled {
        return Err(AppError::Unauthorized("Tài khoản đã bị khoá.".to_owned()));
    }
    sqlx::query("UPDATE platform_users SET last_login_at = now() WHERE id = $1")
        .bind(row.id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        &platform_entry(Some(row.id), &row.username, "platform.login", None),
    )
    .await?;
    let user: PlatformMeDto = sqlx::query_as(SELECT_ME).bind(row.id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    let access_token = state.jwt.issue_platform(row.id)?;
    Ok(Json(LoginResponse { access_token, user }))
}

pub async fn me(current: PlatformSession, State(state): State<AppState>) -> AppResult<Json<PlatformMeDto>> {
    Ok(Json(
        sqlx::query_as(SELECT_ME)
            .bind(current.id)
            .fetch_one(&state.pool)
            .await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePassword {
    current_password: String,
    new_password: String,
}

pub async fn change_password(
    current: PlatformSession,
    State(state): State<AppState>,
    Json(body): Json<ChangePassword>,
) -> AppResult<Json<LoginResponse>> {
    let key = format!("platform:chpw:{}", current.id);
    if let Some(left) = state.throttle.blocked_for(&[&key], Instant::now()) {
        tracing::warn!(user = %current.id, "đổi mật khẩu nền tảng: đang bị chặn vì sai mật khẩu hiện tại quá nhiều lần");
        return Err(throttle::too_many(left));
    }
    let mut tx = state.pool.begin().await?;
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM platform_users WHERE id = $1")
        .bind(current.id)
        .fetch_one(&mut *tx)
        .await?;
    if !auth::verify_password(body.current_password.clone(), hash).await? {
        if state.throttle.fail(&key, throttle::CHANGE_PASSWORD, Instant::now()) {
            tracing::warn!(user = %current.id, "đổi mật khẩu nền tảng: bắt đầu chặn vì sai mật khẩu hiện tại quá nhiều lần");
        }
        return Err(bad("Mật khẩu hiện tại không đúng."));
    }
    state.throttle.clear(&key);
    validate::validate_new_password(&body.current_password, &body.new_password).map_err(bad)?;
    let hash = auth::hash_password(body.new_password).await?;
    sqlx::query(
        "UPDATE platform_users SET password_hash = $2, must_change_password = false, tokens_valid_after = now(), \
           updated_at = now() WHERE id = $1",
    )
    .bind(current.id)
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    let entry = platform_entry(Some(current.id), &current.username, "platform.change_password", None);
    audit::record(&mut tx, &entry).await?;
    let user: PlatformMeDto = sqlx::query_as(SELECT_ME).bind(current.id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    let access_token = state.jwt.issue_platform(current.id)?;
    Ok(Json(LoginResponse { access_token, user }))
}

// ----------------------------------------------------------------------
// Cửa hàng (tenant).

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TenantAdminDto {
    id: Uuid,
    code: String,
    name: String,
    status: String,
    plan: String,
    expires_at: Option<DateTime<Utc>>,
    timezone: String,
    /// Đang dùng được (không bị khoá, chưa hết hạn).
    active: bool,
    created_at: DateTime<Utc>,
}

const SELECT_TENANT: &str = "SELECT t.id, t.code, t.name, t.status, t.plan, t.expires_at, t.timezone, \
     (t.status <> 'suspended' AND (t.expires_at IS NULL OR t.expires_at > now())) AS active, t.created_at \
     FROM tenants t";

async fn fetch_tenant(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<TenantAdminDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_TENANT} WHERE t.id = $1")))
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy cửa hàng.".to_owned()))
}

pub async fn list_tenants(_admin: PlatformUser, State(state): State<AppState>) -> AppResult<Json<Vec<TenantAdminDto>>> {
    Ok(Json(
        sqlx::query_as(AssertSqlSafe(format!("{SELECT_TENANT} ORDER BY t.created_at DESC")))
            .fetch_all(&state.pool)
            .await?,
    ))
}

fn normalize_status(status: &str) -> Result<String, &'static str> {
    match status {
        "trial" | "active" | "suspended" => Ok(status.to_owned()),
        _ => Err("Trạng thái chỉ gồm trial, active hoặc suspended."),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTenant {
    code: String,
    name: String,
    /// Tên quán đầu tiên (mặc định trùng tên cửa hàng).
    shop_name: Option<String>,
    owner_username: String,
    owner_display_name: String,
    owner_phone: Option<String>,
    status: Option<String>,
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedTenant {
    tenant: TenantAdminDto,
    owner_username: String,
    /// Mật khẩu tạm của Chủ quán, trả đúng một lần.
    temporary_password: String,
}

/// Tạo cửa hàng + quán đầu tiên + tài khoản Chủ quán (mật khẩu tạm) trong một transaction.
pub async fn create_tenant(
    admin: PlatformUser,
    State(state): State<AppState>,
    Json(body): Json<CreateTenant>,
) -> AppResult<Json<CreatedTenant>> {
    let code = validate::normalize_tenant_code(&body.code).map_err(bad)?;
    let name = validate::normalize_name(&body.name).map_err(bad)?;
    let shop_name = match validate::optional(body.shop_name.as_deref()) {
        Some(s) => validate::normalize_name(s).map_err(bad)?,
        None => name.clone(),
    };
    let status = normalize_status(body.status.as_deref().unwrap_or("trial")).map_err(bad)?;
    let owner = users::NewUser {
        username: validate::normalize_username(&body.owner_username).map_err(bad)?,
        display_name: validate::normalize_name(&body.owner_display_name).map_err(bad)?,
        email: None,
        phone: validate::optional(body.owner_phone.as_deref())
            .map(validate::normalize_phone)
            .transpose()
            .map_err(bad)?,
        role: OWNER.to_owned(),
    };

    let id = Uuid::new_v4();
    let mut tx = state.pool.begin().await?;
    sqlx::query("INSERT INTO tenants (id, code, name, status, expires_at) VALUES ($1, $2, $3, $4, $5)")
        .bind(id)
        .bind(&code)
        .bind(&name)
        .bind(&status)
        .bind(body.expires_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                AppError::Conflict("Mã cửa hàng đã được dùng.".to_owned())
            }
            _ => e.into(),
        })?;
    db::set_tenant(&mut tx, id).await?;
    shops::insert_shop(&mut tx, id, &shop_name, None, None).await?;
    stations::insert_default_stations(&mut tx, id).await?;
    let (owner_id, password) = users::insert_user(&mut tx, id, &owner).await?;
    let tenant = fetch_tenant(&mut tx, id).await?;
    let entry = Entry::platform(&admin, Some(id), "tenant.create", "tenant", id, &code).changes(json!({
        "name": { "to": name }, "status": { "to": status }, "shopName": { "to": shop_name },
        "ownerUsername": { "to": owner.username }, "ownerId": { "to": owner_id },
    }));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    tracing::info!(admin = %admin.id, tenant = %id, code, "tạo cửa hàng");
    Ok(Json(CreatedTenant {
        tenant,
        owner_username: owner.username,
        temporary_password: password,
    }))
}

/// `Option<Option<T>>`: thiếu trường → `None` (giữ nguyên); `null` → `Some(None)` (xoá).
fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTenant {
    name: Option<String>,
    status: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    expires_at: Option<Option<DateTime<Utc>>>,
    plan: Option<String>,
}

pub async fn update_tenant(
    admin: PlatformUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateTenant>,
) -> AppResult<Json<TenantAdminDto>> {
    let name = body
        .name
        .as_deref()
        .map(validate::normalize_name)
        .transpose()
        .map_err(bad)?;
    let status = body.status.as_deref().map(normalize_status).transpose().map_err(bad)?;
    let plan = body
        .plan
        .as_deref()
        .map(|p| validate::normalize_text(p, 50, "Gói không được để trống.", "Tên gói tối đa 50 ký tự."))
        .transpose()
        .map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, id).await?;
    let before = audit::json_of(&fetch_tenant(&mut tx, id).await?);
    sqlx::query(
        "UPDATE tenants SET name = COALESCE($2, name), status = COALESCE($3, status), \
           expires_at = CASE WHEN $4 THEN $5 ELSE expires_at END, plan = COALESCE($6, plan), updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(&status)
    .bind(body.expires_at.is_some())
    .bind(body.expires_at.flatten())
    .bind(&plan)
    .execute(&mut *tx)
    .await?;
    let tenant = fetch_tenant(&mut tx, id).await?;
    let entry = Entry::platform(&admin, Some(id), "tenant.update", "tenant", id, &tenant.code).changes(audit::diff(
        Some(&before),
        Some(&audit::json_of(&tenant)),
        &["active"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    tracing::info!(admin = %admin.id, tenant = %id, ?status, "sửa cửa hàng");
    Ok(Json(tenant))
}

// ----------------------------------------------------------------------
// Hỗ trợ tài khoản trong một cửa hàng.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TenantUserDto {
    id: Uuid,
    username: String,
    display_name: String,
    role: String,
    disabled_at: Option<DateTime<Utc>>,
    last_login_at: Option<DateTime<Utc>>,
}

/// Chỉ thông tin tối thiểu để chọn người cần hỗ trợ. Có ghi nhật ký vào cửa hàng.
pub async fn list_tenant_users(
    admin: PlatformUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<TenantUserDto>>> {
    let mut tx = db::tenant_tx(&state.pool, id).await?;
    let tenant = fetch_tenant(&mut tx, id).await?;
    let items = sqlx::query_as(
        "SELECT id, username, display_name, role, disabled_at, last_login_at FROM users \
         ORDER BY disabled_at IS NOT NULL, username",
    )
    .fetch_all(&mut *tx)
    .await?;
    let entry = Entry::platform(&admin, Some(id), "platform.view_users", "tenant", id, &tenant.code);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
pub struct SupportAction {
    /// Lý do hỗ trợ (bắt buộc, ghi nhật ký).
    reason: String,
}

pub async fn reset_tenant_user_password(
    admin: PlatformUser,
    State(state): State<AppState>,
    Path((tenant_id, user_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<SupportAction>,
) -> AppResult<Json<users::WithTemporaryPassword>> {
    let reason =
        validate::normalize_text(&body.reason, 500, "Nhập lý do hỗ trợ.", "Lý do tối đa 500 ký tự.").map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, tenant_id).await?;
    fetch_tenant(&mut tx, tenant_id).await?;
    let (user, password) = users::reset_password_in(&mut tx, user_id).await?;
    let entry = Entry::platform(
        &admin,
        Some(tenant_id),
        "user.reset_password",
        "user",
        user_id,
        &user.username,
    )
    .changes(json!({ "reason": reason }));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    tracing::info!(admin = %admin.id, tenant = %tenant_id, user = %user_id, "nền tảng đặt lại mật khẩu");
    Ok(Json(users::WithTemporaryPassword {
        user,
        temporary_password: password,
    }))
}
