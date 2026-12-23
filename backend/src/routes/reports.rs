//! Báo cáo bán hàng (docs/plans/reports.md, việc T1): `GET /api/reports/{summary,timeline,channels,payments,items,
//! losses}?from&to&shopId`. Phần chung (kỳ, quyền, phạm vi quán) và công thức ở `crate::reports`.
//!
//! - Doanh thu (Q2, Q12): Σ `total` của đơn `paid`, theo ngày kinh doanh của `paid_at`. Đơn huỷ / huỷ hoá đơn không vào
//!   doanh thu, chỉ hiện riêng (tổng quan) và ở báo cáo chống thất thoát.
//! - Theo giờ (Q14): giờ địa phương (múi giờ cửa hàng) của `paid_at`.
//! - Món (Q6): giảm cả đơn chia cho dòng theo `line_total` → Σ doanh thu món = doanh thu.
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::AppResult;
use crate::reports::{self, allocate_discount, average, change_percent, Period, ReportQuery};
use crate::state::AppState;
use crate::validate::bad;
use axum::extract::{Query, State};
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use std::collections::HashMap;
use uuid::Uuid;

/// Đơn `paid` trong kỳ (theo ngày kinh doanh của lúc trả). `$1` quán, `$2` / `$3` kỳ.
const PAID_IN_PERIOD: &str = "o.shop_id = ANY($1) AND o.status = 'paid' AND business_date(o.paid_at) BETWEEN $2 AND $3";

// ----------------------------------------------------------------------
// Tổng quan.

#[derive(Serialize, FromRow, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ShopSummary {
    pub shop_id: Uuid,
    pub shop_code: String,
    pub shop_name: String,
    /// Doanh thu = Σ `total` đơn đã trả.
    pub revenue: i64,
    pub orders: i64,
    #[sqlx(default)]
    pub average_order: i64,
    /// Tiền hàng trước mọi giảm giá (Σ đơn giá × số lượng của món không huỷ).
    pub gross_sales: i64,
    pub line_discount: i64,
    pub order_discount: i64,
    /// Đơn chưa trả bị huỷ (theo ngày kinh doanh lúc huỷ) và hoá đơn đã trả bị huỷ (theo ngày trả).
    pub cancelled_orders: i64,
    pub cancelled_amount: i64,
    pub voided_orders: i64,
    pub voided_amount: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodTotals {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub revenue: i64,
    pub orders: i64,
    pub average_order: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryDto {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub revenue: i64,
    pub orders: i64,
    pub average_order: i64,
    pub gross_sales: i64,
    pub line_discount: i64,
    pub order_discount: i64,
    /// `lineDiscount + orderDiscount` (= `grossSales − revenue`).
    pub discount: i64,
    pub cancelled_orders: i64,
    pub cancelled_amount: i64,
    pub voided_orders: i64,
    pub voided_amount: i64,
    pub previous: PeriodTotals,
    /// % so với kỳ trước (1 chữ số thập phân); kỳ trước bằng 0 → `null`.
    pub revenue_change: Option<f64>,
    pub orders_change: Option<f64>,
    pub average_order_change: Option<f64>,
    /// Từng quán trong phạm vi (Q15), kể cả quán không có đơn.
    pub by_shop: Vec<ShopSummary>,
}

async fn shop_summaries(tx: &mut Tx, shop_ids: &[Uuid], period: Period) -> AppResult<Vec<ShopSummary>> {
    let mut rows: Vec<ShopSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "WITH paid AS ( \
           SELECT o.shop_id, o.total, o.subtotal, o.discount_amount, \
             (SELECT COALESCE(SUM(l.discount_amount), 0) FROM order_lines l \
              WHERE l.order_id = o.id AND l.status <> 'void') AS line_discount \
           FROM orders o WHERE {PAID_IN_PERIOD} \
         ), p AS ( \
           SELECT shop_id, COUNT(*) AS orders, SUM(total) AS revenue, SUM(subtotal + line_discount) AS gross_sales, \
             SUM(line_discount) AS line_discount, SUM(discount_amount) AS order_discount \
           FROM paid GROUP BY shop_id \
         ), c AS ( \
           SELECT o.shop_id, \
             COUNT(*) FILTER (WHERE o.status = 'cancelled') AS cancelled_orders, \
             SUM(o.total) FILTER (WHERE o.status = 'cancelled') AS cancelled_amount, \
             COUNT(*) FILTER (WHERE o.status = 'voided') AS voided_orders, \
             SUM(o.total) FILTER (WHERE o.status = 'voided') AS voided_amount \
           FROM orders o WHERE o.shop_id = ANY($1) AND ( \
             (o.status = 'cancelled' AND business_date(o.closed_at) BETWEEN $2 AND $3) \
             OR (o.status = 'voided' AND business_date(o.paid_at) BETWEEN $2 AND $3)) \
           GROUP BY o.shop_id \
         ) \
         SELECT s.id AS shop_id, s.code AS shop_code, s.name AS shop_name, \
           COALESCE(p.revenue, 0)::bigint AS revenue, COALESCE(p.orders, 0)::bigint AS orders, \
           COALESCE(p.gross_sales, 0)::bigint AS gross_sales, COALESCE(p.line_discount, 0)::bigint AS line_discount, \
           COALESCE(p.order_discount, 0)::bigint AS order_discount, \
           COALESCE(c.cancelled_orders, 0)::bigint AS cancelled_orders, \
           COALESCE(c.cancelled_amount, 0)::bigint AS cancelled_amount, \
           COALESCE(c.voided_orders, 0)::bigint AS voided_orders, \
           COALESCE(c.voided_amount, 0)::bigint AS voided_amount \
         FROM shops s LEFT JOIN p ON p.shop_id = s.id LEFT JOIN c ON c.shop_id = s.id \
         WHERE s.id = ANY($1) ORDER BY s.name, s.id"
    )))
    .bind(shop_ids)
    .bind(period.from)
    .bind(period.to)
    .fetch_all(&mut **tx)
    .await?;
    for row in &mut rows {
        row.average_order = average(row.revenue, row.orders);
    }
    Ok(rows)
}

