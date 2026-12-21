//! Tồn kho theo quán (docs/plans/inventory.md mục 5). T1: đặt mức tồn tối thiểu (Q12). Xem tồn, thẻ kho: T2.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinInput {
    /// Đơn vị gốc; `null` = bỏ mức tối thiểu.
    min_quantity: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockMinDto {
    pub shop_id: Uuid,
    pub ingredient_id: Uuid,
    pub min_quantity: Option<i64>,
}

/// Chủ quán, hoặc Quản lý được gán quán. Chưa có dòng tồn thì tạo (số lượng / giá trị 0).
pub async fn set_min(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((shop_id, ingredient_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<MinInput>,
) -> AppResult<Json<StockMinDto>> {
    let min = body
        .min_quantity
        .map(validate::check_min_quantity)
        .transpose()
        .map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let ingredient: Option<String> = sqlx::query_scalar("SELECT name FROM ingredients WHERE id = $1")
        .bind(ingredient_id)
        .fetch_optional(&mut *tx)
        .await?;
    let ingredient = ingredient.ok_or_else(|| AppError::NotFound("Không tìm thấy nguyên liệu.".to_owned()))?;

    // Khoá dòng tồn (tạo nếu chưa có) rồi đọc giá trị cũ cho nhật ký.
    sqlx::query(
        "INSERT INTO shop_stock (tenant_id, shop_id, ingredient_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(ingredient_id)
    .execute(&mut *tx)
    .await?;
    let before: Option<i64> =
        sqlx::query_scalar("SELECT min_quantity FROM shop_stock WHERE shop_id = $1 AND ingredient_id = $2 FOR UPDATE")
            .bind(shop_id)
            .bind(ingredient_id)
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query(
        "UPDATE shop_stock SET min_quantity = $3, updated_at = now() WHERE shop_id = $1 AND ingredient_id = $2",
    )
    .bind(shop_id)
    .bind(ingredient_id)
    .bind(min)
    .execute(&mut *tx)
    .await?;

    let entry = Entry::user(
        &current,
        "stock.min",
        "ingredient",
        ingredient_id,
        format!("{shop_name} / {ingredient}"),
    )
    .changes(audit::diff(
        Some(&json!({ "shopId": shop_id, "minQuantity": before })),
        Some(&json!({ "shopId": shop_id, "minQuantity": min })),
        &[],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(StockMinDto {
        shop_id,
        ingredient_id,
        min_quantity: min,
    }))
}
