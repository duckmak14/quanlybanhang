//! Đơn hàng (docs/plans/orders.md, việc T2): tạo đơn, thêm / sửa / xoá món chưa gửi, gửi bếp, huỷ món đã gửi, giảm giá,
//! chuyển bàn, huỷ đơn. Thanh toán / ca thu ngân (T3) ở `payments.rs`, màn bếp là T4, gộp / tách / trả riêng ở
//! `order_split.rs`.
//!
//! - Quyền theo quán qua `require_shop`; mọi người ở quán gọi món. Huỷ món đã gửi, giảm giá, huỷ đơn có món đã gửi:
//!   Quản lý trở lên, bắt buộc lý do (Q25, Q26), có ghi `audit_log`.
//! - **Server tính giá** từ thực đơn hiện tại và lưu bản chụp (Q18); giá client gửi bị bỏ qua.
//! - Mọi thao tác sửa gửi `version` của đơn; lệch → 409 (Q4). Đơn không còn `open` thì không sửa được.
use crate::audit::{self, Entry};
use crate::auth::{CurrentUser, STAFF};
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::pricing::{self, Discount};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json as SqlJson;
use sqlx::FromRow;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub(crate) const STALE: &str = "Đơn đã được sửa ở máy khác. Tải lại đơn rồi thử lại.";
pub(crate) const CLOSED: &str = "Đơn đã đóng, không sửa được nữa.";
const TABLE_BUSY: &str = "Bàn này đang có đơn mở. Chỉ chọn được bàn trống.";
pub(crate) const NOT_FOUND: &str = "Không tìm thấy đơn.";
pub(crate) const LINE_NOT_FOUND: &str = "Không tìm thấy món trong đơn.";
/// Số dòng tối đa thêm trong một lần gọi.
const MAX_LINES_PER_CALL: usize = 50;

// ----------------------------------------------------------------------
// DTO.

/// Tuỳ chọn đã chọn, chụp lúc gọi món.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LineOption {
    pub group_id: Uuid,
    pub group_name: String,
    pub option_id: Uuid,
    pub option_name: String,
    pub price_delta: i64,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OrderLineDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub item_id: Uuid,
    pub variant_id: Uuid,
    pub station_id: Uuid,
    pub item_name: String,
    pub variant_name: String,
    #[sqlx(json)]
    pub options: Vec<LineOption>,
    pub unit_price: i64,
    pub quantity: i32,
    pub note: Option<String>,
    pub discount_kind: Option<String>,
    pub discount_value: Option<i64>,
    pub discount_amount: i64,
    pub discount_reason: Option<String>,
    pub line_total: i64,
    /// `new` | `sent` | `done` | `void`.
    pub status: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub done_at: Option<DateTime<Utc>>,
    pub void_reason: Option<String>,
    pub voided_by: Option<Uuid>,
    pub voided_at: Option<DateTime<Utc>>,
    /// Dòng `void` do khách trả lại sau khi đã thanh toán.
    pub returned: bool,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OrderDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub business_date: NaiveDate,
    pub number: i32,
    pub code: String,
    /// `dine_in` | `takeaway` | `delivery`.
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub order_type: String,
    pub table_id: Option<Uuid>,
    pub table_name: Option<String>,
    pub channel: Option<String>,
    pub channel_ref: Option<String>,
    pub customer_note: Option<String>,
    /// `open` | `paid` | `cancelled` | `voided` | `merged`.
    pub status: String,
    pub version: i32,
    pub subtotal: i64,
    pub discount_kind: Option<String>,
    pub discount_value: Option<i64>,
    pub discount_amount: i64,
    pub discount_reason: Option<String>,
    pub total: i64,
    pub cancel_reason: Option<String>,
    pub opened_by: Uuid,
    pub opened_by_name: String,
    pub closed_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub paid_at: Option<DateTime<Utc>>,
    /// Số lần đã in hoá đơn (Q29).
    pub receipt_prints: i32,
    /// Đơn đã nhận món khi đơn này bị gộp (`merged`).
    pub merged_into: Option<Uuid>,
    pub merged_into_code: Option<String>,
    /// Đơn gốc khi đơn này được tách ra (tách bàn, trả riêng).
    pub split_from: Option<Uuid>,
    pub split_from_code: Option<String>,
    /// Tên bàn của các đơn đã gộp vào đơn này, kể cả gộp nhiều bước ("Gộp từ Bàn 5").
    #[sqlx(skip)]
    pub merged_tables: Vec<String>,
    #[sqlx(skip)]
    pub lines: Vec<OrderLineDto>,
    /// Khoản thanh toán / hoàn tiền (T3), theo thứ tự ghi.
    #[sqlx(skip)]
    pub payments: Vec<PaymentDto>,
    /// Số tiền còn phải trả: đơn mở = tổng − Σ đã trả + Σ đã hoàn; đơn đã đóng = 0.
    #[sqlx(skip)]
    pub amount_due: i64,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PaymentDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub shift_id: Option<Uuid>,
    /// `payment` | `refund`.
    pub kind: String,
    /// `cash` | `transfer` | `delivery_app`.
    pub method: String,
    pub amount: i64,
    pub received: Option<i64>,
    pub change: Option<i64>,
    pub refund_of: Option<Uuid>,
    pub created_by: Uuid,
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
}

