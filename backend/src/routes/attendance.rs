//! Chấm công (docs/plans/hr.md, Q7–Q12, Q18–Q23).
//!
//! - Của tôi: GET /api/attendance/me, POST /api/attendance/check-in `{shopId}`, POST /api/attendance/check-out.
//! - Quản lý công: GET/POST /api/shops/{id}/attendances, PATCH /api/attendances/{id}, POST /api/attendances/{id}/void.
//!
//! Giờ vào / ra luôn lấy từ server (`now()` của Postgres, Q23). Một lượt mở mỗi người nhờ chỉ mục duy nhất
//! `ux_attendances_open` (hai request song song: một cái 409), một lượt hợp lệ mỗi ca nhờ `ux_attendances_shift`.
//! IP người gọi so với `shops.allowed_ips`: khác thì chỉ đánh dấu `off_site`, không chặn (Q8).
//! Quản lý+ thêm / sửa / huỷ lượt: bắt buộc lý do, nhật ký cũ → mới; Quản lý không sửa công của chính mình (Q12).
//! `late/early/worked_minutes` tính bằng `timesheet::compute` và tính lại sau mỗi lần sửa lượt hoặc sửa giờ ca.
use crate::audit::{self, Entry};
use crate::auth::{CurrentUser, OWNER};
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::throttle::ClientIp;
use crate::timesheet::{self, Candidate, Punch, ShiftTimes, MAX_OPEN_HOURS};
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

/// Khoảng xem lượt chấm tối đa (ngày).
const MAX_RANGE_DAYS: i64 = 62;
/// Một lượt (thêm / sửa tay) dài tối đa.
const MAX_PUNCH_HOURS: i64 = 24;

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceDto {
    id: Uuid,
    shop_id: Uuid,
    shop_name: String,
    user_id: Uuid,
    user_name: String,
    /// `null` = ngoài lịch (`unscheduled`).
    shift_id: Option<Uuid>,
    shift_name: Option<String>,
    shift_starts_at: Option<DateTime<Utc>>,
    shift_ends_at: Option<DateTime<Utc>>,
    /// Ngày công: ngày bắt đầu ca, hoặc ngày (giờ địa phương) chấm vào nếu ngoài lịch.
    work_date: NaiveDate,
    check_in_at: DateTime<Utc>,
    check_out_at: Option<DateTime<Utc>>,
    check_in_ip: Option<String>,
    check_out_ip: Option<String>,
    off_site: bool,
    unscheduled: bool,
    approved_by: Option<Uuid>,
    approved_by_name: Option<String>,
    approved_at: Option<DateTime<Utc>>,
    overtime_minutes: i32,
    late_minutes: i32,
    early_minutes: i32,
    worked_minutes: i32,
    voided_by: Option<Uuid>,
    voided_at: Option<DateTime<Utc>>,
    void_reason: Option<String>,
    edited: bool,
    created_by: Uuid,
    /// Lượt còn mở đã sang ngày sau (so với cuối ca / ngày vào) hoặc quá 16 giờ (Q11).
    missing_check_out: bool,
    /// Lượt mở quá 16 giờ: khoá chấm ra, Quản lý sửa tay (Q23).
    check_out_locked: bool,
    /// Ngày công thuộc tháng đã chốt lương: sửa vẫn được nhưng phiếu lương không đổi theo.
    payroll_locked: bool,
}

// Chỉ ghép hằng số (tham số luôn qua `bind`).
pub(crate) const SELECT_ATTENDANCE: &str = "SELECT a.id, a.shop_id, sh.name AS shop_name, a.user_id, \
       u.display_name AS user_name, a.shift_id, s.name AS shift_name, s.starts_at AS shift_starts_at, \
       s.ends_at AS shift_ends_at, COALESCE(s.work_date, (a.check_in_at AT TIME ZONE t.timezone)::date) AS work_date, \
       a.check_in_at, a.check_out_at, a.check_in_ip, a.check_out_ip, a.off_site, a.unscheduled, a.approved_by, \
       ap.display_name AS approved_by_name, a.approved_at, a.overtime_minutes, a.late_minutes, a.early_minutes, \
       a.worked_minutes, a.voided_by, a.voided_at, a.void_reason, a.edited, a.created_by, \
       (a.check_out_at IS NULL AND a.voided_at IS NULL AND ( \
         now() - a.check_in_at > interval '16 hours' \
         OR (now() AT TIME ZONE t.timezone)::date \
            > (COALESCE(s.ends_at, a.check_in_at) AT TIME ZONE t.timezone)::date)) AS missing_check_out, \
       (a.check_out_at IS NULL AND a.voided_at IS NULL AND now() - a.check_in_at > interval '16 hours') \
         AS check_out_locked, \
       EXISTS (SELECT 1 FROM payroll_runs r WHERE r.status = 'locked' \
         AND r.month = date_trunc('month', COALESCE(s.work_date, (a.check_in_at AT TIME ZONE t.timezone)::date))::date) \
         AS payroll_locked \
     FROM attendances a JOIN shops sh ON sh.id = a.shop_id JOIN users u ON u.id = a.user_id \
     JOIN tenants t ON t.id = a.tenant_id LEFT JOIN shifts s ON s.id = a.shift_id \
     LEFT JOIN users ap ON ap.id = a.approved_by";