pub async fn summary(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<SummaryDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    let by_shop = shop_summaries(&mut tx, &scope.shop_ids, scope.period).await?;
    let before = shop_summaries(&mut tx, &scope.shop_ids, scope.previous).await?;
    tx.commit().await?;

    let sum = |rows: &[ShopSummary], f: fn(&ShopSummary) -> i64| rows.iter().map(f).sum::<i64>();
    let revenue = sum(&by_shop, |r| r.revenue);
    let orders = sum(&by_shop, |r| r.orders);
    let line_discount = sum(&by_shop, |r| r.line_discount);
    let order_discount = sum(&by_shop, |r| r.order_discount);
    let prev_revenue = sum(&before, |r| r.revenue);
    let prev_orders = sum(&before, |r| r.orders);
    let previous = PeriodTotals {
        from: scope.previous.from,
        to: scope.previous.to,
        revenue: prev_revenue,
        orders: prev_orders,
        average_order: average(prev_revenue, prev_orders),
    };
    let average_order = average(revenue, orders);
    Ok(Json(SummaryDto {
        from: scope.period.from,
        to: scope.period.to,
        revenue,
        orders,
        average_order,
        gross_sales: sum(&by_shop, |r| r.gross_sales),
        line_discount,
        order_discount,
        discount: line_discount + order_discount,
        cancelled_orders: sum(&by_shop, |r| r.cancelled_orders),
        cancelled_amount: sum(&by_shop, |r| r.cancelled_amount),
        voided_orders: sum(&by_shop, |r| r.voided_orders),
        voided_amount: sum(&by_shop, |r| r.voided_amount),
        revenue_change: change_percent(revenue, previous.revenue),
        orders_change: change_percent(orders, previous.orders),
        average_order_change: change_percent(average_order, previous.average_order),
        previous,
        by_shop,
    }))
}

// ----------------------------------------------------------------------
// Theo thời gian.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TimelinePoint {
    /// `granularity = day`: ngày kinh doanh; `hour`: `null`.
    pub date: Option<NaiveDate>,
    /// `granularity = hour`: giờ địa phương 0–23 của lúc trả, cộng dồn cả kỳ; `day`: `null`. Thứ tự bắt đầu từ mốc
    /// `day_start_hour` (vd. 4 → 4…23, 0…3): đơn trước mốc thuộc cuối ngày kinh doanh.
    pub hour: Option<i32>,
    pub revenue: i64,
    pub orders: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineDto {
    pub granularity: &'static str,
    /// Đủ mọi ngày của kỳ / đủ 24 giờ (không có đơn → 0).
    pub points: Vec<TimelinePoint>,
}

