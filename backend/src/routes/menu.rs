//! Thực đơn (docs/plans/menu.md): danh mục, món + size, nhóm tuỳ chọn (Chủ quán sửa); thực đơn của từng quán (bật / tắt,
//! hết món hôm nay). Không xoá cứng: ngừng bằng `active = false`.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use uuid::Uuid;

/// Ngày làm việc hiện tại của cửa hàng đang đặt trong transaction (múi giờ + mốc đổi ngày).
const TODAY_SQL: &str = "business_date(now())";

// ----------------------------------------------------------------------
// DTO.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CategoryDto {
    pub id: Uuid,
    pub name: String,
    /// Trạm nhận món của danh mục (Bếp / Bar…).
    pub station_id: Uuid,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct VariantDto {
    pub id: Uuid,
    #[serde(skip)]
    pub item_id: Uuid,
    pub name: String,
    pub price: i64,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ItemRow {
    pub id: Uuid,
    pub category_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDto {
    #[serde(flatten)]
    pub item: ItemRow,
    pub variants: Vec<VariantDto>,
    pub option_group_ids: Vec<Uuid>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OptionDto {
    pub id: Uuid,
    #[serde(skip)]
    pub group_id: Uuid,
    pub name: String,
    pub price_delta: i64,
    pub is_default: bool,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct GroupRow {
    pub id: Uuid,
    pub name: String,
    pub min_select: i32,
    pub max_select: i32,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionGroupDto {
    #[serde(flatten)]
    pub group: GroupRow,
    pub options: Vec<OptionDto>,
}

/// Toàn bộ thực đơn kể cả mục đã ngừng (màn quản lý của Chủ quán).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuDto {
    pub categories: Vec<CategoryDto>,
    pub items: Vec<ItemDto>,
    pub option_groups: Vec<OptionGroupDto>,
}

const SELECT_CATEGORY: &str = "SELECT id, name, station_id, sort_order, active FROM menu_categories";
const SELECT_ITEM: &str = "SELECT id, category_id, name, description, sort_order, active FROM menu_items";
const SELECT_VARIANT: &str = "SELECT id, item_id, name, price, sort_order, active FROM item_variants";
const SELECT_GROUP: &str = "SELECT id, name, min_select, max_select, sort_order, active FROM option_groups";
const SELECT_OPTION: &str = "SELECT id, group_id, name, price_delta, is_default, sort_order, active FROM options";

/// Đọc thực đơn: `item_ids` / `group_ids` = `None` là tất cả.
async fn load(tx: &mut Tx, item_ids: Option<&[Uuid]>, group_ids: Option<&[Uuid]>) -> AppResult<MenuDto> {
    let categories = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_CATEGORY} ORDER BY sort_order, lower(name)"
    )))
    .fetch_all(&mut **tx)
    .await?;
    let items: Vec<ItemRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_ITEM} WHERE $1::uuid[] IS NULL OR id = ANY($1) ORDER BY sort_order, lower(name)"
    )))
    .bind(item_ids)
    .fetch_all(&mut **tx)
    .await?;
    let variants: Vec<VariantDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_VARIANT} WHERE $1::uuid[] IS NULL OR item_id = ANY($1) ORDER BY sort_order, created_at"
    )))
    .bind(item_ids)
    .fetch_all(&mut **tx)
    .await?;
    let links: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT item_id, group_id FROM item_option_groups \
         WHERE $1::uuid[] IS NULL OR item_id = ANY($1) ORDER BY sort_order",
    )
    .bind(item_ids)
    .fetch_all(&mut **tx)
    .await?;
    let groups: Vec<GroupRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_GROUP} WHERE $1::uuid[] IS NULL OR id = ANY($1) ORDER BY sort_order, lower(name)"
    )))
    .bind(group_ids)
    .fetch_all(&mut **tx)
    .await?;
    let options: Vec<OptionDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_OPTION} WHERE $1::uuid[] IS NULL OR group_id = ANY($1) ORDER BY sort_order, created_at"
    )))
    .bind(group_ids)
    .fetch_all(&mut **tx)
    .await?;

    let mut variants_by_item: HashMap<Uuid, Vec<VariantDto>> = HashMap::new();
    for v in variants {
        variants_by_item.entry(v.item_id).or_default().push(v);
    }
    let mut groups_by_item: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (item_id, group_id) in links {
        groups_by_item.entry(item_id).or_default().push(group_id);
    }
    let mut options_by_group: HashMap<Uuid, Vec<OptionDto>> = HashMap::new();
    for o in options {
        options_by_group.entry(o.group_id).or_default().push(o);
    }
    Ok(MenuDto {
        categories,
        items: items
            .into_iter()
            .map(|item| ItemDto {
                variants: variants_by_item.remove(&item.id).unwrap_or_default(),
                option_group_ids: groups_by_item.remove(&item.id).unwrap_or_default(),
                item,
            })
            .collect(),
        option_groups: groups
            .into_iter()
            .map(|group| OptionGroupDto {
                options: options_by_group.remove(&group.id).unwrap_or_default(),
                group,
            })
            .collect(),
    })
}

