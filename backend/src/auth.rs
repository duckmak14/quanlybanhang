//! JWT (HS256) cho hai loại tài khoản, tách bằng `aud`:
//! - `tenant`: người dùng của một cửa hàng (claim `tid` = tenant). Extractor [`SessionUser`] / [`CurrentUser`].
//! - `platform`: tài khoản nền tảng (SuperAdmin). Extractor [`PlatformSession`] / [`PlatformUser`].
//!
//! Token hợp lệ chưa đủ: mỗi request đọc lại tài khoản (và trạng thái cửa hàng) để khoá / đổi quyền / đặt lại mật khẩu /
//! khoá cửa hàng có hiệu lực ngay. Quyền lấy từ DB, không lấy từ token.
use crate::config::JwtConfig;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const OWNER: &str = "Owner";
pub const MANAGER: &str = "Manager";
pub const STAFF: &str = "Staff";

const AUD_TENANT: &str = "tenant";
const AUD_PLATFORM: &str = "platform";

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    /// Tenant của người dùng; `None` với token nền tảng.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tid: Option<Uuid>,
    pub aud: String,
    pub iss: String,
    pub iat: i64,
    pub exp: i64,
}

pub struct Jwt {
    encoding: EncodingKey,
    decoding: DecodingKey,
    tenant: Validation,
    platform: Validation,
    issuer: String,
    expiration_minutes: i64,
}

impl Jwt {
    pub fn new(config: &JwtConfig) -> Self {
        let validation = |aud: &str| {
            let mut v = Validation::new(Algorithm::HS256);
            v.set_issuer(&[config.issuer.as_str()]);
            v.set_audience(&[aud]);
            v
        };
        Self {
            encoding: EncodingKey::from_secret(config.secret.as_bytes()),
            decoding: DecodingKey::from_secret(config.secret.as_bytes()),
            tenant: validation(AUD_TENANT),
            platform: validation(AUD_PLATFORM),
            issuer: config.issuer.clone(),
            expiration_minutes: config.expiration_minutes,
        }
    }

    fn issue(&self, sub: Uuid, tid: Option<Uuid>, aud: &str) -> AppResult<String> {
        let now = Utc::now().timestamp();
        let claims = Claims {
            sub,
            tid,
            aud: aud.to_owned(),
            iss: self.issuer.clone(),
            iat: now,
            exp: now + self.expiration_minutes * 60,
        };
        jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &self.encoding)
            .map_err(|e| AppError::Internal(e.into()))
    }

    pub fn issue_tenant(&self, user_id: Uuid, tenant_id: Uuid) -> AppResult<String> {
        self.issue(user_id, Some(tenant_id), AUD_TENANT)
    }

    pub fn issue_platform(&self, platform_user_id: Uuid) -> AppResult<String> {
        self.issue(platform_user_id, None, AUD_PLATFORM)
    }

    fn decode(&self, token: &str, validation: &Validation) -> AppResult<Claims> {
        jsonwebtoken::decode::<Claims>(token, &self.decoding, validation)
            .map(|data| data.claims)
            .map_err(|_| AppError::Unauthorized("Phiên đăng nhập không hợp lệ hoặc đã hết hạn.".to_owned()))
    }

    pub fn decode_tenant(&self, token: &str) -> AppResult<(Uuid, Uuid, i64)> {
        let claims = self.decode(token, &self.tenant)?;
        let tid = claims
            .tid
            .ok_or_else(|| AppError::Unauthorized("Phiên đăng nhập không hợp lệ.".to_owned()))?;
        Ok((claims.sub, tid, claims.iat))
    }

    pub fn decode_platform(&self, token: &str) -> AppResult<(Uuid, i64)> {
        let claims = self.decode(token, &self.platform)?;
        Ok((claims.sub, claims.iat))
    }
}

/// `Authorization: Bearer <token>`.
pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

/// Token cấp (`iat`, giây) trước `tokens_valid_after` thì hết hiệu lực. `iat` chỉ có giây nên so theo giây (làm tròn
/// xuống): người dùng tự đổi mật khẩu đặt `now()` để token mới cấp cùng giây vẫn dùng được; khoá / đặt lại mật khẩu
/// đặt đầu giây kế tiếp để thu hồi cả token cấp trong giây hiện tại.
pub fn session_revoked(iat: i64, tokens_valid_after: Option<DateTime<Utc>>) -> bool {
    tokens_valid_after.is_some_and(|t| iat < t.timestamp())
}