/// Ngày công của lượt (cùng biểu thức với `work_date` ở `SELECT_ATTENDANCE`).
pub(crate) const ATTENDANCE_WORK_DATE: &str = "COALESCE(s.work_date, (a.check_in_at AT TIME ZONE t.timezone)::date)";

/// Trường tự tính / tên hiển thị: không đưa vào nhật ký.
const AUDIT_IGNORED: [&str; 11] = [
    "shopName",
    "userName",
    "shiftName",
    "shiftStartsAt",
    "shiftEndsAt",
    "approvedByName",
    "missingCheckOut",
    "checkOutLocked",
    "payrollLocked",
    "workDate",
    "shopId",
];

const OPEN_TAKEN: &str = "Đang có lượt chấm công chưa chấm ra (hoặc ca này đã được chấm).";

fn not_found() -> AppError {
    AppError::NotFound("Không tìm thấy lượt chấm công.".to_owned())
}

async fn fetch(tx: &mut Tx, id: Uuid) -> AppResult<AttendanceDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_ATTENDANCE} WHERE a.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(not_found)
}

fn label(a: &AttendanceDto) -> String {
    format!("{} · {}", a.user_name, a.work_date)
}

async fn now(tx: &mut Tx) -> AppResult<DateTime<Utc>> {
    Ok(sqlx::query_scalar("SELECT now()").fetch_one(&mut **tx).await?)
}

