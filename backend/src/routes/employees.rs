//! Hồ sơ nhân sự (docs/plans/hr.md, Q2–Q4, Q16, Q25): GET /api/employees, GET/PATCH /api/employees/{userId},
//! PATCH /api/me/profile, PUT /api/employees/{userId}/leave-allowance/{year}.
//!
//! Ai có tài khoản cũng có hồ sơ: chưa có dòng `employee_profiles` = mọi trường trống, ghi bằng upsert.
//! Quyền xem (lọc ở server): Chủ quán — mọi người, kể cả CCCD / tài khoản ngân hàng; Quản lý — chính mình và người
//! cùng quán được gán, **không** có trường nhạy cảm; Nhân viên — chỉ chính mình, không có trường nhạy cảm.
//! Sửa: Chủ quán sửa mọi trường; ai cũng tự sửa SĐT, địa chỉ, liên hệ khẩn cấp qua `/me/profile`.
//! Nhật ký `employee.update` chỉ ghi tên trường nhạy cảm đã đổi ("đã đổi"), không bao giờ ghi giá trị.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

/// Trường nhạy cảm (Q4): chỉ Chủ quán xem / sửa; nhật ký không ghi giá trị.
const SENSITIVE: [&str; 4] = ["idNumber", "bankBin", "bankAccountNo", "bankAccountName"];

/// Hồ sơ (bảng `employee_profiles`); dòng chưa có = `Default`.
#[derive(Clone, Default, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct Profile {
    birth_date: Option<NaiveDate>,
    gender: Option<String>,
    address: Option<String>,
    hired_on: Option<NaiveDate>,
    left_on: Option<NaiveDate>,
    job_title: Option<String>,
    id_number: Option<String>,
    bank_bin: Option<String>,
    bank_account_no: Option<String>,
    bank_account_name: Option<String>,
    emergency_name: Option<String>,
    emergency_phone: Option<String>,
    note: Option<String>,
}

const PROFILE_COLUMNS: &str = "birth_date, gender, address, hired_on, left_on, job_title, id_number, bank_bin, \
    bank_account_no, bank_account_name, emergency_name, emergency_phone, note";

#[derive(FromRow)]
struct EmployeeRow {
    user_id: Uuid,
    username: String,
    display_name: String,
    email: Option<String>,
    phone: Option<String>,
    role: String,
    disabled_at: Option<DateTime<Utc>>,
    shop_ids: Vec<Uuid>,
    #[sqlx(flatten)]
    profile: Profile,
}

/// CCCD + tài khoản ngân hàng; chỉ có trong JSON trả cho Chủ quán.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SensitiveDto {
    id_number: Option<String>,
    bank_bin: Option<String>,
    bank_account_no: Option<String>,
    bank_account_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeDto {
    user_id: Uuid,
    username: String,
    display_name: String,
    email: Option<String>,
    phone: Option<String>,
    role: String,
    disabled_at: Option<DateTime<Utc>>,
    /// Quán được gán (Chủ quán: rỗng, làm mọi quán).
    shop_ids: Vec<Uuid>,
    birth_date: Option<NaiveDate>,
    gender: Option<String>,
    address: Option<String>,
    hired_on: Option<NaiveDate>,
    left_on: Option<NaiveDate>,
    job_title: Option<String>,
    emergency_name: Option<String>,
    emergency_phone: Option<String>,
    note: Option<String>,
    /// `null` khi người xem không phải Chủ quán (lọc ở server, Q4).
    sensitive: Option<SensitiveDto>,
}