async fn fetch_category(tx: &mut Tx, id: Uuid) -> AppResult<CategoryDto> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_CATEGORY} WHERE id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy danh mục.".to_owned()))
}

async fn fetch_item(tx: &mut Tx, id: Uuid) -> AppResult<ItemDto> {
    load(tx, Some(&[id]), Some(&[]))
        .await?
        .items
        .pop()
        .ok_or_else(|| AppError::NotFound("Không tìm thấy món.".to_owned()))
}

async fn fetch_group(tx: &mut Tx, id: Uuid) -> AppResult<OptionGroupDto> {
    load(tx, Some(&[]), Some(&[id]))
        .await?
        .option_groups
        .pop()
        .ok_or_else(|| AppError::NotFound("Không tìm thấy nhóm tuỳ chọn.".to_owned()))
}

/// Thứ tự hiển thị cho mục mới: cuối danh sách.
async fn next_sort_order(tx: &mut Tx, table: &'static str) -> AppResult<i32> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM {table}"
    )))
    .fetch_one(&mut **tx)
    .await?)
}

/// Bỏ id trùng, giữ thứ tự xuất hiện đầu tiên (thứ tự hiển thị do người dùng chọn).
fn dedup_keep_order(ids: &[Uuid]) -> Vec<Uuid> {
    let mut seen = HashSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

/// Tên trong một danh sách con (size của món, tuỳ chọn của nhóm) không trùng nhau, so không phân biệt hoa thường.
fn check_unique_names<'a>(names: impl Iterator<Item = &'a str>, message: &'static str) -> AppResult<()> {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name.to_lowercase()) {
            return Err(bad(message));
        }
    }
    Ok(())
}

fn normalize_short_name(name: &str) -> Result<String, &'static str> {
    validate::normalize_text(name, 50, "Tên không được để trống.", "Tên tối đa 50 ký tự.")
}

// ----------------------------------------------------------------------
// Quản lý thực đơn (Chủ quán).