pub(crate) const SELECT_ORDER: &str = "SELECT o.id, o.shop_id, o.business_date, o.number, o.code, o.type, \
      o.table_id, t.name AS table_name, o.channel, o.channel_ref, o.customer_note, o.status, o.version, o.subtotal, \
      o.discount_kind, o.discount_value, o.discount_amount, o.discount_reason, o.total, o.cancel_reason, \
      o.opened_by, u.display_name AS opened_by_name, o.closed_by, o.created_at, o.updated_at, o.closed_at, o.paid_at, \
      o.receipt_prints, o.merged_into, mi.code AS merged_into_code, o.split_from, sf.code AS split_from_code \
    FROM orders o \
    JOIN users u ON u.id = o.opened_by \
    LEFT JOIN orders mi ON mi.id = o.merged_into \
    LEFT JOIN orders sf ON sf.id = o.split_from \
    LEFT JOIN dining_tables t ON t.id = o.table_id";

const SELECT_LINE: &str = "SELECT id, order_id, item_id, variant_id, station_id, item_name, variant_name, options, \
      unit_price, quantity, note, discount_kind, discount_value, discount_amount, discount_reason, line_total, status, \
      sent_at, done_at, void_reason, voided_by, voided_at, returned, created_by, created_at \
    FROM order_lines";

/// Gắn món, khoản thanh toán, bàn đã gộp vào và tính số tiền còn phải trả.
pub(crate) async fn attach_details(tx: &mut Tx, orders: &mut [OrderDto]) -> AppResult<()> {
    let ids: Vec<Uuid> = orders.iter().map(|o| o.id).collect();
    let lines: Vec<OrderLineDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_LINE} WHERE order_id = ANY($1) ORDER BY created_at, id"
    )))
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?;
    let mut by_order: HashMap<Uuid, Vec<OrderLineDto>> = HashMap::new();
    for line in lines {
        by_order.entry(line.order_id).or_default().push(line);
    }
    let payments: Vec<PaymentDto> = sqlx::query_as(
        "SELECT p.id, p.order_id, p.shift_id, p.kind, p.method, p.amount, p.received, p.change, p.refund_of, \
           p.created_by, u.display_name AS created_by_name, p.created_at \
         FROM payments p JOIN users u ON u.id = p.created_by \
         WHERE p.order_id = ANY($1) ORDER BY p.created_at, p.id",
    )
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?;
    let mut payments_by_order: HashMap<Uuid, Vec<PaymentDto>> = HashMap::new();
    for p in payments {
        payments_by_order.entry(p.order_id).or_default().push(p);
    }
    // Đơn `merged` không nhận gộp nữa nên chuỗi gộp không có vòng.
    let merged: Vec<(Uuid, String)> = sqlx::query_as(
        "WITH RECURSIVE m AS ( \
           SELECT merged_into AS root, id, table_id, closed_at FROM orders WHERE merged_into = ANY($1) \
           UNION ALL \
           SELECT m.root, o.id, o.table_id, o.closed_at FROM orders o JOIN m ON o.merged_into = m.id \
         ) \
         SELECT m.root, t.name FROM m JOIN dining_tables t ON t.id = m.table_id ORDER BY m.closed_at, m.id",
    )
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?;
    let mut tables_by_order: HashMap<Uuid, Vec<String>> = HashMap::new();
    for (root, name) in merged {
        let names = tables_by_order.entry(root).or_default();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    for order in orders {
        order.merged_tables = tables_by_order.remove(&order.id).unwrap_or_default();
        order.lines = by_order.remove(&order.id).unwrap_or_default();
        order.payments = payments_by_order.remove(&order.id).unwrap_or_default();
        order.amount_due = if order.status == "open" {
            let net: i64 = order
                .payments
                .iter()
                .map(|p| if p.kind == "refund" { -p.amount } else { p.amount })
                .sum();
            order.total - net
        } else {
            0
        };
    }
    Ok(())
}

pub(crate) async fn fetch_order(tx: &mut Tx, id: Uuid) -> AppResult<OrderDto> {
    let order: OrderDto = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_ORDER} WHERE o.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound(NOT_FOUND.to_owned()))?;
    let mut orders = [order];
    attach_details(tx, &mut orders).await?;
    let [order] = orders;
    Ok(order)
}

// ----------------------------------------------------------------------
// Kiểm đầu vào (hàm thuần).

pub(crate) fn is_manager(current: &CurrentUser) -> bool {
    current.role != STAFF
}

fn check_quantity(quantity: i32) -> AppResult<i32> {
    if (1..=99).contains(&quantity) {
        Ok(quantity)
    } else {
        Err(bad("Số lượng từ 1 đến 99."))
    }
}

/// Ghi chú tuỳ chọn ≤ `max` ký tự; rỗng → `None`.
fn optional_text(value: Option<&str>, max: usize, too_long: &'static str) -> AppResult<Option<String>> {
    validate::optional(value)
        .map(|v| validate::normalize_text(v, max, "", too_long))
        .transpose()
        .map_err(bad)
}

fn normalize_note(note: Option<&str>) -> AppResult<Option<String>> {
    optional_text(note, 100, "Ghi chú tối đa 100 ký tự.")
}

/// Lý do huỷ / giảm giá: ≤ 200 ký tự; `required` mà trống → 400.
pub(crate) fn normalize_reason(reason: Option<&str>, required: bool) -> AppResult<Option<String>> {
    let reason = optional_text(reason, 200, "Lý do tối đa 200 ký tự.")?;
    if required && reason.is_none() {
        return Err(bad("Cần nhập lý do."));
    }
    Ok(reason)
}

/// Kiểu đơn, bàn, kênh giao hàng hợp lệ với nhau (Q21, Q22).
fn check_order_kind(order_type: &str, has_table: bool, channel: Option<&str>) -> Result<(), &'static str> {
    match order_type {
        "dine_in" | "takeaway" | "delivery" => {}
        _ => return Err("Loại đơn không hợp lệ."),
    }
    if has_table && order_type != "dine_in" {
        return Err("Chỉ đơn tại chỗ mới chọn bàn.");
    }
    match (order_type, channel) {
        ("delivery", None) => Err("Đơn giao hàng cần chọn kênh."),
        ("delivery", Some("grab" | "shopeefood" | "be" | "other")) => Ok(()),
        ("delivery", Some(_)) => Err("Kênh giao hàng không hợp lệ."),
        (_, Some(_)) => Err("Chỉ đơn giao hàng mới có kênh."),
        _ => Ok(()),
    }
}

