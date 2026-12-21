use crate::auth::Jwt;
use crate::throttle::Throttle;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt: Arc<Jwt>,
    /// Bộ đếm đăng nhập / đổi mật khẩu sai (trong bộ nhớ của tiến trình).
    pub throttle: Arc<Throttle>,
    /// `Security:TrustForwardedFor`: lấy IP người gọi từ `X-Forwarded-For` (chỉ bật khi chạy sau reverse proxy).
    pub trust_forwarded_for: bool,
}
