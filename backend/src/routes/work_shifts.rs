//! Ca mẫu và lịch làm (docs/plans/hr.md, Q5, Q6, Q14, Q16, Q17, Q30, Q31).
//!
//! - Ca mẫu: GET/POST /api/shops/{id}/shift-templates, PATCH /api/shift-templates/{id}.
//! - Lịch: GET/POST /api/shops/{id}/work-shifts, PATCH/DELETE /api/work-shifts/{id},
//!   POST /api/shops/{id}/work-shifts/copy-week. (Không dùng `/shops/{id}/shifts`: đường đó là danh sách ca thu ngân.)
//!
//! Xem: làm ở quán (`ShopAccess::Work`); sửa: Quản lý được gán quán / Chủ quán (`ShopAccess::Manage`).
//! Giờ nhập là `HH:MM` theo múi giờ cửa hàng; `starts_at` / `ends_at` lưu UTC, tính trong SQL. Kết thúc ≤ bắt đầu =
//! qua nửa đêm, ca tính vào ngày bắt đầu (`work_date`).
//! Không chồng giờ cùng người kể cả khác quán (Q17): khoá dòng `users` của người được xếp (`FOR UPDATE`) rồi mới kiểm
//! và ghi (Q30), nên hai request song song cho cùng người chạy lần lượt.
//! Ca đã có lượt chấm công (kể cả đã huỷ) không xoá được và không đổi người / ngày, chỉ sửa giờ (Q31); sửa giờ thì
//! tính lại phút muộn / sớm / công của các lượt gắn ca (`attendance::recompute_for_shift`).
use crate::audit::{self, Entry};
use crate::auth::{CurrentUser, OWNER};
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult, USER_DISABLED_MESSAGE};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

/// Khoảng xem lịch tối đa (ngày).
const MAX_RANGE_DAYS: i64 = 62;

// ----------------------------------------------------------------------
// Ca mẫu.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ShiftTemplateDto {
    id: Uuid,
    shop_id: Uuid,
    name: String,
    /// `HH:MM` giờ địa phương.
    start_time: String,
    /// `HH:MM`; nhỏ hơn hoặc bằng `startTime` = qua nửa đêm.
    end_time: String,
    break_minutes: i16,
    sort_order: i32,
    active: bool,
}

const SELECT_TEMPLATE: &str = "SELECT id, shop_id, name, to_char(start_time, 'HH24:MI') AS start_time, \
    to_char(end_time, 'HH24:MI') AS end_time, break_minutes, sort_order, active FROM shift_templates";

const TEMPLATE_NAME_TAKEN: &str = "Quán đã có ca mẫu tên này.";

fn template_not_found() -> AppError {
    AppError::NotFound("Không tìm thấy ca mẫu.".to_owned())
}

async fn fetch_template(tx: &mut Tx, id: Uuid) -> AppResult<ShiftTemplateDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_TEMPLATE} WHERE id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(template_not_found)
}

/// Mọi ca mẫu của quán (kể cả đã ngừng, xem `active`).
pub async fn list_templates(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> AppResult<Json<Vec<ShiftTemplateDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let items = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_TEMPLATE} WHERE shop_id = $1 ORDER BY sort_order, start_time, name, id"
    )))
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

/// POST: `name`, `startTime`, `endTime` bắt buộc. PATCH: trường thiếu giữ nguyên.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInput {
    name: Option<String>,
    start_time: Option<String>,
    end_time: Option<String>,
    break_minutes: Option<i64>,
    sort_order: Option<i32>,
    active: Option<bool>,
}

/// Ca mẫu đã kiểm.
struct TemplateValues {
    name: String,
    start: u16,
    end: u16,
    break_minutes: i16,
    sort_order: i32,
    active: bool,
}

fn parse_time(value: Option<&str>) -> AppResult<Option<u16>> {
    value.map(validate::parse_hhmm).transpose().map_err(bad)
}

