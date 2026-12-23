//! Đơn nghỉ (docs/plans/hr.md, Q13, Q14, Q24, Q26, Q27): GET/POST /api/leave-requests,
//! POST /api/leave-requests/{id}/{approve,reject,withdraw,cancel}.
//!
//! - Người duyệt: Nhân viên — Quản lý có chung ít nhất một quán, hoặc Chủ quán; Quản lý / Chủ quán — Chủ quán.
//! - Xem: đơn của mình + đơn mình duyệt được (`canDecide`). Không được xem → 404.
//! - Tạo: cho mình (không xin ngày đã qua), hoặc người duyệt tạo hộ (`userId`, được ngày đã qua, Q27). Đơn vẫn chờ duyệt.
//!   Số ngày: cả ngày = số ngày lịch, nửa ngày (`half`: `am` / `pm`, chỉ một ngày) = 0,5. Không vắt qua hai năm, tối
//!   đa 31 ngày, không trùng đơn chờ / đã duyệt khác của cùng người.
//! - Phép năm (Q13): tách phần vượt phép (phép năm của năm − phép đã duyệt) thành không lương; tính lúc tạo (xem trước)
//!   và tính lại lúc duyệt (khoá dòng `users` nên hai lần duyệt song song không vượt phép).
//! - Duyệt: ca của người đó trong khoảng nghỉ (nửa ngày: ca sáng bắt đầu < 12:00 / ca chiều ≥ 12:00), chưa có lượt
//!   chấm hợp lệ, chưa gắn đơn khác → đánh dấu `shifts.leave_request_id` (Q14). Huỷ đơn đã duyệt (người duyệt / Chủ
//!   quán, bắt buộc lý do) → gỡ đánh dấu, ca trở lại (Q27). Rút: chính người đó (hoặc người tạo hộ) khi đơn đang chờ.
//! - Nhật ký: `leave.approve`, `leave.reject`, `leave.cancel`.
use crate::audit::{self, Entry};
use crate::auth::{CurrentUser, MANAGER, STAFF};
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timesheet;
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

/// Một đơn dài tối đa (ngày).
const MAX_LEAVE_DAYS: i64 = 31;

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct LeaveRequestDto {
    id: Uuid,
    user_id: Uuid,
    user_name: String,
    user_role: String,
    /// `annual` | `unpaid` | `sick`.
    kind: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
    /// `am` | `pm` | `null` (cả ngày).
    half: Option<String>,
    days: f64,
    annual_days: f64,
    unpaid_days: f64,
    reason: Option<String>,
    /// `pending` | `approved` | `rejected` | `withdrawn` | `cancelled`.
    status: String,
    decided_by: Option<Uuid>,
    decided_by_name: Option<String>,
    decided_at: Option<DateTime<Utc>>,
    decision_note: Option<String>,
    created_by: Uuid,
    created_by_name: String,
    created_at: DateTime<Utc>,
    /// Người xem duyệt / từ chối được đơn này (không tính trạng thái).
    can_decide: bool,
    /// Có ngày nghỉ thuộc tháng đã chốt lương: sửa vẫn được nhưng phiếu lương không đổi theo.
    payroll_locked: bool,
}

// $1 = người xem, $2 = vai trò người xem. Chỉ ghép hằng số.
const CAN_DECIDE: &str = "($2 = 'Owner' OR ($2 = 'Manager' AND u.role = 'Staff' AND EXISTS ( \
       SELECT 1 FROM user_shops x JOIN user_shops y ON y.shop_id = x.shop_id \
       WHERE x.user_id = $1 AND y.user_id = u.id)))";

fn select_leave() -> String {
    format!(
        "SELECT l.id, l.user_id, u.display_name AS user_name, u.role AS user_role, l.kind, l.start_date, l.end_date, \
           l.half, l.days::float8 AS days, l.annual_days::float8 AS annual_days, \
           l.unpaid_days::float8 AS unpaid_days, l.reason, l.status, l.decided_by, \
           d.display_name AS decided_by_name, l.decided_at, l.decision_note, l.created_by, \
           c.display_name AS created_by_name, l.created_at, {CAN_DECIDE} AS can_decide, \
           EXISTS (SELECT 1 FROM payroll_runs r WHERE r.status = 'locked' AND r.month <= l.end_date \
             AND r.month >= date_trunc('month', l.start_date)::date) AS payroll_locked \
         FROM leave_requests l JOIN users u ON u.id = l.user_id JOIN users c ON c.id = l.created_by \
         LEFT JOIN users d ON d.id = l.decided_by \
         WHERE (l.user_id = $1 OR {CAN_DECIDE})"
    )
}

/// Trường hiển thị / tự tính: không đưa vào nhật ký.
const AUDIT_IGNORED: [&str; 7] = [
    "userName",
    "userRole",
    "decidedByName",
    "createdByName",
    "canDecide",
    "payrollLocked",
    "decidedAt",
];

