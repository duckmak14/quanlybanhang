//! Dữ liệu đầu vào của lương (docs/plans/payroll.md mục 4, T1), **chỉ Chủ quán** (Q13):
//! - `/employees/{id}/pay-rates`, `/pay-rates/{id}`: lịch sử mức lương (thêm, xoá); `/pay-rates`: mức hiện tại + sắp tới của mọi người.
//! - `/allowance-types`: danh mục phụ cấp; `/employees/{id}/allowances`: phụ cấp của người (`amount = 0` = dừng);
//!   `/employee-allowances/{id}`: xoá dòng gán nhầm.
//! - `/pay-adjustments`: thưởng / phạt tay; `/salary-advances`: ứng lương (huỷ có lý do, không xoá).
//!
//! Dữ liệu thuộc tháng đã chốt: 409 `payroll_locked` (`payroll_lock`), kiểm sau khi khoá và trước khi ghi. Người đã bị
//! khoá tài khoản vẫn nhập được: còn phiếu của tháng có công (Q18). Nhật ký có số tiền; `/audit-log` chỉ Chủ quán xem.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::routes::payroll_lock::{ensure_month_open, ensure_open_from, is_month_locked};
use crate::state::AppState;
use crate::timesheet::month_range;
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

/// Không ghi vào nhật ký: định danh / tên đã có ở nhãn và người thao tác.
const AUDIT_IGNORED: [&str; 8] = [
    "userId",
    "userName",
    "createdBy",
    "createdByName",
    "voidedBy",
    "voidedByName",
    "allowanceTypeId",
    "typeActive",
];

fn dmy(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

async fn find_user_name(tx: &mut Tx, user_id: Uuid) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar("SELECT display_name FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?)
}

/// Người trên đường dẫn: không có → 404.
async fn path_user(tx: &mut Tx, user_id: Uuid) -> AppResult<String> {
    find_user_name(tx, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy nhân viên.".to_owned()))
}

/// Người trong body: không có → 400.
async fn body_user(tx: &mut Tx, user_id: Uuid) -> AppResult<String> {
    find_user_name(tx, user_id)
        .await?
        .ok_or_else(|| bad("Nhân viên không tồn tại."))
}

fn required_reason(value: Option<&str>) -> AppResult<String> {
    let reason = validate::optional(value).ok_or(AppError::ReasonRequired)?;
    validate::normalize_text(reason, 200, "Cần nhập lý do.", "Lý do tối đa 200 ký tự.").map_err(bad)
}

async fn record_created<T: Serialize>(
    tx: &mut Tx,
    current: &CurrentUser,
    (action, target_type): (&'static str, &'static str),
    id: Uuid,
    label: String,
    created: &T,
) -> AppResult<()> {
    let changes = audit::diff(None, Some(&audit::json_of(created)), &AUDIT_IGNORED);
    let entry = Entry::user(current, action, target_type, id, label).changes(changes);
    Ok(audit::record(tx, &entry).await?)
}

/// Danh sách theo tháng; `locked`: tháng đã chốt lương → màn hình chỉ cho xem.
#[derive(Serialize)]
pub struct MonthList<T> {
    month: String,
    locked: bool,
    items: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthQuery {
    month: Option<String>,
    user_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct VoidInput {
    reason: Option<String>,
}

fn already_voided() -> AppError {
    AppError::Conflict("Khoản này đã huỷ trước đó.".to_owned())
}

// ----------------------------------------------------------------------
// Mức lương.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PayRateDto {
    id: Uuid,
    user_id: Uuid,
    kind: String,
    amount: i64,
    effective_from: NaiveDate,
    note: Option<String>,
    created_by: Uuid,
    created_by_name: String,
    created_at: DateTime<Utc>,
}

const SELECT_RATE: &str = "SELECT r.id, r.user_id, r.kind, r.amount, r.effective_from, r.note, r.created_by, \
       c.display_name AS created_by_name, r.created_at \
     FROM pay_rates r JOIN users c ON c.id = r.created_by";

async fn fetch_rate(tx: &mut Tx, id: Uuid) -> AppResult<PayRateDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_RATE} WHERE r.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy mức lương.".to_owned()))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateBrief {
    id: Uuid,
    kind: String,
    amount: i64,
    effective_from: NaiveDate,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeRateDto {
    user_id: Uuid,
    user_name: String,
    role: String,
    disabled_at: Option<DateTime<Utc>>,
    /// Đang áp dụng theo ngày kinh doanh hôm nay.
    current: Option<sqlx::types::Json<RateBrief>>,
    /// Sắp áp dụng, gần nhất.
    next: Option<sqlx::types::Json<RateBrief>>,
}

/// Mỗi nhân viên một dòng, kể cả người chưa có mức và người đã khoá (Q18); người đã khoá xếp cuối.
pub async fn list_current_rates(
    current: CurrentUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<EmployeeRateDto>>> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT u.id AS user_id, u.display_name AS user_name, u.role, u.disabled_at, c.rate AS current, n.rate AS next \
         FROM (SELECT business_date(now()) AS today) d CROSS JOIN users u \
         LEFT JOIN LATERAL ( \
           SELECT jsonb_build_object('id', id, 'kind', kind, 'amount', amount, 'effectiveFrom', effective_from) AS rate \
           FROM pay_rates WHERE user_id = u.id AND effective_from <= d.today ORDER BY effective_from DESC LIMIT 1 \
         ) c ON true \
         LEFT JOIN LATERAL ( \
           SELECT jsonb_build_object('id', id, 'kind', kind, 'amount', amount, 'effectiveFrom', effective_from) AS rate \
           FROM pay_rates WHERE user_id = u.id AND effective_from > d.today ORDER BY effective_from LIMIT 1 \
         ) n ON true \
         ORDER BY u.disabled_at IS NOT NULL, u.display_name, u.id",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Mới nhất trước.
pub async fn list_rates(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(user_id): Path<Uuid>,
) -> AppResult<Json<Vec<PayRateDto>>> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    path_user(&mut tx, user_id).await?;
    let rows = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_RATE} WHERE r.user_id = $1 ORDER BY r.effective_from DESC"
    )))
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayRateInput {
    kind: String,
    amount: i64,
    effective_from: String,
    note: Option<String>,
}

