//! Lỗi API → JSON `{ status, message }` (frontend đọc `message`; vài lỗi có thêm `code`).
use axum::http::{header, HeaderValue, StatusCode};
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
    /// Người được thao tác hộ (xếp ca, thêm lượt chấm, tạo đơn nghỉ) đã bị khoá tài khoản: 400, `code = user_disabled`.
    UserDisabled,
    /// Dữ liệu thuộc tháng đã chốt lương (ngày 1 của tháng đó): 409, `code = payroll_locked`.
    PayrollLocked(chrono::NaiveDate),
    /// Chốt lương tháng chưa kết thúc theo ngày kinh doanh: 409, `code = month_not_ended`.
    MonthNotEnded(chrono::NaiveDate),
    /// Thao tác cần tháng đang chốt lương (mở lại, đã trả): 409, `code = payroll_not_locked`.
    PayrollNotLocked(chrono::NaiveDate),
    /// Phiếu lương đã đánh dấu đã trả: 409, `code = already_paid`.
    AlreadyPaid(String),
    /// Thao tác bắt buộc có lý do: 400, `code = reason_required`.
    ReasonRequired,
    /// Sai quá nhiều lần (đăng nhập / đổi mật khẩu): 429 + `Retry-After`, `code = too_many_attempts`.
    TooManyAttempts {
        retry_after_secs: u64,
    },
    Internal(anyhow::Error),
}

/// Thông điệp khi người được thao tác hộ đã bị khoá (`AppError::UserDisabled`, lý do bỏ qua khi chép tuần).
pub const USER_DISABLED_MESSAGE: &str = "Tài khoản đã bị khoá.";

pub type AppResult<T> = Result<T, AppError>;

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let retry_after = match &self {
            AppError::TooManyAttempts { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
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
            AppError::UserDisabled => (
                StatusCode::BAD_REQUEST,
                USER_DISABLED_MESSAGE.to_owned(),
                Some("user_disabled"),
            ),
            AppError::PayrollLocked(month) => (
                StatusCode::CONFLICT,
                format!(
                    "Tháng {} đã chốt lương. Mở lại kỳ lương trước khi thay đổi.",
                    month.format("%m/%Y")
                ),
                Some("payroll_locked"),
            ),
            AppError::MonthNotEnded(month) => (
                StatusCode::CONFLICT,
                format!(
                    "Tháng {} chưa kết thúc nên chưa chốt lương được.",
                    month.format("%m/%Y")
                ),
                Some("month_not_ended"),
            ),
            AppError::PayrollNotLocked(month) => (
                StatusCode::CONFLICT,
                format!("Tháng {} chưa chốt lương.", month.format("%m/%Y")),
                Some("payroll_not_locked"),
            ),
            AppError::AlreadyPaid(m) => (StatusCode::CONFLICT, m, Some("already_paid")),
            AppError::ReasonRequired => (
                StatusCode::BAD_REQUEST,
                "Cần nhập lý do.".to_owned(),
                Some("reason_required"),
            ),
            AppError::TooManyAttempts { retry_after_secs } => (
                StatusCode::TOO_MANY_REQUESTS,
                format!(
                    "Bạn đã nhập sai quá nhiều lần. Thử lại sau {} phút.",
                    crate::throttle::minutes(retry_after_secs)
                ),
                Some("too_many_attempts"),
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
        let mut response = (status, Json(body)).into_response();
        if let Some(secs) = retry_after {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(secs));
        }
        response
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
