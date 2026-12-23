//! Gộp bàn, tách / chuyển món, trả riêng một phần (docs/plans/orders-2b.md, việc T1).
//!
//! - Mọi người ở quán làm được (Q2), có ghi nhật ký; các thao tác này không làm giảm tổng tiền.
//! - Hai đơn luôn khoá theo thứ tự `id` (tránh khoá chéo), kiểm quyền quán, trạng thái và `version` cả hai.
//! - Món chuyển đi giữ nguyên bản chụp giá, trạng thái bếp, giờ gửi / xong, người gọi: không tính lại giá, không gửi
//!   bếp lại. Dòng đã huỷ ở lại đơn gốc.
//! - `plan_split` chỉ tính, không ghi: dùng chung cho xem trước, tách, trả riêng (và trả lại món, T2).
use crate::audit;
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::pricing::{self, Discount, OrderAmounts};
use crate::routes::orders::{
    check_open, fetch_order, head, insert_order, lock_open, order_entry, recalc_order, table_for_order, NewOrder,
    OrderDto, OrderHead, CLOSED, LINE_NOT_FOUND, NOT_FOUND, STALE,
};
use crate::routes::payments::{self, PayLine};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::validate::bad;
use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use std::collections::HashMap;
use uuid::Uuid;

const DINE_IN_ONLY: &str = "Chỉ gộp / chuyển món giữa các đơn tại chỗ.";
const RETURN_ALL: &str = "Khách trả lại hết món: dùng huỷ hoá đơn thay vì trả lại món.";
const HAS_DISCOUNT: &str = "Đơn đang giảm giá cả đơn: bỏ giảm giá trước, Quản lý đặt lại sau khi gộp / chuyển món.";

// ----------------------------------------------------------------------
// Tính phần tách (hàm thuần).

/// Món được chọn và số lượng tách.
#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LinePick {
    pub line_id: Uuid,
    pub quantity: i32,
}

#[derive(FromRow, Clone, Debug)]
pub(crate) struct SplitLine {
    pub id: Uuid,
    pub item_name: String,
    pub variant_name: String,
    pub unit_price: i64,
    pub quantity: i32,
    pub discount_kind: Option<String>,
    pub discount_value: Option<i64>,
    pub line_total: i64,
    pub status: String,
}

/// Một dòng của phần tách.
#[derive(Debug)]
pub(crate) struct PlannedLine {
    pub line_id: Uuid,
    pub quantity: i32,
    /// Số lượng của dòng trước khi tách.
    pub of: i32,
    /// `None`: lấy cả dòng (giữ nguyên dòng). `Some((phần tách, phần còn lại))`: chia dòng.
    pub parts: Option<(pricing::LinePart, pricing::LinePart)>,
}

#[derive(Debug)]
pub(crate) struct SplitPlan {
    pub lines: Vec<PlannedLine>,
    /// Món tách dạng chữ để ghi nhật ký: "2 × Trà sữa (M), 1 × …".
    pub items: String,
    pub taken: OrderAmounts,
    pub taken_discount: Option<Discount>,
    pub rest: OrderAmounts,
    pub rest_discount: Option<Discount>,
}