pub async fn create_rate(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(user_id): Path<Uuid>,
    Json(body): Json<PayRateInput>,
) -> AppResult<Json<PayRateDto>> {
    current.require_owner()?;
    let kind = validate::normalize_pay_kind(&body.kind).map_err(bad)?;
    let amount = validate::check_pay_amount(body.amount).map_err(bad)?;
    let from = validate::parse_pay_date(&body.effective_from).map_err(bad)?;
    let note = validate::normalize_note(body.note.as_deref()).map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let name = path_user(&mut tx, user_id).await?;
    ensure_open_from(&mut tx, from).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO pay_rates (id, tenant_id, user_id, kind, amount, effective_from, note, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(user_id)
    .bind(kind)
    .bind(amount)
    .bind(from)
    .bind(&note)
    .bind(current.id)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Nhân viên đã có mức lương áp dụng từ ngày này."))?;
    let rate = fetch_rate(&mut tx, id).await?;
    let label = format!("{name} · {}", dmy(from));
    record_created(&mut tx, &current, ("pay_rate.create", "pay_rate"), id, label, &rate).await?;
    tx.commit().await?;
    Ok(Json(rate))
}

pub async fn delete_rate(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let rate = fetch_rate(&mut tx, id).await?;
    ensure_open_from(&mut tx, rate.effective_from).await?;
    let deleted = sqlx::query("DELETE FROM pay_rates WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if deleted.rows_affected() == 0 {
        // Người khác vừa xoá xong.
        return Err(AppError::NotFound("Không tìm thấy mức lương.".to_owned()));
    }
    let name = path_user(&mut tx, rate.user_id).await?;
    let label = format!("{name} · {}", dmy(rate.effective_from));
    let changes = audit::diff(Some(&audit::json_of(&rate)), None, &AUDIT_IGNORED);
    let entry = Entry::user(&current, "pay_rate.delete", "pay_rate", id, label).changes(changes);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ----------------------------------------------------------------------
// Danh mục phụ cấp.

const TYPE_NAME_TAKEN: &str = "Đã có phụ cấp trùng tên.";

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AllowanceTypeDto {
    id: Uuid,
    name: String,
    basis: String,
    active: bool,
    sort_order: i32,
}

/// `suffix`: hằng số trong mã nguồn, tham số luôn qua `bind`.
async fn fetch_type(tx: &mut Tx, id: Uuid, suffix: &'static str) -> AppResult<Option<AllowanceTypeDto>> {
    Ok(sqlx::query_as(AssertSqlSafe(format!(
        "SELECT id, name, basis, active, sort_order FROM allowance_types WHERE id = $1 {suffix}"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

fn type_not_found() -> AppError {
    AppError::NotFound("Không tìm thấy loại phụ cấp.".to_owned())
}

/// Kể cả loại đã ngừng dùng.
pub async fn list_types(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<AllowanceTypeDto>>> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let rows = sqlx::query_as(
        "SELECT id, name, basis, active, sort_order FROM allowance_types ORDER BY sort_order, lower(name), id",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// POST: `name`, `basis` bắt buộc, thiếu `sortOrder` → xếp cuối. PATCH: trường thiếu giữ nguyên.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowanceTypeInput {
    name: Option<String>,
    basis: Option<String>,
    active: Option<bool>,
    sort_order: Option<i32>,
}

impl AllowanceTypeInput {
    fn name(&self) -> AppResult<Option<String>> {
        self.name
            .as_deref()
            .map(validate::normalize_allowance_name)
            .transpose()
            .map_err(bad)
    }

    fn basis(&self) -> AppResult<Option<&'static str>> {
        self.basis
            .as_deref()
            .map(validate::normalize_allowance_basis)
            .transpose()
            .map_err(bad)
    }
}

pub async fn create_type(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<AllowanceTypeInput>,
) -> AppResult<Json<AllowanceTypeDto>> {
    current.require_owner()?;
    let (Some(name), Some(basis)) = (body.name()?, body.basis()?) else {
        return Err(bad("Cần tên phụ cấp và cách tính."));
    };
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO allowance_types (id, tenant_id, name, basis, active, sort_order) VALUES ($1, $2, $3, $4, $5, \
           COALESCE($6, (SELECT COALESCE(max(sort_order) + 1, 0) FROM allowance_types)))",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(&name)
    .bind(basis)
    .bind(body.active.unwrap_or(true))
    .bind(body.sort_order)
    .execute(&mut *tx)
    .await
    .map_err(unique_as(TYPE_NAME_TAKEN))?;
    let created = fetch_type(&mut tx, id, "").await?.ok_or_else(type_not_found)?;
    let target = ("allowance_type.create", "allowance_type");
    record_created(&mut tx, &current, target, id, name, &created).await?;
    tx.commit().await?;
    Ok(Json(created))
}

/// Đổi cách tính (`basis`) chỉ khi chưa gán cho ai: số tiền đã gán sẽ đổi nghĩa ở mọi tháng, kể cả tháng đã chốt.
pub async fn update_type(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<AllowanceTypeInput>,
) -> AppResult<Json<AllowanceTypeDto>> {
    current.require_owner()?;
    let (name, basis) = (body.name()?, body.basis()?);
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_type(&mut tx, id, "FOR UPDATE")
        .await?
        .ok_or_else(type_not_found)?;
    if basis.is_some_and(|b| b != before.basis) {
        let used: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM employee_allowances WHERE allowance_type_id = $1)")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if used {
            return Err(AppError::Conflict(
                "Phụ cấp đã gán cho nhân viên nên không đổi được cách tính. Hãy tạo loại phụ cấp mới.".to_owned(),
            ));
        }
    }
    sqlx::query(
        "UPDATE allowance_types SET name = COALESCE($2, name), basis = COALESCE($3, basis), \
           active = COALESCE($4, active), sort_order = COALESCE($5, sort_order), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(basis)
    .bind(body.active)
    .bind(body.sort_order)
    .execute(&mut *tx)
    .await
    .map_err(unique_as(TYPE_NAME_TAKEN))?;
    let after = fetch_type(&mut tx, id, "").await?.ok_or_else(type_not_found)?;
    let changes = audit::diff(Some(&audit::json_of(&before)), Some(&audit::json_of(&after)), &[]);
    let entry = Entry::user(&current, "allowance_type.update", "allowance_type", id, &after.name).changes(changes);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}

// ----------------------------------------------------------------------
// Phụ cấp của người.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeAllowanceDto {
    id: Uuid,
    user_id: Uuid,
    allowance_type_id: Uuid,
    type_name: String,
    basis: String,
    type_active: bool,
    /// 0 = dừng từ `effective_from`.
    amount: i64,
    effective_from: NaiveDate,
    created_by: Uuid,
    created_by_name: String,
    created_at: DateTime<Utc>,
}

const SELECT_ALLOWANCE: &str = "SELECT a.id, a.user_id, a.allowance_type_id, t.name AS type_name, t.basis, \
       t.active AS type_active, a.amount, a.effective_from, a.created_by, c.display_name AS created_by_name, \
       a.created_at \
     FROM employee_allowances a JOIN allowance_types t ON t.id = a.allowance_type_id \
     JOIN users c ON c.id = a.created_by";

async fn fetch_allowance(tx: &mut Tx, id: Uuid) -> AppResult<EmployeeAllowanceDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_ALLOWANCE} WHERE a.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(allowance_not_found)
}

fn allowance_not_found() -> AppError {
    AppError::NotFound("Không tìm thấy phụ cấp của nhân viên.".to_owned())
}

/// Cả lịch sử: theo thứ tự loại phụ cấp, trong mỗi loại mới nhất trước.
pub async fn list_allowances(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(user_id): Path<Uuid>,
) -> AppResult<Json<Vec<EmployeeAllowanceDto>>> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    path_user(&mut tx, user_id).await?;
    let rows = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_ALLOWANCE} WHERE a.user_id = $1 ORDER BY t.sort_order, lower(t.name), t.id, a.effective_from DESC"
    )))
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeAllowanceInput {
    allowance_type_id: Uuid,
    amount: i64,
    effective_from: String,
}

