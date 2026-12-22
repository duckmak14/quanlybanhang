//! Người dùng cửa hàng: POST /api/auth/login, GET /api/auth/me, POST /api/me/password.
use crate::audit::{self, Entry};
use crate::auth::{self, SessionUser, TENANT_ACTIVE_SQL};
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::throttle::{self, ClientIp, LoginKeys};
use crate::validate;
use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, FromRow};
use std::time::Instant;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    /// Mã cửa hàng (`tenants.code`).
    tenant_code: String,
    username: String,
    password: String,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TenantDto {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub status: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub timezone: String,
    /// Mốc đổi ngày làm việc (giờ địa phương): trước giờ này vẫn tính là ngày hôm trước.
    pub day_start_hour: i16,
    /// Du di muộn / về sớm (phút).
    pub late_grace_minutes: i16,
    /// Được chấm vào sớm tối đa trước giờ ca (phút).
    pub early_checkin_minutes: i16,
    /// Phép năm mặc định (ngày, bước 0,5) khi chưa đặt riêng cho người.
    pub default_leave_days: f64,
    /// Cài đặt lương (Q13 của docs/plans/payroll.md): `null` khi người xem không phải Chủ quán.
    pub standard_workdays: Option<i16>,
    pub overtime_multiplier: Option<f64>,
    pub late_penalty_amount: Option<i64>,
    pub absence_penalty_amount: Option<i64>,
}