/// Biểu thức SQL: cửa hàng còn được dùng (bảng `tenants` alias `t`).
pub const TENANT_ACTIVE_SQL: &str = "(t.status <> 'suspended' AND (t.expires_at IS NULL OR t.expires_at > now()))";

fn not_logged_in() -> AppError {
    AppError::Unauthorized("Chưa đăng nhập.".to_owned())
}

fn session_expired() -> AppError {
    AppError::Unauthorized("Phiên đăng nhập đã hết hiệu lực, hãy đăng nhập lại.".to_owned())
}

// ----------------------------------------------------------------------
// Người dùng cửa hàng.

/// Người dùng cửa hàng đang đăng nhập, kể cả khi còn phải đổi mật khẩu tạm. Chỉ dùng cho `/auth/me` và `/me/password`.
pub struct SessionUser {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub username: String,
    pub role: String,
    pub must_change_password: bool,
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    username: String,
    role: String,
    disabled: bool,
    must_change_password: bool,
    tokens_valid_after: Option<DateTime<Utc>>,
    tenant_active: bool,
}

impl FromRequestParts<AppState> for SessionUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = bearer(&parts.headers).ok_or_else(not_logged_in)?;
        let (user_id, tenant_id, iat) = state.jwt.decode_tenant(token)?;
        let mut tx = db::tenant_tx(&state.pool, tenant_id).await?;
        let row: Option<SessionRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT u.username, u.role, u.disabled_at IS NOT NULL AS disabled, u.must_change_password, \
               u.tokens_valid_after, {TENANT_ACTIVE_SQL} AS tenant_active \
             FROM users u JOIN tenants t ON t.id = u.tenant_id WHERE u.id = $1"
        )))
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        let row = row.ok_or_else(|| AppError::Unauthorized("Tài khoản không còn tồn tại.".to_owned()))?;
        if row.disabled {
            return Err(AppError::Unauthorized("Tài khoản đã bị khoá.".to_owned()));
        }
        if session_revoked(iat, row.tokens_valid_after) {
            return Err(session_expired());
        }
        if !row.tenant_active {
            return Err(AppError::TenantInactive);
        }
        Ok(Self {
            id: user_id,
            tenant_id,
            username: row.username,
            role: row.role,
            must_change_password: row.must_change_password,
        })
    }
}

/// Người dùng cửa hàng đang đăng nhập và đã đổi mật khẩu tạm (nếu có). Thêm vào tham số handler để bắt buộc đăng nhập.
pub struct CurrentUser {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub username: String,
    pub role: String,
}

impl CurrentUser {
    pub fn is_owner(&self) -> bool {
        self.role == OWNER
    }

    pub fn require_owner(&self) -> AppResult<()> {
        if self.is_owner() {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }

    /// Chủ quán hoặc Quản lý (không xét quán; quyền theo quán dùng `routes::shops::require_shop`).
    pub fn require_manager(&self) -> AppResult<()> {
        if self.is_owner() || self.role == MANAGER {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let session = SessionUser::from_request_parts(parts, state).await?;
        if session.must_change_password {
            return Err(AppError::MustChangePassword);
        }
        Ok(Self {
            id: session.id,
            tenant_id: session.tenant_id,
            username: session.username,
            role: session.role,
        })
    }
}

// ----------------------------------------------------------------------
// Tài khoản nền tảng.

/// Tài khoản nền tảng đang đăng nhập, kể cả khi còn mật khẩu tạm (chỉ cho `me` và đổi mật khẩu).
pub struct PlatformSession {
    pub id: Uuid,
    pub username: String,
    pub must_change_password: bool,
}

#[derive(sqlx::FromRow)]
struct PlatformRow {
    username: String,
    disabled: bool,
    must_change_password: bool,
    tokens_valid_after: Option<DateTime<Utc>>,
}

impl FromRequestParts<AppState> for PlatformSession {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = bearer(&parts.headers).ok_or_else(not_logged_in)?;
        let (id, iat) = state.jwt.decode_platform(token)?;
        let row: PlatformRow = sqlx::query_as(
            "SELECT username, disabled_at IS NOT NULL AS disabled, must_change_password, tokens_valid_after \
             FROM platform_users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Tài khoản không còn tồn tại.".to_owned()))?;
        if row.disabled {
            return Err(AppError::Unauthorized("Tài khoản đã bị khoá.".to_owned()));
        }
        if session_revoked(iat, row.tokens_valid_after) {
            return Err(session_expired());
        }
        Ok(Self {
            id,
            username: row.username,
            must_change_password: row.must_change_password,
        })
    }
}