/// Tính lại `late/early/worked_minutes` của một lượt từ giờ vào / ra, ca, duyệt, làm thêm và du di hiện tại.
pub(crate) async fn recompute(tx: &mut Tx, id: Uuid) -> AppResult<()> {
    type Row = (
        DateTime<Utc>,
        Option<DateTime<Utc>>,
        bool,
        i32,
        Option<DateTime<Utc>>,
        Option<DateTime<Utc>>,
        Option<i16>,
        i16,
    );
    let (check_in, check_out, approved, overtime, starts, ends, break_minutes, grace): Row = sqlx::query_as(
        "SELECT a.check_in_at, a.check_out_at, a.approved_at IS NOT NULL, a.overtime_minutes, s.starts_at, s.ends_at, \
           s.break_minutes, t.late_grace_minutes \
         FROM attendances a JOIN tenants t ON t.id = a.tenant_id LEFT JOIN shifts s ON s.id = a.shift_id \
         WHERE a.id = $1",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await?;
    let shift = match (starts, ends) {
        (Some(starts_at), Some(ends_at)) => Some(ShiftTimes {
            starts_at,
            ends_at,
            break_minutes: i32::from(break_minutes.unwrap_or(0)),
        }),
        _ => None,
    };
    let m = timesheet::compute(
        &Punch {
            check_in,
            check_out,
            shift,
            approved,
            overtime_minutes: overtime,
        },
        i64::from(grace),
    );
    sqlx::query("UPDATE attendances SET late_minutes = $2, early_minutes = $3, worked_minutes = $4 WHERE id = $1")
        .bind(id)
        .bind(m.late)
        .bind(m.early)
        .bind(m.worked)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Tính lại mọi lượt gắn ca `shift_id` (gọi sau khi sửa giờ ca).
pub(crate) async fn recompute_for_shift(tx: &mut Tx, shift_id: Uuid) -> AppResult<()> {
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM attendances WHERE shift_id = $1 ORDER BY id")
        .bind(shift_id)
        .fetch_all(&mut **tx)
        .await?;
    for id in ids {
        recompute(tx, id).await?;
    }
    Ok(())
}

/// IP của quán; `true` nếu `ip` nằm ngoài danh sách (Q8).
async fn is_off_site(tx: &mut Tx, shop_id: Uuid, ip: &str) -> AppResult<bool> {
    let allowed: Vec<String> = sqlx::query_scalar("SELECT allowed_ips FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_one(&mut **tx)
        .await?;
    Ok(timesheet::off_site(ip, &allowed))
}

/// IP để lưu: dạng chuẩn nếu đọc được, không thì chuỗi gốc (cắt 45 ký tự).
fn stored_ip(ip: &str) -> String {
    timesheet::canonical_ip(ip).unwrap_or_else(|| ip.chars().take(45).collect())
}

// ----------------------------------------------------------------------
// Của tôi.

/// Ca của tôi quanh hiện tại (để chọn quán / xem ca hôm nay).
#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MyShiftDto {
    id: Uuid,
    shop_id: Uuid,
    shop_name: String,
    work_date: NaiveDate,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    /// `HH:MM` giờ địa phương.
    start_time: String,
    end_time: String,
    break_minutes: i16,
    name: Option<String>,
    leave_request_id: Option<Uuid>,
    /// Lượt chấm hợp lệ của ca (nếu có).
    attendance_id: Option<Uuid>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyAttendance {
    /// Giờ server (frontend dùng để hiển thị, không dùng giờ máy).
    server_time: DateTime<Utc>,
    /// Lượt đang mở (chưa chấm ra), nếu có.
    open: Option<AttendanceDto>,
    /// Ca kết thúc trong 12 giờ qua hoặc bắt đầu trong 36 giờ tới, theo giờ bắt đầu.
    shifts: Vec<MyShiftDto>,
}

pub async fn me(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<MyAttendance>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let server_time = now(&mut tx).await?;
    let open = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_ATTENDANCE} WHERE a.user_id = $1 AND a.check_out_at IS NULL AND a.voided_at IS NULL"
    )))
    .bind(current.id)
    .fetch_optional(&mut *tx)
    .await?;
    let shifts = sqlx::query_as(
        "SELECT s.id, s.shop_id, sh.name AS shop_name, s.work_date, s.starts_at, s.ends_at, \
           to_char(s.starts_at AT TIME ZONE t.timezone, 'HH24:MI') AS start_time, \
           to_char(s.ends_at AT TIME ZONE t.timezone, 'HH24:MI') AS end_time, s.break_minutes, s.name, \
           s.leave_request_id, \
           (SELECT a.id FROM attendances a WHERE a.shift_id = s.id AND a.voided_at IS NULL) AS attendance_id \
         FROM shifts s JOIN shops sh ON sh.id = s.shop_id JOIN tenants t ON t.id = s.tenant_id \
         WHERE s.user_id = $1 AND s.ends_at > now() - interval '12 hours' AND s.starts_at < now() + interval '36 hours' \
         ORDER BY s.starts_at, s.id",
    )
    .bind(current.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(MyAttendance {
        server_time,
        open,
        shifts,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckInInput {
    shop_id: Uuid,
}

/// Chấm vào ở quán được làm (Q7–Q9): khớp ca gần nhất, không khớp → ngoài lịch (chờ Quản lý duyệt).
pub async fn check_in(
    current: CurrentUser,
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Json(body): Json<CheckInInput>,
) -> AppResult<Json<AttendanceDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, body.shop_id, ShopAccess::Work).await?;
    let open: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM attendances WHERE user_id = $1 AND check_out_at IS NULL AND voided_at IS NULL",
    )
    .bind(current.id)
    .fetch_optional(&mut *tx)
    .await?;
    if open.is_some() {
        return Err(AppError::Conflict(
            "Bạn đang có lượt chấm công chưa chấm ra.".to_owned(),
        ));
    }
    let now = now(&mut tx).await?;
    let early: i16 = sqlx::query_scalar("SELECT early_checkin_minutes FROM tenants WHERE id = app_tenant_id()")
        .fetch_one(&mut *tx)
        .await?;
    let candidates: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT s.id, s.starts_at, s.ends_at FROM shifts s \
         WHERE s.user_id = $1 AND s.shop_id = $2 AND s.leave_request_id IS NULL AND s.ends_at > $3 \
           AND s.starts_at <= $3 + make_interval(mins => $4) \
           AND NOT EXISTS (SELECT 1 FROM attendances a WHERE a.shift_id = s.id AND a.voided_at IS NULL)",
    )
    .bind(current.id)
    .bind(body.shop_id)
    .bind(now)
    .bind(i32::from(early))
    .fetch_all(&mut *tx)
    .await?;
    let candidates: Vec<Candidate> = candidates
        .into_iter()
        .map(|(id, starts_at, ends_at)| Candidate { id, starts_at, ends_at })
        .collect();
    let shift_id = timesheet::match_shift(now, i64::from(early), &candidates);
    let off_site = is_off_site(&mut tx, body.shop_id, &ip).await?;

    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO attendances (id, tenant_id, shop_id, user_id, shift_id, check_in_at, check_in_ip, off_site, \
           unscheduled, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $4)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(body.shop_id)
    .bind(current.id)
    .bind(shift_id)
    .bind(now)
    .bind(stored_ip(&ip))
    .bind(off_site)
    .bind(shift_id.is_none())
    .execute(&mut *tx)
    .await
    .map_err(unique_as(OPEN_TAKEN))?;
    recompute(&mut tx, id).await?;
    let out = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Chấm ra lượt đang mở. Lượt mở quá 16 giờ: 409, Quản lý sửa tay (Q23).