impl EmployeeDto {
    fn from_row(row: EmployeeRow, show_sensitive: bool) -> Self {
        let p = row.profile;
        let sensitive = show_sensitive.then_some(SensitiveDto {
            id_number: p.id_number,
            bank_bin: p.bank_bin,
            bank_account_no: p.bank_account_no,
            bank_account_name: p.bank_account_name,
        });
        Self {
            user_id: row.user_id,
            username: row.username,
            display_name: row.display_name,
            email: row.email,
            phone: row.phone,
            role: row.role,
            disabled_at: row.disabled_at,
            shop_ids: row.shop_ids,
            birth_date: p.birth_date,
            gender: p.gender,
            address: p.address,
            hired_on: p.hired_on,
            left_on: p.left_on,
            job_title: p.job_title,
            emergency_name: p.emergency_name,
            emergency_phone: p.emergency_phone,
            note: p.note,
            sensitive,
        }
    }
}

/// Phép năm của một người trong một năm: `custom = false` là đang theo mặc định của cửa hàng.
#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct LeaveAllowanceDto {
    user_id: Uuid,
    year: i32,
    days: f64,
    custom: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeDetail {
    #[serde(flatten)]
    employee: EmployeeDto,
    /// Phép năm của năm hiện tại (theo múi giờ cửa hàng).
    leave_allowance: LeaveAllowanceDto,
}

// Chỉ ghép hằng số (tham số luôn qua `bind`). $1 = người xem, $2 = vai trò người xem.
const SELECT_EMPLOYEE: &str = "SELECT u.id AS user_id, u.username, u.display_name, u.email, u.phone, u.role, \
       u.disabled_at, \
       COALESCE((SELECT array_agg(us.shop_id ORDER BY us.shop_id) FROM user_shops us WHERE us.user_id = u.id), \
         '{}') AS shop_ids, \
       p.birth_date, p.gender, p.address, p.hired_on, p.left_on, p.job_title, p.id_number, p.bank_bin, \
       p.bank_account_no, p.bank_account_name, p.emergency_name, p.emergency_phone, p.note \
     FROM users u LEFT JOIN employee_profiles p ON p.user_id = u.id \
     WHERE ($2 = 'Owner' OR u.id = $1 OR ($2 = 'Manager' AND EXISTS ( \
       SELECT 1 FROM user_shops a JOIN user_shops b ON b.shop_id = a.shop_id \
       WHERE a.user_id = $1 AND b.user_id = u.id)))";

fn not_found() -> AppError {
    AppError::NotFound("Không tìm thấy nhân viên.".to_owned())
}

/// Hồ sơ người dùng `user_id` nếu `current` được xem (không được xem → 404 như không tồn tại).
async fn fetch_visible(tx: &mut Tx, current: &CurrentUser, user_id: Uuid) -> AppResult<EmployeeDto> {
    let row: EmployeeRow = sqlx::query_as(AssertSqlSafe(format!("{SELECT_EMPLOYEE} AND u.id = $3")))
        .bind(current.id)
        .bind(&current.role)
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(not_found)?;
    Ok(EmployeeDto::from_row(row, current.is_owner()))
}

/// Năm hiện tại theo múi giờ cửa hàng.
async fn current_year(tx: &mut Tx) -> AppResult<i32> {
    Ok(sqlx::query_scalar(
        "SELECT EXTRACT(YEAR FROM now() AT TIME ZONE timezone)::int FROM tenants WHERE id = app_tenant_id()",
    )
    .fetch_one(&mut **tx)
    .await?)
}

async fn fetch_allowance(tx: &mut Tx, user_id: Uuid, year: i32) -> AppResult<LeaveAllowanceDto> {
    Ok(sqlx::query_as(
        "SELECT $1::uuid AS user_id, $2::int AS year, \
           COALESCE(a.days, t.default_leave_days)::float8 AS days, a.days IS NOT NULL AS custom \
         FROM tenants t LEFT JOIN leave_allowances a ON a.user_id = $1 AND a.year = $2 \
         WHERE t.id = app_tenant_id()",
    )
    .bind(user_id)
    .bind(year)
    .fetch_one(&mut **tx)
    .await?)
}