/// Một tuỳ chọn đang bán của món (nhóm đang dùng gắn với món, tuỳ chọn đang dùng).
#[derive(FromRow, Clone)]
struct OptionRow {
    group_id: Uuid,
    group_name: String,
    min_select: i32,
    max_select: i32,
    option_id: Uuid,
    option_name: String,
    price_delta: i64,
}

/// Kiểm tuỳ chọn đã chọn: thuộc món, không trùng, số lượng mỗi nhóm trong [min, max]. Trả bản chụp theo thứ tự
/// thực đơn. Nhóm không còn tuỳ chọn đang dùng không hiện ở thực đơn nên không bắt buộc.
fn pick_options(available: &[OptionRow], chosen: &[Uuid]) -> Result<Vec<LineOption>, String> {
    let chosen_set: HashSet<Uuid> = chosen.iter().copied().collect();
    if chosen_set.len() != chosen.len() {
        return Err("Tuỳ chọn bị chọn trùng.".to_owned());
    }
    if chosen.iter().any(|id| !available.iter().any(|o| o.option_id == *id)) {
        return Err("Tuỳ chọn không thuộc món này hoặc đã ngừng dùng.".to_owned());
    }
    let mut groups: Vec<&OptionRow> = Vec::new();
    for o in available {
        if !groups.iter().any(|g| g.group_id == o.group_id) {
            groups.push(o);
        }
    }
    for g in groups {
        let count = available
            .iter()
            .filter(|o| o.group_id == g.group_id && chosen_set.contains(&o.option_id))
            .count() as i32;
        if count < g.min_select || count > g.max_select {
            let rule = if g.min_select == g.max_select {
                format!("đúng {}", g.min_select)
            } else {
                format!("từ {} đến {}", g.min_select, g.max_select)
            };
            return Err(format!("Nhóm \"{}\" cần chọn {rule} tuỳ chọn.", g.group_name));
        }
    }
    Ok(available
        .iter()
        .filter(|o| chosen_set.contains(&o.option_id))
        .map(|o| LineOption {
            group_id: o.group_id,
            group_name: o.group_name.clone(),
            option_id: o.option_id,
            option_name: o.option_name.clone(),
            price_delta: o.price_delta,
        })
        .collect())
}

// ----------------------------------------------------------------------
// Tính giá từ thực đơn hiện tại.

/// Dòng món đã kiểm với thực đơn và đã tính đơn giá.
struct PricedLine {
    item_id: Uuid,
    variant_id: Uuid,
    station_id: Uuid,
    item_name: String,
    variant_name: String,
    options: Vec<LineOption>,
    unit_price: i64,
}

/// Món phải đang bán ở quán (không ngừng, không tắt, không hết hôm nay — Q17), size và tuỳ chọn thuộc món.
async fn price_line(
    tx: &mut Tx,
    shop_id: Uuid,
    item_id: Uuid,
    variant_id: Uuid,
    option_ids: &[Uuid],
) -> AppResult<PricedLine> {
    let item: Option<(String, bool, Uuid, bool, bool)> = sqlx::query_as(
        "SELECT i.name, i.active AND c.active, c.station_id, COALESCE(si.disabled, false), \
           COALESCE(si.sold_out_on = business_date(now()), false) \
         FROM menu_items i \
         JOIN menu_categories c ON c.id = i.category_id \
         LEFT JOIN shop_items si ON si.item_id = i.id AND si.shop_id = $2 \
         WHERE i.id = $1",
    )
    .bind(item_id)
    .bind(shop_id)
    .fetch_optional(&mut **tx)
    .await?;
    let (item_name, active, station_id, disabled, sold_out) =
        item.ok_or_else(|| bad("Món không có trong thực đơn."))?;
    if !active {
        return Err(bad(&format!("Món \"{item_name}\" đã ngừng bán.")));
    }
    if disabled {
        return Err(bad(&format!("Món \"{item_name}\" không bán ở quán này.")));
    }
    if sold_out {
        return Err(bad(&format!("Món \"{item_name}\" đã hết hôm nay.")));
    }

    let variant: Option<(String, i64, bool)> =
        sqlx::query_as("SELECT name, price, active FROM item_variants WHERE id = $1 AND item_id = $2")
            .bind(variant_id)
            .bind(item_id)
            .fetch_optional(&mut **tx)
            .await?;
    let (variant_name, price, variant_active) = variant.ok_or_else(|| bad("Size không thuộc món này."))?;
    if !variant_active {
        return Err(bad(&format!("Size \"{variant_name}\" đã ngừng bán.")));
    }

    let available: Vec<OptionRow> = sqlx::query_as(
        "SELECT g.id AS group_id, g.name AS group_name, g.min_select, g.max_select, \
           o.id AS option_id, o.name AS option_name, o.price_delta \
         FROM item_option_groups ig \
         JOIN option_groups g ON g.id = ig.group_id \
         JOIN options o ON o.group_id = g.id \
         WHERE ig.item_id = $1 AND g.active AND o.active \
         ORDER BY ig.sort_order, lower(g.name), g.id, o.sort_order, lower(o.name), o.id",
    )
    .bind(item_id)
    .fetch_all(&mut **tx)
    .await?;
    let options = pick_options(&available, option_ids).map_err(|e| bad(&e))?;
    let deltas: Vec<i64> = options.iter().map(|o| o.price_delta).collect();
    Ok(PricedLine {
        item_id,
        variant_id,
        station_id,
        item_name,
        variant_name,
        options,
        unit_price: pricing::unit_price(price, &deltas),
    })
}