fn check_template(v: &TemplateValues) -> AppResult<()> {
    let minutes = validate::shift_minutes(v.start, v.end).map_err(bad)?;
    validate::check_break_minutes(i64::from(v.break_minutes), minutes).map_err(bad)?;
    Ok(())
}

fn merge_template(base: TemplateValues, b: &TemplateInput) -> AppResult<TemplateValues> {
    let v = TemplateValues {
        name: match b.name.as_deref() {
            Some(n) => validate::normalize_shift_name(n).map_err(bad)?,
            None => base.name,
        },
        start: parse_time(b.start_time.as_deref())?.unwrap_or(base.start),
        end: parse_time(b.end_time.as_deref())?.unwrap_or(base.end),
        break_minutes: match b.break_minutes {
            // Kiểm khoảng ở `check_template` (cần độ dài ca).
            Some(m) => i16::try_from(m).map_err(|_| bad("Nghỉ giữa ca từ 0 đến 240 phút."))?,
            None => base.break_minutes,
        },
        sort_order: b.sort_order.unwrap_or(base.sort_order),
        active: b.active.unwrap_or(base.active),
    };
    check_template(&v)?;
    Ok(v)
}

pub async fn create_template(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<TemplateInput>,
) -> AppResult<Json<ShiftTemplateDto>> {
    let (Some(_), Some(start), Some(end)) = (
        body.name.as_deref(),
        parse_time(body.start_time.as_deref())?,
        parse_time(body.end_time.as_deref())?,
    ) else {
        return Err(bad("Cần tên ca, giờ bắt đầu và giờ kết thúc."));
    };
    let base = TemplateValues {
        name: String::new(),
        start,
        end,
        break_minutes: 0,
        sort_order: 0,
        active: true,
    };
    let v = merge_template(base, &body)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO shift_templates (id, tenant_id, shop_id, name, start_time, end_time, break_minutes, sort_order, \
           active) VALUES ($1, $2, $3, $4, $5::time, $6::time, $7, $8, $9)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(&v.name)
    .bind(validate::format_hhmm(v.start))
    .bind(validate::format_hhmm(v.end))
    .bind(v.break_minutes)
    .bind(v.sort_order)
    .bind(v.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as(TEMPLATE_NAME_TAKEN))?;
    let template = fetch_template(&mut tx, id).await?;
    let label = format!("{shop_name} · {}", template.name);
    let entry = Entry::user(&current, "shift_template.create", "shift_template", id, label).changes(audit::diff(
        None,
        Some(&audit::json_of(&template)),
        &["shopId"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(template))
}

/// Sửa ca mẫu không đổi các ca đã xếp (ca chụp lại tên / giờ lúc xếp).
pub async fn update_template(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<TemplateInput>,
) -> AppResult<Json<ShiftTemplateDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_template(&mut tx, id).await?;
    let shop_name = require_shop(&mut tx, &current, before.shop_id, ShopAccess::Manage)
        .await
        .map_err(|e| match e {
            AppError::NotFound(_) => template_not_found(),
            e => e,
        })?;
    let base = TemplateValues {
        name: before.name.clone(),
        start: validate::parse_hhmm(&before.start_time).map_err(bad)?,
        end: validate::parse_hhmm(&before.end_time).map_err(bad)?,
        break_minutes: before.break_minutes,
        sort_order: before.sort_order,
        active: before.active,
    };
    let v = merge_template(base, &body)?;
    sqlx::query(
        "UPDATE shift_templates SET name = $2, start_time = $3::time, end_time = $4::time, break_minutes = $5, \
           sort_order = $6, active = $7, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&v.name)
    .bind(validate::format_hhmm(v.start))
    .bind(validate::format_hhmm(v.end))
    .bind(v.break_minutes)
    .bind(v.sort_order)
    .bind(v.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as(TEMPLATE_NAME_TAKEN))?;
    let template = fetch_template(&mut tx, id).await?;
    let label = format!("{shop_name} · {}", template.name);
    let entry = Entry::user(&current, "shift_template.update", "shift_template", id, label).changes(audit::diff(
        Some(&audit::json_of(&before)),
        Some(&audit::json_of(&template)),
        &[],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(template))
}

// ----------------------------------------------------------------------
// Lịch làm.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct WorkShiftDto {
    id: Uuid,
    shop_id: Uuid,
    user_id: Uuid,
    user_name: String,
    /// Ngày bắt đầu ca (giờ địa phương).
    work_date: NaiveDate,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    /// `HH:MM` giờ địa phương của `startsAt` / `endsAt`.
    start_time: String,
    end_time: String,
    break_minutes: i16,
    template_id: Option<Uuid>,
    name: Option<String>,
    /// Ca nằm trong đơn nghỉ đã duyệt ("nghỉ có đơn", Q14; T2 đặt).
    leave_request_id: Option<Uuid>,
    /// Đã có lượt chấm công (kể cả đã huỷ): không xoá, không đổi người / ngày (Q31).
    has_attendance: bool,
}

const SELECT_SHIFT: &str = "SELECT s.id, s.shop_id, s.user_id, u.display_name AS user_name, s.work_date, \
       s.starts_at, s.ends_at, to_char(s.starts_at AT TIME ZONE t.timezone, 'HH24:MI') AS start_time, \
       to_char(s.ends_at AT TIME ZONE t.timezone, 'HH24:MI') AS end_time, s.break_minutes, s.template_id, s.name, \
       s.leave_request_id, EXISTS (SELECT 1 FROM attendances a WHERE a.shift_id = s.id) AS has_attendance \
     FROM shifts s JOIN users u ON u.id = s.user_id JOIN tenants t ON t.id = s.tenant_id";

/// Trường tự tính / trùng lặp: không đưa vào nhật ký.
const SHIFT_AUDIT_IGNORED: [&str; 4] = ["startsAt", "endsAt", "hasAttendance", "shopId"];

fn shift_not_found() -> AppError {
    AppError::NotFound("Không tìm thấy ca làm.".to_owned())
}

async fn fetch_shift(tx: &mut Tx, id: Uuid) -> AppResult<WorkShiftDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_SHIFT} WHERE s.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(shift_not_found)
}