async fn detail(tx: &mut Tx, current: &CurrentUser, user_id: Uuid) -> AppResult<EmployeeDetail> {
    let employee = fetch_visible(tx, current, user_id).await?;
    let year = current_year(tx).await?;
    let leave_allowance = fetch_allowance(tx, user_id, year).await?;
    Ok(EmployeeDetail {
        employee,
        leave_allowance,
    })
}

/// Chủ quán: mọi tài khoản. Quản lý: chính mình + người cùng quán. Nhân viên: chính mình.
pub async fn list(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<EmployeeDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let rows: Vec<EmployeeRow> = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_EMPLOYEE} ORDER BY u.disabled_at IS NOT NULL, u.display_name, u.id"
    )))
    .bind(current.id)
    .bind(&current.role)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let owner = current.is_owner();
    Ok(Json(
        rows.into_iter().map(|r| EmployeeDto::from_row(r, owner)).collect(),
    ))
}

pub async fn get_one(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(user_id): Path<Uuid>,
) -> AppResult<Json<EmployeeDetail>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let out = detail(&mut tx, &current, user_id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

// ----------------------------------------------------------------------
// Sửa hồ sơ.

/// Trường thiếu / `null`: giữ nguyên. Chuỗi rỗng: xoá. Ngày dạng `YYYY-MM-DD`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInput {
    birth_date: Option<String>,
    gender: Option<String>,
    address: Option<String>,
    hired_on: Option<String>,
    left_on: Option<String>,
    job_title: Option<String>,
    id_number: Option<String>,
    bank_bin: Option<String>,
    bank_account_no: Option<String>,
    bank_account_name: Option<String>,
    emergency_name: Option<String>,
    emergency_phone: Option<String>,
    note: Option<String>,
}

/// Tự sửa (Q4): SĐT (tài khoản), địa chỉ, liên hệ khẩn cấp. Cùng quy ước trường thiếu / rỗng như `ProfileInput`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MyProfileInput {
    phone: Option<String>,
    address: Option<String>,
    emergency_name: Option<String>,
    emergency_phone: Option<String>,
}

type Normalize = fn(&str) -> Result<String, &'static str>;

/// Gán trường chuỗi: `None` giữ nguyên, rỗng xoá, còn lại chuẩn hoá.
fn set_text(target: &mut Option<String>, value: Option<&str>, normalize: Normalize) -> AppResult<()> {
    if let Some(v) = value {
        *target = validate::optional(Some(v)).map(normalize).transpose().map_err(bad)?;
    }
    Ok(())
}

fn set_date(target: &mut Option<NaiveDate>, value: Option<&str>) -> AppResult<()> {
    if let Some(v) = value {
        *target = validate::optional(Some(v))
            .map(validate::parse_date)
            .transpose()
            .map_err(bad)?;
    }
    Ok(())
}

fn normalize_address(value: &str) -> Result<String, &'static str> {
    validate::normalize_text(value, 300, "Địa chỉ không được để trống.", "Địa chỉ tối đa 300 ký tự.")
}

fn set_contact(p: &mut Profile, address: Option<&str>, name: Option<&str>, phone: Option<&str>) -> AppResult<()> {
    set_text(&mut p.address, address, normalize_address)?;
    set_text(&mut p.emergency_name, name, validate::normalize_person_name)?;
    set_text(&mut p.emergency_phone, phone, validate::normalize_phone)
}

fn apply_input(p: &mut Profile, b: &ProfileInput) -> AppResult<()> {
    set_date(&mut p.birth_date, b.birth_date.as_deref())?;
    set_text(&mut p.gender, b.gender.as_deref(), validate::normalize_gender)?;
    set_date(&mut p.hired_on, b.hired_on.as_deref())?;
    set_date(&mut p.left_on, b.left_on.as_deref())?;
    set_text(&mut p.job_title, b.job_title.as_deref(), validate::normalize_job_title)?;
    set_text(&mut p.id_number, b.id_number.as_deref(), validate::normalize_id_number)?;
    set_text(&mut p.bank_bin, b.bank_bin.as_deref(), validate::normalize_bank_bin)?;
    set_text(
        &mut p.bank_account_no,
        b.bank_account_no.as_deref(),
        validate::normalize_bank_account_no,
    )?;
    set_text(
        &mut p.bank_account_name,
        b.bank_account_name.as_deref(),
        validate::normalize_bank_account_name,
    )?;
    set_text(&mut p.note, b.note.as_deref(), validate::normalize_profile_note)?;
    set_contact(
        p,
        b.address.as_deref(),
        b.emergency_name.as_deref(),
        b.emergency_phone.as_deref(),
    )
}