/// Món gọi thêm. Các trường giá (`unitPrice`, `lineTotal`…) client gửi kèm bị bỏ qua.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineInput {
    item_id: Uuid,
    variant_id: Uuid,
    #[serde(default)]
    option_ids: Vec<Uuid>,
    quantity: Option<i32>,
    note: Option<String>,
}

async fn insert_lines(
    tx: &mut Tx,
    current: &CurrentUser,
    shop_id: Uuid,
    order_id: Uuid,
    lines: &[LineInput],
) -> AppResult<()> {
    if lines.len() > MAX_LINES_PER_CALL {
        return Err(bad("Gọi tối đa 50 món mỗi lần."));
    }
    for input in lines {
        let quantity = check_quantity(input.quantity.unwrap_or(1))?;
        let note = normalize_note(input.note.as_deref())?;
        let p = price_line(tx, shop_id, input.item_id, input.variant_id, &input.option_ids).await?;
        let amounts = pricing::line_amounts(p.unit_price, quantity, None);
        // `clock_timestamp()`: các món thêm cùng lúc giữ đúng thứ tự gửi lên.
        sqlx::query(
            "INSERT INTO order_lines (id, tenant_id, order_id, item_id, variant_id, station_id, item_name, \
               variant_name, options, unit_price, quantity, note, line_total, created_by, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, clock_timestamp())",
        )
        .bind(Uuid::new_v4())
        .bind(current.tenant_id)
        .bind(order_id)
        .bind(p.item_id)
        .bind(p.variant_id)
        .bind(p.station_id)
        .bind(&p.item_name)
        .bind(&p.variant_name)
        .bind(SqlJson(&p.options))
        .bind(p.unit_price)
        .bind(quantity)
        .bind(&note)
        .bind(amounts.line_total)
        .bind(current.id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Tính lại tổng đơn từ các dòng (thành tiền dòng đã tính lúc ghi), tăng `version`.
pub(crate) async fn recalc_order(tx: &mut Tx, order_id: Uuid) -> AppResult<()> {
    let lines: Vec<(i64, String)> = sqlx::query_as("SELECT line_total, status FROM order_lines WHERE order_id = $1")
        .bind(order_id)
        .fetch_all(&mut **tx)
        .await?;
    let (kind, value): (Option<String>, Option<i64>) =
        sqlx::query_as("SELECT discount_kind, discount_value FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_one(&mut **tx)
            .await?;
    let lines: Vec<(i64, bool)> = lines.into_iter().map(|(t, s)| (t, s == "void")).collect();
    let a = pricing::order_amounts(&lines, Discount::from_columns(kind.as_deref(), value));
    sqlx::query(
        "UPDATE orders SET subtotal = $2, discount_amount = $3, total = $4, version = version + 1, updated_at = now() \
         WHERE id = $1",
    )
    .bind(order_id)
    .bind(a.subtotal)
    .bind(a.discount_amount)
    .bind(a.total)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

// ----------------------------------------------------------------------
// Khoá đơn để sửa.

#[derive(FromRow)]
pub(crate) struct OrderHead {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub code: String,
    #[sqlx(rename = "type")]
    pub order_type: String,
    pub table_id: Option<Uuid>,
    pub status: String,
    pub version: i32,
    pub closed_at: Option<DateTime<Utc>>,
    pub total: i64,
    pub discount_kind: Option<String>,
    pub discount_value: Option<i64>,
}

impl OrderHead {
    /// Giảm giá cả đơn đang đặt.
    pub(crate) fn discount(&self) -> Option<Discount> {
        Discount::from_columns(self.discount_kind.as_deref(), self.discount_value)
    }
}

pub(crate) async fn head(tx: &mut Tx, id: Uuid, lock: bool) -> AppResult<OrderHead> {
    let lock = if lock { " FOR UPDATE" } else { "" };
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, shop_id, code, type, table_id, status, version, closed_at, total, discount_kind, discount_value \
         FROM orders WHERE id = $1{lock}"
    )))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound(NOT_FOUND.to_owned()))
}

/// Đơn phải đang mở và đúng `version` client đang xem; sai → 409.
pub(crate) fn check_open(order: &OrderHead, version: i32) -> AppResult<()> {
    if order.status != "open" {
        return Err(AppError::Conflict(CLOSED.to_owned()));
    }
    if order.version != version {
        return Err(AppError::Conflict(STALE.to_owned()));
    }
    Ok(())
}

/// Khoá đơn đang mở của quán người dùng được làm việc, kiểm `version`. Trả (đơn, tên quán).
pub(crate) async fn lock_open(
    tx: &mut Tx,
    current: &CurrentUser,
    id: Uuid,
    version: i32,
) -> AppResult<(OrderHead, String)> {
    let order = head(tx, id, true).await?;
    let shop_name = require_shop(tx, current, order.shop_id, ShopAccess::Work).await?;
    check_open(&order, version)?;
    Ok((order, shop_name))
}

#[derive(FromRow)]
struct LineHead {
    item_name: String,
    variant_name: String,
    item_id: Uuid,
    variant_id: Uuid,
    #[sqlx(json)]
    options: Vec<LineOption>,
    unit_price: i64,
    quantity: i32,
    note: Option<String>,
    discount_kind: Option<String>,
    discount_value: Option<i64>,
    status: String,
}

async fn line_head(tx: &mut Tx, order_id: Uuid, line_id: Uuid) -> AppResult<LineHead> {
    sqlx::query_as(
        "SELECT item_name, variant_name, item_id, variant_id, options, unit_price, quantity, note, discount_kind, \
           discount_value, status FROM order_lines WHERE id = $1 AND order_id = $2",
    )
    .bind(line_id)
    .bind(order_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound(LINE_NOT_FOUND.to_owned()))
}

/// Bàn thuộc quán và đang dùng.
async fn check_table(tx: &mut Tx, shop_id: Uuid, table_id: Uuid) -> AppResult<String> {
    let table: Option<(String, bool)> =
        sqlx::query_as("SELECT name, active FROM dining_tables WHERE id = $1 AND shop_id = $2")
            .bind(table_id)
            .bind(shop_id)
            .fetch_optional(&mut **tx)
            .await?;
    let (name, active) = table.ok_or_else(|| bad("Bàn không thuộc quán này."))?;
    if !active {
        return Err(bad("Bàn đã ngừng dùng."));
    }
    Ok(name)
}

/// Bàn để đặt đơn mới: quán phục vụ tại bàn, bàn thuộc quán và đang dùng.
pub(crate) async fn table_for_order(tx: &mut Tx, shop_id: Uuid, table_id: Uuid) -> AppResult<()> {
    let service_mode: String = sqlx::query_scalar("SELECT service_mode FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_one(&mut **tx)
        .await?;
    if service_mode == "counter" {
        return Err(bad("Quán đang bán tại quầy, không gọi món theo bàn."));
    }
    check_table(tx, shop_id, table_id).await?;
    Ok(())
}

pub(crate) struct NewOrder<'a> {
    pub shop_id: Uuid,
    pub order_type: &'a str,
    pub table_id: Option<Uuid>,
    pub channel: Option<&'a str>,
    pub channel_ref: Option<&'a str>,
    pub customer_note: Option<&'a str>,
    pub split_from: Option<Uuid>,
    /// `open`, hoặc `paid` cho đơn trả riêng (thanh toán ngay trong cùng transaction).
    pub status: &'static str,
}

/// Tạo đơn trống (`version` 0), cấp số theo ngày làm việc hiện tại (Q24). Bàn đang có đơn mở → 409. Gọi
/// `recalc_order` sau khi có món.
pub(crate) async fn insert_order(tx: &mut Tx, current: &CurrentUser, order: NewOrder<'_>) -> AppResult<Uuid> {
    let shop_code: String = sqlx::query_scalar("SELECT code FROM shops WHERE id = $1")
        .bind(order.shop_id)
        .fetch_one(&mut **tx)
        .await?;
    let (business_date, number): (NaiveDate, i32) = sqlx::query_as(
        "INSERT INTO order_counters (tenant_id, shop_id, business_date, last_no) \
         VALUES ($1, $2, business_date(now()), 1) \
         ON CONFLICT (tenant_id, shop_id, business_date) DO UPDATE SET last_no = order_counters.last_no + 1 \
         RETURNING business_date, last_no",
    )
    .bind(current.tenant_id)
    .bind(order.shop_id)
    .fetch_one(&mut **tx)
    .await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO orders (id, tenant_id, shop_id, business_date, number, code, type, table_id, channel, \
           channel_ref, customer_note, version, opened_by, split_from, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 0, $12, $13, $14)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(order.shop_id)
    .bind(business_date)
    .bind(number)
    .bind(pricing::order_code(&shop_code, business_date, number))
    .bind(order.order_type)
    .bind(order.table_id)
    .bind(order.channel)
    .bind(order.channel_ref)
    .bind(order.customer_note)
    .bind(current.id)
    .bind(order.split_from)
    .bind(order.status)
    .execute(&mut **tx)
    .await
    .map_err(unique_as(TABLE_BUSY))?;
    Ok(id)
}

pub(crate) fn order_entry(current: &CurrentUser, action: &'static str, order: &OrderHead, shop_name: &str) -> Entry {
    Entry::user(
        current,
        action,
        "order",
        order.id,
        format!("{} · {shop_name}", order.code),
    )
}

// ----------------------------------------------------------------------
// Handler.

#[derive(Deserialize)]
pub struct ListQuery {
    status: Option<String>,
}

/// Đơn đang mở của quán (Q32: mọi người ở quán), kèm món.
pub async fn list(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(query): Query<ListQuery>,
) -> AppResult<Json<Vec<OrderDto>>> {
    if query.status.as_deref().is_some_and(|s| s != "open") {
        return Err(bad("Chỉ xem được đơn đang mở (status=open)."));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let mut orders: Vec<OrderDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_ORDER} WHERE o.shop_id = $1 AND o.status = 'open' ORDER BY o.created_at, o.id"
    )))
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    attach_details(&mut tx, &mut orders).await?;
    tx.commit().await?;
    Ok(Json(orders))
}

