//! Nguyên liệu + đơn vị nhập, nhà cung cấp (docs/plans/inventory.md mục 5). Dùng chung cửa hàng (Q16).
//! Xem nguyên liệu: mọi người; xem NCC: Quản lý trở lên; sửa: Chủ quán. Không xoá cứng: ngừng bằng `active = false`.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

// ----------------------------------------------------------------------
// Nguyên liệu.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct UnitDto {
    pub id: Uuid,
    #[serde(skip)]
    pub ingredient_id: Uuid,
    pub name: String,
    /// Số đơn vị gốc trong một đơn vị nhập ("bao" = 25.000 g).
    pub factor: i32,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct IngredientRow {
    pub id: Uuid,
    pub name: String,
    pub base_unit: String,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngredientDto {
    #[serde(flatten)]
    pub ingredient: IngredientRow,
    pub units: Vec<UnitDto>,
}

const SELECT_INGREDIENT: &str = "SELECT id, name, base_unit, sort_order, active FROM ingredients";

/// `ids = None`: tất cả.
async fn load_ingredients(tx: &mut Tx, ids: Option<&[Uuid]>) -> AppResult<Vec<IngredientDto>> {
    let rows: Vec<IngredientRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_INGREDIENT} WHERE $1::uuid[] IS NULL OR id = ANY($1) ORDER BY sort_order, lower(name), id"
    )))
    .bind(ids)
    .fetch_all(&mut **tx)
    .await?;
    let units: Vec<UnitDto> = sqlx::query_as(
        "SELECT id, ingredient_id, name, factor FROM ingredient_units \
         WHERE $1::uuid[] IS NULL OR ingredient_id = ANY($1) ORDER BY sort_order, factor",
    )
    .bind(ids)
    .fetch_all(&mut **tx)
    .await?;
    let mut by_ingredient: HashMap<Uuid, Vec<UnitDto>> = HashMap::new();
    for u in units {
        by_ingredient.entry(u.ingredient_id).or_default().push(u);
    }
    Ok(rows
        .into_iter()
        .map(|ingredient| IngredientDto {
            units: by_ingredient.remove(&ingredient.id).unwrap_or_default(),
            ingredient,
        })
        .collect())
}

async fn fetch_ingredient(tx: &mut Tx, id: Uuid) -> AppResult<IngredientDto> {
    load_ingredients(tx, Some(&[id]))
        .await?
        .pop()
        .ok_or_else(|| AppError::NotFound("Không tìm thấy nguyên liệu.".to_owned()))
}

/// Mọi người dùng của cửa hàng (nhân viên cần khi tạo phiếu kiểm / huỷ). Gồm cả nguyên liệu đã ngừng dùng.
pub async fn list_ingredients(
    current: CurrentUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<IngredientDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = load_ingredients(&mut tx, None).await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitInput {
    name: String,
    factor: i64,
}

/// POST: `name`, `baseUnit` bắt buộc. PATCH: trường thiếu giữ nguyên; `units` có thì thay cả danh sách.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngredientInput {
    name: Option<String>,
    base_unit: Option<String>,
    active: Option<bool>,
    units: Option<Vec<UnitInput>>,
}

struct IngredientChanges {
    name: Option<String>,
    base_unit: Option<String>,
    active: Option<bool>,
    units: Option<Vec<(String, i32)>>,
}

fn validate_ingredient(body: IngredientInput) -> AppResult<IngredientChanges> {
    let units = body
        .units
        .map(|units| {
            let units = units
                .into_iter()
                .map(|u| {
                    Ok((
                        validate::normalize_unit_name(&u.name).map_err(bad)?,
                        validate::check_unit_factor(u.factor).map_err(bad)?,
                    ))
                })
                .collect::<AppResult<Vec<_>>>()?;
            let mut seen = HashSet::new();
            if !units.iter().all(|(name, _)| seen.insert(name.to_lowercase())) {
                return Err(bad("Hai đơn vị nhập trùng tên."));
            }
            if units.len() > 20 {
                return Err(bad("Tối đa 20 đơn vị nhập cho một nguyên liệu."));
            }
            Ok(units)
        })
        .transpose()?;
    Ok(IngredientChanges {
        name: body
            .name
            .as_deref()
            .map(validate::normalize_name)
            .transpose()
            .map_err(bad)?,
        base_unit: body
            .base_unit
            .as_deref()
            .map(validate::normalize_base_unit)
            .transpose()
            .map_err(bad)?,
        active: body.active,
        units,
    })
}