fn not_found() -> AppError {
    AppError::NotFound("Không tìm thấy đơn nghỉ.".to_owned())
}

async fn fetch(tx: &mut Tx, current: &CurrentUser, id: Uuid) -> AppResult<LeaveRequestDto> {
    sqlx::query_as(AssertSqlSafe(format!("{} AND l.id = $3", select_leave())))
        .bind(current.id)
        .bind(&current.role)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(not_found)
}

fn label(l: &LeaveRequestDto) -> String {
    if l.start_date == l.end_date {
        format!("{} · {}", l.user_name, l.start_date)
    } else {
        format!("{} · {} → {}", l.user_name, l.start_date, l.end_date)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    status: Option<String>,
    user_id: Option<Uuid>,
    /// Đơn có ngày nghỉ giao với `[from, to]`.
    from: Option<String>,
    to: Option<String>,
}

fn opt_date(value: Option<&str>) -> AppResult<Option<NaiveDate>> {
    validate::optional(value)
        .map(validate::parse_date)
        .transpose()
        .map_err(bad)
}

/// Đơn của mình + đơn mình duyệt được, mới nhất trước (tối đa 500).
pub async fn list(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Vec<LeaveRequestDto>>> {
    let status = validate::optional(q.status.as_deref());
    if let Some(s) = status
        && !matches!(s, "pending" | "approved" | "rejected" | "withdrawn" | "cancelled")
    {
        return Err(bad("Trạng thái đơn không hợp lệ."));
    }
    let from = opt_date(q.from.as_deref())?;
    let to = opt_date(q.to.as_deref())?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = sqlx::query_as(AssertSqlSafe(format!(
        "{} AND ($3::text IS NULL OR l.status = $3) AND ($4::uuid IS NULL OR l.user_id = $4) \
           AND ($5::date IS NULL OR l.end_date >= $5) AND ($6::date IS NULL OR l.start_date <= $6) \
         ORDER BY l.start_date DESC, l.created_at DESC, l.id LIMIT 500",
        select_leave()
    )))
    .bind(current.id)
    .bind(&current.role)
    .bind(status)
    .bind(q.user_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

/// Phép năm của `user_id` trong `year` và phần phép năm đã duyệt (trừ đơn `exclude`).
async fn allowance_and_used(tx: &mut Tx, user_id: Uuid, year: i32, exclude: Option<Uuid>) -> AppResult<(f64, f64)> {
    Ok(sqlx::query_as(
        "SELECT COALESCE(a.days, t.default_leave_days)::float8, \
           COALESCE((SELECT sum(l.annual_days) FROM leave_requests l WHERE l.user_id = $1 AND l.status = 'approved' \
             AND l.kind = 'annual' AND EXTRACT(YEAR FROM l.start_date) = $2 \
             AND ($3::uuid IS NULL OR l.id <> $3)), 0)::float8 \
         FROM tenants t LEFT JOIN leave_allowances a ON a.user_id = $1 AND a.year = $2 \
         WHERE t.id = app_tenant_id()",
    )
    .bind(user_id)
    .bind(year)
    .bind(exclude)
    .fetch_one(&mut **tx)
    .await?)
}

/// `(phép năm, không lương)` của đơn theo loại.
async fn split(
    tx: &mut Tx,
    kind: &str,
    user_id: Uuid,
    start: NaiveDate,
    days: f64,
    exclude: Option<Uuid>,
) -> AppResult<(f64, f64)> {
    Ok(match kind {
        "annual" => {
            let (allowance, used) = allowance_and_used(tx, user_id, start.year(), exclude).await?;
            timesheet::split_annual(days, allowance, used)
        }
        "unpaid" => (0.0, days),
        _ => (0.0, 0.0),
    })
}

/// POST: `kind`, `startDate` bắt buộc; `endDate` mặc định = `startDate`; `userId` = tạo hộ (người duyệt).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInput {
    user_id: Option<Uuid>,
    kind: String,
    start_date: String,
    end_date: Option<String>,
    half: Option<String>,
    reason: Option<String>,
}

pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<CreateInput>,
) -> AppResult<Json<LeaveRequestDto>> {
    let kind = body.kind.trim();
    if !matches!(kind, "annual" | "unpaid" | "sick") {
        return Err(bad("Loại nghỉ không hợp lệ (annual, unpaid, sick)."));
    }
    let start = validate::parse_date(&body.start_date).map_err(bad)?;
    let end = opt_date(body.end_date.as_deref())?.unwrap_or(start);
    let half = validate::optional(body.half.as_deref());
    if let Some(h) = half
        && !matches!(h, "am" | "pm")
    {
        return Err(bad("Nửa ngày là am (sáng) hoặc pm (chiều)."));
    }
    if end < start {
        return Err(bad("Ngày kết thúc phải từ ngày bắt đầu trở đi."));
    }
    if half.is_some() && start != end {
        return Err(bad("Nghỉ nửa ngày chỉ trong một ngày."));
    }
    if !timesheet::same_year(start, end) {
        return Err(bad("Đơn nghỉ không vắt qua hai năm: tách thành hai đơn."));
    }
    if (end - start).num_days() >= MAX_LEAVE_DAYS {
        return Err(bad("Một đơn nghỉ tối đa 31 ngày."));
    }
    let reason = validate::optional(body.reason.as_deref())
        .map(|r| validate::normalize_text(r, 500, "", "Lý do tối đa 500 ký tự.").map_err(bad))
        .transpose()?;
    let user_id = body.user_id.unwrap_or(current.id);
    let on_behalf = user_id != current.id;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    // Khoá dòng người nghỉ: kiểm trùng đơn rồi ghi không bị chen.
    let target: Option<(String, bool, bool)> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT u.role, {CAN_DECIDE}, u.disabled_at IS NOT NULL FROM users u WHERE u.id = $3 FOR UPDATE"
    )))
    .bind(current.id)
    .bind(&current.role)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((_, can_decide, disabled)) = target else {
        return Err(AppError::NotFound("Không tìm thấy nhân viên.".to_owned()));
    };
    if on_behalf && !can_decide {
        return Err(if current.role == STAFF {
            AppError::Forbidden
        } else {
            AppError::NotFound("Không tìm thấy nhân viên.".to_owned())
        });
    }
    // Người đã khoá (nghỉ việc) không có đơn mới; tự tạo thì đã bị chặn ở đăng nhập.
    if disabled {
        return Err(AppError::UserDisabled);
    }
    if !on_behalf {
        let today: NaiveDate =
            sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenants WHERE id = app_tenant_id()")
                .fetch_one(&mut *tx)
                .await?;
        if start < today {
            return Err(bad("Không xin nghỉ cho ngày đã qua (nhờ Quản lý tạo hộ)."));
        }
    }
    let overlap: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT start_date FROM leave_requests WHERE user_id = $1 AND status IN ('pending', 'approved') \
           AND start_date <= $3 AND end_date >= $2 \
           AND NOT (half IS NOT NULL AND $4::text IS NOT NULL AND half <> $4) LIMIT 1",
    )
    .bind(user_id)
    .bind(start)
    .bind(end)
    .bind(half)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(date) = overlap {
        return Err(AppError::Conflict(format!(
            "Trùng với đơn nghỉ khác đang chờ / đã duyệt (từ ngày {date})."
        )));
    }
    let days = timesheet::leave_days(start, end, half.is_some());
    let (annual, unpaid) = split(&mut tx, kind, user_id, start, days, None).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO leave_requests (id, tenant_id, user_id, kind, start_date, end_date, half, days, annual_days, \
           unpaid_days, reason, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8::float8::numeric, $9::float8::numeric, $10::float8::numeric, $11, $12)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(user_id)
    .bind(kind)
    .bind(start)
    .bind(end)
    .bind(half)
    .bind(days)
    .bind(annual)
    .bind(unpaid)
    .bind(&reason)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    let out = fetch(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct DecisionInput {
    /// Ghi chú khi duyệt / từ chối (tuỳ chọn); lý do khi huỷ (bắt buộc). Tối đa 200 ký tự.
    note: Option<String>,
}

fn note_of(body: &DecisionInput, required: bool) -> AppResult<Option<String>> {
    match validate::optional(body.note.as_deref()) {
        None if required => Err(bad("Cần nhập lý do huỷ.")),
        None => Ok(None),
        Some(n) => validate::normalize_text(n, 200, "", "Ghi chú tối đa 200 ký tự.")
            .map(Some)
            .map_err(bad),
    }
}

/// Khoá dòng đơn rồi đọc (không được xem → 404).
async fn lock(tx: &mut Tx, current: &CurrentUser, id: Uuid) -> AppResult<LeaveRequestDto> {
    sqlx::query("SELECT 1 FROM leave_requests WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(not_found)?;
    fetch(tx, current, id).await
}

fn require_status(l: &LeaveRequestDto, status: &str, message: &str) -> AppResult<()> {
    if l.status == status {
        Ok(())
    } else {
        Err(AppError::Conflict(message.to_owned()))
    }
}

async fn set_status(tx: &mut Tx, current: &CurrentUser, id: Uuid, status: &str, note: Option<&str>) -> AppResult<()> {
    sqlx::query(
        "UPDATE leave_requests SET status = $2, decided_by = $3, decided_at = now(), decision_note = $4, \
           updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(current.id)
    .bind(note)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn record(
    tx: &mut Tx,
    current: &CurrentUser,
    action: &'static str,
    before: &LeaveRequestDto,
    after: &LeaveRequestDto,
    extra: Option<(&str, serde_json::Value)>,
) -> AppResult<()> {
    let mut changes = audit::diff(
        Some(&audit::json_of(before)),
        Some(&audit::json_of(after)),
        &AUDIT_IGNORED,
    );
    if let Some((key, value)) = extra {
        changes[key] = json!({ "to": value });
    }
    let entry = Entry::user(current, action, "leave_request", after.id, label(after)).changes(changes);
    audit::record(tx, &entry).await?;
    Ok(())
}

/// Duyệt: tính lại phần phép năm / không lương, đánh dấu ca nghỉ có đơn (Q14).
pub async fn approve(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DecisionInput>,
) -> AppResult<Json<LeaveRequestDto>> {
    let note = note_of(&body, false)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock(&mut tx, &current, id).await?;
    if !before.can_decide {
        return Err(AppError::Forbidden);
    }
    require_status(&before, "pending", "Chỉ duyệt được đơn đang chờ.")?;
    // Khoá dòng người nghỉ: hai lần duyệt song song của cùng người không cùng dùng một phần phép.
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE")
        .bind(before.user_id)
        .execute(&mut *tx)
        .await?;
    let (annual, unpaid) = split(
        &mut tx,
        &before.kind,
        before.user_id,
        before.start_date,
        before.days,
        Some(id),
    )
    .await?;
    sqlx::query(
        "UPDATE leave_requests SET annual_days = $2::float8::numeric, unpaid_days = $3::float8::numeric WHERE id = $1",
    )
    .bind(id)
    .bind(annual)
    .bind(unpaid)
    .execute(&mut *tx)
    .await?;
    set_status(&mut tx, &current, id, "approved", note.as_deref()).await?;
    let marked = sqlx::query(
        "UPDATE shifts s SET leave_request_id = $1, updated_at = now() FROM tenants t \
         WHERE t.id = s.tenant_id AND s.user_id = $2 AND s.work_date BETWEEN $3 AND $4 AND s.leave_request_id IS NULL \
           AND ($5::text IS NULL OR ($5 = 'am') = ((s.starts_at AT TIME ZONE t.timezone)::time < time '12:00')) \
           AND NOT EXISTS (SELECT 1 FROM attendances a WHERE a.shift_id = s.id AND a.voided_at IS NULL)",
    )
    .bind(id)
    .bind(before.user_id)
    .bind(before.start_date)
    .bind(before.end_date)
    .bind(&before.half)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let after = fetch(&mut tx, &current, id).await?;
    record(
        &mut tx,
        &current,
        "leave.approve",
        &before,
        &after,
        Some(("markedShifts", json!(marked))),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(after))
}

pub async fn reject(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DecisionInput>,
) -> AppResult<Json<LeaveRequestDto>> {
    let note = note_of(&body, false)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock(&mut tx, &current, id).await?;
    if !before.can_decide {
        return Err(AppError::Forbidden);
    }
    require_status(&before, "pending", "Chỉ từ chối được đơn đang chờ.")?;
    set_status(&mut tx, &current, id, "rejected", note.as_deref()).await?;
    let after = fetch(&mut tx, &current, id).await?;
    record(&mut tx, &current, "leave.reject", &before, &after, None).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Rút đơn đang chờ: chính người nghỉ hoặc người tạo hộ.
pub async fn withdraw(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<LeaveRequestDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock(&mut tx, &current, id).await?;
    if before.user_id != current.id && before.created_by != current.id {
        return Err(AppError::Forbidden);
    }
    require_status(&before, "pending", "Chỉ rút được đơn đang chờ duyệt.")?;
    set_status(&mut tx, &current, id, "withdrawn", None).await?;
    let after = fetch(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Huỷ đơn đã duyệt: người đã duyệt hoặc Chủ quán, bắt buộc lý do; gỡ đánh dấu nghỉ khỏi ca (Q27).
pub async fn cancel(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DecisionInput>,
) -> AppResult<Json<LeaveRequestDto>> {
    let note = note_of(&body, true)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock(&mut tx, &current, id).await?;
    let approver = before.decided_by == Some(current.id) && (current.role == MANAGER || current.is_owner());
    if !(current.is_owner() || approver && before.can_decide) {
        return Err(AppError::Forbidden);
    }
    require_status(&before, "approved", "Chỉ huỷ được đơn đã duyệt.")?;
    let freed =
        sqlx::query("UPDATE shifts SET leave_request_id = NULL, updated_at = now() WHERE leave_request_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    set_status(&mut tx, &current, id, "cancelled", note.as_deref()).await?;
    let after = fetch(&mut tx, &current, id).await?;
    record(
        &mut tx,
        &current,
        "leave.cancel",
        &before,
        &after,
        Some(("freedShifts", json!(freed))),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(after))
}
