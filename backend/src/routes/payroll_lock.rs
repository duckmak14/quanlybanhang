//! Tháng đã chốt lương (docs/plans/payroll.md, Q11 và quy ước suy ra): dữ liệu thuộc tháng đã chốt không thêm / huỷ
//! được (409 `payroll_locked`), phải mở lại kỳ trước.
//!
//! Chống đua với thao tác chốt: hai bên cùng khoá dòng `tenants` của cửa hàng, **trước mọi khoá khác** trong
//! transaction:
//! - Ghi dữ liệu lương (các hàm dưới đây): `FOR SHARE` — nhiều người nhập song song được.
//! - Chốt / mở lại (`hold_exclusive`): `FOR NO KEY UPDATE`, rồi mới đọc dữ liệu
//!   tính lương và ghi `payroll_runs`. Khoá này chờ mọi lượt nhập đang dở và chặn lượt mới tới khi commit; đổi cài đặt
//!   lương (`UPDATE tenants`) cũng bị xếp hàng; khoá ngoại (`FOR KEY SHARE`) của bán hàng, chấm công không bị chặn.
//!
//! Lệnh khoá và lệnh đọc `payroll_runs` phải tách nhau: READ COMMITTED chụp lại dữ liệu theo từng lệnh, nên lệnh đọc
//! sau khi có khoá mới thấy kỳ vừa chốt.
use crate::db::Tx;
use crate::error::{AppError, AppResult};
use chrono::{Datelike, NaiveDate};

/// Ngày 1 của tháng chứa `date`.
pub fn month_start(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// Khoá chia sẻ: chờ thao tác chốt / mở lại đang chạy, chặn thao tác mới tới khi commit.
pub async fn hold(tx: &mut Tx) -> AppResult<()> {
    sqlx::query("SELECT 1 FROM tenants WHERE id = app_tenant_id() FOR SHARE")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Chốt / mở lại: gọi đầu tiên trong transaction, trước mọi truy vấn khác.
pub async fn hold_exclusive(tx: &mut Tx) -> AppResult<()> {
    sqlx::query("SELECT 1 FROM tenants WHERE id = app_tenant_id() FOR NO KEY UPDATE")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Tháng chứa `date` đang chốt hay không (chỉ để hiển thị, không khoá).
pub async fn is_month_locked(tx: &mut Tx, date: NaiveDate) -> AppResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM payroll_runs WHERE month = $1 AND status = 'locked')")
            .bind(month_start(date))
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// Dữ liệu chỉ thuộc một tháng (điều chỉnh, ứng lương): chặn khi tháng chứa `date` đã chốt.
pub async fn ensure_month_open(tx: &mut Tx, date: NaiveDate) -> AppResult<()> {
    hold(tx).await?;
    if is_month_locked(tx, date).await? {
        return Err(AppError::PayrollLocked(month_start(date)));
    }
    Ok(())
}

/// Dữ liệu có hiệu lực từ `date` trở đi (mức lương, phụ cấp): chặn khi tháng chứa `date` **hoặc bất kỳ tháng nào sau
/// đó** đã chốt, vì hiệu lực lùi về trước cũng đổi lương của tháng ấy.
pub async fn ensure_open_from(tx: &mut Tx, date: NaiveDate) -> AppResult<()> {
    hold(tx).await?;
    let locked: Option<NaiveDate> =
        sqlx::query_scalar("SELECT max(month) FROM payroll_runs WHERE month >= $1 AND status = 'locked'")
            .bind(month_start(date))
            .fetch_one(&mut **tx)
            .await?;
    match locked {
        Some(month) => Err(AppError::PayrollLocked(month)),
        None => Ok(()),
    }
}