pub async fn check_out(
    current: CurrentUser,
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
) -> AppResult<Json<AttendanceDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let open: Option<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, shop_id, check_in_at FROM attendances \
         WHERE user_id = $1 AND check_out_at IS NULL AND voided_at IS NULL FOR UPDATE",
    )
    .bind(current.id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, shop_id, check_in)) = open else {
        return Err(AppError::Conflict("Bạn chưa chấm vào.".to_owned()));
    };
    let now = now(&mut tx).await?;
    if now - check_in > Duration::hours(MAX_OPEN_HOURS) {
        return Err(AppError::Conflict(
            "Lượt chấm vào đã quá 16 giờ: nhờ Quản lý sửa giờ ra.".to_owned(),
        ));
    }
    if now <= check_in {
        return Err(AppError::Conflict("Vừa chấm vào, thử lại sau giây lát.".to_owned()));
    }
    let off_site = is_off_site(&mut tx, shop_id, &ip).await?;
    sqlx::query(
        "UPDATE attendances SET check_out_at = $2, check_out_ip = $3, off_site = off_site OR $4, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(now)
    .bind(stored_ip(&ip))
    .bind(off_site)
    .execute(&mut *tx)
    .await?;
    recompute(&mut tx, id).await?;
    let out = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

// ----------------------------------------------------------------------
// Quản lý công.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    from: Option<String>,
    to: Option<String>,
    user_id: Option<Uuid>,
}

/// Lượt chấm của quán theo ngày công trong `[from, to]` (tối đa 62 ngày), kể cả lượt đã huỷ, mới nhất trước.
pub async fn list(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Vec<AttendanceDto>>> {
    let (Some(from), Some(to)) = (q.from.as_deref(), q.to.as_deref()) else {
        return Err(bad("Cần khoảng ngày from, to (YYYY-MM-DD)."));
    };
    let from = validate::parse_date(from).map_err(bad)?;
    let to = validate::parse_date(to).map_err(bad)?;
    if to < from || (to - from).num_days() >= MAX_RANGE_DAYS {
        return Err(bad("Khoảng ngày không hợp lệ (tối đa 62 ngày)."));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let items = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_ATTENDANCE} WHERE a.shop_id = $1 AND {ATTENDANCE_WORK_DATE} BETWEEN $2 AND $3 \
           AND ($4::uuid IS NULL OR a.user_id = $4) \
         ORDER BY a.check_in_at DESC, a.id"
    )))
    .bind(shop_id)
    .bind(from)
    .bind(to)
    .bind(q.user_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

fn parse_time(value: &str) -> AppResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value.trim())
        .map(|t| t.with_timezone(&Utc))
        .map_err(|_| bad("Giờ phải có dạng ISO 8601 (vd. 2027-01-04T01:00:00Z)."))
}

fn parse_opt_time(value: Option<&str>) -> AppResult<Option<DateTime<Utc>>> {
    value.map(parse_time).transpose()
}

fn required_reason(value: Option<&str>) -> AppResult<String> {
    validate::normalize_text(value.unwrap_or(""), 200, "Cần nhập lý do.", "Lý do tối đa 200 ký tự.").map_err(bad)
}