async fn replace_units(tx: &mut Tx, tenant_id: Uuid, ingredient_id: Uuid, units: &[(String, i32)]) -> AppResult<()> {
    sqlx::query("DELETE FROM ingredient_units WHERE ingredient_id = $1")
        .bind(ingredient_id)
        .execute(&mut **tx)
        .await?;
    for (order, (name, factor)) in units.iter().enumerate() {
        sqlx::query(
            "INSERT INTO ingredient_units (id, tenant_id, ingredient_id, name, factor, sort_order) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(ingredient_id)
        .bind(name)
        .bind(factor)
        .bind(order as i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

const INGREDIENT_TAKEN: &str = "Đã có nguyên liệu cùng tên.";

pub async fn create_ingredient(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<IngredientInput>,
) -> AppResult<Json<IngredientDto>> {
    current.require_owner()?;
    let c = validate_ingredient(body)?;
    let name = c.name.ok_or_else(|| bad("Tên không được để trống."))?;
    let base_unit = c.base_unit.ok_or_else(|| bad("Chọn đơn vị gốc (g, ml hoặc pcs)."))?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ingredients (id, tenant_id, name, base_unit, sort_order, active) \
         VALUES ($1, $2, $3, $4, (SELECT COALESCE(MAX(sort_order) + 1, 0) FROM ingredients), $5)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(&name)
    .bind(&base_unit)
    .bind(c.active.unwrap_or(true))
    .execute(&mut *tx)
    .await
    .map_err(unique_as(INGREDIENT_TAKEN))?;
    replace_units(&mut tx, current.tenant_id, id, &c.units.unwrap_or_default()).await?;
    let ingredient = fetch_ingredient(&mut tx, id).await?;
    let entry = Entry::user(
        &current,
        "ingredient.create",
        "ingredient",
        id,
        &ingredient.ingredient.name,
    )
    .changes(audit::diff(None, Some(&audit::json_of(&ingredient)), &["sortOrder"]));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(ingredient))
}

pub async fn update_ingredient(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<IngredientInput>,
) -> AppResult<Json<IngredientDto>> {
    current.require_owner()?;
    let c = validate_ingredient(body)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    // Khoá dòng: đổi đơn vị gốc / ngừng dùng không chạy song song với việc khác trên cùng nguyên liệu.
    let locked: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ingredients WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if locked.is_none() {
        return Err(AppError::NotFound("Không tìm thấy nguyên liệu.".to_owned()));
    }
    let before = fetch_ingredient(&mut tx, id).await?;

    // Q15: đơn vị gốc cố định khi kho đã ghi theo đơn vị đó (biến động, hoặc dòng phiếu kể cả nháp).
    if c.base_unit.as_ref().is_some_and(|u| *u != before.ingredient.base_unit) {
        let used: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM stock_movements WHERE ingredient_id = $1) \
                 OR EXISTS (SELECT 1 FROM stock_doc_lines WHERE ingredient_id = $1)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if used {
            return Err(bad(
                "Không đổi được đơn vị gốc: nguyên liệu đã có trong phiếu kho hoặc biến động kho.",
            ));
        }
    }
    // Q23: không ngừng dùng nguyên liệu còn trong công thức.
    if c.active == Some(false) && before.ingredient.active {
        let in_recipes: i64 = sqlx::query_scalar("SELECT count(*) FROM recipe_lines WHERE ingredient_id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if in_recipes > 0 {
            return Err(bad(
                "Nguyên liệu còn trong công thức: bỏ khỏi các công thức trước khi ngừng dùng.",
            ));
        }
    }

    sqlx::query(
        "UPDATE ingredients SET name = COALESCE($2, name), base_unit = COALESCE($3, base_unit), \
           active = COALESCE($4, active), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&c.name)
    .bind(&c.base_unit)
    .bind(c.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as(INGREDIENT_TAKEN))?;
    if let Some(units) = &c.units {
        replace_units(&mut tx, current.tenant_id, id, units).await?;
    }
    let ingredient = fetch_ingredient(&mut tx, id).await?;
    let entry = Entry::user(
        &current,
        "ingredient.update",
        "ingredient",
        id,
        &ingredient.ingredient.name,
    )
    .changes(audit::diff(
        Some(&audit::json_of(&strip_unit_ids(&before))),
        Some(&audit::json_of(&strip_unit_ids(&ingredient))),
        &["sortOrder"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(ingredient))
}

/// Nhật ký so đơn vị theo tên + hệ số: id đơn vị cấp lại mỗi lần thay danh sách, không phải thay đổi thật.
fn strip_unit_ids(i: &IngredientDto) -> serde_json::Value {
    let mut value = audit::json_of(i);
    if let Some(units) = value.get_mut("units").and_then(serde_json::Value::as_array_mut) {
        for u in units {
            if let Some(obj) = u.as_object_mut() {
                obj.remove("id");
            }
        }
    }
    value
}

// ----------------------------------------------------------------------
// Nhà cung cấp.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SupplierDto {
    pub id: Uuid,
    pub name: String,
    pub phone: Option<String>,
    pub note: Option<String>,
    pub active: bool,
}

const SELECT_SUPPLIER: &str = "SELECT id, name, phone, note, active FROM suppliers";
const SUPPLIER_TAKEN: &str = "Đã có nhà cung cấp cùng tên.";

async fn fetch_supplier(tx: &mut Tx, id: Uuid) -> AppResult<SupplierDto> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_SUPPLIER} WHERE id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy nhà cung cấp.".to_owned()))
}

pub async fn list_suppliers(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<SupplierDto>>> {
    current.require_manager()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_SUPPLIER} ORDER BY active DESC, lower(name), id"
    )))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