pub async fn timeline(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<TimelineDto>> {
    let granularity = match query.granularity.as_deref().unwrap_or("day") {
        "day" => "day",
        "hour" => "hour",
        _ => return Err(bad("granularity phải là day hoặc hour.")),
    };
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    let sql = if granularity == "day" {
        format!(
            "WITH p AS ( \
               SELECT business_date(o.paid_at) AS d, SUM(o.total) AS revenue, COUNT(*) AS orders \
               FROM orders o WHERE {PAID_IN_PERIOD} GROUP BY 1 \
             ) \
             SELECT g.d::date AS date, NULL::int AS hour, COALESCE(p.revenue, 0)::bigint AS revenue, \
               COALESCE(p.orders, 0)::bigint AS orders \
             FROM generate_series($2::date, $3::date, interval '1 day') AS g(d) \
             LEFT JOIN p ON p.d = g.d::date ORDER BY g.d"
        )
    } else {
        format!(
            "WITH p AS ( \
               SELECT EXTRACT(HOUR FROM o.paid_at AT TIME ZONE t.timezone)::int AS h, SUM(o.total) AS revenue, \
                 COUNT(*) AS orders \
               FROM orders o JOIN tenants t ON t.id = o.tenant_id WHERE {PAID_IN_PERIOD} GROUP BY 1 \
             ) \
             SELECT NULL::date AS date, g.h AS hour, COALESCE(p.revenue, 0)::bigint AS revenue, \
               COALESCE(p.orders, 0)::bigint AS orders \
             FROM generate_series(0, 23) AS g(h) LEFT JOIN p ON p.h = g.h \
             CROSS JOIN (SELECT day_start_hour FROM tenants WHERE id = app_tenant_id()) ds \
             ORDER BY (g.h - ds.day_start_hour + 24) % 24"
        )
    };
    let points = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(&scope.shop_ids)
        .bind(scope.period.from)
        .bind(scope.period.to)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(TimelineDto { granularity, points }))
}

// ----------------------------------------------------------------------
// Loại đơn + kênh giao hàng.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ChannelRow {
    /// `dine_in` | `takeaway` | `delivery`.
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub order_type: String,
    /// Chỉ đơn `delivery`: `grab` | `shopeefood` | `be` | `other`.
    pub channel: Option<String>,
    pub orders: i64,
    /// Theo giá bán (không trừ hoa hồng app, Q2).
    pub revenue: i64,
    /// Giảm giá dòng + đơn.
    pub discount: i64,
}

#[derive(Serialize)]
pub struct RowsDto<T> {
    pub rows: Vec<T>,
}

pub async fn channels(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<RowsDto<ChannelRow>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    let rows = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT o.type, o.channel, COUNT(*)::bigint AS orders, COALESCE(SUM(o.total), 0)::bigint AS revenue, \
           COALESCE(SUM(o.discount_amount + (SELECT COALESCE(SUM(l.discount_amount), 0) FROM order_lines l \
             WHERE l.order_id = o.id AND l.status <> 'void')), 0)::bigint AS discount \
         FROM orders o WHERE {PAID_IN_PERIOD} \
         GROUP BY o.type, o.channel \
         ORDER BY array_position(ARRAY['dine_in', 'takeaway', 'delivery'], o.type), \
           array_position(ARRAY['grab', 'shopeefood', 'be', 'other'], o.channel)"
    )))
    .bind(&scope.shop_ids)
    .bind(scope.period.from)
    .bind(scope.period.to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(RowsDto { rows }))
}

// ----------------------------------------------------------------------
// Phương thức thanh toán.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRow {
    /// `cash` | `transfer` | `delivery_app`; luôn đủ ba dòng theo thứ tự này.
    pub method: String,
    /// Số khoản trả.
    pub payments: i64,
    pub paid: i64,
    /// Hoàn tiền do huỷ hoá đơn / trả lại món (của đơn trả trong kỳ).
    pub refunded: i64,
    /// `paid − refunded`; Σ ba phương thức = doanh thu.
    pub net: i64,
}

pub async fn payments(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<RowsDto<PaymentRow>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    let rows = sqlx::query_as(
        "WITH p AS ( \
           SELECT p.method, \
             COUNT(*) FILTER (WHERE p.kind = 'payment') AS payments, \
             SUM(p.amount) FILTER (WHERE p.kind = 'payment') AS paid, \
             SUM(p.amount) FILTER (WHERE p.kind = 'refund') AS refunded \
           FROM payments p JOIN orders o ON o.id = p.order_id \
           WHERE o.shop_id = ANY($1) AND o.status IN ('paid', 'voided') \
             AND business_date(o.paid_at) BETWEEN $2 AND $3 \
           GROUP BY p.method \
         ) \
         SELECT m.method, COALESCE(p.payments, 0)::bigint AS payments, COALESCE(p.paid, 0)::bigint AS paid, \
           COALESCE(p.refunded, 0)::bigint AS refunded, \
           (COALESCE(p.paid, 0) - COALESCE(p.refunded, 0))::bigint AS net \
         FROM unnest(ARRAY['cash', 'transfer', 'delivery_app']) WITH ORDINALITY AS m(method, n) \
         LEFT JOIN p ON p.method = m.method ORDER BY m.n",
    )
    .bind(&scope.shop_ids)
    .bind(scope.period.from)
    .bind(scope.period.to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(RowsDto { rows }))
}