pub async fn create_allowance(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(user_id): Path<Uuid>,
    Json(body): Json<EmployeeAllowanceInput>,
) -> AppResult<Json<EmployeeAllowanceDto>> {
    current.require_owner()?;
    let amount = match body.amount {
        0 => 0,
        n => validate::check_pay_amount(n).map_err(bad)?,
    };
    let from = validate::parse_pay_date(&body.effective_from).map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let name = path_user(&mut tx, user_id).await?;
    ensure_open_from(&mut tx, from).await?;
    let kind = fetch_type(&mut tx, body.allowance_type_id, "FOR SHARE")
        .await?
        .ok_or_else(|| bad("Loại phụ cấp không tồn tại."))?;
    // Loại đã ngừng dùng: vẫn cho dừng (0 đ) với người đang hưởng.
    if !kind.active && amount > 0 {
        return Err(bad("Loại phụ cấp này đã ngừng dùng."));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO employee_allowances (id, tenant_id, user_id, allowance_type_id, amount, effective_from, \
           created_by) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(user_id)
    .bind(kind.id)
    .bind(amount)
    .bind(from)
    .bind(current.id)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Nhân viên đã có mức phụ cấp này áp dụng từ ngày đã chọn."))?;
    let created = fetch_allowance(&mut tx, id).await?;
    let label = format!("{name} · {} · {}", kind.name, dmy(from));
    let target = ("allowance.create", "employee_allowance");
    record_created(&mut tx, &current, target, id, label, &created).await?;
    tx.commit().await?;
    Ok(Json(created))
}

/// Xoá dòng gán nhầm: dòng liền trước cùng loại (nếu có) áp dụng trở lại. Muốn dừng phụ cấp thì thêm dòng 0 đ.
pub async fn delete_allowance(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let allowance = fetch_allowance(&mut tx, id).await?;
    ensure_open_from(&mut tx, allowance.effective_from).await?;
    let deleted = sqlx::query("DELETE FROM employee_allowances WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if deleted.rows_affected() == 0 {
        // Người khác vừa xoá xong.
        return Err(allowance_not_found());
    }
    let name = path_user(&mut tx, allowance.user_id).await?;
    let label = format!("{name} · {} · {}", allowance.type_name, dmy(allowance.effective_from));
    let changes = audit::diff(Some(&audit::json_of(&allowance)), None, &AUDIT_IGNORED);
    let entry = Entry::user(&current, "allowance.delete", "employee_allowance", id, label).changes(changes);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ----------------------------------------------------------------------
// Thưởng / phạt tay.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PayAdjustmentDto {
    id: Uuid,
    user_id: Uuid,
    user_name: String,
    /// `YYYY-MM`.
    month: String,
    /// Dương: thưởng; âm: phạt / khấu trừ.
    amount: i64,
    reason: String,
    created_by: Uuid,
    created_by_name: String,
    created_at: DateTime<Utc>,
    voided_by: Option<Uuid>,
    voided_by_name: Option<String>,
    voided_at: Option<DateTime<Utc>>,
    void_reason: Option<String>,
}

const SELECT_ADJUSTMENT: &str = "SELECT a.id, a.user_id, u.display_name AS user_name, \
       to_char(a.month, 'YYYY-MM') AS month, a.amount, a.reason, a.created_by, c.display_name AS created_by_name, \
       a.created_at, a.voided_by, v.display_name AS voided_by_name, a.voided_at, a.void_reason \
     FROM pay_adjustments a JOIN users u ON u.id = a.user_id JOIN users c ON c.id = a.created_by \
     LEFT JOIN users v ON v.id = a.voided_by";

async fn fetch_adjustment(tx: &mut Tx, id: Uuid) -> AppResult<PayAdjustmentDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_ADJUSTMENT} WHERE a.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy khoản thưởng / phạt.".to_owned()))
}

