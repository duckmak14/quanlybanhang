//! Quán / chi nhánh của cửa hàng: GET /api/shops (quán được làm việc), POST /api/shops, PATCH /api/shops/{id}
//! (Chủ quán; gồm cấu hình quán: mã, SĐT, lời chào hoá đơn, tài khoản nhận tiền, chế độ phục vụ, IP chấm công).
//! Chưa có xoá: dữ liệu kho / hoá đơn sau này trỏ tới quán.
use crate::audit::{self, Entry};
use crate::auth::{CurrentUser, MANAGER};
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ShopDto {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub receipt_footer: Option<String>,
    pub bank_bin: Option<String>,
    pub bank_account_no: Option<String>,
    pub bank_account_name: Option<String>,
    pub service_mode: String,
    /// IP công cộng của quán để đánh dấu chấm công "ngoài quán" (rỗng = không kiểm).
    pub allowed_ips: Vec<String>,
    pub created_at: DateTime<Utc>,
}

const SELECT_SHOP: &str = "SELECT id, code, name, address, phone, receipt_footer, bank_bin, bank_account_no, \
    bank_account_name, service_mode, allowed_ips, created_at FROM shops";

const CODE_TAKEN: &str = "Đã có quán dùng mã này.";

async fn fetch_one(tx: &mut Tx, id: Uuid) -> AppResult<ShopDto> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_SHOP} WHERE id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy quán.".to_owned()))
}

/// Chủ quán: mọi quán. Người khác: quán được gán.
pub async fn list(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<ShopDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_SHOP} s WHERE $2 = 'Owner' \
           OR EXISTS (SELECT 1 FROM user_shops us WHERE us.shop_id = s.id AND us.user_id = $1) \
         ORDER BY name, id"
    )))
    .bind(current.id)
    .bind(&current.role)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

/// POST: `name` bắt buộc, `code` thiếu thì tự cấp. PATCH: trường thiếu giữ nguyên; trường tuỳ chọn gửi chuỗi rỗng là
/// xoá.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopInput {
    name: Option<String>,
    code: Option<String>,
    address: Option<String>,
    phone: Option<String>,
    receipt_footer: Option<String>,
    bank_bin: Option<String>,
    bank_account_no: Option<String>,
    bank_account_name: Option<String>,
    service_mode: Option<String>,
    /// Thay cả danh sách (tối đa 5); `[]` xoá.
    allowed_ips: Option<Vec<String>>,
}

fn normalize_address(address: &str) -> Result<String, &'static str> {
    validate::normalize_text(
        address,
        300,
        "Địa chỉ không được để trống.",
        "Địa chỉ tối đa 300 ký tự.",
    )
}

type Normalize = fn(&str) -> Result<String, &'static str>;

/// Trường bắt buộc khi có: `None` giữ nguyên.
fn required_field(value: Option<&str>, normalize: Normalize) -> AppResult<Option<String>> {
    value.map(normalize).transpose().map_err(bad)
}

/// Trường tuỳ chọn: `None` giữ nguyên, `Some(None)` xoá (chuỗi rỗng), `Some(Some(v))` đặt `v` đã chuẩn hoá.
fn optional_field(value: Option<&str>, normalize: Normalize) -> AppResult<Option<Option<String>>> {
    value
        .map(|v| validate::optional(Some(v)).map(normalize).transpose())
        .transpose()
        .map_err(bad)
}

/// Thay đổi đã kiểm của một quán.
struct ShopChanges {
    name: Option<String>,
    code: Option<String>,
    address: Option<Option<String>>,
    phone: Option<Option<String>>,
    receipt_footer: Option<Option<String>>,
    bank_bin: Option<Option<String>>,
    bank_account_no: Option<Option<String>>,
    bank_account_name: Option<Option<String>>,
    service_mode: Option<String>,
    allowed_ips: Option<Vec<String>>,
}

fn validate_input(body: &ShopInput) -> AppResult<ShopChanges> {
    Ok(ShopChanges {
        name: required_field(body.name.as_deref(), validate::normalize_name)?,
        code: required_field(body.code.as_deref(), validate::normalize_shop_code)?,
        address: optional_field(body.address.as_deref(), normalize_address)?,
        phone: optional_field(body.phone.as_deref(), validate::normalize_phone)?,
        receipt_footer: optional_field(body.receipt_footer.as_deref(), validate::normalize_receipt_footer)?,
        bank_bin: optional_field(body.bank_bin.as_deref(), validate::normalize_bank_bin)?,
        bank_account_no: optional_field(body.bank_account_no.as_deref(), validate::normalize_bank_account_no)?,
        bank_account_name: optional_field(body.bank_account_name.as_deref(), validate::normalize_bank_account_name)?,
        service_mode: required_field(body.service_mode.as_deref(), validate::normalize_service_mode)?,
        allowed_ips: body
            .allowed_ips
            .as_deref()
            .map(validate::normalize_allowed_ips)
            .transpose()
            .map_err(bad)?,
    })
}

/// Mã quán kế tiếp chưa dùng trong cửa hàng: Q1, Q2…
async fn next_shop_code(tx: &mut Tx) -> AppResult<String> {
    Ok(sqlx::query_scalar(
        "SELECT 'Q' || n FROM generate_series(1, (SELECT count(*) + 1 FROM shops)::int) n \
         WHERE NOT EXISTS (SELECT 1 FROM shops WHERE code = 'Q' || n) ORDER BY n LIMIT 1",
    )
    .fetch_one(&mut **tx)
    .await?)
}