fn shift_label(s: &WorkShiftDto) -> String {
    let name = s
        .name
        .clone()
        .unwrap_or_else(|| format!("{}–{}", s.start_time, s.end_time));
    format!("{} · {} · {name}", s.user_name, s.work_date)
}

#[derive(Deserialize)]
pub struct RangeQuery {
    from: Option<String>,
    to: Option<String>,
}

/// Lịch của quán theo `work_date` trong `[from, to]` (tối đa 62 ngày). Nhân viên xem được cả quán (Q15).
pub async fn list_shifts(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(q): Query<RangeQuery>,
) -> AppResult<Json<Vec<WorkShiftDto>>> {
    let (Some(from), Some(to)) = (q.from.as_deref(), q.to.as_deref()) else {
        return Err(bad("Cần khoảng ngày from, to (YYYY-MM-DD)."));
    };
    let from = validate::parse_date(from).map_err(bad)?;
    let to = validate::parse_date(to).map_err(bad)?;
    if to < from || (to - from).num_days() >= MAX_RANGE_DAYS {
        return Err(bad("Khoảng ngày không hợp lệ (tối đa 62 ngày)."));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let items = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_SHIFT} WHERE s.shop_id = $1 AND s.work_date BETWEEN $2 AND $3 \
         ORDER BY s.work_date, s.starts_at, u.display_name, s.id"
    )))
    .bind(shop_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

/// Một ca cần ghi (đã kiểm giờ / nghỉ).
struct ShiftPlan {
    user_id: Uuid,
    work_date: NaiveDate,
    start: u16,
    end: u16,
    break_minutes: i16,
    template_id: Option<Uuid>,
    name: Option<String>,
}

fn check_plan(p: &ShiftPlan) -> AppResult<()> {
    let minutes = validate::shift_minutes(p.start, p.end).map_err(bad)?;
    validate::check_break_minutes(i64::from(p.break_minutes), minutes).map_err(bad)?;
    Ok(())
}

/// Khoá dòng tài khoản (Q30) và kiểm được xếp ở quán (Q16). `Some(lý do)` nếu không xếp được.
async fn assignee_problem(tx: &mut Tx, shop_id: Uuid, user_id: Uuid) -> AppResult<Option<&'static str>> {
    let row: Option<(String, bool, bool)> = sqlx::query_as(
        "SELECT u.role, u.disabled_at IS NOT NULL, \
           EXISTS (SELECT 1 FROM user_shops us WHERE us.user_id = u.id AND us.shop_id = $2) \
         FROM users u WHERE u.id = $1 FOR UPDATE",
    )
    .bind(user_id)
    .bind(shop_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(match row {
        None => Some("Không tìm thấy nhân viên."),
        Some((_, true, _)) => Some(USER_DISABLED_MESSAGE),
        Some((role, _, assigned)) if role != OWNER && !assigned => Some("Nhân viên không được gán quán này."),
        Some(_) => None,
    })
}

/// Giờ địa phương của cửa hàng → UTC; kết thúc ≤ bắt đầu thì sang ngày sau.
async fn to_utc(tx: &mut Tx, p: &ShiftPlan) -> AppResult<(DateTime<Utc>, DateTime<Utc>)> {
    let end_day = if p.end <= p.start { 1 } else { 0 };
    Ok(sqlx::query_as(
        "SELECT ($1::date + $2::time) AT TIME ZONE timezone, ($1::date + $3::int + $4::time) AT TIME ZONE timezone \
         FROM tenants WHERE id = app_tenant_id()",
    )
    .bind(p.work_date)
    .bind(validate::format_hhmm(p.start))
    .bind(end_day)
    .bind(validate::format_hhmm(p.end))
    .fetch_one(&mut **tx)
    .await?)
}

/// Ca khác của cùng người (mọi quán) chồng giờ với `[starts, ends)` (Q17). Gọi sau `assignee_problem` (đã khoá).
async fn overlap(
    tx: &mut Tx,
    user_id: Uuid,
    exclude: Option<Uuid>,
    starts: DateTime<Utc>,
    ends: DateTime<Utc>,
) -> AppResult<Option<String>> {
    let row: Option<(NaiveDate, String)> = sqlx::query_as(
        "SELECT s.work_date, sh.name FROM shifts s JOIN shops sh ON sh.id = s.shop_id \
         WHERE s.user_id = $1 AND ($2::uuid IS NULL OR s.id <> $2) AND s.starts_at < $4 AND s.ends_at > $3 \
         ORDER BY s.starts_at LIMIT 1",
    )
    .bind(user_id)
    .bind(exclude)
    .bind(starts)
    .bind(ends)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|(date, shop)| format!("Trùng giờ với ca khác của người này ngày {date} ở quán {shop}.")))
}