/// Tính tiền hai phần khi tách `picks` khỏi đơn có `lines` và giảm giá cả đơn `discount` (`docs/plans/orders-2b.md`
/// mục 3). Chưa chọn món, chọn trùng, món đã huỷ, số lượng sai, tách hết đơn → 400; món không thuộc đơn → 404.
pub(crate) fn plan_split(lines: &[SplitLine], picks: &[LinePick], discount: Option<Discount>) -> AppResult<SplitPlan> {
    if picks.is_empty() {
        return Err(bad("Chưa chọn món."));
    }
    let mut chosen: HashMap<Uuid, i32> = HashMap::new();
    for p in picks {
        if chosen.insert(p.line_id, p.quantity).is_some() {
            return Err(bad("Món bị chọn trùng."));
        }
        if !lines.iter().any(|l| l.id == p.line_id) {
            return Err(AppError::NotFound(LINE_NOT_FOUND.to_owned()));
        }
    }
    let mut planned = Vec::with_capacity(picks.len());
    let mut items = Vec::with_capacity(picks.len());
    let (mut before, mut taken, mut rest) = (Vec::new(), Vec::new(), Vec::new());
    for l in lines {
        let void = l.status == "void";
        if !void {
            before.push((l.line_total, false));
        }
        let Some(&quantity) = chosen.get(&l.id) else {
            if !void {
                rest.push((l.line_total, false));
            }
            continue;
        };
        let name = format!("{} ({})", l.item_name, l.variant_name);
        if void {
            return Err(bad(&format!("Món \"{name}\" đã huỷ.")));
        }
        if quantity < 1 || quantity > l.quantity {
            return Err(bad(&format!(
                "Số lượng tách của \"{name}\" phải từ 1 đến {}.",
                l.quantity
            )));
        }
        let parts = if quantity == l.quantity {
            taken.push((l.line_total, false));
            None
        } else {
            let line_discount = Discount::from_columns(l.discount_kind.as_deref(), l.discount_value);
            let (a, b) = pricing::split_line(l.unit_price, l.quantity, quantity, line_discount);
            taken.push((a.amounts.line_total, false));
            rest.push((b.amounts.line_total, false));
            Some((a, b))
        };
        items.push(format!("{quantity} × {name}"));
        planned.push(PlannedLine {
            line_id: l.id,
            quantity,
            of: l.quantity,
            parts,
        });
    }
    if rest.is_empty() {
        return Err(bad("Đơn phải còn lại ít nhất một món."));
    }
    let before = pricing::order_amounts(&before, discount);
    let taken_subtotal = pricing::order_amounts(&taken, None).subtotal;
    let (taken_discount, mut rest_discount) = pricing::split_order_discount(discount, before.subtotal, taken_subtotal);
    let mut rest_amounts = pricing::order_amounts(&rest, rest_discount);
    // Giảm dòng theo % làm tròn ở từng phần nên hai phần có thể cộng lại nhiều hơn dòng cũ 1 đ. Khi đó đơn giảm giá theo
    // số tiền có thể còn lại nhiều hơn tổng cũ: tăng giảm giá để tiền hoàn khi trả lại món không bao giờ âm.
    let over = rest_amounts.total - before.total;
    if over > 0 {
        rest_discount = Some(Discount::Amount(rest_amounts.discount_amount + over));
        rest_amounts = pricing::order_amounts(&rest, rest_discount);
    }
    Ok(SplitPlan {
        lines: planned,
        items: items.join(", "),
        taken: pricing::order_amounts(&taken, taken_discount),
        taken_discount,
        rest: rest_amounts,
        rest_discount,
    })
}

/// Đọc món của đơn rồi tính phần tách. Muốn ghi thì gọi sau khi đã khoá đơn.
pub(crate) async fn plan_for_order(tx: &mut Tx, order: &OrderHead, picks: &[LinePick]) -> AppResult<SplitPlan> {
    let lines: Vec<SplitLine> = sqlx::query_as(
        "SELECT id, item_name, variant_name, unit_price, quantity, discount_kind, discount_value, \
           line_total, status FROM order_lines WHERE order_id = $1 ORDER BY created_at, id",
    )
    .bind(order.id)
    .fetch_all(&mut **tx)
    .await?;
    // Đơn đã trả: phần tách là món khách trả lại (Q16).
    let returns_all =
        |l: &SplitLine| l.status == "void" || picks.iter().any(|p| p.line_id == l.id && p.quantity == l.quantity);
    if order.status == "paid" && !picks.is_empty() && lines.iter().all(returns_all) {
        return Err(bad(RETURN_ALL));
    }
    plan_split(&lines, picks, order.discount())
}

// ----------------------------------------------------------------------
// Ghi phần tách.