/// `show_payroll`: người xem là Chủ quán; không thì cài đặt lương là `null`.
pub async fn fetch_tenant(tx: &mut Tx, tenant_id: Uuid, show_payroll: bool) -> AppResult<TenantDto> {
    Ok(sqlx::query_as(
        "SELECT id, code, name, status, expires_at, timezone, day_start_hour, late_grace_minutes, \
               early_checkin_minutes, default_leave_days::float8 AS default_leave_days, \
               CASE WHEN $2 THEN standard_workdays END AS standard_workdays, \
               CASE WHEN $2 THEN overtime_multiplier::float8 END AS overtime_multiplier, \
               CASE WHEN $2 THEN late_penalty_amount END AS late_penalty_amount, \
               CASE WHEN $2 THEN absence_penalty_amount END AS absence_penalty_amount \
         FROM tenants WHERE id = $1",
    )
    .bind(tenant_id)
    .bind(show_payroll)
    .fetch_one(&mut **tx)
    .await?)
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ShopRef {
    pub id: Uuid,
    pub name: String,
}

#[derive(FromRow)]
struct MeRow {
    id: Uuid,
    username: String,
    display_name: String,
    email: Option<String>,
    phone: Option<String>,
    role: String,
    must_change_password: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeDto {
    id: Uuid,
    username: String,
    display_name: String,
    email: Option<String>,
    phone: Option<String>,
    role: String,
    /// Đang dùng mật khẩu tạm: web chuyển thẳng tới màn đổi mật khẩu.
    must_change_password: bool,
    tenant: TenantDto,
    /// Quán được làm việc: Chủ quán thấy mọi quán, người khác thấy quán được gán.
    shops: Vec<ShopRef>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponse {
    access_token: String,
    user: MeDto,
}

/// Quán mà người dùng được làm việc (trong transaction của tenant).
pub async fn visible_shops(tx: &mut Tx, user_id: Uuid, role: &str) -> AppResult<Vec<ShopRef>> {
    Ok(sqlx::query_as(
        "SELECT s.id, s.name FROM shops s \
         WHERE $2 = 'Owner' OR EXISTS (SELECT 1 FROM user_shops us WHERE us.shop_id = s.id AND us.user_id = $1) \
         ORDER BY s.name, s.id",
    )
    .bind(user_id)
    .bind(role)
    .fetch_all(&mut **tx)
    .await?)
}

async fn me_dto(tx: &mut Tx, tenant_id: Uuid, user_id: Uuid) -> AppResult<MeDto> {
    let u: MeRow = sqlx::query_as(
        "SELECT id, username, display_name, email, phone, role, must_change_password FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::Unauthorized("Tài khoản không còn tồn tại.".to_owned()))?;
    let tenant = fetch_tenant(tx, tenant_id, u.role == auth::OWNER).await?;
    let shops = visible_shops(tx, u.id, &u.role).await?;
    Ok(MeDto {
        id: u.id,
        username: u.username,
        display_name: u.display_name,
        email: u.email,
        phone: u.phone,
        role: u.role,
        must_change_password: u.must_change_password,
        tenant,
        shops,
    })
}

#[derive(FromRow)]
struct TenantLogin {
    id: Uuid,
    active: bool,
}

#[derive(FromRow)]
struct UserLogin {
    id: Uuid,
    username: String,
    password_hash: String,
    disabled: bool,
}

/// Username / mã cửa hàng nhập vào lưu tối đa chừng này ký tự vào nhật ký.
const AUDIT_INPUT_MAX: usize = 100;

pub async fn login(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> AppResult<Json<LoginResponse>> {
    let invalid = || AppError::Unauthorized("Mã cửa hàng, tên đăng nhập hoặc mật khẩu không đúng.".to_owned());
    let code = body.tenant_code.trim().to_lowercase();
    let username: String = body
        .username
        .trim()
        .to_lowercase()
        .chars()
        .take(AUDIT_INPUT_MAX)
        .collect();
    let short_code = throttle::clip(&code);

    // Kiểm chặn trước khi tra DB / bcrypt. Mã cửa hàng / tên đăng nhập không tồn tại bị chặn y như có thật.
    let keys = LoginKeys::new("", &format!("{short_code}:{username}"), &ip);
    if let Some(left) = state.throttle.blocked_for(&keys.all(), Instant::now()) {
        tracing::warn!(%ip, code = %short_code, %username, "đăng nhập: đang bị chặn vì sai quá nhiều lần");
        return Err(throttle::too_many(left));
    }

    let tenant: Option<TenantLogin> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT t.id, {TENANT_ACTIVE_SQL} AS active FROM tenants t WHERE t.code = $1"
    )))
    .bind(&code)
    .fetch_optional(&state.pool)
    .await?;
    let Some(tenant) = tenant else {
        tracing::info!(code = %short_code, "đăng nhập: mã cửa hàng không tồn tại");
        // Không có cửa hàng: chỉ đếm theo IP (không có nơi ghi nhật ký).
        if state.throttle.fail(&keys.ip, throttle::IP, Instant::now()) {
            tracing::warn!(%ip, "đăng nhập: bắt đầu chặn IP vì sai quá nhiều lần");
        }
        return Err(invalid());
    };

    let mut tx = db::tenant_tx(&state.pool, tenant.id).await?;
    let user: Option<UserLogin> = sqlx::query_as(
        "SELECT id, username, password_hash, disabled_at IS NOT NULL AS disabled FROM users WHERE username = $1",
    )
    .bind(&username)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user) = user else {
        audit_login(&mut tx, tenant.id, None, &username, Some("unknown_user")).await?;
        record_failure(&state, &mut tx, tenant.id, None, &username, &keys, &ip).await?;
        tx.commit().await?;
        return Err(invalid());
    };

    if !auth::verify_password(body.password, user.password_hash.clone()).await? {
        audit_login(
            &mut tx,
            tenant.id,
            Some(user.id),
            &user.username,
            Some("wrong_password"),
        )
        .await?;
        record_failure(&state, &mut tx, tenant.id, Some(user.id), &user.username, &keys, &ip).await?;
        tx.commit().await?;
        return Err(invalid());
    }
    // Đúng mật khẩu: máy này hết bị đếm với tài khoản này (khoá `ip` / `acct` giữ nguyên).
    state.throttle.clear(&keys.acct_ip);
    // Báo khoá chỉ sau khi mật khẩu đúng: người không biết mật khẩu không dò được tài khoản nào bị khoá.
    if user.disabled {
        audit_login(&mut tx, tenant.id, Some(user.id), &user.username, Some("disabled")).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized("Tài khoản đã bị khoá.".to_owned()));
    }
    if !tenant.active {
        audit_login(
            &mut tx,
            tenant.id,
            Some(user.id),
            &user.username,
            Some("tenant_inactive"),
        )
        .await?;
        tx.commit().await?;
        return Err(AppError::TenantInactive);
    }

    sqlx::query("UPDATE users SET last_login_at = now() WHERE id = $1")
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    audit_login(&mut tx, tenant.id, Some(user.id), &user.username, None).await?;
    let me = me_dto(&mut tx, tenant.id, user.id).await?;
    tx.commit().await?;

    let access_token = state.jwt.issue_tenant(user.id, tenant.id)?;
    Ok(Json(LoginResponse { access_token, user: me }))
}