async fn insert_shift(
    tx: &mut Tx,
    current: &CurrentUser,
    shop_id: Uuid,
    p: &ShiftPlan,
    (starts, ends): (DateTime<Utc>, DateTime<Utc>),
) -> AppResult<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO shifts (id, tenant_id, shop_id, user_id, work_date, starts_at, ends_at, break_minutes, \
           template_id, name, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(p.user_id)
    .bind(p.work_date)
    .bind(starts)
    .bind(ends)
    .bind(p.break_minutes)
    .bind(p.template_id)
    .bind(&p.name)
    .bind(current.id)
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

/// Kiểm người được xếp + chồng giờ, trả giờ UTC. Lỗi: 400 (người không xếp được) / 409 (trùng giờ).
async fn check_slot(
    tx: &mut Tx,
    shop_id: Uuid,
    p: &ShiftPlan,
    exclude: Option<Uuid>,
) -> AppResult<(DateTime<Utc>, DateTime<Utc>)> {
    if let Some(problem) = assignee_problem(tx, shop_id, p.user_id).await? {
        return Err(if problem == USER_DISABLED_MESSAGE {
            AppError::UserDisabled
        } else {
            bad(problem)
        });
    }
    let (starts, ends) = to_utc(tx, p).await?;
    if let Some(message) = overlap(tx, p.user_id, exclude, starts, ends).await? {
        return Err(AppError::Conflict(message));
    }
    Ok((starts, ends))
}

/// POST: `userId`, `workDate` bắt buộc; có `templateId` thì lấy giờ / nghỉ / tên của ca mẫu (đang dùng, cùng quán),
/// các trường gửi kèm ghi đè. Không có ca mẫu: `startTime`, `endTime` bắt buộc.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateShiftInput {
    user_id: Uuid,
    work_date: String,
    template_id: Option<Uuid>,
    start_time: Option<String>,
    end_time: Option<String>,
    break_minutes: Option<i64>,
    name: Option<String>,
}