pub async fn get_menu(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<MenuDto>> {
    current.require_owner()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let menu = load(&mut tx, None, None).await?;
    tx.commit().await?;
    Ok(Json(menu))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryInput {
    name: String,
    active: Option<bool>,
    /// Tạo: thiếu thì lấy trạm đang dùng đứng đầu. Sửa: thiếu thì giữ nguyên.
    station_id: Option<Uuid>,
}

/// Trạm gán cho danh mục phải thuộc cửa hàng này (RLS) và đang dùng.
async fn check_station(tx: &mut Tx, station_id: Uuid) -> AppResult<()> {
    let active: Option<bool> = sqlx::query_scalar("SELECT active FROM stations WHERE id = $1")
        .bind(station_id)
        .fetch_optional(&mut **tx)
        .await?;
    match active {
        Some(true) => Ok(()),
        Some(false) => Err(bad("Trạm đã ngừng dùng.")),
        None => Err(bad("Trạm không tồn tại.")),
    }
}

/// Trạm mặc định cho danh mục mới: trạm đang dùng đứng đầu.
async fn default_station(tx: &mut Tx) -> AppResult<Uuid> {
    sqlx::query_scalar("SELECT id FROM stations WHERE active ORDER BY sort_order, lower(name) LIMIT 1")
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| bad("Cửa hàng chưa có trạm nào đang dùng."))
}

pub async fn create_category(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<CategoryInput>,
) -> AppResult<Json<CategoryDto>> {
    current.require_owner()?;
    let name = validate::normalize_name(&body.name).map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let station_id = match body.station_id {
        Some(s) => {
            check_station(&mut tx, s).await?;
            s
        }
        None => default_station(&mut tx).await?,
    };
    let id = Uuid::new_v4();
    let sort_order = next_sort_order(&mut tx, "menu_categories").await?;
    sqlx::query(
        "INSERT INTO menu_categories (id, tenant_id, name, station_id, sort_order, active) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(&name)
    .bind(station_id)
    .bind(sort_order)
    .bind(body.active.unwrap_or(true))
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Đã có danh mục cùng tên."))?;
    let category = fetch_category(&mut tx, id).await?;
    let entry = Entry::user(&current, "menu_category.create", "menu_category", id, &category.name)
        .changes(audit::diff(None, Some(&audit::json_of(&category)), &["sortOrder"]));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(category))
}

pub async fn update_category(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<CategoryInput>,
) -> AppResult<Json<CategoryDto>> {
    current.require_owner()?;
    let name = validate::normalize_name(&body.name).map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_category(&mut tx, id).await?;
    if let Some(station_id) = body.station_id.filter(|s| *s != before.station_id) {
        check_station(&mut tx, station_id).await?;
    }
    let before = audit::json_of(&before);
    sqlx::query(
        "UPDATE menu_categories SET name = $2, active = COALESCE($3, active), \
           station_id = COALESCE($4, station_id), updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(body.active)
    .bind(body.station_id)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Đã có danh mục cùng tên."))?;
    let category = fetch_category(&mut tx, id).await?;
    let entry = Entry::user(&current, "menu_category.update", "menu_category", id, &category.name).changes(
        audit::diff(Some(&before), Some(&audit::json_of(&category)), &["sortOrder"]),
    );
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(category))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantInput {
    /// Có: sửa size đã có; không: thêm size mới.
    id: Option<Uuid>,
    name: String,
    price: i64,
    active: Option<bool>,
}

/// Toàn bộ món (POST tạo, PUT thay). Size không có trong danh sách bị ngừng (không xoá).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemInput {
    category_id: Uuid,
    name: String,
    description: Option<String>,
    active: Option<bool>,
    variants: Vec<VariantInput>,
    /// Nhóm tuỳ chọn áp cho món, theo thứ tự hiển thị.
    #[serde(default)]
    option_group_ids: Vec<Uuid>,
}

struct ValidItem {
    category_id: Uuid,
    name: String,
    description: Option<String>,
    active: bool,
    variants: Vec<(Option<Uuid>, String, i64, bool)>,
    option_group_ids: Vec<Uuid>,
}

fn validate_item(body: ItemInput) -> AppResult<ValidItem> {
    let name = validate::normalize_name(&body.name).map_err(bad)?;
    let description = validate::normalize_description(body.description.as_deref()).map_err(bad)?;
    let variants = body
        .variants
        .into_iter()
        .map(|v| {
            Ok((
                v.id,
                normalize_short_name(&v.name).map_err(bad)?,
                validate::check_price(v.price).map_err(bad)?,
                v.active.unwrap_or(true),
            ))
        })
        .collect::<AppResult<Vec<_>>>()?;
    if !variants.iter().any(|v| v.3) {
        return Err(bad(
            "Món cần ít nhất một size đang bán (món không có size: đặt tên \"Mặc định\").",
        ));
    }
    check_unique_names(variants.iter().map(|v| v.1.as_str()), "Hai size của món trùng tên.")?;
    Ok(ValidItem {
        category_id: body.category_id,
        name,
        description,
        active: body.active.unwrap_or(true),
        variants,
        option_group_ids: dedup_keep_order(&body.option_group_ids),
    })
}

/// Danh mục và nhóm tuỳ chọn được trỏ tới phải thuộc cửa hàng này (RLS: của cửa hàng khác coi như không có).
async fn check_item_refs(tx: &mut Tx, item: &ValidItem) -> AppResult<()> {
    let category: Option<Uuid> = sqlx::query_scalar("SELECT id FROM menu_categories WHERE id = $1")
        .bind(item.category_id)
        .fetch_optional(&mut **tx)
        .await?;
    if category.is_none() {
        return Err(bad("Danh mục không tồn tại."));
    }
    let found: i64 = sqlx::query_scalar("SELECT count(*) FROM option_groups WHERE id = ANY($1)")
        .bind(&item.option_group_ids)
        .fetch_one(&mut **tx)
        .await?;
    if found != item.option_group_ids.len() as i64 {
        return Err(bad("Có nhóm tuỳ chọn không tồn tại."));
    }
    Ok(())
}

async fn save_item_children(tx: &mut Tx, tenant_id: Uuid, item_id: Uuid, item: &ValidItem) -> AppResult<()> {
    let kept: Vec<Uuid> = item.variants.iter().filter_map(|v| v.0).collect();
    sqlx::query(
        "UPDATE item_variants SET active = false, updated_at = now() \
         WHERE item_id = $1 AND active AND NOT (id = ANY($2))",
    )
    .bind(item_id)
    .bind(&kept)
    .execute(&mut **tx)
    .await?;
    for (order, (id, name, price, active)) in item.variants.iter().enumerate() {
        let result = match id {
            Some(id) => sqlx::query(
                "UPDATE item_variants SET name = $3, price = $4, sort_order = $5, active = $6, updated_at = now() \
                 WHERE id = $1 AND item_id = $2 AND tenant_id = $7",
            )
            .bind(id)
            .bind(item_id),
            None => sqlx::query(
                "INSERT INTO item_variants (id, tenant_id, item_id, name, price, sort_order, active) \
                 VALUES ($1, $7, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(item_id),
        }
        .bind(name)
        .bind(price)
        .bind(order as i32)
        .bind(active)
        .bind(tenant_id)
        .execute(&mut **tx)
        .await
        .map_err(unique_as("Món đã có size cùng tên (kể cả size đã ngừng)."))?;
        if result.rows_affected() == 0 {
            return Err(bad("Có size không thuộc món này."));
        }
    }

    sqlx::query("DELETE FROM item_option_groups WHERE item_id = $1")
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO item_option_groups (tenant_id, item_id, group_id, sort_order) \
         SELECT $1, $2, g.id, g.ord - 1 FROM unnest($3::uuid[]) WITH ORDINALITY AS g(id, ord)",
    )
    .bind(tenant_id)
    .bind(item_id)
    .bind(&item.option_group_ids)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn create_item(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<ItemInput>,
) -> AppResult<Json<ItemDto>> {
    current.require_owner()?;
    let item = validate_item(body)?;
    if item.variants.iter().any(|v| v.0.is_some()) {
        return Err(bad("Món mới chưa có size cũ."));
    }

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    check_item_refs(&mut tx, &item).await?;
    let id = Uuid::new_v4();
    let sort_order = next_sort_order(&mut tx, "menu_items").await?;
    sqlx::query(
        "INSERT INTO menu_items (id, tenant_id, category_id, name, description, sort_order, active) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(item.category_id)
    .bind(&item.name)
    .bind(&item.description)
    .bind(sort_order)
    .bind(item.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Đã có món cùng tên (kể cả món đã ngừng bán)."))?;
    save_item_children(&mut tx, current.tenant_id, id, &item).await?;
    let saved = fetch_item(&mut tx, id).await?;
    let entry = Entry::user(&current, "menu_item.create", "menu_item", id, &saved.item.name).changes(audit::diff(
        None,
        Some(&audit::json_of(&saved)),
        &["sortOrder"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(saved))
}

pub async fn update_item(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<ItemInput>,
) -> AppResult<Json<ItemDto>> {
    current.require_owner()?;
    let item = validate_item(body)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = audit::json_of(&fetch_item(&mut tx, id).await?);
    check_item_refs(&mut tx, &item).await?;
    sqlx::query(
        "UPDATE menu_items SET category_id = $2, name = $3, description = $4, active = $5, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(item.category_id)
    .bind(&item.name)
    .bind(&item.description)
    .bind(item.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Đã có món cùng tên (kể cả món đã ngừng bán)."))?;
    save_item_children(&mut tx, current.tenant_id, id, &item).await?;
    let saved = fetch_item(&mut tx, id).await?;
    let entry = Entry::user(&current, "menu_item.update", "menu_item", id, &saved.item.name).changes(audit::diff(
        Some(&before),
        Some(&audit::json_of(&saved)),
        &["sortOrder"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(saved))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionInput {
    id: Option<Uuid>,
    name: String,
    #[serde(default)]
    price_delta: i64,
    #[serde(default)]
    is_default: bool,
    active: Option<bool>,
}

/// Toàn bộ nhóm tuỳ chọn (POST tạo, PUT thay). Tuỳ chọn không có trong danh sách bị ngừng.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionGroupInput {
    name: String,
    min_select: i32,
    max_select: i32,
    active: Option<bool>,
    options: Vec<OptionInput>,
}

struct ValidGroup {
    name: String,
    min_select: i32,
    max_select: i32,
    active: bool,
    options: Vec<(Option<Uuid>, String, i64, bool, bool)>,
}

fn validate_group(body: OptionGroupInput) -> AppResult<ValidGroup> {
    let name = validate::normalize_name(&body.name).map_err(bad)?;
    validate::check_select_range(body.min_select, body.max_select).map_err(bad)?;
    let options = body
        .options
        .into_iter()
        .map(|o| {
            let active = o.active.unwrap_or(true);
            Ok((
                o.id,
                normalize_short_name(&o.name).map_err(bad)?,
                validate::check_price(o.price_delta).map_err(bad)?,
                o.is_default && active,
                active,
            ))
        })
        .collect::<AppResult<Vec<_>>>()?;
    check_unique_names(
        options.iter().map(|o| o.1.as_str()),
        "Hai tuỳ chọn trong nhóm trùng tên.",
    )?;
    let active_count = options.iter().filter(|o| o.4).count() as i32;
    if active_count < body.min_select.max(1) {
        return Err(AppError::BadRequest(format!(
            "Nhóm cần ít nhất {} tuỳ chọn đang dùng.",
            body.min_select.max(1)
        )));
    }
    let default_count = options.iter().filter(|o| o.3).count() as i32;
    if default_count > body.max_select {
        return Err(bad("Số tuỳ chọn mặc định vượt quá số lựa chọn tối đa."));
    }
    Ok(ValidGroup {
        name,
        min_select: body.min_select,
        max_select: body.max_select,
        active: body.active.unwrap_or(true),
        options,
    })
}

async fn save_options(tx: &mut Tx, tenant_id: Uuid, group_id: Uuid, group: &ValidGroup) -> AppResult<()> {
    let kept: Vec<Uuid> = group.options.iter().filter_map(|o| o.0).collect();
    sqlx::query(
        "UPDATE options SET active = false, is_default = false, updated_at = now() \
         WHERE group_id = $1 AND active AND NOT (id = ANY($2))",
    )
    .bind(group_id)
    .bind(&kept)
    .execute(&mut **tx)
    .await?;
    for (order, (id, name, price_delta, is_default, active)) in group.options.iter().enumerate() {
        let result = match id {
            Some(id) => sqlx::query(
                "UPDATE options SET name = $3, price_delta = $4, is_default = $5, sort_order = $6, active = $7, \
                   updated_at = now() WHERE id = $1 AND group_id = $2 AND tenant_id = $8",
            )
            .bind(id)
            .bind(group_id),
            None => sqlx::query(
                "INSERT INTO options (id, tenant_id, group_id, name, price_delta, is_default, sort_order, active) \
                 VALUES ($1, $8, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(group_id),
        }
        .bind(name)
        .bind(price_delta)
        .bind(is_default)
        .bind(order as i32)
        .bind(active)
        .bind(tenant_id)
        .execute(&mut **tx)
        .await
        .map_err(unique_as("Nhóm đã có tuỳ chọn cùng tên (kể cả tuỳ chọn đã ngừng)."))?;
        if result.rows_affected() == 0 {
            return Err(bad("Có tuỳ chọn không thuộc nhóm này."));
        }
    }
    Ok(())
}

pub async fn create_option_group(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<OptionGroupInput>,
) -> AppResult<Json<OptionGroupDto>> {
    current.require_owner()?;
    let group = validate_group(body)?;
    if group.options.iter().any(|o| o.0.is_some()) {
        return Err(bad("Nhóm mới chưa có tuỳ chọn cũ."));
    }

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let id = Uuid::new_v4();
    let sort_order = next_sort_order(&mut tx, "option_groups").await?;
    sqlx::query(
        "INSERT INTO option_groups (id, tenant_id, name, min_select, max_select, sort_order, active) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(&group.name)
    .bind(group.min_select)
    .bind(group.max_select)
    .bind(sort_order)
    .bind(group.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Đã có nhóm tuỳ chọn cùng tên."))?;
    save_options(&mut tx, current.tenant_id, id, &group).await?;
    let saved = fetch_group(&mut tx, id).await?;
    let entry = Entry::user(&current, "option_group.create", "option_group", id, &saved.group.name)
        .changes(audit::diff(None, Some(&audit::json_of(&saved)), &["sortOrder"]));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(saved))
}

pub async fn update_option_group(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<OptionGroupInput>,
) -> AppResult<Json<OptionGroupDto>> {
    current.require_owner()?;
    let group = validate_group(body)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = audit::json_of(&fetch_group(&mut tx, id).await?);
    sqlx::query(
        "UPDATE option_groups SET name = $2, min_select = $3, max_select = $4, active = $5, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(&group.name)
    .bind(group.min_select)
    .bind(group.max_select)
    .bind(group.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Đã có nhóm tuỳ chọn cùng tên."))?;
    save_options(&mut tx, current.tenant_id, id, &group).await?;
    let saved = fetch_group(&mut tx, id).await?;
    let entry = Entry::user(&current, "option_group.update", "option_group", id, &saved.group.name).changes(
        audit::diff(Some(&before), Some(&audit::json_of(&saved)), &["sortOrder"]),
    );
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(saved))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderInput {
    /// `category`, `item` hoặc `optionGroup`.
    kind: String,
    /// Id theo thứ tự hiển thị mới; id không có trong danh sách giữ nguyên thứ tự cũ.
    ids: Vec<Uuid>,
}

pub async fn reorder(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<ReorderInput>,
) -> AppResult<StatusCode> {
    current.require_owner()?;
    let table = match body.kind.as_str() {
        "category" => "menu_categories",
        "item" => "menu_items",
        "optionGroup" => "option_groups",
        _ => return Err(bad("Loại sắp xếp không hợp lệ.")),
    };
    let ids = dedup_keep_order(&body.ids);

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {table} t SET sort_order = x.ord - 1, updated_at = now() \
         FROM unnest($1::uuid[]) WITH ORDINALITY AS x(id, ord) WHERE t.id = x.id"
    )))
    .bind(&ids)
    .execute(&mut *tx)
    .await?;
    let entry = Entry::user(&current, "menu.reorder", "menu", &body.kind, &body.kind);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ----------------------------------------------------------------------
// Thực đơn theo quán.

/// Món ở một quán: đang bán / bị tắt / hết hôm nay (màn "Món theo quán").
#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ShopItemDto {
    pub id: Uuid,
    pub name: String,
    pub category_id: Uuid,
    pub category_name: String,
    pub disabled: bool,
    pub sold_out: bool,
}

fn select_shop_items(where_item: &str) -> String {
    format!(
        "SELECT i.id, i.name, i.category_id, c.name AS category_name, \
           COALESCE(si.disabled, false) AS disabled, \
           COALESCE(si.sold_out_on = {TODAY_SQL}, false) AS sold_out \
         FROM menu_items i \
         JOIN menu_categories c ON c.id = i.category_id \
         LEFT JOIN shop_items si ON si.item_id = i.id AND si.shop_id = $1 \
         WHERE i.active {where_item} \
         ORDER BY c.sort_order, lower(c.name), i.sort_order, lower(i.name)"
    )
}

pub async fn list_shop_items(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> AppResult<Json<Vec<ShopItemDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(select_shop_items("")))
        .bind(shop_id)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopItemInput {
    /// Quán không bán món này (Quản lý trở lên).
    disabled: Option<bool>,
    /// Hết món hôm nay (mọi người ở quán).
    sold_out: Option<bool>,
}

pub async fn update_shop_item(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((shop_id, item_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<ShopItemInput>,
) -> AppResult<Json<ShopItemDto>> {
    let access = if body.disabled.is_some() {
        ShopAccess::Manage
    } else {
        ShopAccess::Work
    };
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, access).await?;

    let before: ShopItemDto = sqlx::query_as(sqlx::AssertSqlSafe(select_shop_items("AND i.id = $2")))
        .bind(shop_id)
        .bind(item_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy món.".to_owned()))?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO shop_items (tenant_id, shop_id, item_id, disabled, sold_out_on) \
         VALUES ($1, $2, $3, COALESCE($4, false), CASE WHEN $5::bool THEN {TODAY_SQL} END) \
         ON CONFLICT (shop_id, item_id) DO UPDATE SET \
           disabled = COALESCE($4, shop_items.disabled), \
           sold_out_on = CASE WHEN $5::bool IS NULL THEN shop_items.sold_out_on \
                              WHEN $5 THEN {TODAY_SQL} END, \
           updated_at = now()"
    )))
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(item_id)
    .bind(body.disabled)
    .bind(body.sold_out)
    .execute(&mut *tx)
    .await?;
    let after: ShopItemDto = sqlx::query_as(sqlx::AssertSqlSafe(select_shop_items("AND i.id = $2")))
        .bind(shop_id)
        .bind(item_id)
        .fetch_one(&mut *tx)
        .await?;
    let pick = |s: &ShopItemDto| json!({ "disabled": s.disabled, "soldOut": s.sold_out });
    let entry = Entry::user(
        &current,
        "shop_item.update",
        "shop_item",
        item_id,
        format!("{} · {}", after.name, shop_name),
    )
    .changes(audit::diff(Some(&pick(&before)), Some(&pick(&after)), &[]));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Thực đơn đang bán của một quán, gọn cho màn gọi món: chỉ mục đang dùng, bỏ món bị tắt ở quán.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopMenuDto {
    pub shop_id: Uuid,
    pub categories: Vec<ShopMenuCategory>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopMenuCategory {
    pub id: Uuid,
    pub name: String,
    pub items: Vec<ShopMenuItem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopMenuItem {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub sold_out: bool,
    pub variants: Vec<ShopMenuVariant>,
    pub option_groups: Vec<ShopMenuGroup>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopMenuVariant {
    pub id: Uuid,
    pub name: String,
    pub price: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopMenuGroup {
    pub id: Uuid,
    pub name: String,
    pub min_select: i32,
    pub max_select: i32,
    pub options: Vec<ShopMenuOption>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopMenuOption {
    pub id: Uuid,
    pub name: String,
    pub price_delta: i64,
    pub is_default: bool,
}

/// Ghép thực đơn đang bán của quán (hàm thuần, có unit test).
fn shop_menu(shop_id: Uuid, menu: MenuDto, states: &HashMap<Uuid, (bool, bool)>) -> ShopMenuDto {
    let groups: HashMap<Uuid, ShopMenuGroup> = menu
        .option_groups
        .into_iter()
        .filter(|g| g.group.active)
        .map(|g| {
            let options: Vec<ShopMenuOption> = g
                .options
                .into_iter()
                .filter(|o| o.active)
                .map(|o| ShopMenuOption {
                    id: o.id,
                    name: o.name,
                    price_delta: o.price_delta,
                    is_default: o.is_default,
                })
                .collect();
            (
                g.group.id,
                ShopMenuGroup {
                    id: g.group.id,
                    name: g.group.name,
                    min_select: g.group.min_select,
                    max_select: g.group.max_select,
                    options,
                },
            )
        })
        .filter(|(_, g)| !g.options.is_empty())
        .collect();

    let mut items_by_category: HashMap<Uuid, Vec<ShopMenuItem>> = HashMap::new();
    for item in menu.items {
        let (disabled, sold_out) = states.get(&item.item.id).copied().unwrap_or_default();
        if !item.item.active || disabled {
            continue;
        }
        let variants: Vec<ShopMenuVariant> = item
            .variants
            .into_iter()
            .filter(|v| v.active)
            .map(|v| ShopMenuVariant {
                id: v.id,
                name: v.name,
                price: v.price,
            })
            .collect();
        if variants.is_empty() {
            continue;
        }
        let option_groups = item
            .option_group_ids
            .iter()
            .filter_map(|id| groups.get(id))
            .map(|g| ShopMenuGroup {
                id: g.id,
                name: g.name.clone(),
                min_select: g.min_select,
                max_select: g.max_select,
                options: g
                    .options
                    .iter()
                    .map(|o| ShopMenuOption {
                        id: o.id,
                        name: o.name.clone(),
                        price_delta: o.price_delta,
                        is_default: o.is_default,
                    })
                    .collect(),
            })
            .collect();
        items_by_category
            .entry(item.item.category_id)
            .or_default()
            .push(ShopMenuItem {
                id: item.item.id,
                name: item.item.name,
                description: item.item.description,
                sold_out,
                variants,
                option_groups,
            });
    }

    ShopMenuDto {
        shop_id,
        categories: menu
            .categories
            .into_iter()
            .filter(|c| c.active)
            .filter_map(|c| {
                let items = items_by_category.remove(&c.id)?;
                Some(ShopMenuCategory {
                    id: c.id,
                    name: c.name,
                    items,
                })
            })
            .collect(),
    }
}

/// Thực đơn đang bán của quán. Có `ETag`: máy bán hàng gửi `If-None-Match` để tải lại nhẹ khi không đổi.
pub async fn get_shop_menu(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let menu = load(&mut tx, None, None).await?;
    let rows: Vec<(Uuid, bool, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT item_id, disabled, COALESCE(sold_out_on = {TODAY_SQL}, false) FROM shop_items WHERE shop_id = $1"
    )))
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let states = rows.into_iter().map(|(id, d, s)| (id, (d, s))).collect();
    let body = serde_json::to_vec(&shop_menu(shop_id, menu, &states)).map_err(|e| AppError::Internal(e.into()))?;
    let mut hasher = DefaultHasher::new();
    body.hash(&mut hasher);
    let etag = format!("\"{:016x}\"", hasher.finish());
    let headers_out = [
        (header::ETAG, etag.clone()),
        (header::CACHE_CONTROL, "no-cache".to_owned()),
    ];
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == etag)
    {
        return Ok((StatusCode::NOT_MODIFIED, headers_out).into_response());
    }
    Ok((headers_out, [(header::CONTENT_TYPE, "application/json")], body).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn variant(n: u128, item: u128, active: bool) -> VariantDto {
        VariantDto {
            id: id(n),
            item_id: id(item),
            name: format!("v{n}"),
            price: 10_000,
            sort_order: 0,
            active,
        }
    }

    fn item(n: u128, category: u128, active: bool, variants: Vec<VariantDto>, groups: Vec<Uuid>) -> ItemDto {
        ItemDto {
            item: ItemRow {
                id: id(n),
                category_id: id(category),
                name: format!("i{n}"),
                description: None,
                sort_order: 0,
                active,
            },
            variants,
            option_group_ids: groups,
        }
    }

    #[test]
    fn shop_menu_keeps_only_what_is_on_sale() {
        let category = |n, active| CategoryDto {
            id: id(n),
            name: format!("c{n}"),
            station_id: id(900),
            sort_order: 0,
            active,
        };
        let option = |n, group, active| OptionDto {
            id: id(n),
            group_id: id(group),
            name: format!("o{n}"),
            price_delta: 5_000,
            is_default: false,
            sort_order: 0,
            active,
        };
        let group = |n, active, options| OptionGroupDto {
            group: GroupRow {
                id: id(n),
                name: format!("g{n}"),
                min_select: 0,
                max_select: 2,
                sort_order: 0,
                active,
            },
            options,
        };
        let menu = MenuDto {
            categories: vec![category(1, true), category(2, true), category(3, false)],
            items: vec![
                // Bán: một size đang bán, nhóm 40 (một tuỳ chọn đang dùng), nhóm 50 ngừng, nhóm 60 không còn tuỳ chọn.
                item(
                    10,
                    1,
                    true,
                    vec![variant(100, 10, true), variant(101, 10, false)],
                    vec![id(40), id(50), id(60)],
                ),
                item(11, 1, false, vec![variant(110, 11, true)], vec![]), // món ngừng
                item(12, 1, true, vec![variant(120, 12, false)], vec![]), // không còn size đang bán
                item(13, 1, true, vec![variant(130, 13, true)], vec![]),  // quán tắt
                item(14, 1, true, vec![variant(140, 14, true)], vec![]),  // hết hôm nay: vẫn hiện, đánh dấu
                item(20, 3, true, vec![variant(200, 20, true)], vec![]),  // danh mục ngừng
            ],
            option_groups: vec![
                group(40, true, vec![option(400, 40, true), option(401, 40, false)]),
                group(50, false, vec![option(500, 50, true)]),
                group(60, true, vec![option(600, 60, false)]),
            ],
        };
        let states = HashMap::from([(id(13), (true, false)), (id(14), (false, true))]);
        let out = shop_menu(id(9), menu, &states);

        assert_eq!(out.categories.len(), 1, "danh mục 2 rỗng và 3 ngừng đều bị bỏ");
        let items = &out.categories[0].items;
        let ids: Vec<Uuid> = items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![id(10), id(14)]);
        assert_eq!(items[0].variants.len(), 1);
        assert_eq!(items[0].option_groups.len(), 1);
        assert_eq!(items[0].option_groups[0].options.len(), 1);
        assert!(!items[0].sold_out);
        assert!(items[1].sold_out);
    }

    #[test]
    fn item_validation() {
        let input = |variants: serde_json::Value| -> ItemInput {
            serde_json::from_value(json!({
                "categoryId": id(1), "name": " Trà đào ", "variants": variants, "optionGroupIds": [id(2), id(3), id(2)]
            }))
            .unwrap()
        };
        let ok = validate_item(input(
            json!([{ "name": "M", "price": 35000 }, { "name": "L", "price": 45000 }]),
        ))
        .unwrap();
        assert_eq!(ok.name, "Trà đào");
        assert_eq!(ok.option_group_ids, vec![id(2), id(3)]);
        assert!(validate_item(input(json!([]))).is_err());
        assert!(validate_item(input(json!([{ "name": "M", "price": 1, "active": false }]))).is_err());
        assert!(validate_item(input(json!([{ "name": "M", "price": 1 }, { "name": "m", "price": 2 }]))).is_err());
        assert!(validate_item(input(json!([{ "name": "M", "price": -1 }]))).is_err());
    }

    #[test]
    fn group_validation() {
        let input = |min: i32, max: i32, options: serde_json::Value| -> OptionGroupInput {
            serde_json::from_value(json!({ "name": "Đường", "minSelect": min, "maxSelect": max, "options": options }))
                .unwrap()
        };
        let three = json!([{ "name": "0%" }, { "name": "50%" }, { "name": "100%", "isDefault": true }]);
        assert!(validate_group(input(1, 1, three.clone())).is_ok());
        assert!(validate_group(input(2, 1, three.clone())).is_err());
        assert!(validate_group(input(0, 1, json!([]))).is_err());
        assert!(validate_group(input(2, 3, json!([{ "name": "a" }, { "name": "b", "active": false }]))).is_err());
        let two_defaults = json!([{ "name": "a", "isDefault": true }, { "name": "b", "isDefault": true }]);
        assert!(validate_group(input(0, 1, two_defaults)).is_err());
    }
}