/// Kiểm sau khi gộp với giá trị cũ.
fn check_profile(p: &Profile) -> AppResult<()> {
    if matches!((p.hired_on, p.left_on), (Some(hired), Some(left)) if left < hired) {
        return Err(bad("Ngày nghỉ việc không được trước ngày vào làm."));
    }
    if p.bank_bin.is_some() != p.bank_account_no.is_some() {
        return Err(bad("Tài khoản ngân hàng cần cả mã ngân hàng và số tài khoản."));
    }
    Ok(())
}

async fn load_profile(tx: &mut Tx, user_id: Uuid) -> AppResult<Profile> {
    let row: Option<Profile> = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT {PROFILE_COLUMNS} FROM employee_profiles WHERE user_id = $1"
    )))
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.unwrap_or_default())
}

async fn save_profile(tx: &mut Tx, tenant_id: Uuid, user_id: Uuid, p: &Profile) -> AppResult<()> {
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO employee_profiles (tenant_id, user_id, {PROFILE_COLUMNS}) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) \
         ON CONFLICT (tenant_id, user_id) DO UPDATE SET birth_date = EXCLUDED.birth_date, \
           gender = EXCLUDED.gender, address = EXCLUDED.address, hired_on = EXCLUDED.hired_on, \
           left_on = EXCLUDED.left_on, job_title = EXCLUDED.job_title, id_number = EXCLUDED.id_number, \
           bank_bin = EXCLUDED.bank_bin, bank_account_no = EXCLUDED.bank_account_no, \
           bank_account_name = EXCLUDED.bank_account_name, emergency_name = EXCLUDED.emergency_name, \
           emergency_phone = EXCLUDED.emergency_phone, note = EXCLUDED.note, updated_at = now()"
    )))
    .bind(tenant_id)
    .bind(user_id)
    .bind(p.birth_date)
    .bind(&p.gender)
    .bind(&p.address)
    .bind(p.hired_on)
    .bind(p.left_on)
    .bind(&p.job_title)
    .bind(&p.id_number)
    .bind(&p.bank_bin)
    .bind(&p.bank_account_no)
    .bind(&p.bank_account_name)
    .bind(&p.emergency_name)
    .bind(&p.emergency_phone)
    .bind(&p.note)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Thay đổi cho nhật ký: trường thường `{from, to}`; trường nhạy cảm chỉ ghi `"đã đổi"`, không ghi giá trị.
fn profile_changes(before: &Profile, after: &Profile) -> Value {
    let (old, new) = (audit::json_of(before), audit::json_of(after));
    let mut changes = audit::diff(Some(&old), Some(&new), &SENSITIVE);
    if let Some(map) = changes.as_object_mut() {
        for key in SENSITIVE {
            if old.get(key) != new.get(key) {
                map.insert(key.to_owned(), json!("đã đổi"));
            }
        }
    }
    changes
}

/// Tên hiển thị + khoá dòng tài khoản (404 nếu không có).
async fn lock_user(tx: &mut Tx, user_id: Uuid) -> AppResult<(String, Option<String>)> {
    sqlx::query_as("SELECT display_name, phone FROM users WHERE id = $1 FOR UPDATE")
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(not_found)
}