/// Tài khoản nền tảng đang đăng nhập và đã đổi mật khẩu tạm.
pub struct PlatformUser {
    pub id: Uuid,
    pub username: String,
}

impl FromRequestParts<AppState> for PlatformUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let session = PlatformSession::from_request_parts(parts, state).await?;
        if session.must_change_password {
            return Err(AppError::MustChangePassword);
        }
        Ok(Self {
            id: session.id,
            username: session.username,
        })
    }
}

/// So mật khẩu với hash bcrypt (tốn CPU: chạy ngoài luồng async).
pub async fn verify_password(password: String, hash: String) -> AppResult<bool> {
    tokio::task::spawn_blocking(move || bcrypt::verify(password, &hash).unwrap_or(false))
        .await
        .map_err(|e| AppError::Internal(e.into()))
}

pub async fn hash_password(password: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || bcrypt::hash(password, bcrypt::DEFAULT_COST))
        .await
        .map_err(|e| AppError::Internal(e.into()))?
        .map_err(|e| AppError::Internal(e.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt() -> Jwt {
        Jwt::new(&JwtConfig {
            secret: "test-secret-0123456789abcdef-0123456789".to_owned(),
            issuer: "test".to_owned(),
            expiration_minutes: 5,
        })
    }

    #[test]
    fn session_revoked_by_tokens_valid_after() {
        let t: DateTime<Utc> = "2026-12-15T03:00:00.750Z".parse().unwrap();
        let s = t.timestamp();
        assert!(!session_revoked(s - 100, None));
        assert!(session_revoked(s - 1, Some(t)));
        // Token cấp ngay sau khi đổi mật khẩu, cùng giây: vẫn dùng được.
        assert!(!session_revoked(s, Some(t)));
        assert!(!session_revoked(s + 1, Some(t)));
        // Khoá / đặt lại mật khẩu: đầu giây kế tiếp → token cùng giây cũng bị thu hồi.
        let next: DateTime<Utc> = "2026-12-15T03:00:01Z".parse().unwrap();
        assert!(session_revoked(s, Some(next)));
        assert!(!session_revoked(s + 1, Some(next)));
    }

    #[test]
    fn tenant_and_platform_tokens_are_not_interchangeable() {
        let jwt = jwt();
        let (user, tenant, admin) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let tenant_token = jwt.issue_tenant(user, tenant).unwrap();
        let platform_token = jwt.issue_platform(admin).unwrap();

        let (sub, tid, _) = jwt.decode_tenant(&tenant_token).unwrap();
        assert_eq!((sub, tid), (user, tenant));
        assert_eq!(jwt.decode_platform(&platform_token).unwrap().0, admin);

        assert!(jwt.decode_platform(&tenant_token).is_err());
        assert!(jwt.decode_tenant(&platform_token).is_err());
    }

    #[test]
    fn token_from_other_secret_rejected() {
        let other = Jwt::new(&JwtConfig {
            secret: "another-secret-0123456789abcdef-0123456".to_owned(),
            issuer: "test".to_owned(),
            expiration_minutes: 5,
        });
        let token = other.issue_tenant(Uuid::new_v4(), Uuid::new_v4()).unwrap();
        assert!(jwt().decode_tenant(&token).is_err());
    }

    // Mật khẩu dev "admin123", hash do bcrypt 0.17 sinh ra: nâng bcrypt không được làm hỏng hash cũ.
    #[test]
    fn bcrypt_verifies_existing_hashes() {
        let old = "$2b$12$ST6G/QKxXcahvLblsBlZFuCLNHUzBzueRVXRfQgmF7PdXEn02PNai";
        assert!(bcrypt::verify("admin123", old).unwrap());
        assert!(!bcrypt::verify("admin124", old).unwrap());
    }
}