// ----------------------------------------------------------------------
// Món bán chạy.

#[derive(FromRow)]
struct SoldLine {
    order_id: Uuid,
    order_discount: i64,
    item_id: Uuid,
    item_name: String,
    variant_id: Uuid,
    variant_name: String,
    category_id: Uuid,
    category_name: String,
    quantity: i32,
    unit_price: i64,
    discount_amount: i64,
    line_total: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRow {
    /// Id của nhóm: món (`item`), size (`variant`) hoặc danh mục (`category`).
    pub key: Uuid,
    /// `null` khi `groupBy = category`.
    pub item_id: Option<Uuid>,
    pub item_name: Option<String>,
    /// Chỉ khi `groupBy = variant`.
    pub variant_id: Option<Uuid>,
    pub variant_name: Option<String>,
    pub category_id: Uuid,
    pub category_name: String,
    pub quantity: i64,
    /// Σ đơn giá × số lượng (trước giảm giá).
    pub gross_sales: i64,
    pub line_discount: i64,
    /// Phần giảm cả đơn chia cho dòng (Q6).
    pub order_discount: i64,
    /// `grossSales − lineDiscount − orderDiscount`; Σ mọi nhóm = doanh thu.
    pub revenue: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemsDto {
    pub group_by: &'static str,
    /// Xếp theo doanh thu giảm dần, rồi số lượng, rồi tên.
    pub rows: Vec<ItemRow>,
}

pub async fn items(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<ItemsDto>> {
    let group_by = match query.group_by.as_deref().unwrap_or("item") {
        "item" => "item",
        "variant" => "variant",
        "category" => "category",
        _ => return Err(bad("groupBy phải là item, variant hoặc category.")),
    };
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    // Tên theo thực đơn hiện tại (gom đúng một dòng cho mỗi món dù đã đổi tên).
    let lines: Vec<SoldLine> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT l.order_id, o.discount_amount AS order_discount, l.item_id, mi.name AS item_name, l.variant_id, \
           v.name AS variant_name, c.id AS category_id, c.name AS category_name, l.quantity, l.unit_price, \
           l.discount_amount, l.line_total \
         FROM order_lines l JOIN orders o ON o.id = l.order_id \
         JOIN menu_items mi ON mi.id = l.item_id JOIN item_variants v ON v.id = l.variant_id \
         JOIN menu_categories c ON c.id = mi.category_id \
         WHERE {PAID_IN_PERIOD} AND l.status <> 'void' \
         ORDER BY l.order_id, l.created_at, l.id"
    )))
    .bind(&scope.shop_ids)
    .bind(scope.period.from)
    .bind(scope.period.to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let mut groups: HashMap<Uuid, ItemRow> = HashMap::new();
    for order in lines.chunk_by(|a, b| a.order_id == b.order_id) {
        let totals: Vec<i64> = order.iter().map(|l| l.line_total).collect();
        let shares = allocate_discount(order[0].order_discount, &totals);
        for (l, share) in order.iter().zip(shares) {
            let (key, item, variant) = match group_by {
                "item" => (l.item_id, true, false),
                "variant" => (l.variant_id, true, true),
                _ => (l.category_id, false, false),
            };
            let row = groups.entry(key).or_insert_with(|| ItemRow {
                key,
                item_id: item.then_some(l.item_id),
                item_name: item.then(|| l.item_name.clone()),
                variant_id: variant.then_some(l.variant_id),
                variant_name: variant.then(|| l.variant_name.clone()),
                category_id: l.category_id,
                category_name: l.category_name.clone(),
                quantity: 0,
                gross_sales: 0,
                line_discount: 0,
                order_discount: 0,
                revenue: 0,
            });
            row.quantity += i64::from(l.quantity);
            row.gross_sales += l.unit_price * i64::from(l.quantity);
            row.line_discount += l.discount_amount;
            row.order_discount += share;
            row.revenue += l.line_total - share;
        }
    }
    let mut rows: Vec<ItemRow> = groups.into_values().collect();
    let name = |r: &ItemRow| {
        (
            r.item_name.clone().unwrap_or_else(|| r.category_name.clone()),
            r.variant_name.clone(),
        )
    };
    rows.sort_by(|a, b| {
        b.revenue
            .cmp(&a.revenue)
            .then(b.quantity.cmp(&a.quantity))
            .then_with(|| name(a).cmp(&name(b)))
    });
    Ok(Json(ItemsDto { group_by, rows }))
}

// ----------------------------------------------------------------------
// Chống thất thoát.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct VoidedLineRow {
    pub order_id: Uuid,
    pub order_code: String,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub item_name: String,
    pub variant_name: String,
    pub quantity: i32,
    /// Tiền món bị huỷ (`line_total` của dòng huỷ).
    pub amount: i64,
    pub reason: Option<String>,
    pub user_id: Option<Uuid>,
    pub user_name: Option<String>,
    pub at: DateTime<Utc>,
}

