//! Báo cáo kho + food cost (docs/plans/reports.md mục 2–3, việc T2): `GET /api/reports/food-cost`,
//! `GET /api/reports/stock`. Công thức thuần ở `crate::reports` (phần T2); file này chỉ truy vấn + ghép kết quả.
//!
//! Đọc `stock_movements` (chỉ ghi thêm) theo **ngày kinh doanh** của `created_at`; đơn theo ngày kinh doanh của
//! `paid_at`. Mọi truy vấn trong `db::tenant_tx` (RLS). Kỳ, quyền, phạm vi quán và chia giảm giá đơn (Q6) dùng phần
//! chung của T1: `reports::scope`, `reports::allocate_discount`.
use crate::auth::CurrentUser;
use crate::db;
use crate::error::AppResult;
use crate::reports::{self, FoodCostSummary, MovementSum, ReportQuery, SoldLine, StockFlowValues};
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::Json;
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::HashMap;
use uuid::Uuid;

// ----------------------------------------------------------------------
// Food cost.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoodCostItemDto {
    item_id: Uuid,
    item_name: String,
    quantity: i64,
    /// Doanh thu sau chia giảm giá đơn.
    revenue: i64,
    /// Phần doanh thu của các dòng đã có giá vốn (mẫu số của tỷ lệ).
    costed_revenue: i64,
    /// Giá vốn theo công thức.
    cost: i64,
    /// Số ly / phần bán ra chưa có giá vốn (chưa có công thức lúc bán, nguyên liệu chưa có giá, hoặc thiếu giá một
    /// số nguyên liệu) — không vào `cost` / tỷ lệ.
    missing_cost_quantity: i64,
    /// Phần của `missing_cost_quantity` có công thức nhưng thiếu giá một số nguyên liệu (giá vốn bình quân 0 / chưa có
    /// ở quán lúc bán).
    partial_cost_quantity: i64,
    cost_ratio: Option<f64>,
    gross_profit: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoodCostReport {
    from: NaiveDate,
    to: NaiveDate,
    shop_ids: Vec<Uuid>,
    summary: FoodCostSummary,
    items: Vec<FoodCostItemDto>,
}

#[derive(sqlx::FromRow)]
struct PaidLine {
    order_id: Uuid,
    order_discount: i64,
    line_id: Uuid,
    item_id: Uuid,
    quantity: i32,
    line_total: i64,
}

