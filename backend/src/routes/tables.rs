//! Khu vực và bàn của từng quán: mọi người ở quán xem; Chủ quán / Quản lý được gán quán sửa. Không xoá: ngừng dùng.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AreaDto {
    pub id: Uuid,
    pub name: String,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TableDto {
    pub id: Uuid,
    pub area_id: Option<Uuid>,
    pub name: String,
    pub seats: Option<i32>,
    pub sort_order: i32,
    pub active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopTablesDto {
    pub areas: Vec<AreaDto>,
    pub tables: Vec<TableDto>,
}

const SELECT_AREA: &str = "SELECT id, name, sort_order, active FROM areas";
const SELECT_TABLE: &str = "SELECT id, area_id, name, seats, sort_order, active FROM dining_tables";

async fn fetch_area(tx: &mut Tx, shop_id: Uuid, id: Uuid) -> AppResult<AreaDto> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_AREA} WHERE id = $1 AND shop_id = $2"
    )))
    .bind(id)
    .bind(shop_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Không tìm thấy khu vực.".to_owned()))
}

async fn fetch_table(tx: &mut Tx, shop_id: Uuid, id: Uuid) -> AppResult<TableDto> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_TABLE} WHERE id = $1 AND shop_id = $2"
    )))
    .bind(id)
    .bind(shop_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Không tìm thấy bàn.".to_owned()))
}

async fn next_sort_order(tx: &mut Tx, table: &'static str, shop_id: Uuid) -> AppResult<i32> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM {table} WHERE shop_id = $1"
    )))
    .bind(shop_id)
    .fetch_one(&mut **tx)
    .await?)
}