/// Ghi lần sai vào bộ đếm; khoá nào vừa bắt đầu bị chặn thì ghi `login.throttled` vào nhật ký cửa hàng (một dòng mỗi
/// lần bắt đầu chặn, các lần bị từ chối sau đó không ghi). Không chứa mật khẩu.
async fn record_failure(
    state: &AppState,
    tx: &mut Tx,
    tenant_id: Uuid,
    user_id: Option<Uuid>,
    username: &str,
    keys: &LoginKeys,
    ip: &str,
) -> AppResult<()> {
    for scope in keys.fail(&state.throttle, Instant::now()) {
        tracing::warn!(%ip, tenant = %tenant_id, %username, scope, "đăng nhập: bắt đầu chặn vì sai quá nhiều lần");
        let entry = Entry {
            tenant_id: Some(tenant_id),
            actor_id: user_id,
            actor_label: username.to_owned(),
            source: "web",
            action: "login.throttled",
            target_type: "user",
            target_id: user_id.map(|id| id.to_string()),
            target_label: Some(username.to_owned()),
            changes: json!({ "scope": scope, "ip": ip }),
        };
        audit::record(tx, &entry).await?;
    }
    Ok(())
}

/// Ghi `auth.login` (reason = None) hoặc `auth.login_failed`. Không bao giờ ghi mật khẩu.
async fn audit_login(
    tx: &mut Tx,
    tenant_id: Uuid,
    user_id: Option<Uuid>,
    username: &str,
    reason: Option<&str>,
) -> AppResult<()> {
    let entry = Entry {
        tenant_id: Some(tenant_id),
        actor_id: user_id,
        actor_label: username.to_owned(),
        source: "web",
        action: if reason.is_some() {
            "auth.login_failed"
        } else {
            "auth.login"
        },
        target_type: "user",
        target_id: user_id.map(|id| id.to_string()),
        target_label: Some(username.to_owned()),
        changes: reason.map_or_else(|| json!({}), |r| json!({ "reason": r })),
    };
    audit::record(tx, &entry).await?;
    Ok(())
}

/// Cho phép cả khi còn mật khẩu tạm: web đọc `mustChangePassword` để chuyển màn đổi mật khẩu.
pub async fn me(current: SessionUser, State(state): State<AppState>) -> AppResult<Json<MeDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let me = me_dto(&mut tx, current.tenant_id, current.id).await?;
    tx.commit().await?;
    Ok(Json(me))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePassword {
    current_password: String,
    new_password: String,
}

/// Đổi mật khẩu của chính mình (kể cả mật khẩu tạm). Các phiên khác bị đăng xuất; phiên này nhận token mới.
pub async fn change_password(
    current: SessionUser,
    State(state): State<AppState>,
    Json(body): Json<ChangePassword>,
) -> AppResult<Json<LoginResponse>> {
    let key = format!("chpw:{}", current.id);
    if let Some(left) = state.throttle.blocked_for(&[&key], Instant::now()) {
        tracing::warn!(user = %current.id, "đổi mật khẩu: đang bị chặn vì sai mật khẩu hiện tại quá nhiều lần");
        return Err(throttle::too_many(left));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(current.id)
        .fetch_one(&mut *tx)
        .await?;
    if !auth::verify_password(body.current_password.clone(), hash).await? {
        if state.throttle.fail(&key, throttle::CHANGE_PASSWORD, Instant::now()) {
            tracing::warn!(user = %current.id, "đổi mật khẩu: bắt đầu chặn vì sai mật khẩu hiện tại quá nhiều lần");
        }
        return Err(validate::bad("Mật khẩu hiện tại không đúng."));
    }
    state.throttle.clear(&key);
    validate::validate_new_password(&body.current_password, &body.new_password).map_err(validate::bad)?;
    let hash = auth::hash_password(body.new_password).await?;
    sqlx::query(
        "UPDATE users SET password_hash = $2, must_change_password = false, tokens_valid_after = now(), \
           updated_at = now() WHERE id = $1",
    )
    .bind(current.id)
    .bind(hash)
    .execute(&mut *tx)
    .await?;
    let entry = Entry {
        tenant_id: Some(current.tenant_id),
        actor_id: Some(current.id),
        actor_label: current.username.clone(),
        source: "web",
        action: "auth.change_password",
        target_type: "user",
        target_id: Some(current.id.to_string()),
        target_label: Some(current.username.clone()),
        changes: json!({}),
    };
    audit::record(&mut tx, &entry).await?;
    let me = me_dto(&mut tx, current.tenant_id, current.id).await?;
    tx.commit().await?;
    tracing::info!(user = %current.id, tenant = %current.tenant_id, "người dùng đổi mật khẩu");

    let access_token = state.jwt.issue_tenant(current.id, current.tenant_id)?;
    Ok(Json(LoginResponse { access_token, user: me }))
}
