//! Lỗi API → JSON `{ status, message }` (frontend đọc `message`; vài lỗi có thêm `code`).
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden,
    NotFound(String),
    Conflict(String),
    /// Còn mật khẩu tạm: mọi API trừ `/auth/me`, `/me/password` trả 403 với `code` để frontend chuyển màn đổi mật khẩu.
    MustChangePassword,
    /// Cửa hàng bị khoá / hết hạn: 403 với `code` để frontend báo và đăng xuất.
    TenantInactive,
    Internal(anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message, code) = match self {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m, None),
            AppError::Unauthorized(m) => (StatusCode::UNAUTHORIZED, m, None),
            AppError::Forbidden => (
                StatusCode::FORBIDDEN,
                "Bạn không có quyền thực hiện thao tác này.".to_owned(),
                None,
            ),
            AppError::NotFound(m) => (StatusCode::NOT_FOUND, m, None),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m, None),
            AppError::MustChangePassword => (
                StatusCode::FORBIDDEN,
                "Cần đổi mật khẩu trước khi tiếp tục.".to_owned(),
                Some("must_change_password"),
            ),
            AppError::TenantInactive => (
                StatusCode::FORBIDDEN,
                "Cửa hàng đang bị tạm khoá hoặc đã hết hạn sử dụng. Liên hệ nhà cung cấp phần mềm.".to_owned(),
                Some("tenant_inactive"),
            ),
            AppError::Internal(error) => {
                tracing::error!(error = ?error, "internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, "Lỗi hệ thống.".to_owned(), None)
            }
        };
        let mut body = json!({ "status": status.as_u16(), "message": message });
        if let Some(code) = code {
            body["code"] = json!(code);
        }
        (status, Json(body)).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        if matches!(error, sqlx::Error::RowNotFound) {
            return AppError::NotFound("Không tìm thấy.".to_owned());
        }
        if let sqlx::Error::Database(db) = &error
            && db.is_unique_violation()
        {
            return AppError::Conflict("Dữ liệu đã tồn tại.".to_owned());
        }
        AppError::Internal(error.into())
    }
}

impl From<anyhow::Error> for AppError {
    fn from(error: anyhow::Error) -> Self {
        AppError::Internal(error)
    }
}

/// Trùng khoá duy nhất → 409 với thông báo cụ thể; lỗi khác giữ nguyên cách đổi mặc định.
pub fn unique_as(message: &'static str) -> impl FnOnce(sqlx::Error) -> AppError {
    move |error| match &error {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::Conflict(message.to_owned()),
        _ => error.into(),
    }
}