/// Đơn đang mở: mọi người ở quán. Đơn đã đóng (Q32): Quản lý trở lên; Nhân viên chỉ đơn đóng trong ca đang mở.
pub async fn get_order(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let order = head(&mut tx, id, false).await?;
    require_shop(&mut tx, &current, order.shop_id, ShopAccess::Work).await?;
    crate::routes::payments::check_can_view(&mut tx, &current, &order).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOrderInput {
    #[serde(rename = "type")]
    order_type: String,
    table_id: Option<Uuid>,
    channel: Option<String>,
    channel_ref: Option<String>,
    customer_note: Option<String>,
    #[serde(default)]
    lines: Vec<LineInput>,
}

/// Tạo đơn, cấp số theo ngày làm việc (Q24), có thể gọi món luôn.
pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<CreateOrderInput>,
) -> AppResult<Json<OrderDto>> {
    let channel = validate::optional(body.channel.as_deref());
    check_order_kind(&body.order_type, body.table_id.is_some(), channel).map_err(bad)?;
    let channel_ref = optional_text(body.channel_ref.as_deref(), 50, "Mã đơn của kênh tối đa 50 ký tự.")?;
    if channel_ref.is_some() && channel.is_none() {
        return Err(bad("Chỉ đơn giao hàng mới có mã đơn của kênh."));
    }
    let customer_note = optional_text(body.customer_note.as_deref(), 100, "Tên / SĐT khách tối đa 100 ký tự.")?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    if let Some(table_id) = body.table_id {
        table_for_order(&mut tx, shop_id, table_id).await?;
    }
    let id = insert_order(
        &mut tx,
        &current,
        NewOrder {
            shop_id,
            order_type: &body.order_type,
            table_id: body.table_id,
            channel,
            channel_ref: channel_ref.as_deref(),
            customer_note: customer_note.as_deref(),
            split_from: None,
            status: "open",
        },
    )
    .await?;
    insert_lines(&mut tx, &current, shop_id, id, &body.lines).await?;
    recalc_order(&mut tx, id).await?;
    let order = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(order))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddLinesInput {
    version: i32,
    lines: Vec<LineInput>,
}