/// Món khách trả lại sau khi đã thanh toán (docs/plans/orders-2b.md, Q15).
#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ReturnedLineRow {
    pub order_id: Uuid,
    pub order_code: String,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub item_name: String,
    pub variant_name: String,
    pub quantity: i32,
    /// Tiền đã hoàn cho dòng này (đã trừ giảm giá món và phần giảm cả đơn); Σ các dòng = tiền hoàn.
    pub amount: i64,
    /// `true`: món chưa làm, đã cộng lại kho; `false`: món đã làm, mất nguyên liệu.
    pub restock: bool,
    pub reason: Option<String>,
    pub user_id: Option<Uuid>,
    pub user_name: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CancelledOrderRow {
    pub order_id: Uuid,
    pub order_code: String,
    pub shop_id: Uuid,
    pub shop_name: String,
    /// `cancelled` (huỷ đơn chưa trả) | `voided` (huỷ hoá đơn đã trả, đã hoàn tiền).
    pub status: String,
    pub total: i64,
    pub reason: Option<String>,
    pub user_id: Option<Uuid>,
    pub user_name: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct DiscountRow {
    pub order_id: Uuid,
    pub order_code: String,
    pub shop_id: Uuid,
    pub shop_name: String,
    /// `line` (giảm món) | `order` (giảm cả đơn).
    pub target: String,
    /// Tên món (`target = line`).
    pub item_name: Option<String>,
    pub kind: String,
    pub value: i64,
    pub amount: i64,
    pub reason: Option<String>,
    #[serde(skip)]
    pub line_id: Option<Uuid>,
    /// Người đặt giảm giá (theo nhật ký, xem `fill_discount_users`); không rõ → `null`.
    #[sqlx(default)]
    pub user_id: Option<Uuid>,
    #[sqlx(default)]
    pub user_name: Option<String>,
    /// Lúc đơn được trả.
    pub at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ReprintRow {
    pub order_id: Uuid,
    pub order_code: String,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub user_id: Option<Uuid>,
    pub user_name: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ShiftRow {
    pub shift_id: Uuid,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub opened_by_name: String,
    pub opened_at: DateTime<Utc>,
    pub user_id: Option<Uuid>,
    /// Người chốt ca.
    pub user_name: Option<String>,
    pub closed_at: DateTime<Utc>,
    pub expected_cash: i64,
    pub counted_cash: i64,
    /// Đếm được − hệ thống tính (âm: thiếu, dương: thừa).
    pub difference: i64,
    pub note: Option<String>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LossByUser {
    /// `null`: không rõ người làm.
    pub user_id: Option<Uuid>,
    pub user_name: Option<String>,
    pub voided_lines: i64,
    pub voided_lines_amount: i64,
    pub returned_lines: i64,
    pub returned_lines_amount: i64,
    pub cancelled_orders: i64,
    pub cancelled_amount: i64,
    pub discounts: i64,
    pub discount_amount: i64,
    pub reprints: i64,
    /// Ca do người này chốt.
    pub shifts: i64,
    pub shift_difference: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LossesDto {
    /// Món đã gửi / xong bị huỷ khi chưa thanh toán (theo ngày kinh doanh lúc huỷ).
    pub voided_lines: Vec<VoidedLineRow>,
    /// Món khách trả lại sau khi thanh toán (theo ngày kinh doanh lúc trả lại), kể cả khi hoá đơn sau đó bị huỷ.
    pub returned_lines: Vec<ReturnedLineRow>,
    /// Đơn huỷ (ngày lúc huỷ) và hoá đơn huỷ (ngày lúc trả).
    pub cancelled_orders: Vec<CancelledOrderRow>,
    /// Giảm giá của đơn trả trong kỳ.
    pub discounts: Vec<DiscountRow>,
    /// Lần in lại hoá đơn (theo ngày kinh doanh lúc in).
    pub reprints: Vec<ReprintRow>,
    /// Ca chốt trong kỳ (theo ngày kinh doanh lúc chốt).
    pub shifts: Vec<ShiftRow>,
    /// Tổng theo người làm; xếp theo tên.
    pub by_user: Vec<LossByUser>,
}

/// Điền người giảm giá theo nhật ký `order.discount`, kể cả khi món / đơn bị gộp, tách sau khi giảm.
/// - Dòng: lần giảm gần nhất của chính dòng đó, ở bất kỳ đơn nào (gộp / chuyển cả dòng giữ nguyên id). Dòng tách ra có
///   id mới nhưng giữ `created_at` (`order_split::move_line`), người gọi, lý do giảm: lấy người đã giảm dòng cùng gốc
///   với cùng kiểu và lý do; nhiều hơn một người khớp thì để trống, không đoán.
/// - Đơn: lần giảm gần nhất của đơn, hoặc của đơn gốc (`split_from`) trước lúc tách.
async fn fill_discount_users(tx: &mut Tx, rows: &mut [DiscountRow]) -> AppResult<()> {
    let lines: Vec<Uuid> = rows.iter().filter_map(|r| r.line_id).collect();
    let orders: Vec<Uuid> = rows
        .iter()
        .filter(|r| r.line_id.is_none())
        .map(|r| r.order_id)
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    let mut found: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "WITH l AS ( \
           SELECT id, created_at, item_id, created_by, discount_kind, discount_value, discount_reason \
           FROM order_lines WHERE id = ANY($1) \
         ), a AS MATERIALIZED ( \
           SELECT id, at, actor_id, changes, changes -> 'target' ->> 'lineId' AS line_id FROM audit_log \
           WHERE action = 'order.discount' AND target_type = 'order' AND at >= (SELECT MIN(created_at) FROM l) \
         ), own AS ( \
           SELECT DISTINCT ON (l.id) l.id, a.actor_id FROM l JOIN a ON a.line_id = l.id::text \
           ORDER BY l.id, a.at DESC, a.id DESC \
         ) \
         SELECT id, actor_id FROM own \
         UNION ALL \
         SELECT l.id, MIN(a.actor_id::text)::uuid \
         FROM l JOIN order_lines s ON s.created_at = l.created_at AND s.item_id = l.item_id \
             AND s.created_by = l.created_by AND s.id <> l.id \
           JOIN a ON a.line_id = s.id::text AND a.changes ->> 'reason' = l.discount_reason \
             AND a.changes -> 'discount' -> 'to' ->> 'kind' = l.discount_kind \
             AND (l.discount_kind = 'amount' \
               OR a.changes -> 'discount' -> 'to' ->> 'value' = l.discount_value::text) \
         WHERE l.id NOT IN (SELECT id FROM own) \
         GROUP BY l.id HAVING COUNT(DISTINCT a.actor_id) = 1",
    )
    .bind(&lines)
    .fetch_all(&mut **tx)
    .await?;
    let by_order: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "WITH RECURSIVE c AS ( \
           SELECT id AS root, id, split_from, created_at, 'infinity'::timestamptz AS until \
           FROM orders WHERE id = ANY($1) \
           UNION ALL \
           SELECT c.root, o.id, o.split_from, o.created_at, c.created_at FROM c JOIN orders o ON o.id = c.split_from \
         ) \
         SELECT DISTINCT ON (c.root) c.root, a.actor_id \
         FROM c JOIN audit_log a ON a.target_type = 'order' AND a.target_id = c.id::text AND a.at <= c.until \
         WHERE a.action = 'order.discount' AND a.changes -> 'target' = '\"order\"'::jsonb \
         ORDER BY c.root, a.at DESC, a.id DESC",
    )
    .bind(&orders)
    .fetch_all(&mut **tx)
    .await?;
    // Id dòng và id đơn đều là UUID ngẫu nhiên nên dùng chung một bảng tra.
    found.extend(by_order);
    let actors: HashMap<Uuid, Uuid> = found.into_iter().filter_map(|(id, a)| Some((id, a?))).collect();
    let user_ids: Vec<Uuid> = actors.values().copied().collect();
    let names: HashMap<Uuid, String> = sqlx::query_as("SELECT id, display_name FROM users WHERE id = ANY($1)")
        .bind(&user_ids)
        .fetch_all(&mut **tx)
        .await?
        .into_iter()
        .collect();
    for row in rows {
        row.user_id = actors.get(&row.line_id.unwrap_or(row.order_id)).copied();
        row.user_name = row.user_id.and_then(|id| names.get(&id).cloned());
    }
    Ok(())
}

pub async fn losses(
    current: CurrentUser,
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<LossesDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let scope = reports::scope(&mut tx, &current, &query).await?;
    let (ids, from, to) = (&scope.shop_ids, scope.period.from, scope.period.to);

    let voided_lines: Vec<VoidedLineRow> = sqlx::query_as(
        "SELECT o.id AS order_id, o.code AS order_code, s.id AS shop_id, s.name AS shop_name, l.item_name, \
           l.variant_name, l.quantity, l.line_total AS amount, l.void_reason AS reason, l.voided_by AS user_id, \
           u.display_name AS user_name, l.voided_at AS at \
         FROM order_lines l JOIN orders o ON o.id = l.order_id JOIN shops s ON s.id = o.shop_id \
         LEFT JOIN users u ON u.id = l.voided_by \
         WHERE o.shop_id = ANY($1) AND l.status = 'void' AND NOT l.returned \
           AND business_date(l.voided_at) BETWEEN $2 AND $3 \
         ORDER BY l.voided_at, l.id",
    )
    .bind(ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;

    // Tiền hoàn từng dòng và "cộng lại kho" lấy từ nhật ký `order.return` (`order_return.rs`).
    let returned_lines: Vec<ReturnedLineRow> = sqlx::query_as(
        "SELECT o.id AS order_id, o.code AS order_code, s.id AS shop_id, s.name AS shop_name, l.item_name, \
           l.variant_name, l.quantity, COALESCE(a.amount, l.line_total) AS amount, \
           COALESCE(a.restock, false) AS restock, l.void_reason AS reason, l.voided_by AS user_id, \
           u.display_name AS user_name, l.voided_at AS at \
         FROM order_lines l JOIN orders o ON o.id = l.order_id JOIN shops s ON s.id = o.shop_id \
         LEFT JOIN users u ON u.id = l.voided_by \
         LEFT JOIN LATERAL ( \
           SELECT (e ->> 'amount')::bigint AS amount, (a.changes ->> 'restock')::boolean AS restock \
           FROM audit_log a CROSS JOIN LATERAL jsonb_array_elements(a.changes -> 'lineRefunds') e \
           WHERE a.action = 'order.return' AND a.target_type = 'order' AND a.target_id = o.id::text \
             AND e ->> 'lineId' = l.id::text LIMIT 1) a ON true \
         WHERE o.shop_id = ANY($1) AND l.returned AND business_date(l.voided_at) BETWEEN $2 AND $3 \
         ORDER BY l.voided_at, l.id",
    )
    .bind(ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;

    // Huỷ đơn: người đóng đơn. Huỷ hoá đơn: người ghi nhật ký `order.void`.
    let cancelled_orders: Vec<CancelledOrderRow> = sqlx::query_as(
        "SELECT o.id AS order_id, o.code AS order_code, s.id AS shop_id, s.name AS shop_name, o.status, o.total, \
           o.cancel_reason AS reason, x.user_id, u.display_name AS user_name, x.at \
         FROM orders o JOIN shops s ON s.id = o.shop_id \
         CROSS JOIN LATERAL ( \
           SELECT o.closed_by AS user_id, o.closed_at AS at WHERE o.status = 'cancelled' \
           UNION ALL \
           SELECT * FROM ( \
             SELECT a.actor_id, a.at FROM audit_log a \
             WHERE o.status = 'voided' AND a.action = 'order.void' AND a.target_type = 'order' \
               AND a.target_id = o.id::text \
             ORDER BY a.at DESC, a.id DESC LIMIT 1) v \
         ) x \
         LEFT JOIN users u ON u.id = x.user_id \
         WHERE o.shop_id = ANY($1) AND ( \
           (o.status = 'cancelled' AND business_date(o.closed_at) BETWEEN $2 AND $3) \
           OR (o.status = 'voided' AND business_date(o.paid_at) BETWEEN $2 AND $3)) \
         ORDER BY x.at, o.id",
    )
    .bind(ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;

    let mut discounts: Vec<DiscountRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM ( \
           SELECT o.id AS order_id, o.code AS order_code, s.id AS shop_id, s.name AS shop_name, 'line' AS target, \
             l.item_name || ' (' || l.variant_name || ')' AS item_name, l.discount_kind AS kind, \
             l.discount_value AS value, l.discount_amount AS amount, l.discount_reason AS reason, l.id AS line_id, \
             o.paid_at AS at, l.created_at AS sort_at \
           FROM orders o JOIN shops s ON s.id = o.shop_id JOIN order_lines l ON l.order_id = o.id \
           WHERE {PAID_IN_PERIOD} AND l.status <> 'void' AND l.discount_amount > 0 \
           UNION ALL \
           SELECT o.id, o.code, s.id, s.name, 'order', NULL, o.discount_kind, o.discount_value, o.discount_amount, \
             o.discount_reason, NULL, o.paid_at, o.paid_at \
           FROM orders o JOIN shops s ON s.id = o.shop_id \
           WHERE {PAID_IN_PERIOD} AND o.discount_amount > 0 \
         ) d ORDER BY at, order_id, target, sort_at"
    )))
    .bind(ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    fill_discount_users(&mut tx, &mut discounts).await?;

    let reprints: Vec<ReprintRow> = sqlx::query_as(
        "SELECT o.id AS order_id, o.code AS order_code, s.id AS shop_id, s.name AS shop_name, \
           a.actor_id AS user_id, COALESCE(u.display_name, a.actor_label) AS user_name, a.at \
         FROM audit_log a JOIN orders o ON a.target_id = o.id::text JOIN shops s ON s.id = o.shop_id \
         LEFT JOIN users u ON u.id = a.actor_id \
         WHERE a.action = 'order.reprint' AND a.target_type = 'order' AND o.shop_id = ANY($1) \
           AND business_date(a.at) BETWEEN $2 AND $3 \
         ORDER BY a.at, a.id",
    )
    .bind(ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;

    let shifts: Vec<ShiftRow> = sqlx::query_as(
        "SELECT c.id AS shift_id, s.id AS shop_id, s.name AS shop_name, ou.display_name AS opened_by_name, \
           c.opened_at, c.closed_by AS user_id, cu.display_name AS user_name, c.closed_at, c.expected_cash, \
           c.counted_cash, c.difference, c.note \
         FROM cash_shifts c JOIN shops s ON s.id = c.shop_id JOIN users ou ON ou.id = c.opened_by \
         LEFT JOIN users cu ON cu.id = c.closed_by \
         WHERE c.shop_id = ANY($1) AND c.closed_at IS NOT NULL AND business_date(c.closed_at) BETWEEN $2 AND $3 \
         ORDER BY c.closed_at, c.id",
    )
    .bind(ids)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let by_user = losses_by_user(
        &voided_lines,
        &returned_lines,
        &cancelled_orders,
        &discounts,
        &reprints,
        &shifts,
    );
    Ok(Json(LossesDto {
        voided_lines,
        returned_lines,
        cancelled_orders,
        discounts,
        reprints,
        shifts,
        by_user,
    }))
}

fn user_entry<'a>(
    users: &'a mut HashMap<Option<Uuid>, LossByUser>,
    id: Option<Uuid>,
    name: &Option<String>,
) -> &'a mut LossByUser {
    let row = users.entry(id).or_insert_with(|| LossByUser {
        user_id: id,
        ..Default::default()
    });
    if row.user_name.is_none() {
        row.user_name = name.clone();
    }
    row
}

/// Tổng chống thất thoát theo người làm; người không rõ (`userId = null`) xếp cuối.
fn losses_by_user(
    voided_lines: &[VoidedLineRow],
    returned_lines: &[ReturnedLineRow],
    cancelled_orders: &[CancelledOrderRow],
    discounts: &[DiscountRow],
    reprints: &[ReprintRow],
    shifts: &[ShiftRow],
) -> Vec<LossByUser> {
    let mut users = HashMap::new();
    for r in voided_lines {
        let u = user_entry(&mut users, r.user_id, &r.user_name);
        u.voided_lines += 1;
        u.voided_lines_amount += r.amount;
    }
    for r in returned_lines {
        let u = user_entry(&mut users, r.user_id, &r.user_name);
        u.returned_lines += 1;
        u.returned_lines_amount += r.amount;
    }
    for r in cancelled_orders {
        let u = user_entry(&mut users, r.user_id, &r.user_name);
        u.cancelled_orders += 1;
        u.cancelled_amount += r.total;
    }
    for r in discounts {
        let u = user_entry(&mut users, r.user_id, &r.user_name);
        u.discounts += 1;
        u.discount_amount += r.amount;
    }
    for r in reprints {
        user_entry(&mut users, r.user_id, &r.user_name).reprints += 1;
    }
    for r in shifts {
        let u = user_entry(&mut users, r.user_id, &r.user_name);
        u.shifts += 1;
        u.shift_difference += r.difference;
    }
    let mut rows: Vec<LossByUser> = users.into_values().collect();
    rows.sort_by(|a, b| {
        (a.user_id.is_none(), &a.user_name, a.user_id).cmp(&(b.user_id.is_none(), &b.user_name, b.user_id))
    });
    rows
}