/// Chuyển một dòng của phần tách sang đơn `to`; trả id dòng ở đó (dòng tách một phần có id mới). Không tính lại đơn.
/// `to` có thể chính là đơn gốc: khi đó chỉ chia dòng (dùng cho trả lại món, T2).
pub(crate) async fn move_line(tx: &mut Tx, line: &PlannedLine, to: Uuid) -> AppResult<Uuid> {
    let Some((taken, rest)) = &line.parts else {
        sqlx::query("UPDATE order_lines SET order_id = $2, updated_at = now() WHERE id = $1")
            .bind(line.line_id)
            .bind(to)
            .execute(&mut **tx)
            .await?;
        return Ok(line.line_id);
    };
    let id = Uuid::new_v4();
    let (kind, value) = pricing::discount_columns(taken.discount);
    sqlx::query(
        "INSERT INTO order_lines (id, tenant_id, order_id, item_id, variant_id, station_id, item_name, variant_name, \
           options, unit_price, quantity, note, discount_kind, discount_value, discount_reason, discount_amount, \
           line_total, status, sent_at, done_at, created_by, created_at) \
         SELECT $2, tenant_id, $3, item_id, variant_id, station_id, item_name, variant_name, options, unit_price, $4, \
           note, $5, $6, CASE WHEN $5::text IS NULL THEN NULL ELSE discount_reason END, $7, $8, status, sent_at, \
           done_at, created_by, created_at \
         FROM order_lines WHERE id = $1",
    )
    .bind(line.line_id)
    .bind(id)
    .bind(to)
    .bind(line.quantity)
    .bind(kind)
    .bind(value)
    .bind(taken.amounts.discount_amount)
    .bind(taken.amounts.line_total)
    .execute(&mut **tx)
    .await?;
    let (kind, value) = pricing::discount_columns(rest.discount);
    sqlx::query(
        "UPDATE order_lines SET quantity = quantity - $2, discount_kind = $3, discount_value = $4, \
           discount_reason = CASE WHEN $3::text IS NULL THEN NULL ELSE discount_reason END, discount_amount = $5, \
           line_total = $6, updated_at = now() WHERE id = $1",
    )
    .bind(line.line_id)
    .bind(line.quantity)
    .bind(kind)
    .bind(value)
    .bind(rest.amounts.discount_amount)
    .bind(rest.amounts.line_total)
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

/// Đặt lại giảm giá cả đơn sau khi chia, giữ lý do (bỏ giảm thì xoá lý do). Gọi `recalc_order` sau đó.
pub(crate) async fn set_order_discount(tx: &mut Tx, order_id: Uuid, discount: Option<Discount>) -> AppResult<()> {
    let (kind, value) = pricing::discount_columns(discount);
    sqlx::query(
        "UPDATE orders SET discount_kind = $2, discount_value = $3, \
           discount_reason = CASE WHEN $2::text IS NULL THEN NULL ELSE discount_reason END WHERE id = $1",
    )
    .bind(order_id)
    .bind(kind)
    .bind(value)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Tạo đơn mới từ phần tách của `from` (đã khoá) rồi tính lại cả hai. `status = "paid"`: đơn trả riêng, không bao giờ
/// ở trạng thái mở nên không vướng "một đơn mở mỗi bàn"; gọi `payments::settle` ngay trong cùng transaction.
async fn split_to_new(
    tx: &mut Tx,
    current: &CurrentUser,
    from: &OrderHead,
    plan: &SplitPlan,
    table_id: Option<Uuid>,
    status: &'static str,
) -> AppResult<Uuid> {
    let (channel, channel_ref, customer_note): (Option<String>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT channel, channel_ref, customer_note FROM orders WHERE id = $1")
            .bind(from.id)
            .fetch_one(&mut **tx)
            .await?;
    let to = insert_order(
        tx,
        current,
        NewOrder {
            shop_id: from.shop_id,
            order_type: &from.order_type,
            table_id,
            channel: channel.as_deref(),
            channel_ref: channel_ref.as_deref(),
            customer_note: customer_note.as_deref(),
            split_from: Some(from.id),
            status,
        },
    )
    .await?;
    for line in &plan.lines {
        move_line(tx, line, to).await?;
    }
    sqlx::query("UPDATE orders SET discount_reason = (SELECT discount_reason FROM orders WHERE id = $2) WHERE id = $1")
        .bind(to)
        .bind(from.id)
        .execute(&mut **tx)
        .await?;
    set_order_discount(tx, to, plan.taken_discount).await?;
    set_order_discount(tx, from.id, plan.rest_discount).await?;
    recalc_order(tx, from.id).await?;
    recalc_order(tx, to).await?;
    Ok(to)
}

// ----------------------------------------------------------------------
// Khoá hai đơn.

/// Khoá hai đơn đang mở theo thứ tự `id`, kiểm quyền, trạng thái, `version` cả hai; phải cùng quán (khác quán → 404),
/// cùng là đơn tại chỗ (Q4) và không đơn nào giảm giá cả đơn (Q5). Trả (đơn `a`, đơn `b`, tên quán).
async fn lock_pair(
    tx: &mut Tx,
    current: &CurrentUser,
    a: (Uuid, i32),
    b: (Uuid, i32),
) -> AppResult<(OrderHead, OrderHead, String)> {
    if a.0 == b.0 {
        return Err(bad("Chọn hai đơn khác nhau."));
    }
    let (order_a, order_b) = if a.0 < b.0 {
        let first = head(tx, a.0, true).await?;
        (first, head(tx, b.0, true).await?)
    } else {
        let first = head(tx, b.0, true).await?;
        (head(tx, a.0, true).await?, first)
    };
    let shop_name = require_shop(tx, current, order_a.shop_id, ShopAccess::Work).await?;
    if order_b.shop_id != order_a.shop_id {
        return Err(AppError::NotFound(NOT_FOUND.to_owned()));
    }
    check_open(&order_a, a.1)?;
    check_open(&order_b, b.1)?;
    if order_a.order_type != "dine_in" || order_b.order_type != "dine_in" {
        return Err(bad(DINE_IN_ONLY));
    }
    if order_a.discount().is_some() || order_b.discount().is_some() {
        return Err(bad(HAS_DISCOUNT));
    }
    Ok((order_a, order_b, shop_name))
}

/// (tên bàn, tổng tiền) của đơn, để ghi nhật ký.
async fn table_and_total(tx: &mut Tx, order_id: Uuid) -> AppResult<(Option<String>, i64)> {
    Ok(sqlx::query_as(
        "SELECT t.name, o.total FROM orders o LEFT JOIN dining_tables t ON t.id = o.table_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await?)
}

// ----------------------------------------------------------------------
// Handler.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeInput {
    version: i32,
    from_order_id: Uuid,
    from_version: i32,
}

/// Gộp đơn `fromOrderId` vào đơn này: món chưa huỷ chuyển sang, đơn kia thành `merged` 0 đ, bàn của nó trống (Q3).
/// Trả đơn đích.
pub async fn merge(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<MergeInput>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, from, shop_name) = lock_pair(
        &mut tx,
        &current,
        (id, body.version),
        (body.from_order_id, body.from_version),
    )
    .await?;
    let (to_table, to_total) = table_and_total(&mut tx, id).await?;
    let (from_table, from_total) = table_and_total(&mut tx, from.id).await?;
    let items: Option<String> = sqlx::query_scalar(
        "SELECT string_agg(quantity || ' × ' || item_name || ' (' || variant_name || ')', ', ' \
           ORDER BY created_at, id) FROM order_lines WHERE order_id = $1 AND status <> 'void'",
    )
    .bind(from.id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE order_lines SET order_id = $2, updated_at = now() WHERE order_id = $1 AND status <> 'void'")
        .bind(from.id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    // Tên / SĐT khách của đơn gộp chỉ lấy khi đơn đích chưa có.
    sqlx::query(
        "UPDATE orders SET customer_note = COALESCE(customer_note, (SELECT customer_note FROM orders WHERE id = $2)) \
         WHERE id = $1",
    )
    .bind(id)
    .bind(from.id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE orders SET status = 'merged', merged_into = $2, subtotal = 0, discount_amount = 0, total = 0, \
           closed_by = $3, closed_at = now(), version = version + 1, updated_at = now() WHERE id = $1",
    )
    .bind(from.id)
    .bind(id)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    recalc_order(&mut tx, id).await?;
    let dto = fetch_order(&mut tx, id).await?;
    let entry = order_entry(&current, "order.merge", &order, &shop_name).changes(json!({
        "fromCode": from.code,
        "toCode": order.code,
        "fromTable": from_table,
        "toTable": to_table,
        "items": items,
        "amount": from_total,
        "total": { "from": to_total, "to": dto.total },
    }));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitInput {
    version: i32,
    lines: Vec<LinePick>,
    /// Bàn trống: tạo đơn mới ở bàn này.
    table_id: Option<Uuid>,
    /// Hoặc đơn đang mở nhận món, kèm `version` của nó.
    to_order_id: Option<Uuid>,
    to_version: Option<i32>,
}

/// Tách / chuyển món sang bàn trống (đơn mới, chia giảm giá cả đơn theo mục 3) hoặc sang đơn đang mở (Q5, Q6).
/// Trả đơn gốc sau khi tách.
pub async fn split(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<SplitInput>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name, plan, to_id) = match (body.table_id, body.to_order_id) {
        (Some(table_id), None) => {
            let (order, shop_name) = lock_open(&mut tx, &current, id, body.version).await?;
            if order.order_type != "dine_in" {
                return Err(bad(DINE_IN_ONLY));
            }
            let plan = plan_for_order(&mut tx, &order, &body.lines).await?;
            table_for_order(&mut tx, order.shop_id, table_id).await?;
            let to = split_to_new(&mut tx, &current, &order, &plan, Some(table_id), "open").await?;
            (order, shop_name, plan, to)
        }
        (None, Some(to)) => {
            let to_version = body
                .to_version
                .ok_or_else(|| bad("Thiếu toVersion của đơn nhận món."))?;
            let (order, _, shop_name) = lock_pair(&mut tx, &current, (id, body.version), (to, to_version)).await?;
            let plan = plan_for_order(&mut tx, &order, &body.lines).await?;
            for line in &plan.lines {
                move_line(&mut tx, line, to).await?;
            }
            recalc_order(&mut tx, id).await?;
            recalc_order(&mut tx, to).await?;
            (order, shop_name, plan, to)
        }
        _ => return Err(bad("Chọn bàn trống hoặc đơn đang mở để chuyển món sang.")),
    };
    let to = head(&mut tx, to_id, false).await?;
    let (to_table, _) = table_and_total(&mut tx, to_id).await?;
    let dto = fetch_order(&mut tx, id).await?;
    let entry = order_entry(&current, "order.split", &order, &shop_name).changes(json!({
        "fromCode": order.code,
        "toCode": to.code,
        "fromTable": dto.table_name,
        "toTable": to_table,
        "items": plan.items,
        "amount": plan.taken.total,
        "total": { "from": order.total, "to": dto.total },
    }));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInput {
    version: i32,
    lines: Vec<LinePick>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitPreviewDto {
    /// Tiền phần tách: số phải thu khi trả riêng (`expectedTotal`).
    pub taken: OrderAmounts,
    /// Tiền phần còn lại ở đơn gốc. Tiền hoàn khi trả lại món = tổng đơn − `remaining.total`.
    pub remaining: OrderAmounts,
}

/// Tính trước tiền hai phần, không ghi gì. Đơn đang mở (trả riêng / tách) hoặc đã trả (trả lại món, T2).
pub async fn split_preview(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<PreviewInput>,
) -> AppResult<Json<SplitPreviewDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let order = head(&mut tx, id, false).await?;
    require_shop(&mut tx, &current, order.shop_id, ShopAccess::Work).await?;
    payments::check_can_view(&mut tx, &current, &order).await?;
    if order.status != "open" && order.status != "paid" {
        return Err(AppError::Conflict(CLOSED.to_owned()));
    }
    if order.version != body.version {
        return Err(AppError::Conflict(STALE.to_owned()));
    }
    let plan = plan_for_order(&mut tx, &order, &body.lines).await?;
    tx.commit().await?;
    Ok(Json(SplitPreviewDto {
        taken: plan.taken,
        remaining: plan.rest,
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitPayInput {
    version: i32,
    lines: Vec<LinePick>,
    expected_total: i64,
    payments: Vec<PayLine>,
}

/// Trả riêng một phần (Q7): tách món đã chọn thành đơn mới và thu tiền luôn trong một transaction (gồm trừ kho); đơn
/// gốc vẫn mở. Tiền phần tách khác `expectedTotal` → 409. Trả đơn mới (đã thanh toán) để in hoá đơn.
pub async fn split_pay(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<SplitPayInput>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name) = lock_open(&mut tx, &current, id, body.version).await?;
    let plan = plan_for_order(&mut tx, &order, &body.lines).await?;
    if plan.taken.total != body.expected_total {
        return Err(AppError::Conflict(format!(
            "Số tiền phần trả riêng là {} đ, khác số đang hiện. Tải lại đơn rồi thử lại.",
            plan.taken.total
        )));
    }
    let paid_id = split_to_new(&mut tx, &current, &order, &plan, order.table_id, "paid").await?;
    let paid = head(&mut tx, paid_id, false).await?;
    payments::settle(&mut tx, &current, &paid, &body.payments).await?;
    let entry = order_entry(&current, "order.split_pay", &order, &shop_name).changes(json!({
        "fromCode": order.code,
        "toCode": paid.code,
        "items": plan.items,
        "amount": plan.taken.total,
        "total": { "from": order.total, "to": plan.rest.total },
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_order(&mut tx, paid_id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: u128, unit_price: i64, quantity: i32, discount: Option<Discount>, status: &str) -> SplitLine {
        let a = pricing::line_amounts(unit_price, quantity, discount);
        let (kind, value) = pricing::discount_columns(discount);
        SplitLine {
            id: Uuid::from_u128(id),
            item_name: format!("Món {id}"),
            variant_name: "M".to_owned(),
            unit_price,
            quantity,
            discount_kind: kind.map(str::to_owned),
            discount_value: value,
            line_total: a.line_total,
            status: status.to_owned(),
        }
    }

    fn pick(id: u128, quantity: i32) -> LinePick {
        LinePick {
            line_id: Uuid::from_u128(id),
            quantity,
        }
    }

    #[test]
    fn plan_follows_example_and_ignores_void_lines() {
        // Ví dụ mục 3: 2 trà 35.000 + 1 cơm 60.000, giảm 13.000 cả đơn; dòng đã huỷ không tính.
        let lines = [
            line(1, 35_000, 2, None, "sent"),
            line(2, 60_000, 1, None, "done"),
            line(3, 99_000, 1, None, "void"),
        ];
        let p = plan_split(&lines, &[pick(1, 1)], Some(Discount::Amount(13_000))).unwrap();
        assert_eq!((p.taken.total, p.rest.total), (31_500, 85_500));
        assert_eq!(p.items, "1 × Món 1 (M)");
        // Lấy cả dòng: không chia dòng.
        let p = plan_split(&lines, &[pick(2, 1)], None).unwrap();
        assert!(p.lines[0].parts.is_none());
        assert_eq!((p.taken.total, p.rest.total), (60_000, 70_000));
    }

    #[test]
    fn rest_never_exceeds_order() {
        // Giảm dòng theo % + giảm cả đơn, đủ kiểu làm tròn lẻ, gồm đơn về 0 đ.
        for (price, quantity, p) in (1..40).flat_map(|a| (2..5).flat_map(move |b| [10, 33, 50, 66].map(|c| (a, b, c))))
        {
            let lines = [
                line(1, price, quantity, Some(Discount::Percent(p)), "sent"),
                line(2, 7, 1, None, "sent"),
            ];
            let subtotal: i64 = lines.iter().map(|l| l.line_total).sum();
            let discounts = [
                Discount::Amount(1),
                Discount::Amount(subtotal - 1),
                Discount::Amount(subtotal),
                Discount::Percent(p),
            ];
            for d in discounts {
                let before = subtotal - d.amount_on(subtotal);
                for q in 1..quantity {
                    let rest = plan_split(&lines, &[pick(1, q)], Some(d)).unwrap().rest.total;
                    assert!(
                        (0..=before).contains(&rest),
                        "{price} × {quantity} −{p} %, {d:?}, tách {q}: {rest}"
                    );
                }
            }
        }
    }

    #[test]
    fn plan_rejects_bad_picks() {
        let lines = [line(1, 35_000, 2, None, "sent"), line(3, 99_000, 1, None, "void")];
        let is_400 = |picks: &[LinePick]| matches!(plan_split(&lines, picks, None), Err(AppError::BadRequest(_)));
        assert!(is_400(&[]));
        assert!(is_400(&[pick(1, 1), pick(1, 1)]));
        assert!(is_400(&[pick(1, 0)]));
        assert!(is_400(&[pick(1, 3)]));
        assert!(is_400(&[pick(3, 1)]));
        // Tách hết món: phần còn lại chỉ có dòng đã huỷ.
        assert!(is_400(&[pick(1, 2)]));
        assert!(matches!(
            plan_split(&lines, &[pick(9, 1)], None),
            Err(AppError::NotFound(_))
        ));
    }
}