pub async fn list(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> AppResult<Json<ShopTablesDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let areas = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_AREA} WHERE shop_id = $1 ORDER BY sort_order, lower(name)"
    )))
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    let tables = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_TABLE} WHERE shop_id = $1 ORDER BY sort_order, lower(name)"
    )))
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(ShopTablesDto { areas, tables }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaInput {
    name: String,
    active: Option<bool>,
}

pub async fn create_area(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<AreaInput>,
) -> AppResult<Json<AreaDto>> {
    let name = validate::normalize_name(&body.name).map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let id = Uuid::new_v4();
    let sort_order = next_sort_order(&mut tx, "areas", shop_id).await?;
    sqlx::query("INSERT INTO areas (id, tenant_id, shop_id, name, sort_order, active) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(id)
        .bind(current.tenant_id)
        .bind(shop_id)
        .bind(&name)
        .bind(sort_order)
        .bind(body.active.unwrap_or(true))
        .execute(&mut *tx)
        .await
        .map_err(unique_as("Quán đã có khu vực cùng tên."))?;
    let area = fetch_area(&mut tx, shop_id, id).await?;
    let entry = Entry::user(
        &current,
        "area.create",
        "area",
        id,
        format!("{} · {shop_name}", area.name),
    )
    .changes(audit::diff(None, Some(&audit::json_of(&area)), &["sortOrder"]));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(area))
}

pub async fn update_area(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((shop_id, id)): Path<(Uuid, Uuid)>,
    Json(body): Json<AreaInput>,
) -> AppResult<Json<AreaDto>> {
    let name = validate::normalize_name(&body.name).map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let before = audit::json_of(&fetch_area(&mut tx, shop_id, id).await?);
    sqlx::query(
        "UPDATE areas SET name = $3, active = COALESCE($4, active), updated_at = now() WHERE id = $1 AND shop_id = $2",
    )
    .bind(id)
    .bind(shop_id)
    .bind(&name)
    .bind(body.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Quán đã có khu vực cùng tên."))?;
    let area = fetch_area(&mut tx, shop_id, id).await?;
    let entry = Entry::user(
        &current,
        "area.update",
        "area",
        id,
        format!("{} · {shop_name}", area.name),
    )
    .changes(audit::diff(Some(&before), Some(&audit::json_of(&area)), &["sortOrder"]));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(area))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInput {
    name: String,
    area_id: Option<Uuid>,
    seats: Option<i32>,
    active: Option<bool>,
}

/// Khu vực (nếu có) phải thuộc đúng quán này.
async fn check_area(tx: &mut Tx, shop_id: Uuid, area_id: Option<Uuid>) -> AppResult<()> {
    if let Some(area_id) = area_id {
        let found: Option<Uuid> = sqlx::query_scalar("SELECT id FROM areas WHERE id = $1 AND shop_id = $2")
            .bind(area_id)
            .bind(shop_id)
            .fetch_optional(&mut **tx)
            .await?;
        if found.is_none() {
            return Err(bad("Khu vực không thuộc quán này."));
        }
    }
    Ok(())
}

pub async fn create_table(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<TableInput>,
) -> AppResult<Json<TableDto>> {
    let name = validate::normalize_name(&body.name).map_err(bad)?;
    let seats = body.seats.map(validate::check_seats).transpose().map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    check_area(&mut tx, shop_id, body.area_id).await?;
    let id = Uuid::new_v4();
    let sort_order = next_sort_order(&mut tx, "dining_tables", shop_id).await?;
    sqlx::query(
        "INSERT INTO dining_tables (id, tenant_id, shop_id, area_id, name, seats, sort_order, active) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(body.area_id)
    .bind(&name)
    .bind(seats)
    .bind(sort_order)
    .bind(body.active.unwrap_or(true))
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Quán đã có bàn cùng tên."))?;
    let table = fetch_table(&mut tx, shop_id, id).await?;
    let entry = Entry::user(
        &current,
        "table.create",
        "table",
        id,
        format!("{} · {shop_name}", table.name),
    )
    .changes(audit::diff(None, Some(&audit::json_of(&table)), &["sortOrder"]));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(table))
}

/// Thay toàn bộ thông tin bàn (`areaId` / `seats` vắng mặt = bỏ trống).
pub async fn update_table(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((shop_id, id)): Path<(Uuid, Uuid)>,
    Json(body): Json<TableInput>,
) -> AppResult<Json<TableDto>> {
    let name = validate::normalize_name(&body.name).map_err(bad)?;
    let seats = body.seats.map(validate::check_seats).transpose().map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let before = audit::json_of(&fetch_table(&mut tx, shop_id, id).await?);
    check_area(&mut tx, shop_id, body.area_id).await?;
    sqlx::query(
        "UPDATE dining_tables SET area_id = $3, name = $4, seats = $5, active = COALESCE($6, active), \
           updated_at = now() WHERE id = $1 AND shop_id = $2",
    )
    .bind(id)
    .bind(shop_id)
    .bind(body.area_id)
    .bind(&name)
    .bind(seats)
    .bind(body.active)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Quán đã có bàn cùng tên."))?;
    let table = fetch_table(&mut tx, shop_id, id).await?;
    let entry = Entry::user(
        &current,
        "table.update",
        "table",
        id,
        format!("{} · {shop_name}", table.name),
    )
    .changes(audit::diff(
        Some(&before),
        Some(&audit::json_of(&table)),
        &["sortOrder"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(table))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderInput {
    /// `area` hoặc `table`.
    kind: String,
    ids: Vec<Uuid>,
}

pub async fn reorder(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<ReorderInput>,
) -> AppResult<StatusCode> {
    let table = match body.kind.as_str() {
        "area" => "areas",
        "table" => "dining_tables",
        _ => return Err(bad("Loại sắp xếp không hợp lệ.")),
    };
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {table} t SET sort_order = x.ord - 1, updated_at = now() \
         FROM unnest($2::uuid[]) WITH ORDINALITY AS x(id, ord) WHERE t.id = x.id AND t.shop_id = $1"
    )))
    .bind(shop_id)
    .bind(&body.ids)
    .execute(&mut *tx)
    .await?;
    let entry = Entry::user(&current, "table.reorder", "shop", shop_id, shop_name);
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