fn opt_name(value: Option<&str>) -> AppResult<Option<String>> {
    validate::optional(value)
        .map(validate::normalize_shift_name)
        .transpose()
        .map_err(bad)
}

fn break_of(value: i64) -> AppResult<i16> {
    i16::try_from(value).map_err(|_| bad("Nghỉ giữa ca từ 0 đến 240 phút."))
}

pub async fn create_shift(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<CreateShiftInput>,
) -> AppResult<Json<WorkShiftDto>> {
    let work_date = validate::parse_date(&body.work_date).map_err(bad)?;
    let start = parse_time(body.start_time.as_deref())?;
    let end = parse_time(body.end_time.as_deref())?;
    let name = opt_name(body.name.as_deref())?;
    let break_minutes = body.break_minutes.map(break_of).transpose()?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let plan = match body.template_id {
        Some(template_id) => {
            let t: Option<ShiftTemplateDto> = sqlx::query_as(AssertSqlSafe(format!(
                "{SELECT_TEMPLATE} WHERE id = $1 AND shop_id = $2 AND active"
            )))
            .bind(template_id)
            .bind(shop_id)
            .fetch_optional(&mut *tx)
            .await?;
            let t = t.ok_or_else(|| bad("Ca mẫu không có ở quán này hoặc đã ngừng dùng."))?;
            ShiftPlan {
                user_id: body.user_id,
                work_date,
                start: start.unwrap_or(validate::parse_hhmm(&t.start_time).map_err(bad)?),
                end: end.unwrap_or(validate::parse_hhmm(&t.end_time).map_err(bad)?),
                break_minutes: break_minutes.unwrap_or(t.break_minutes),
                template_id: Some(template_id),
                name: if body.name.is_some() { name } else { Some(t.name) },
            }
        }
        None => {
            let (Some(start), Some(end)) = (start, end) else {
                return Err(bad("Cần giờ bắt đầu và giờ kết thúc (hoặc chọn ca mẫu)."));
            };
            ShiftPlan {
                user_id: body.user_id,
                work_date,
                start,
                end,
                break_minutes: break_minutes.unwrap_or(0),
                template_id: None,
                name,
            }
        }
    };
    check_plan(&plan)?;
    let times = check_slot(&mut tx, shop_id, &plan, None).await?;
    let id = insert_shift(&mut tx, &current, shop_id, &plan, times).await?;
    let shift = fetch_shift(&mut tx, id).await?;
    let entry = Entry::user(&current, "shift.create", "shift", id, shift_label(&shift)).changes(audit::diff(
        None,
        Some(&audit::json_of(&shift)),
        &SHIFT_AUDIT_IGNORED,
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(shift))
}

/// Trường thiếu giữ nguyên; `name` rỗng xoá tên. Sửa giờ chỉ đổi ca này (không đổi ca mẫu).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateShiftInput {
    user_id: Option<Uuid>,
    work_date: Option<String>,
    start_time: Option<String>,
    end_time: Option<String>,
    break_minutes: Option<i64>,
    name: Option<String>,
}