/// `GET /api/reports/food-cost?from&to&shopId`.
pub async fn food_cost(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<FoodCostReport>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    let (from, to) = (scope.period.from, scope.period.to);

    // Dòng món không huỷ của đơn đã thanh toán trong kỳ (đơn huỷ hoá đơn có trạng thái `voided`, không tính).
    let lines: Vec<PaidLine> = sqlx::query_as(
        "SELECT o.id AS order_id, o.discount_amount AS order_discount, l.id AS line_id, l.item_id, l.quantity, \
                l.line_total \
         FROM orders o JOIN order_lines l ON l.order_id = o.id \
         WHERE o.status = 'paid' AND o.shop_id = ANY($1) AND business_date(o.paid_at) BETWEEN $2 AND $3 \
           AND l.status <> 'void' \
         ORDER BY o.id, l.created_at, l.id",
    )
    .bind(&scope.shop_ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    // Giá vốn theo công thức đã ghi lúc thanh toán, gán theo đơn (không theo thời điểm biến động) để khớp doanh thu.
    // `partial`: có nguyên liệu xuất bán mà giá trị 0 (giá vốn bình quân 0 / chưa có ở quán lúc bán).
    let costs: HashMap<Uuid, (i64, bool)> = sqlx::query_as::<_, (Uuid, i64, bool)>(
        "SELECT m.order_line_id, (-SUM(m.value_delta))::int8, \
                COALESCE(bool_or(m.kind = 'sale' AND m.quantity_delta < 0 AND m.value_delta = 0), false) \
         FROM stock_movements m JOIN orders o ON o.id = m.order_id \
         WHERE m.kind IN ('sale', 'sale_reversal') AND o.status = 'paid' AND o.shop_id = ANY($1) \
           AND business_date(o.paid_at) BETWEEN $2 AND $3 \
         GROUP BY m.order_line_id",
    )
    .bind(&scope.shop_ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(line, cost, partial)| (line, (cost, partial)))
    .collect();
    // Giá vốn món đã làm bị khách trả lại (Q15 của docs/plans/orders-2b.md): số ròng trên dòng `returned`, gán theo đơn
    // như giá vốn công thức. Dòng gốc chỉ có thêm `sale_reversal` nên cờ `partial` ở trên không đổi; món trả lại đã
    // cộng lại kho thì ròng 0.
    let returned_cost: i64 = sqlx::query_scalar(
        "SELECT COALESCE(-SUM(m.value_delta), 0)::int8 \
         FROM stock_movements m JOIN order_lines l ON l.id = m.order_line_id JOIN orders o ON o.id = m.order_id \
         WHERE l.returned AND m.kind IN ('sale', 'sale_reversal') AND o.status = 'paid' AND o.shop_id = ANY($1) \
           AND business_date(o.paid_at) BETWEEN $2 AND $3",
    )
    .bind(&scope.shop_ids)
    .bind(from)
    .bind(to)
    .fetch_one(&mut *tx)
    .await?;
    // Huỷ hàng + kiểm kho trong kỳ, kể cả dòng đảo của phiếu huỷ / kiểm bị huỷ.
    let losses: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
        "SELECT d.kind, SUM(m.value_delta)::int8 \
         FROM stock_movements m JOIN stock_docs d ON d.id = m.doc_id \
         WHERE m.shop_id = ANY($1) AND d.kind IN ('waste', 'count') \
           AND business_date(m.created_at) BETWEEN $2 AND $3 \
         GROUP BY d.kind",
    )
    .bind(&scope.shop_ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();

    let mut sold = Vec::with_capacity(lines.len());
    for order in lines.chunk_by(|a, b| a.order_id == b.order_id) {
        let totals: Vec<i64> = order.iter().map(|l| l.line_total).collect();
        let shares = reports::allocate_discount(order[0].order_discount, &totals);
        for (l, share) in order.iter().zip(shares) {
            let (cost, partial) = costs.get(&l.line_id).copied().unwrap_or((0, false));
            sold.push(SoldLine {
                item_id: l.item_id,
                quantity: i64::from(l.quantity),
                revenue: l.line_total - share,
                cost,
                partial,
            });
        }
    }
    let items = reports::food_cost_items(&sold);
    let summary = reports::food_cost_summary(
        &items,
        losses.get("waste").copied().unwrap_or(0),
        losses.get("count").copied().unwrap_or(0),
    )
    .with_returned_cost(returned_cost);
    let item_ids: Vec<Uuid> = items.iter().map(|i| i.item_id).collect();
    let names: HashMap<Uuid, String> = sqlx::query_as("SELECT id, name FROM menu_items WHERE id = ANY($1)")
        .bind(&item_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
    tx.commit().await?;

    let items = items
        .into_iter()
        .map(|i| FoodCostItemDto {
            item_name: names.get(&i.item_id).cloned().unwrap_or_default(),
            item_id: i.item_id,
            quantity: i.quantity,
            revenue: i.revenue,
            costed_revenue: i.costed_revenue,
            cost: i.cost,
            missing_cost_quantity: i.missing_cost_quantity,
            partial_cost_quantity: i.partial_cost_quantity,
            cost_ratio: reports::cost_ratio(i.cost, i.costed_revenue),
            gross_profit: i.revenue - i.cost,
        })
        .collect();
    Ok(Json(FoodCostReport {
        from,
        to,
        shop_ids: scope.shop_ids,
        summary,
        items,
    }))
}

// ----------------------------------------------------------------------
// Kho nhập – xuất – tồn.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockRowDto {
    shop_id: Uuid,
    shop_name: String,
    ingredient_id: Uuid,
    ingredient_name: String,
    base_unit: String,
    #[serde(flatten)]
    flow: reports::StockFlow,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WasteReasonDto {
    reason: String,
    /// Giá trị huỷ (dương = mất), đã trừ phần phiếu bị huỷ trong kỳ.
    value: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountVarianceDto {
    shop_id: Uuid,
    shop_name: String,
    ingredient_id: Uuid,
    ingredient_name: String,
    base_unit: String,
    /// Có dấu: dương = kiểm thừa, âm = kiểm thiếu.
    quantity: i64,
    value: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockReport {
    from: NaiveDate,
    to: NaiveDate,
    shop_ids: Vec<Uuid>,
    rows: Vec<StockRowDto>,
    total_value: StockFlowValues,
    waste_by_reason: Vec<WasteReasonDto>,
    count_variances: Vec<CountVarianceDto>,
}

#[derive(sqlx::FromRow)]
struct SumRow {
    shop_id: Uuid,
    ingredient_id: Uuid,
    kind: String,
    before: bool,
    quantity: i64,
    value: i64,
}

/// `GET /api/reports/stock?from&to&shopId`.
pub async fn stock(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<StockReport>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    let (from, to) = (scope.period.from, scope.period.to);

    let sums: Vec<SumRow> = sqlx::query_as(
        "SELECT m.shop_id, m.ingredient_id, m.kind, business_date(m.created_at) < $2 AS before, \
                SUM(m.quantity_delta)::int8 AS quantity, SUM(m.value_delta)::int8 AS value \
         FROM stock_movements m \
         WHERE m.shop_id = ANY($1) AND business_date(m.created_at) <= $3 \
         GROUP BY 1, 2, 3, 4",
    )
    .bind(&scope.shop_ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    let sums: Vec<MovementSum> = sums
        .into_iter()
        .map(|s| MovementSum {
            shop_id: s.shop_id,
            ingredient_id: s.ingredient_id,
            kind: s.kind,
            before: s.before,
            quantity: s.quantity,
            value: s.value,
        })
        .collect();
    let flows = reports::stock_flows(&sums);

    // Huỷ hàng theo lý do của dòng phiếu (phiếu huỷ bị huỷ trong kỳ thì dòng đảo trừ lại).
    let waste_by_reason: Vec<WasteReasonDto> = sqlx::query_as::<_, (String, i64)>(
        "SELECT l.reason, (-SUM(m.value_delta))::int8 \
         FROM stock_movements m JOIN stock_docs d ON d.id = m.doc_id \
           JOIN stock_doc_lines l ON l.doc_id = m.doc_id AND l.ingredient_id = m.ingredient_id \
         WHERE m.shop_id = ANY($1) AND d.kind = 'waste' AND business_date(m.created_at) BETWEEN $2 AND $3 \
         GROUP BY l.reason HAVING SUM(m.value_delta) <> 0 \
         ORDER BY 2 DESC, 1",
    )
    .bind(&scope.shop_ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(reason, value)| WasteReasonDto { reason, value })
    .collect();
    let variances: Vec<(Uuid, Uuid, i64, i64)> = sqlx::query_as(
        "SELECT m.shop_id, m.ingredient_id, SUM(m.quantity_delta)::int8, SUM(m.value_delta)::int8 \
         FROM stock_movements m JOIN stock_docs d ON d.id = m.doc_id \
         WHERE m.shop_id = ANY($1) AND d.kind = 'count' AND business_date(m.created_at) BETWEEN $2 AND $3 \
         GROUP BY 1, 2 HAVING SUM(m.quantity_delta) <> 0 OR SUM(m.value_delta) <> 0",
    )
    .bind(&scope.shop_ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;

    let shops: HashMap<Uuid, String> = sqlx::query_as("SELECT id, name FROM shops WHERE id = ANY($1)")
        .bind(&scope.shop_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
    let ingredients: HashMap<Uuid, (String, String)> = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id, name, base_unit FROM ingredients \
         WHERE id IN (SELECT DISTINCT ingredient_id FROM stock_movements WHERE shop_id = ANY($1))",
    )
    .bind(&scope.shop_ids)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(id, name, unit)| (id, (name, unit)))
    .collect();
    tx.commit().await?;

    let names = |shop_id: Uuid, ingredient_id: Uuid| {
        let shop = shops.get(&shop_id).cloned().unwrap_or_default();
        let (ingredient, unit) = ingredients.get(&ingredient_id).cloned().unwrap_or_default();
        (shop, ingredient, unit)
    };
    let total_value = reports::stock_flow_values(flows.values());
    let mut rows: Vec<StockRowDto> = flows
        .into_iter()
        .map(|((shop_id, ingredient_id), flow)| {
            let (shop_name, ingredient_name, base_unit) = names(shop_id, ingredient_id);
            StockRowDto {
                shop_id,
                shop_name,
                ingredient_id,
                ingredient_name,
                base_unit,
                flow,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        (&a.shop_name, a.shop_id, &a.ingredient_name, a.ingredient_id).cmp(&(
            &b.shop_name,
            b.shop_id,
            &b.ingredient_name,
            b.ingredient_id,
        ))
    });
    let mut count_variances: Vec<CountVarianceDto> = variances
        .into_iter()
        .map(|(shop_id, ingredient_id, quantity, value)| {
            let (shop_name, ingredient_name, base_unit) = names(shop_id, ingredient_id);
            CountVarianceDto {
                shop_id,
                shop_name,
                ingredient_id,
                ingredient_name,
                base_unit,
                quantity,
                value,
            }
        })
        .collect();
    count_variances.sort_by(|a, b| {
        (&a.shop_name, a.shop_id, &a.ingredient_name).cmp(&(&b.shop_name, b.shop_id, &b.ingredient_name))
    });
    Ok(Json(StockReport {
        from,
        to,
        shop_ids: scope.shop_ids,
        rows,
        total_value,
        waste_by_reason,
        count_variances,
    }))
}