/// Thêm quán (trong transaction đã đặt tenant); `code = None` thì tự cấp mã kế tiếp. Dùng chung với trang nền tảng
/// khi tạo cửa hàng.
pub async fn insert_shop(
    tx: &mut Tx,
    tenant_id: Uuid,
    name: &str,
    code: Option<&str>,
    address: Option<&str>,
) -> AppResult<Uuid> {
    let code = match code {
        Some(c) => c.to_owned(),
        None => next_shop_code(tx).await?,
    };
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO shops (id, tenant_id, name, code, address) VALUES ($1, $2, $3, $4, $5)")
        .bind(id)
        .bind(tenant_id)
        .bind(name)
        .bind(&code)
        .bind(address)
        .execute(&mut **tx)
        .await
        .map_err(unique_as(CODE_TAKEN))?;
    Ok(id)
}

/// Ghi các trường có trong `changes`, rồi kiểm tài khoản nhận tiền sau khi gộp với giá trị cũ.
async fn apply_changes(tx: &mut Tx, id: Uuid, c: &ShopChanges) -> AppResult<()> {
    let set = |v: &Option<Option<String>>| v.is_some();
    let value = |v: &Option<Option<String>>| v.clone().flatten();
    let (bank_bin, bank_account_no): (Option<String>, Option<String>) = sqlx::query_as(
        "UPDATE shops SET name = COALESCE($2, name), code = COALESCE($3, code), \
           address = CASE WHEN $4 THEN $5 ELSE address END, \
           phone = CASE WHEN $6 THEN $7 ELSE phone END, \
           receipt_footer = CASE WHEN $8 THEN $9 ELSE receipt_footer END, \
           bank_bin = CASE WHEN $10 THEN $11 ELSE bank_bin END, \
           bank_account_no = CASE WHEN $12 THEN $13 ELSE bank_account_no END, \
           bank_account_name = CASE WHEN $14 THEN $15 ELSE bank_account_name END, \
           service_mode = COALESCE($16, service_mode), allowed_ips = COALESCE($17, allowed_ips), updated_at = now() \
         WHERE id = $1 RETURNING bank_bin, bank_account_no",
    )
    .bind(id)
    .bind(&c.name)
    .bind(&c.code)
    .bind(set(&c.address))
    .bind(value(&c.address))
    .bind(set(&c.phone))
    .bind(value(&c.phone))
    .bind(set(&c.receipt_footer))
    .bind(value(&c.receipt_footer))
    .bind(set(&c.bank_bin))
    .bind(value(&c.bank_bin))
    .bind(set(&c.bank_account_no))
    .bind(value(&c.bank_account_no))
    .bind(set(&c.bank_account_name))
    .bind(value(&c.bank_account_name))
    .bind(&c.service_mode)
    .bind(&c.allowed_ips)
    .fetch_optional(&mut **tx)
    .await
    .map_err(unique_as(CODE_TAKEN))?
    .ok_or_else(|| AppError::NotFound("Không tìm thấy quán.".to_owned()))?;
    validate::check_bank_account(bank_bin.as_deref(), bank_account_no.as_deref()).map_err(bad)
}

pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<ShopInput>,
) -> AppResult<Json<ShopDto>> {
    current.require_owner()?;
    let mut changes = validate_input(&body)?;
    let name = changes.name.take().ok_or_else(|| bad("Tên không được để trống."))?;
    let code = changes.code.take();

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let id = insert_shop(&mut tx, current.tenant_id, &name, code.as_deref(), None).await?;
    apply_changes(&mut tx, id, &changes).await?;
    let shop = fetch_one(&mut tx, id).await?;
    let entry = Entry::user(&current, "shop.create", "shop", id, &shop.name).changes(audit::diff(
        None,
        Some(&audit::json_of(&shop)),
        &[],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(shop))
}

pub async fn update(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<ShopInput>,
) -> AppResult<Json<ShopDto>> {
    current.require_owner()?;
    let changes = validate_input(&body)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = audit::json_of(&fetch_one(&mut tx, id).await?);
    apply_changes(&mut tx, id, &changes).await?;
    let shop = fetch_one(&mut tx, id).await?;
    let entry = Entry::user(&current, "shop.update", "shop", id, &shop.name).changes(audit::diff(
        Some(&before),
        Some(&audit::json_of(&shop)),
        &[],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(shop))
}

/// Mức quyền cần với một quán.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShopAccess {
    /// Chủ quán, hoặc được gán quán (Quản lý / Nhân viên).
    Work,
    /// Chủ quán, hoặc Quản lý được gán quán.
    Manage,
}

/// Kiểm quán thuộc cửa hàng của phiên (RLS) và người dùng có quyền ở quán đó. Trả tên quán.
/// Không được gán quán → 404 như quán không tồn tại; được gán nhưng thiếu vai trò → 403.
pub async fn require_shop(tx: &mut Tx, current: &CurrentUser, shop_id: Uuid, access: ShopAccess) -> AppResult<String> {
    let row: Option<(String, bool)> = sqlx::query_as(
        "SELECT s.name, EXISTS (SELECT 1 FROM user_shops us WHERE us.shop_id = s.id AND us.user_id = $2) \
         FROM shops s WHERE s.id = $1",
    )
    .bind(shop_id)
    .bind(current.id)
    .fetch_optional(&mut **tx)
    .await?;
    let not_found = || AppError::NotFound("Không tìm thấy quán.".to_owned());
    let (name, assigned) = row.ok_or_else(not_found)?;
    if current.is_owner() {
        return Ok(name);
    }
    if !assigned {
        return Err(not_found());
    }
    if access == ShopAccess::Manage && current.role != MANAGER {
        return Err(AppError::Forbidden);
    }
    Ok(name)
}
