//! Bảng công tháng (docs/plans/hr.md mục 3, Q22): GET /api/shops/{id}/timesheet?month=YYYY-MM (Quản lý quán / Chủ
//! quán), GET /api/me/timesheet?month=YYYY-MM (của tôi, mọi quán).
//!
//! - Công, muộn / sớm: tổng các lượt hợp lệ (chưa huỷ) có ngày công trong tháng (ngày bắt đầu ca, hoặc ngày chấm vào
//!   nếu ngoài lịch); bảng công quán chỉ tính lượt ở quán đó.
//! - Vắng (Q22): ca đã kết thúc, không có lượt hợp lệ, không nghỉ có đơn (đánh dấu ca hoặc đơn đã duyệt phủ ngày /
//!   buổi của ca) — tính khi đọc, không lưu.
//! - Nghỉ: số ngày phép năm / không lương / ốm của đơn đã duyệt rơi vào tháng (mọi quán), phép năm đã dùng / còn lại
//!   theo năm của tháng.
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::AppResult;
use crate::routes::attendance::{AttendanceDto, ATTENDANCE_WORK_DATE, SELECT_ATTENDANCE};
use crate::routes::payroll_lock::is_month_locked;
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::timesheet::{self, LeaveSpan};
use crate::validate::bad;
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, FromRow};
use std::collections::HashMap;
use uuid::Uuid;

/// Ca nghỉ có đơn: đã đánh dấu, hoặc có đơn đã duyệt phủ ngày (và buổi, nếu nửa ngày) của ca. Cần alias `s`, `t`.
const ON_LEAVE: &str = "(s.leave_request_id IS NOT NULL OR EXISTS (SELECT 1 FROM leave_requests l \
       WHERE l.user_id = s.user_id AND l.status = 'approved' AND s.work_date BETWEEN l.start_date AND l.end_date \
         AND (l.half IS NULL OR (l.half = 'am') = ((s.starts_at AT TIME ZONE t.timezone)::time < time '12:00'))))";

/// Ca vắng không phép. Cần alias `s`, `t`; bảng lương dùng chung định nghĩa này.
pub(crate) fn absent_sql() -> String {
    format!(
        "(s.ends_at <= now() AND NOT EXISTS (SELECT 1 FROM attendances a WHERE a.shift_id = s.id \
           AND a.voided_at IS NULL) AND NOT {ON_LEAVE})"
    )
}

#[derive(Deserialize)]
pub struct MonthQuery {
    month: Option<String>,
}