/// Giờ vào / ra hợp lệ: không ở tương lai, ra sau vào, dài tối đa 24 giờ.
fn check_times(check_in: DateTime<Utc>, check_out: Option<DateTime<Utc>>, now: DateTime<Utc>) -> AppResult<()> {
    if check_in > now {
        return Err(bad("Giờ vào không được ở tương lai."));
    }
    if let Some(out) = check_out {
        if out > now {
            return Err(bad("Giờ ra không được ở tương lai."));
        }
        if out <= check_in {
            return Err(bad("Giờ ra phải sau giờ vào."));
        }
        if out - check_in > Duration::hours(MAX_PUNCH_HOURS) {
            return Err(bad("Một lượt chấm công dài tối đa 24 giờ."));
        }
    }
    Ok(())
}

/// Quản lý không sửa công của chính mình (Q12); Chủ quán sửa được mọi lượt.
fn forbid_self(current: &CurrentUser, user_id: Uuid) -> AppResult<()> {
    if !current.is_owner() && current.id == user_id {
        return Err(AppError::Forbidden);
    }
    Ok(())
}

/// POST: thêm tay một lượt (quên chấm). Có `shiftId` thì gắn ca (cùng người, cùng quán); không có thì là lượt ngoài
/// lịch và **được duyệt luôn** (người thêm là Quản lý). `checkOutAt` bỏ trống = lượt còn mở.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInput {
    user_id: Uuid,
    shift_id: Option<Uuid>,
    check_in_at: String,
    check_out_at: Option<String>,
    reason: Option<String>,
}

pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<CreateInput>,
) -> AppResult<Json<AttendanceDto>> {
    let check_in = parse_time(&body.check_in_at)?;
    let check_out = parse_opt_time(body.check_out_at.as_deref())?;
    let reason = required_reason(body.reason.as_deref())?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    forbid_self(&current, body.user_id)?;
    let user: Option<(String, bool, bool)> = sqlx::query_as(
        "SELECT u.role, EXISTS (SELECT 1 FROM user_shops us WHERE us.user_id = u.id AND us.shop_id = $2), \
           u.disabled_at IS NOT NULL \
         FROM users u WHERE u.id = $1 FOR UPDATE",
    )
    .bind(body.user_id)
    .bind(shop_id)
    .fetch_optional(&mut *tx)
    .await?;
    match user {
        None => return Err(bad("Không tìm thấy nhân viên.")),
        Some((_, _, true)) => return Err(AppError::UserDisabled),
        Some((role, assigned, _)) if role != OWNER && !assigned => {
            return Err(bad("Nhân viên không được gán quán này."))
        }
        Some(_) => {}
    }
    if let Some(shift_id) = body.shift_id {
        let ok: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM shifts WHERE id = $1 AND user_id = $2 AND shop_id = $3")
                .bind(shift_id)
                .bind(body.user_id)
                .bind(shop_id)
                .fetch_optional(&mut *tx)
                .await?;
        if ok.is_none() {
            return Err(bad("Ca không thuộc người này ở quán này."));
        }
    }
    let now = now(&mut tx).await?;
    check_times(check_in, check_out, now)?;
    let unscheduled = body.shift_id.is_none();

    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO attendances (id, tenant_id, shop_id, user_id, shift_id, check_in_at, check_out_at, unscheduled, \
           approved_by, approved_at, edited, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, true, $11)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(body.user_id)
    .bind(body.shift_id)
    .bind(check_in)
    .bind(check_out)
    .bind(unscheduled)
    .bind(unscheduled.then_some(current.id))
    .bind(unscheduled.then_some(now))
    .bind(current.id)
    .execute(&mut *tx)
    .await
    .map_err(unique_as(OPEN_TAKEN))?;
    recompute(&mut tx, id).await?;
    let after = fetch(&mut tx, id).await?;
    let mut changes = audit::diff(None, Some(&audit::json_of(&after)), &AUDIT_IGNORED);
    changes["reason"] = json!({ "to": reason });
    let entry = Entry::user(&current, "attendance.create", "attendance", id, label(&after)).changes(changes);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Khoá dòng lượt rồi đọc; kiểm Quản lý ở quán của lượt (không làm ở quán → 404) và không phải công của mình.
async fn lock(tx: &mut Tx, current: &CurrentUser, id: Uuid) -> AppResult<AttendanceDto> {
    sqlx::query("SELECT 1 FROM attendances WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(not_found)?;
    let a = fetch(tx, id).await?;
    require_shop(tx, current, a.shop_id, ShopAccess::Manage)
        .await
        .map_err(|e| match e {
            AppError::NotFound(_) => not_found(),
            e => e,
        })?;
    forbid_self(current, a.user_id)?;
    if a.voided_at.is_some() {
        return Err(AppError::Conflict("Lượt chấm công đã bị huỷ.".to_owned()));
    }
    Ok(a)
}

/// PATCH: trường thiếu / `null` giữ nguyên; `reason` bắt buộc.
/// - `checkInAt`, `checkOutAt`: sửa giờ (không xoá được giờ ra).
/// - `approved`: duyệt / bỏ duyệt lượt ngoài lịch (Q21).
/// - `overtimeMinutes`: phút làm thêm được duyệt, lượt có ca (Q20), 0–1440.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInput {
    check_in_at: Option<String>,
    check_out_at: Option<String>,
    approved: Option<bool>,
    overtime_minutes: Option<i64>,
    reason: Option<String>,
}

pub async fn update(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateInput>,
) -> AppResult<Json<AttendanceDto>> {
    let new_in = parse_opt_time(body.check_in_at.as_deref())?;
    let new_out = parse_opt_time(body.check_out_at.as_deref())?;
    let reason = required_reason(body.reason.as_deref())?;
    if new_in.is_none() && new_out.is_none() && body.approved.is_none() && body.overtime_minutes.is_none() {
        return Err(bad("Không có gì để sửa."));
    }
    let overtime = body
        .overtime_minutes
        .map(|m| {
            i32::try_from(m)
                .ok()
                .filter(|m| (0..=1440).contains(m))
                .ok_or_else(|| bad("Phút làm thêm từ 0 đến 1440."))
        })
        .transpose()?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock(&mut tx, &current, id).await?;
    if body.approved.is_some() && !before.unscheduled {
        return Err(bad("Chỉ duyệt lượt ngoài lịch; lượt có ca dùng phút làm thêm."));
    }
    if overtime.is_some() && before.unscheduled {
        return Err(bad("Lượt ngoài lịch không có làm thêm: duyệt cả lượt."));
    }
    let check_in = new_in.unwrap_or(before.check_in_at);
    let check_out = new_out.or(before.check_out_at);
    let now = now(&mut tx).await?;
    check_times(check_in, check_out, now)?;
    let times_changed = check_in != before.check_in_at || check_out != before.check_out_at;
    let (approved_by, approved_at) = match body.approved {
        Some(true) if before.approved_at.is_some() => (before.approved_by, before.approved_at),
        Some(true) => (Some(current.id), Some(now)),
        Some(false) => (None, None),
        None => (before.approved_by, before.approved_at),
    };
    sqlx::query(
        "UPDATE attendances SET check_in_at = $2, check_out_at = $3, approved_by = $4, approved_at = $5, \
           overtime_minutes = $6, edited = edited OR $7, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(check_in)
    .bind(check_out)
    .bind(approved_by)
    .bind(approved_at)
    .bind(overtime.unwrap_or(before.overtime_minutes))
    .bind(times_changed)
    .execute(&mut *tx)
    .await?;
    recompute(&mut tx, id).await?;
    let after = fetch(&mut tx, id).await?;
    let action = if before.approved_at.is_none() && after.approved_at.is_some() && !times_changed {
        "attendance.approve"
    } else {
        "attendance.edit"
    };
    let mut changes = audit::diff(
        Some(&audit::json_of(&before)),
        Some(&audit::json_of(&after)),
        &AUDIT_IGNORED,
    );
    changes["reason"] = json!({ "to": reason });
    let entry = Entry::user(&current, action, "attendance", id, label(&after)).changes(changes);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}

#[derive(Deserialize)]
pub struct VoidInput {
    reason: Option<String>,
}

/// Huỷ lượt (không xoá): không tính công, ca được chấm lại / thêm tay lượt khác.
pub async fn void(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<VoidInput>,
) -> AppResult<Json<AttendanceDto>> {
    let reason = required_reason(body.reason.as_deref())?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock(&mut tx, &current, id).await?;
    sqlx::query(
        "UPDATE attendances SET voided_by = $2, voided_at = now(), void_reason = $3, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(current.id)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    let after = fetch(&mut tx, id).await?;
    let changes = audit::diff(
        Some(&audit::json_of(&before)),
        Some(&audit::json_of(&after)),
        &AUDIT_IGNORED,
    );
    let entry = Entry::user(&current, "attendance.void", "attendance", id, label(&after)).changes(changes);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}
