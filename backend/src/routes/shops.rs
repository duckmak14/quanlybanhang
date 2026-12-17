//! Quán / chi nhánh của cửa hàng: GET /api/shops (quán được làm việc), POST /api/shops, PATCH /api/shops/{id}
//! (Chủ quán). Chưa có xoá: dữ liệu kho / hoá đơn sau này trỏ tới quán.
use crate::audit::{self, Entry};
use crate::auth::{CurrentUser, MANAGER};
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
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
    pub name: String,
    pub address: Option<String>,
    pub created_at: DateTime<Utc>,
}

const SELECT_SHOP: &str = "SELECT id, name, address, created_at FROM shops";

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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopInput {
    name: Option<String>,
    /// Chuỗi rỗng: xoá.
    address: Option<String>,
}

fn normalize_address(address: &str) -> Result<String, &'static str> {
    validate::normalize_text(
        address,
        300,
        "Địa chỉ không được để trống.",
        "Địa chỉ tối đa 300 ký tự.",
    )
}

/// Thêm quán (trong transaction đã đặt tenant). Dùng chung với trang nền tảng khi tạo cửa hàng.
pub async fn insert_shop(tx: &mut Tx, tenant_id: Uuid, name: &str, address: Option<&str>) -> AppResult<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO shops (id, tenant_id, name, address) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(tenant_id)
        .bind(name)
        .bind(address)
        .execute(&mut **tx)
        .await?;
    Ok(id)
}

pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<ShopInput>,
) -> AppResult<Json<ShopDto>> {
    current.require_owner()?;
    let name = validate::normalize_name(body.name.as_deref().unwrap_or_default()).map_err(bad)?;
    let address = validate::optional(body.address.as_deref())
        .map(normalize_address)
        .transpose()
        .map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let id = insert_shop(&mut tx, current.tenant_id, &name, address.as_deref()).await?;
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
    let name = body
        .name
        .as_deref()
        .map(validate::normalize_name)
        .transpose()
        .map_err(bad)?;
    let address = body
        .address
        .as_deref()
        .map(|a| validate::optional(Some(a)).map(normalize_address).transpose())
        .transpose()
        .map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = audit::json_of(&fetch_one(&mut tx, id).await?);
    sqlx::query(
        "UPDATE shops SET name = COALESCE($2, name), address = CASE WHEN $3 THEN $4 ELSE address END, \
           updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(address.is_some())
    .bind(address.flatten())
    .execute(&mut *tx)
    .await?;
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