fn month_of(q: &MonthQuery) -> AppResult<(NaiveDate, NaiveDate)> {
    timesheet::month_range(q.month.as_deref().unwrap_or("")).map_err(bad)
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LeaveSummary {
    year: i32,
    /// Phép năm của năm (số riêng hoặc mặc định của cửa hàng).
    allowance: f64,
    /// Phép năm đã duyệt trong năm / còn lại (không âm).
    annual_used: f64,
    annual_remaining: f64,
    /// Số ngày nghỉ đã duyệt rơi vào tháng.
    annual_days: f64,
    unpaid_days: f64,
    sick_days: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimesheetRow {
    user_id: Uuid,
    user_name: String,
    role: String,
    worked_minutes: i64,
    late_minutes: i64,
    late_count: i64,
    early_minutes: i64,
    early_count: i64,
    /// Lượt hợp lệ trong tháng.
    attendance_count: i64,
    /// Lượt ngoài lịch chưa duyệt (chưa tính công).
    unapproved_count: i64,
    /// Lượt còn mở (chưa chấm ra).
    open_count: i64,
    /// Ca đã xếp trong tháng / ca vắng / ca nghỉ có đơn.
    scheduled_shifts: i64,
    absent_shifts: i64,
    leave_shifts: i64,
    leave: LeaveSummary,
}

#[derive(FromRow)]
struct AttendanceAgg {
    user_id: Uuid,
    worked: i64,
    late: i64,
    late_count: i64,
    early: i64,
    early_count: i64,
    total: i64,
    unapproved: i64,
    open: i64,
}

#[derive(FromRow)]
struct ShiftAgg {
    user_id: Uuid,
    total: i64,
    absent: i64,
    on_leave: i64,
}

#[derive(FromRow)]
struct LeaveRow {
    user_id: Uuid,
    kind: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
    half: bool,
    annual_days: f64,
}

/// Dòng bảng công của `users` (id, tên, vai trò) trong `[from, to]`; `shop` = chỉ tính công / ca ở quán đó.
async fn build_rows(
    tx: &mut Tx,
    users: Vec<(Uuid, String, String)>,
    shop: Option<Uuid>,
    (from, to): (NaiveDate, NaiveDate),
) -> AppResult<Vec<TimesheetRow>> {
    let ids: Vec<Uuid> = users.iter().map(|u| u.0).collect();
    let att: Vec<AttendanceAgg> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT a.user_id, COALESCE(sum(a.worked_minutes), 0)::int8 AS worked, \
           COALESCE(sum(a.late_minutes), 0)::int8 AS late, count(*) FILTER (WHERE a.late_minutes > 0) AS late_count, \
           COALESCE(sum(a.early_minutes), 0)::int8 AS early, \
           count(*) FILTER (WHERE a.early_minutes > 0) AS early_count, count(*) AS total, \
           count(*) FILTER (WHERE a.unscheduled AND a.approved_at IS NULL) AS unapproved, \
           count(*) FILTER (WHERE a.check_out_at IS NULL) AS open \
         FROM attendances a JOIN tenants t ON t.id = a.tenant_id LEFT JOIN shifts s ON s.id = a.shift_id \
         WHERE a.voided_at IS NULL AND a.user_id = ANY($1) AND ($2::uuid IS NULL OR a.shop_id = $2) \
           AND {ATTENDANCE_WORK_DATE} BETWEEN $3 AND $4 \
         GROUP BY a.user_id"
    )))
    .bind(&ids)
    .bind(shop)
    .bind(from)
    .bind(to)
    .fetch_all(&mut **tx)
    .await?;
    let shifts: Vec<ShiftAgg> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT s.user_id, count(*) AS total, count(*) FILTER (WHERE {absent}) AS absent, \
           count(*) FILTER (WHERE {ON_LEAVE}) AS on_leave \
         FROM shifts s JOIN tenants t ON t.id = s.tenant_id \
         WHERE s.user_id = ANY($1) AND ($2::uuid IS NULL OR s.shop_id = $2) AND s.work_date BETWEEN $3 AND $4 \
         GROUP BY s.user_id",
        absent = absent_sql()
    )))
    .bind(&ids)
    .bind(shop)
    .bind(from)
    .bind(to)
    .fetch_all(&mut **tx)
    .await?;
    let year = from.year();
    let leaves: Vec<LeaveRow> = sqlx::query_as(
        "SELECT user_id, kind, start_date, end_date, half IS NOT NULL AS half, annual_days::float8 AS annual_days \
         FROM leave_requests WHERE user_id = ANY($1) AND status = 'approved' AND EXTRACT(YEAR FROM start_date) = $2",
    )
    .bind(&ids)
    .bind(year)
    .fetch_all(&mut **tx)
    .await?;
    let allowances: Vec<(Uuid, f64)> = sqlx::query_as(
        "SELECT u.id, COALESCE(a.days, t.default_leave_days)::float8 FROM users u JOIN tenants t ON t.id = u.tenant_id \
         LEFT JOIN leave_allowances a ON a.user_id = u.id AND a.year = $2 WHERE u.id = ANY($1)",
    )
    .bind(&ids)
    .bind(year)
    .fetch_all(&mut **tx)
    .await?;

    let att: HashMap<Uuid, AttendanceAgg> = att.into_iter().map(|a| (a.user_id, a)).collect();
    let shifts: HashMap<Uuid, ShiftAgg> = shifts.into_iter().map(|s| (s.user_id, s)).collect();
    let allowances: HashMap<Uuid, f64> = allowances.into_iter().collect();
    let mut leave: HashMap<Uuid, LeaveSummary> = HashMap::new();
    for l in &leaves {
        let sum = leave.entry(l.user_id).or_default();
        let span = LeaveSpan {
            kind: &l.kind,
            start: l.start_date,
            end: l.end_date,
            half: l.half,
            annual_days: l.annual_days,
        };
        let t = timesheet::leave_in_range(&span, from, to);
        sum.annual_days += t.annual;
        sum.unpaid_days += t.unpaid;
        sum.sick_days += t.sick;
        sum.annual_used += l.annual_days;
    }

    Ok(users
        .into_iter()
        .map(|(user_id, user_name, role)| {
            let a = att.get(&user_id);
            let s = shifts.get(&user_id);
            let mut l = leave.remove(&user_id).unwrap_or_default();
            l.year = year;
            l.allowance = allowances.get(&user_id).copied().unwrap_or(0.0);
            l.annual_remaining =
                timesheet::days_of((timesheet::halves(l.allowance) - timesheet::halves(l.annual_used)).max(0));
            TimesheetRow {
                user_id,
                user_name,
                role,
                worked_minutes: a.map_or(0, |a| a.worked),
                late_minutes: a.map_or(0, |a| a.late),
                late_count: a.map_or(0, |a| a.late_count),
                early_minutes: a.map_or(0, |a| a.early),
                early_count: a.map_or(0, |a| a.early_count),
                attendance_count: a.map_or(0, |a| a.total),
                unapproved_count: a.map_or(0, |a| a.unapproved),
                open_count: a.map_or(0, |a| a.open),
                scheduled_shifts: s.map_or(0, |s| s.total),
                absent_shifts: s.map_or(0, |s| s.absent),
                leave_shifts: s.map_or(0, |s| s.on_leave),
                leave: l,
            }
        })
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopTimesheet {
    shop_id: Uuid,
    /// `YYYY-MM`.
    month: String,
    from: NaiveDate,
    to: NaiveDate,
    /// Tháng đã chốt lương: sửa công vẫn được nhưng phiếu lương không đổi theo.
    payroll_locked: bool,
    rows: Vec<TimesheetRow>,
}

/// Mọi người được gán quán + người có ca / lượt chấm ở quán trong tháng, theo tên.
pub async fn shop(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<ShopTimesheet>> {
    let range = month_of(&q)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let users: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT u.id, u.display_name, u.role FROM users u \
         WHERE EXISTS (SELECT 1 FROM user_shops us WHERE us.user_id = u.id AND us.shop_id = $1) \
            OR EXISTS (SELECT 1 FROM shifts s WHERE s.user_id = u.id AND s.shop_id = $1 \
                 AND s.work_date BETWEEN $2 AND $3) \
            OR EXISTS (SELECT 1 FROM attendances a WHERE a.user_id = u.id AND a.shop_id = $1 \
                 AND a.check_in_at >= $2::date - 1 AND a.check_in_at < $3::date + 2) \
         ORDER BY u.display_name, u.id",
    )
    .bind(shop_id)
    .bind(range.0)
    .bind(range.1)
    .fetch_all(&mut *tx)
    .await?;
    let rows = build_rows(&mut tx, users, Some(shop_id), range).await?;
    let payroll_locked = is_month_locked(&mut tx, range.0).await?;
    tx.commit().await?;
    Ok(Json(ShopTimesheet {
        shop_id,
        month: range.0.format("%Y-%m").to_string(),
        from: range.0,
        to: range.1,
        payroll_locked,
        rows,
    }))
}

/// Ca vắng của tôi (Q22).
#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AbsentShift {
    shift_id: Uuid,
    shop_id: Uuid,
    shop_name: String,
    work_date: NaiveDate,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyTimesheet {
    month: String,
    from: NaiveDate,
    to: NaiveDate,
    /// Tháng đã chốt lương: sửa công vẫn được nhưng phiếu lương không đổi theo.
    payroll_locked: bool,
    row: TimesheetRow,
    /// Mọi lượt chấm có ngày công trong tháng (kể cả đã huỷ), theo giờ vào.
    attendances: Vec<AttendanceDto>,
    absent_shifts: Vec<AbsentShift>,
}

pub async fn me(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<MyTimesheet>> {
    let range = month_of(&q)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let user: (Uuid, String, String) = sqlx::query_as("SELECT id, display_name, role FROM users WHERE id = $1")
        .bind(current.id)
        .fetch_one(&mut *tx)
        .await?;
    let row = build_rows(&mut tx, vec![user], None, range)
        .await?
        .pop()
        .ok_or_else(|| bad("Không đọc được bảng công."))?;
    let attendances = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_ATTENDANCE} WHERE a.user_id = $1 AND {ATTENDANCE_WORK_DATE} BETWEEN $2 AND $3 \
         ORDER BY a.check_in_at, a.id"
    )))
    .bind(current.id)
    .bind(range.0)
    .bind(range.1)
    .fetch_all(&mut *tx)
    .await?;
    let absent_shifts = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT s.id AS shift_id, s.shop_id, sh.name AS shop_name, s.work_date, s.starts_at, s.ends_at, s.name \
         FROM shifts s JOIN shops sh ON sh.id = s.shop_id JOIN tenants t ON t.id = s.tenant_id \
         WHERE s.user_id = $1 AND s.work_date BETWEEN $2 AND $3 AND {absent} ORDER BY s.starts_at, s.id",
        absent = absent_sql()
    )))
    .bind(current.id)
    .bind(range.0)
    .bind(range.1)
    .fetch_all(&mut *tx)
    .await?;
    let payroll_locked = is_month_locked(&mut tx, range.0).await?;
    tx.commit().await?;
    Ok(Json(MyTimesheet {
        month: range.0.format("%Y-%m").to_string(),
        from: range.0,
        to: range.1,
        payroll_locked,
        row,
        attendances,
        absent_shifts,
    }))
}