/// Kể cả khoản đã huỷ (`voidedAt`), mới nhất trước.
pub async fn list_adjustments(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<MonthList<PayAdjustmentDto>>> {
    current.require_owner()?;
    let (month, _) = month_range(q.month.as_deref().unwrap_or("")).map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_ADJUSTMENT} WHERE a.month = $1 AND ($2::uuid IS NULL OR a.user_id = $2) \
         ORDER BY a.created_at DESC, a.id"
    )))
    .bind(month)
    .bind(q.user_id)
    .fetch_all(&mut *tx)
    .await?;
    let locked = is_month_locked(&mut tx, month).await?;
    tx.commit().await?;
    Ok(Json(MonthList {
        month: month.format("%Y-%m").to_string(),
        locked,
        items,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayAdjustmentInput {
    user_id: Uuid,
    month: String,
    amount: i64,
    reason: Option<String>,
}

pub async fn create_adjustment(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<PayAdjustmentInput>,
) -> AppResult<Json<PayAdjustmentDto>> {
    current.require_owner()?;
    let (month, _) = month_range(&body.month).map_err(bad)?;
    let amount = validate::check_adjustment_amount(body.amount).map_err(bad)?;
    let reason = required_reason(body.reason.as_deref())?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let name = body_user(&mut tx, body.user_id).await?;
    ensure_month_open(&mut tx, month).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO pay_adjustments (id, tenant_id, user_id, month, amount, reason, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(body.user_id)
    .bind(month)
    .bind(amount)
    .bind(&reason)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    let created = fetch_adjustment(&mut tx, id).await?;
    let label = format!("{name} · {}", month.format("%m/%Y"));
    let target = ("pay_adjustment.create", "pay_adjustment");
    record_created(&mut tx, &current, target, id, label, &created).await?;
    tx.commit().await?;
    Ok(Json(created))
}

pub async fn void_adjustment(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<VoidInput>,
) -> AppResult<Json<PayAdjustmentDto>> {
    current.require_owner()?;
    let reason = required_reason(body.reason.as_deref())?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_adjustment(&mut tx, id).await?;
    let (month, _) = month_range(&before.month).map_err(bad)?;
    ensure_month_open(&mut tx, month).await?;
    let updated = sqlx::query(
        "UPDATE pay_adjustments SET voided_by = $2, voided_at = now(), void_reason = $3 \
         WHERE id = $1 AND voided_at IS NULL",
    )
    .bind(id)
    .bind(current.id)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(already_voided());
    }
    let after = fetch_adjustment(&mut tx, id).await?;
    let label = format!("{} · {}", after.user_name, month.format("%m/%Y"));
    let entry = Entry::user(&current, "pay_adjustment.void", "pay_adjustment", id, label)
        .changes(void_changes(&audit::json_of(&before), &audit::json_of(&after)));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Nhật ký huỷ: phần đổi + số tiền đã huỷ (không đổi nên `diff` bỏ qua).
fn void_changes(before: &Value, after: &Value) -> Value {
    let mut changes = audit::diff(Some(before), Some(after), &AUDIT_IGNORED);
    changes["amount"] = serde_json::json!({ "from": before["amount"] });
    changes
}

// ----------------------------------------------------------------------
// Ứng lương.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SalaryAdvanceDto {
    id: Uuid,
    user_id: Uuid,
    user_name: String,
    advanced_on: NaiveDate,
    amount: i64,
    note: Option<String>,
    created_by: Uuid,
    created_by_name: String,
    created_at: DateTime<Utc>,
    voided_by: Option<Uuid>,
    voided_by_name: Option<String>,
    voided_at: Option<DateTime<Utc>>,
    void_reason: Option<String>,
}

const SELECT_ADVANCE: &str = "SELECT a.id, a.user_id, u.display_name AS user_name, a.advanced_on, a.amount, a.note, \
       a.created_by, c.display_name AS created_by_name, a.created_at, a.voided_by, \
       v.display_name AS voided_by_name, a.voided_at, a.void_reason \
     FROM salary_advances a JOIN users u ON u.id = a.user_id JOIN users c ON c.id = a.created_by \
     LEFT JOIN users v ON v.id = a.voided_by";

async fn fetch_advance(tx: &mut Tx, id: Uuid) -> AppResult<SalaryAdvanceDto> {
    sqlx::query_as(AssertSqlSafe(format!("{SELECT_ADVANCE} WHERE a.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy khoản ứng lương.".to_owned()))
}

/// Kể cả khoản đã huỷ (`voidedAt`), ngày ứng mới nhất trước.
pub async fn list_advances(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<MonthList<SalaryAdvanceDto>>> {
    current.require_owner()?;
    let (from, to) = month_range(q.month.as_deref().unwrap_or("")).map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_ADVANCE} WHERE a.advanced_on BETWEEN $1 AND $2 AND ($3::uuid IS NULL OR a.user_id = $3) \
         ORDER BY a.advanced_on DESC, a.created_at DESC, a.id"
    )))
    .bind(from)
    .bind(to)
    .bind(q.user_id)
    .fetch_all(&mut *tx)
    .await?;
    let locked = is_month_locked(&mut tx, from).await?;
    tx.commit().await?;
    Ok(Json(MonthList {
        month: from.format("%Y-%m").to_string(),
        locked,
        items,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SalaryAdvanceInput {
    user_id: Uuid,
    advanced_on: String,
    amount: i64,
    note: Option<String>,
}

pub async fn create_advance(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<SalaryAdvanceInput>,
) -> AppResult<Json<SalaryAdvanceDto>> {
    current.require_owner()?;
    let on = validate::parse_pay_date(&body.advanced_on).map_err(bad)?;
    let amount = validate::check_pay_amount(body.amount).map_err(bad)?;
    let note = validate::normalize_note(body.note.as_deref()).map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let name = body_user(&mut tx, body.user_id).await?;
    let today: NaiveDate = sqlx::query_scalar("SELECT business_date(now())")
        .fetch_one(&mut *tx)
        .await?;
    if on > today {
        return Err(bad("Ngày ứng không được ở tương lai."));
    }
    ensure_month_open(&mut tx, on).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO salary_advances (id, tenant_id, user_id, advanced_on, amount, note, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(body.user_id)
    .bind(on)
    .bind(amount)
    .bind(&note)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    let created = fetch_advance(&mut tx, id).await?;
    let label = format!("{name} · {}", dmy(on));
    let target = ("advance.create", "salary_advance");
    record_created(&mut tx, &current, target, id, label, &created).await?;
    tx.commit().await?;
    Ok(Json(created))
}

pub async fn void_advance(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<VoidInput>,
) -> AppResult<Json<SalaryAdvanceDto>> {
    current.require_owner()?;
    let reason = required_reason(body.reason.as_deref())?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_advance(&mut tx, id).await?;
    ensure_month_open(&mut tx, before.advanced_on).await?;
    let updated = sqlx::query(
        "UPDATE salary_advances SET voided_by = $2, voided_at = now(), void_reason = $3 \
         WHERE id = $1 AND voided_at IS NULL",
    )
    .bind(id)
    .bind(current.id)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(already_voided());
    }
    let after = fetch_advance(&mut tx, id).await?;
    let label = format!("{} · {}", after.user_name, dmy(after.advanced_on));
    let entry = Entry::user(&current, "advance.void", "salary_advance", id, label)
        .changes(void_changes(&audit::json_of(&before), &audit::json_of(&after)));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}