/// Chủ quán sửa hồ sơ bất kỳ ai (kể cả trường nhạy cảm).
pub async fn update(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(user_id): Path<Uuid>,
    Json(body): Json<ProfileInput>,
) -> AppResult<Json<EmployeeDetail>> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (name, _) = lock_user(&mut tx, user_id).await?;
    let before = load_profile(&mut tx, user_id).await?;
    let mut after = before.clone();
    apply_input(&mut after, &body)?;
    check_profile(&after)?;
    save_profile(&mut tx, current.tenant_id, user_id, &after).await?;
    let changes = profile_changes(&before, &after);
    let entry = Entry::user(&current, "employee.update", "employee", user_id, name).changes(changes);
    audit::record(&mut tx, &entry).await?;
    let out = detail(&mut tx, &current, user_id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Tự sửa SĐT, địa chỉ, liên hệ khẩn cấp (mọi vai trò).
pub async fn update_me(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<MyProfileInput>,
) -> AppResult<Json<EmployeeDetail>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (name, old_phone) = lock_user(&mut tx, current.id).await?;
    let mut phone = old_phone.clone();
    set_text(&mut phone, body.phone.as_deref(), validate::normalize_phone)?;
    let before = load_profile(&mut tx, current.id).await?;
    let mut after = before.clone();
    set_contact(
        &mut after,
        body.address.as_deref(),
        body.emergency_name.as_deref(),
        body.emergency_phone.as_deref(),
    )?;
    save_profile(&mut tx, current.tenant_id, current.id, &after).await?;
    if phone != old_phone {
        sqlx::query("UPDATE users SET phone = $2, updated_at = now() WHERE id = $1")
            .bind(current.id)
            .bind(&phone)
            .execute(&mut *tx)
            .await?;
    }
    let mut changes = profile_changes(&before, &after);
    if phone != old_phone {
        changes["phone"] = json!({ "from": old_phone, "to": phone });
    }
    let entry = Entry::user(&current, "employee.update", "employee", current.id, name).changes(changes);
    audit::record(&mut tx, &entry).await?;
    let out = detail(&mut tx, &current, current.id).await?;
    tx.commit().await?;
    Ok(Json(out))
}

// ----------------------------------------------------------------------
// Phép năm (Q25).

/// `days = null` (hoặc thiếu): bỏ số riêng, quay về phép mặc định của cửa hàng.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveAllowanceInput {
    #[serde(default)]
    days: Option<f64>,
}

pub async fn put_leave_allowance(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((user_id, year)): Path<(Uuid, i32)>,
    Json(body): Json<LeaveAllowanceInput>,
) -> AppResult<Json<LeaveAllowanceDto>> {
    current.require_owner()?;
    if !(2000..=2100).contains(&year) {
        return Err(bad("Năm phải từ 2000 đến 2100."));
    }
    let days = body
        .days
        .map(|d| validate::check_leave_days(d, 366.0))
        .transpose()
        .map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (name, _) = lock_user(&mut tx, user_id).await?;
    let before = fetch_allowance(&mut tx, user_id, year).await?;
    match days {
        Some(days) => {
            sqlx::query(
                "INSERT INTO leave_allowances (tenant_id, user_id, year, days) VALUES ($1, $2, $3, $4::float8::numeric) \
                 ON CONFLICT (tenant_id, user_id, year) DO UPDATE SET days = EXCLUDED.days, updated_at = now()",
            )
            .bind(current.tenant_id)
            .bind(user_id)
            .bind(year as i16)
            .bind(days)
            .execute(&mut *tx)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM leave_allowances WHERE user_id = $1 AND year = $2")
                .bind(user_id)
                .bind(year as i16)
                .execute(&mut *tx)
                .await?;
        }
    }
    let after = fetch_allowance(&mut tx, user_id, year).await?;
    let label = format!("{name} · {year}");
    let entry = Entry::user(&current, "leave_allowance.update", "employee", user_id, label).changes(audit::diff(
        Some(&audit::json_of(&before)),
        Some(&audit::json_of(&after)),
        &["userId", "year"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}