/// Khoá dòng ca rồi đọc; kiểm quyền Quản lý ở quán của ca (không làm ở quán → 404).
async fn lock_shift(tx: &mut Tx, current: &CurrentUser, id: Uuid) -> AppResult<WorkShiftDto> {
    sqlx::query("SELECT 1 FROM shifts WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(shift_not_found)?;
    let shift = fetch_shift(tx, id).await?;
    require_shop(tx, current, shift.shop_id, ShopAccess::Manage)
        .await
        .map_err(|e| match e {
            AppError::NotFound(_) => shift_not_found(),
            e => e,
        })?;
    Ok(shift)
}

pub async fn update_shift(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateShiftInput>,
) -> AppResult<Json<WorkShiftDto>> {
    let work_date = body
        .work_date
        .as_deref()
        .map(validate::parse_date)
        .transpose()
        .map_err(bad)?;
    let start = parse_time(body.start_time.as_deref())?;
    let end = parse_time(body.end_time.as_deref())?;
    let break_minutes = body.break_minutes.map(break_of).transpose()?;
    let name = opt_name(body.name.as_deref())?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock_shift(&mut tx, &current, id).await?;
    let plan = ShiftPlan {
        user_id: body.user_id.unwrap_or(before.user_id),
        work_date: work_date.unwrap_or(before.work_date),
        start: start.unwrap_or(validate::parse_hhmm(&before.start_time).map_err(bad)?),
        end: end.unwrap_or(validate::parse_hhmm(&before.end_time).map_err(bad)?),
        break_minutes: break_minutes.unwrap_or(before.break_minutes),
        template_id: before.template_id,
        name: if body.name.is_some() { name } else { before.name.clone() },
    };
    let moved = plan.user_id != before.user_id || plan.work_date != before.work_date;
    if moved && before.has_attendance {
        return Err(AppError::Conflict(
            "Ca đã có lượt chấm công: chỉ sửa được giờ, không đổi người / ngày.".to_owned(),
        ));
    }
    if plan.user_id != before.user_id && before.leave_request_id.is_some() {
        return Err(AppError::Conflict(
            "Ca đang đánh dấu nghỉ có đơn: không đổi người được.".to_owned(),
        ));
    }
    check_plan(&plan)?;
    let (starts, ends) = check_slot(&mut tx, before.shop_id, &plan, Some(id)).await?;
    sqlx::query(
        "UPDATE shifts SET user_id = $2, work_date = $3, starts_at = $4, ends_at = $5, break_minutes = $6, \
           name = $7, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(plan.user_id)
    .bind(plan.work_date)
    .bind(starts)
    .bind(ends)
    .bind(plan.break_minutes)
    .bind(&plan.name)
    .execute(&mut *tx)
    .await?;
    if before.has_attendance {
        // Giờ ca đổi → phút muộn / sớm / công của lượt chấm gắn ca đổi theo.
        crate::routes::attendance::recompute_for_shift(&mut tx, id).await?;
    }
    let shift = fetch_shift(&mut tx, id).await?;
    let entry = Entry::user(&current, "shift.update", "shift", id, shift_label(&shift)).changes(audit::diff(
        Some(&audit::json_of(&before)),
        Some(&audit::json_of(&shift)),
        &SHIFT_AUDIT_IGNORED,
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(shift))
}

/// Xoá ca chưa có lượt chấm công nào (Q31).
pub async fn delete_shift(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = lock_shift(&mut tx, &current, id).await?;
    if before.has_attendance {
        return Err(AppError::Conflict(
            "Ca đã có lượt chấm công: không xoá được, chỉ sửa giờ.".to_owned(),
        ));
    }
    sqlx::query("DELETE FROM shifts WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let entry = Entry::user(&current, "shift.delete", "shift", id, shift_label(&before)).changes(audit::diff(
        Some(&audit::json_of(&before)),
        None,
        &SHIFT_AUDIT_IGNORED,
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ----------------------------------------------------------------------
// Chép tuần (Q6).

/// `fromWeek`, `toWeek`: ngày thứ Hai của tuần nguồn / tuần đích (`YYYY-MM-DD`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyWeekInput {
    from_week: String,
    to_week: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedShift {
    user_id: Uuid,
    user_name: String,
    /// Ngày ở tuần đích.
    work_date: NaiveDate,
    name: Option<String>,
    reason: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyWeekResult {
    created: usize,
    /// Ca không chép được (người không còn gán quán / đã khoá, trùng giờ): bỏ qua, không làm hỏng cả lần chép.
    skipped: Vec<SkippedShift>,
}

/// Chép mọi ca của quán trong tuần nguồn sang tuần đích (cùng thứ, cùng giờ địa phương, cùng người). Không chép
/// đánh dấu nghỉ. Ca nào không xếp được thì bỏ qua và báo trong `skipped`.
pub async fn copy_week(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<CopyWeekInput>,
) -> AppResult<Json<CopyWeekResult>> {
    let from = validate::parse_date(&body.from_week).map_err(bad)?;
    let to = validate::parse_date(&body.to_week).map_err(bad)?;
    if from.weekday() != Weekday::Mon || to.weekday() != Weekday::Mon {
        return Err(bad("Tuần nguồn và tuần đích phải bắt đầu từ thứ Hai."));
    }
    if from == to {
        return Err(bad("Tuần đích phải khác tuần nguồn."));
    }
    let offset = to - from;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let source: Vec<WorkShiftDto> = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_SHIFT} WHERE s.shop_id = $1 AND s.work_date >= $2 AND s.work_date < $3 \
         ORDER BY s.work_date, s.starts_at, s.id"
    )))
    .bind(shop_id)
    .bind(from)
    .bind(from + Duration::days(7))
    .fetch_all(&mut *tx)
    .await?;

    // Khoá trước mọi tài khoản liên quan theo thứ tự id (tránh deadlock giữa hai lần chép song song).
    let mut users: Vec<Uuid> = source.iter().map(|s| s.user_id).collect();
    users.sort();
    users.dedup();
    sqlx::query("SELECT 1 FROM users WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind(&users)
        .execute(&mut *tx)
        .await?;

    let mut created = 0;
    let mut skipped = Vec::new();
    for s in source {
        let plan = ShiftPlan {
            user_id: s.user_id,
            work_date: s.work_date + offset,
            start: validate::parse_hhmm(&s.start_time).map_err(bad)?,
            end: validate::parse_hhmm(&s.end_time).map_err(bad)?,
            break_minutes: s.break_minutes,
            template_id: s.template_id,
            name: s.name.clone(),
        };
        let reason = match assignee_problem(&mut tx, shop_id, plan.user_id).await? {
            Some(problem) => Some(problem.to_owned()),
            None => {
                let times = to_utc(&mut tx, &plan).await?;
                match overlap(&mut tx, plan.user_id, None, times.0, times.1).await? {
                    Some(message) => Some(message),
                    None => {
                        insert_shift(&mut tx, &current, shop_id, &plan, times).await?;
                        created += 1;
                        None
                    }
                }
            }
        };
        if let Some(reason) = reason {
            skipped.push(SkippedShift {
                user_id: s.user_id,
                user_name: s.user_name,
                work_date: plan.work_date,
                name: s.name,
                reason,
            });
        }
    }

    let entry = Entry::user(&current, "shift.copy_week", "shop", shop_id, shop_name).changes(json!({
        "fromWeek": { "to": from },
        "toWeek": { "to": to },
        "created": { "to": created },
        "skipped": { "to": skipped.len() },
    }));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(CopyWeekResult { created, skipped }))
}