/// POST: `name` bắt buộc. PATCH: trường thiếu giữ nguyên; `phone` / `note` gửi chuỗi rỗng là xoá.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierInput {
    name: Option<String>,
    phone: Option<String>,
    note: Option<String>,
    active: Option<bool>,
}

struct SupplierChanges {
    name: Option<String>,
    phone: Option<Option<String>>,
    note: Option<Option<String>>,
    active: Option<bool>,
}

fn validate_supplier(body: &SupplierInput) -> AppResult<SupplierChanges> {
    Ok(SupplierChanges {
        name: body
            .name
            .as_deref()
            .map(validate::normalize_name)
            .transpose()
            .map_err(bad)?,
        phone: body
            .phone
            .as_deref()
            .map(|p| validate::optional(Some(p)).map(validate::normalize_phone).transpose())
            .transpose()
            .map_err(bad)?,
        note: body
            .note
            .as_deref()
            .map(|n| validate::normalize_note(Some(n)))
            .transpose()
            .map_err(bad)?,
        active: body.active,
    })
}

pub async fn create_supplier(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<SupplierInput>,
) -> AppResult<Json<SupplierDto>> {
    current.require_owner()?;
    let c = validate_supplier(&body)?;
    let name = c.name.ok_or_else(|| bad("Tên không được để trống."))?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO suppliers (id, tenant_id, name, phone, note, active) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(id)
        .bind(current.tenant_id)
        .bind(&name)
        .bind(c.phone.flatten())
        .bind(c.note.flatten())
        .bind(c.active.unwrap_or(true))
        .execute(&mut *tx)
        .await
        .map_err(unique_as(SUPPLIER_TAKEN))?;
    let supplier = fetch_supplier(&mut tx, id).await?;
    let entry = Entry::user(&current, "supplier.create", "supplier", id, &supplier.name).changes(audit::diff(
        None,
        Some(&audit::json_of(&supplier)),
        &[],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(supplier))
}

pub async fn update_supplier(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<SupplierInput>,
) -> AppResult<Json<SupplierDto>> {
    current.require_owner()?;
    let c = validate_supplier(&body)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = audit::json_of(&fetch_supplier(&mut tx, id).await?);
    sqlx::query(
        "UPDATE suppliers SET name = COALESCE($2, name), \
           phone = CASE WHEN $3 THEN $4 ELSE phone END, \
           note = CASE WHEN $5 THEN $6 ELSE note END, \
           active = COALESCE($7, active), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&c.name)
    .bind(c.phone.is_some())
    .bind(c.phone.clone().flatten())
    .bind(c.note.is_some())
    .bind(c.note.clone().flatten())
    .bind(c.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as(SUPPLIER_TAKEN))?;
    let supplier = fetch_supplier(&mut tx, id).await?;
    let entry = Entry::user(&current, "supplier.update", "supplier", id, &supplier.name).changes(audit::diff(
        Some(&before),
        Some(&audit::json_of(&supplier)),
        &[],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(supplier))
}