pub async fn add_lines(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<AddLinesInput>,
) -> AppResult<Json<OrderDto>> {
    if body.lines.is_empty() {
        return Err(bad("Chưa chọn món."));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, _) = lock_open(&mut tx, &current, id, body.version).await?;
    insert_lines(&mut tx, &current, order.shop_id, id, &body.lines).await?;
    recalc_order(&mut tx, id).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// Sửa món chưa gửi. Trường thiếu giữ nguyên; `note` rỗng là xoá. Đổi size / tuỳ chọn thì tính lại giá từ thực đơn
/// hiện tại (món phải còn bán).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateLineInput {
    version: i32,
    quantity: Option<i32>,
    note: Option<String>,
    variant_id: Option<Uuid>,
    option_ids: Option<Vec<Uuid>>,
}

pub async fn update_line(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((id, line_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<UpdateLineInput>,
) -> AppResult<Json<OrderDto>> {
    let quantity = body.quantity.map(check_quantity).transpose()?;
    let note = body.note.as_deref().map(|n| normalize_note(Some(n))).transpose()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, _) = lock_open(&mut tx, &current, id, body.version).await?;
    let line = line_head(&mut tx, id, line_id).await?;
    if line.status != "new" {
        return Err(bad("Chỉ sửa được món chưa gửi bếp."));
    }

    let (variant_name, variant_id, options, unit_price) = if body.variant_id.is_some() || body.option_ids.is_some() {
        let variant_id = body.variant_id.unwrap_or(line.variant_id);
        let option_ids = body
            .option_ids
            .clone()
            .unwrap_or_else(|| line.options.iter().map(|o| o.option_id).collect());
        let p = price_line(&mut tx, order.shop_id, line.item_id, variant_id, &option_ids).await?;
        (p.variant_name, p.variant_id, p.options, p.unit_price)
    } else {
        (line.variant_name, line.variant_id, line.options, line.unit_price)
    };
    let quantity = quantity.unwrap_or(line.quantity);
    let note = note.unwrap_or(line.note);
    let discount = Discount::from_columns(line.discount_kind.as_deref(), line.discount_value);
    let amounts = pricing::line_amounts(unit_price, quantity, discount);
    sqlx::query(
        "UPDATE order_lines SET variant_id = $2, variant_name = $3, options = $4, unit_price = $5, quantity = $6, \
           note = $7, discount_amount = $8, line_total = $9, updated_at = now() WHERE id = $1",
    )
    .bind(line_id)
    .bind(variant_id)
    .bind(&variant_name)
    .bind(SqlJson(&options))
    .bind(unit_price)
    .bind(quantity)
    .bind(&note)
    .bind(amounts.discount_amount)
    .bind(amounts.line_total)
    .execute(&mut *tx)
    .await?;
    recalc_order(&mut tx, id).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
pub struct VersionQuery {
    version: i32,
}

/// Xoá món chưa gửi (Q25: ai cũng xoá được). `DELETE …?version=`.
pub async fn delete_line(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((id, line_id)): Path<(Uuid, Uuid)>,
    Query(query): Query<VersionQuery>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    lock_open(&mut tx, &current, id, query.version).await?;
    let line = line_head(&mut tx, id, line_id).await?;
    if line.status != "new" {
        return Err(bad("Món đã gửi bếp: dùng huỷ món (cần Quản lý) thay vì xoá."));
    }
    sqlx::query("DELETE FROM order_lines WHERE id = $1")
        .bind(line_id)
        .execute(&mut *tx)
        .await?;
    recalc_order(&mut tx, id).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
pub struct VersionInput {
    version: i32,
}

/// Gửi mọi món `new` tới trạm của món.
pub async fn send(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<VersionInput>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    lock_open(&mut tx, &current, id, body.version).await?;
    let sent = sqlx::query(
        "UPDATE order_lines SET status = 'sent', sent_at = now(), updated_at = now() \
         WHERE order_id = $1 AND status = 'new'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if sent == 0 {
        return Err(bad("Không có món mới để gửi."));
    }
    recalc_order(&mut tx, id).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoidLineInput {
    version: i32,
    reason: Option<String>,
    /// Số lượng huỷ (mặc định cả dòng). Huỷ một phần tách thành dòng `void` riêng.
    quantity: Option<i32>,
}

/// Huỷ món đã gửi / đã xong, kể cả giảm số lượng (Q25): Quản lý trở lên, bắt buộc lý do.
pub async fn void_line(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((id, line_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<VoidLineInput>,
) -> AppResult<Json<OrderDto>> {
    let reason = normalize_reason(body.reason.as_deref(), true)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name) = lock_open(&mut tx, &current, id, body.version).await?;
    let line = line_head(&mut tx, id, line_id).await?;
    match line.status.as_str() {
        "new" => return Err(bad("Món chưa gửi bếp: xoá món thay vì huỷ.")),
        "void" => return Err(bad("Món đã huỷ.")),
        _ => {}
    }
    if !is_manager(&current) {
        return Err(AppError::Forbidden);
    }
    let quantity = body.quantity.unwrap_or(line.quantity);
    if quantity < 1 || quantity > line.quantity {
        return Err(bad("Số lượng huỷ không hợp lệ."));
    }

    if quantity == line.quantity {
        sqlx::query(
            "UPDATE order_lines SET status = 'void', void_reason = $2, voided_by = $3, voided_at = now(), \
               updated_at = now() WHERE id = $1",
        )
        .bind(line_id)
        .bind(&reason)
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    } else {
        // Phần huỷ thành dòng `void` riêng (giữ giờ gửi để bếp biết), phần còn lại giữ nguyên trạng thái.
        sqlx::query(
            "INSERT INTO order_lines (id, tenant_id, order_id, item_id, variant_id, station_id, item_name, \
               variant_name, options, unit_price, quantity, note, line_total, status, sent_at, done_at, void_reason, \
               voided_by, voided_at, created_by, created_at) \
             SELECT $2, tenant_id, order_id, item_id, variant_id, station_id, item_name, variant_name, options, \
               unit_price, $3, note, unit_price * $3, 'void', sent_at, done_at, $4, $5, now(), created_by, clock_timestamp() \
             FROM order_lines WHERE id = $1",
        )
        .bind(line_id)
        .bind(Uuid::new_v4())
        .bind(quantity)
        .bind(&reason)
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
        let remaining = line.quantity - quantity;
        let discount = Discount::from_columns(line.discount_kind.as_deref(), line.discount_value);
        let amounts = pricing::line_amounts(line.unit_price, remaining, discount);
        sqlx::query(
            "UPDATE order_lines SET quantity = $2, discount_amount = $3, line_total = $4, updated_at = now() \
             WHERE id = $1",
        )
        .bind(line_id)
        .bind(remaining)
        .bind(amounts.discount_amount)
        .bind(amounts.line_total)
        .execute(&mut *tx)
        .await?;
    }
    recalc_order(&mut tx, id).await?;
    let entry = order_entry(&current, "order.line_void", &order, &shop_name).changes(json!({
        "lineId": line_id,
        "item": format!("{} ({})", line.item_name, line.variant_name),
        "status": line.status,
        "quantity": { "from": line.quantity, "to": line.quantity - quantity },
        "reason": reason,
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscountInput {
    version: i32,
    /// Có: giảm dòng này; không: giảm cả đơn.
    line_id: Option<Uuid>,
    /// `percent` | `amount`; `null` bỏ giảm giá.
    kind: Option<String>,
    value: Option<i64>,
    reason: Option<String>,
}

/// Giảm giá dòng / cả đơn (Q26): Quản lý trở lên; đặt giảm bắt buộc lý do, gửi lại là thay mức cũ.
pub async fn discount(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DiscountInput>,
) -> AppResult<Json<OrderDto>> {
    let discount = match body.kind.as_deref() {
        Some(kind) => {
            let value = body.value.ok_or_else(|| bad("Thiếu mức giảm."))?;
            Some(Discount::parse(kind, value).map_err(bad)?)
        }
        None => None,
    };
    let reason = normalize_reason(body.reason.as_deref(), discount.is_some())?;
    let (kind, value) = match discount {
        Some(Discount::Percent(p)) => (Some("percent"), Some(p)),
        Some(Discount::Amount(a)) => (Some("amount"), Some(a)),
        None => (None, None),
    };

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name) = lock_open(&mut tx, &current, id, body.version).await?;
    if !is_manager(&current) {
        return Err(AppError::Forbidden);
    }
    let (target, before) = match body.line_id {
        Some(line_id) => {
            let line = line_head(&mut tx, id, line_id).await?;
            if line.status == "void" {
                return Err(bad("Món đã huỷ, không giảm giá được."));
            }
            let amounts = pricing::line_amounts(line.unit_price, line.quantity, discount);
            sqlx::query(
                "UPDATE order_lines SET discount_kind = $2, discount_value = $3, discount_reason = $4, \
                   discount_amount = $5, line_total = $6, updated_at = now() WHERE id = $1",
            )
            .bind(line_id)
            .bind(kind)
            .bind(value)
            .bind(&reason)
            .bind(amounts.discount_amount)
            .bind(amounts.line_total)
            .execute(&mut *tx)
            .await?;
            (
                json!({ "lineId": line_id, "item": format!("{} ({})", line.item_name, line.variant_name) }),
                json!({ "kind": line.discount_kind, "value": line.discount_value }),
            )
        }
        None => {
            let (old_kind, old_value): (Option<String>, Option<i64>) =
                sqlx::query_as("SELECT discount_kind, discount_value FROM orders WHERE id = $1")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            sqlx::query(
                "UPDATE orders SET discount_kind = $2, discount_value = $3, discount_reason = $4 WHERE id = $1",
            )
            .bind(id)
            .bind(kind)
            .bind(value)
            .bind(&reason)
            .execute(&mut *tx)
            .await?;
            (json!("order"), json!({ "kind": old_kind, "value": old_value }))
        }
    };
    recalc_order(&mut tx, id).await?;
    let entry = order_entry(&current, "order.discount", &order, &shop_name).changes(json!({
        "target": target,
        "discount": { "from": before, "to": { "kind": kind, "value": value } },
        "reason": reason,
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveInput {
    version: i32,
    table_id: Uuid,
}

/// Chuyển đơn tại chỗ sang bàn trống cùng quán (Q22).
pub async fn move_table(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<MoveInput>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name) = lock_open(&mut tx, &current, id, body.version).await?;
    if order.order_type != "dine_in" {
        return Err(bad("Chỉ đơn tại chỗ mới chuyển bàn."));
    }
    if order.table_id == Some(body.table_id) {
        return Err(bad("Đơn đang ở bàn này."));
    }
    let to_name = check_table(&mut tx, order.shop_id, body.table_id).await?;
    let from_name: Option<String> = match order.table_id {
        Some(t) => {
            sqlx::query_scalar("SELECT name FROM dining_tables WHERE id = $1")
                .bind(t)
                .fetch_optional(&mut *tx)
                .await?
        }
        None => None,
    };
    sqlx::query("UPDATE orders SET table_id = $2 WHERE id = $1")
        .bind(id)
        .bind(body.table_id)
        .execute(&mut *tx)
        .await
        .map_err(unique_as(TABLE_BUSY))?;
    recalc_order(&mut tx, id).await?;
    let entry = order_entry(&current, "order.move", &order, &shop_name).changes(json!({
        "tableId": { "from": order.table_id, "to": body.table_id },
        "tableName": { "from": from_name, "to": to_name },
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelInput {
    version: i32,
    reason: Option<String>,
}

/// Huỷ đơn chưa trả (Q25): chưa có món đã gửi → ai cũng huỷ; có → Quản lý trở lên, bắt buộc lý do.
/// Dòng món giữ nguyên trạng thái (màn bếp chỉ lấy món của đơn chưa huỷ).
pub async fn cancel(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<CancelInput>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name) = lock_open(&mut tx, &current, id, body.version).await?;
    let has_sent: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM order_lines WHERE order_id = $1 AND status IN ('sent', 'done'))",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if has_sent && !is_manager(&current) {
        return Err(AppError::Forbidden);
    }
    let reason = normalize_reason(body.reason.as_deref(), has_sent)?;
    let total: i64 = sqlx::query_scalar(
        "UPDATE orders SET status = 'cancelled', cancel_reason = $2, closed_by = $3, closed_at = now(), \
           version = version + 1, updated_at = now() WHERE id = $1 RETURNING total",
    )
    .bind(id)
    .bind(&reason)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    let entry = order_entry(&current, "order.cancel", &order, &shop_name).changes(json!({
        "status": { "from": "open", "to": "cancelled" },
        "total": total,
        "hadSentLines": has_sent,
        "reason": reason,
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomerInput {
    version: i32,
    customer_note: Option<String>,
}

/// Sửa tên / SĐT khách của đơn đang mở (Q31): mọi người ở quán; `null` / chuỗi rỗng là xoá.
/// Không ghi nhật ký (giống lúc tạo đơn).
pub async fn update_customer(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<CustomerInput>,
) -> AppResult<Json<OrderDto>> {
    let customer_note = optional_text(body.customer_note.as_deref(), 100, "Tên / SĐT khách tối đa 100 ký tự.")?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    lock_open(&mut tx, &current, id, body.version).await?;
    sqlx::query("UPDATE orders SET customer_note = $2, version = version + 1, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&customer_note)
        .execute(&mut *tx)
        .await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(group: u128, min: i32, max: i32, option: u128, delta: i64) -> OptionRow {
        OptionRow {
            group_id: Uuid::from_u128(group),
            group_name: format!("G{group}"),
            min_select: min,
            max_select: max,
            option_id: Uuid::from_u128(option),
            option_name: format!("O{option}"),
            price_delta: delta,
        }
    }

    #[test]
    fn pick_options_checks_groups() {
        // Nhóm 1: đúng 1 (đường); nhóm 2: 0–2 (topping).
        let menu = vec![
            opt(1, 1, 1, 11, 0),
            opt(1, 1, 1, 12, 0),
            opt(2, 0, 2, 21, 5_000),
            opt(2, 0, 2, 22, 7_000),
            opt(2, 0, 2, 23, 3_000),
        ];
        let id = Uuid::from_u128;
        let picked = pick_options(&menu, &[id(22), id(12)]).unwrap();
        // Thứ tự theo thực đơn, không theo thứ tự gửi lên.
        assert_eq!(
            picked.iter().map(|o| o.option_id).collect::<Vec<_>>(),
            vec![id(12), id(22)]
        );
        assert_eq!(picked[1].price_delta, 7_000);
        // Thiếu nhóm bắt buộc, vượt max, trùng, lạ.
        assert!(pick_options(&menu, &[]).unwrap_err().contains("đúng 1"));
        assert!(pick_options(&menu, &[id(11), id(12)]).is_err());
        assert!(pick_options(&menu, &[id(11), id(21), id(22), id(23)])
            .unwrap_err()
            .contains("từ 0 đến 2"));
        assert!(pick_options(&menu, &[id(11), id(11)]).unwrap_err().contains("trùng"));
        assert!(pick_options(&menu, &[id(11), id(99)])
            .unwrap_err()
            .contains("không thuộc"));
        // Món không có tuỳ chọn.
        assert_eq!(pick_options(&[], &[]).unwrap(), vec![]);
        assert!(pick_options(&[], &[id(11)]).is_err());
    }

    #[test]
    fn order_kind_rules() {
        assert!(check_order_kind("dine_in", true, None).is_ok());
        assert!(check_order_kind("dine_in", false, None).is_ok());
        assert!(check_order_kind("takeaway", false, None).is_ok());
        assert!(check_order_kind("takeaway", true, None).is_err());
        assert!(check_order_kind("delivery", false, Some("grab")).is_ok());
        assert!(check_order_kind("delivery", false, None).is_err());
        assert!(check_order_kind("delivery", false, Some("uber")).is_err());
        assert!(check_order_kind("takeaway", false, Some("grab")).is_err());
        assert!(check_order_kind("eat", false, None).is_err());
    }
}
