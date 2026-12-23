//! Thanh toán + ca thu ngân (docs/plans/orders.md, việc T3): mở / chốt ca, thanh toán nhiều khoản, huỷ hoá đơn đã trả
//! (hoàn tiền), ghi lần in hoá đơn, lịch sử hoá đơn.
//!
//! - Ca (Q20): một ca mở mỗi quán, ai ở quán cũng mở / chốt; chốt ca ghi chênh lệch, không chặn. Tiền hệ thống tính và
//!   chênh lệch chỉ Quản lý trở lên thấy (Nhân viên đếm "mù").
//! - Thanh toán (Q7, Q27, Q33): tổng các khoản = đúng số còn phải trả; tiền mặt cần ca đang mở, server tính tiền thối.
//! - Huỷ hoá đơn (Q9, Q34): Quản lý trở lên, lý do, trong ngày làm việc của lúc trả; hoàn theo đúng phương thức.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::routes::orders::{
    attach_details, fetch_order, head, is_manager, lock_open, normalize_reason, order_entry, OrderDto, OrderHead,
    SELECT_ORDER, STALE,
};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::routes::stock;
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

/// Tiền tối đa một khoản / một lần nhập (1.000 tỷ đồng): chặn số vô lý và tràn khi cộng.
const MAX_MONEY: i64 = 1_000_000_000_000;
/// Số khoản tối đa trong một lần thanh toán.
const MAX_PAYMENTS: usize = 10;
/// Khoảng ngày tối đa khi xem lịch sử hoá đơn / danh sách ca.
const MAX_RANGE_DAYS: i64 = 31;
const NO_SHIFT: &str = "Quán chưa mở ca thu ngân: mở ca trước khi thu / hoàn tiền mặt.";

// ----------------------------------------------------------------------
// Ca thu ngân.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ShiftDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub opened_by: Uuid,
    pub opened_by_name: String,
    pub opened_at: DateTime<Utc>,
    pub opening_cash: i64,
    pub closed_by: Option<Uuid>,
    pub closed_by_name: Option<String>,
    pub closed_at: Option<DateTime<Utc>>,
    pub counted_cash: Option<i64>,
    pub note: Option<String>,
    // Các trường dưới: chỉ Quản lý trở lên (Nhân viên nhận `null`).
    /// Ca đã chốt: số đã ghi lúc chốt; ca đang mở: tính tới hiện tại.
    pub expected_cash: Option<i64>,
    pub difference: Option<i64>,
    pub cash_in: Option<i64>,
    pub cash_refund: Option<i64>,
    pub transfer_in: Option<i64>,
    pub transfer_refund: Option<i64>,
    pub delivery_app_in: Option<i64>,
    pub delivery_app_refund: Option<i64>,
}

const SELECT_SHIFT: &str = "SELECT s.id, s.shop_id, s.opened_by, ou.display_name AS opened_by_name, s.opened_at, \
      s.opening_cash, s.closed_by, cu.display_name AS closed_by_name, s.closed_at, s.counted_cash, s.note, \
      COALESCE(s.expected_cash, s.opening_cash + t.cash_in - t.cash_refund) AS expected_cash, s.difference, \
      t.cash_in, t.cash_refund, t.transfer_in, t.transfer_refund, t.delivery_app_in, t.delivery_app_refund \
    FROM cash_shifts s \
    JOIN users ou ON ou.id = s.opened_by \
    LEFT JOIN users cu ON cu.id = s.closed_by \
    CROSS JOIN LATERAL ( \
      SELECT \
        COALESCE(SUM(p.amount) FILTER (WHERE p.method = 'cash' AND p.kind = 'payment'), 0)::bigint AS cash_in, \
        COALESCE(SUM(p.amount) FILTER (WHERE p.method = 'cash' AND p.kind = 'refund'), 0)::bigint AS cash_refund, \
        COALESCE(SUM(p.amount) FILTER (WHERE p.method = 'transfer' AND p.kind = 'payment'), 0)::bigint \
          AS transfer_in, \
        COALESCE(SUM(p.amount) FILTER (WHERE p.method = 'transfer' AND p.kind = 'refund'), 0)::bigint \
          AS transfer_refund, \
        COALESCE(SUM(p.amount) FILTER (WHERE p.method = 'delivery_app' AND p.kind = 'payment'), 0)::bigint \
          AS delivery_app_in, \
        COALESCE(SUM(p.amount) FILTER (WHERE p.method = 'delivery_app' AND p.kind = 'refund'), 0)::bigint \
          AS delivery_app_refund \
      FROM payments p WHERE p.shift_id = s.id \
    ) t";

impl ShiftDto {
    /// Nhân viên không thấy tiền hệ thống tính / chênh lệch / tổng thu (Q20).
    fn for_user(mut self, current: &CurrentUser) -> Self {
        if !is_manager(current) {
            self.expected_cash = None;
            self.difference = None;
            self.cash_in = None;
            self.cash_refund = None;
            self.transfer_in = None;
            self.transfer_refund = None;
            self.delivery_app_in = None;
            self.delivery_app_refund = None;
        }
        self
    }
}

async fn fetch_shift(tx: &mut Tx, id: Uuid) -> AppResult<ShiftDto> {
    Ok(
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_SHIFT} WHERE s.id = $1")))
            .bind(id)
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// Ca đang mở của quán. `lock`: `FOR UPDATE` (chốt ca) / `FOR SHARE` (ghi khoản tiền: chốt ca phải chờ).
async fn open_shift_id(tx: &mut Tx, shop_id: Uuid, lock: &str) -> AppResult<Option<Uuid>> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM cash_shifts WHERE shop_id = $1 AND closed_at IS NULL {lock}"
    )))
    .bind(shop_id)
    .fetch_optional(&mut **tx)
    .await?)
}

fn check_money(value: i64, message: &'static str) -> AppResult<i64> {
    if (0..=MAX_MONEY).contains(&value) {
        Ok(value)
    } else {
        Err(bad(message))
    }
}

/// Ca đang mở của quán (`null` nếu chưa mở): mọi người ở quán.
pub async fn current_shift(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> AppResult<Json<Option<ShiftDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let shift = match open_shift_id(&mut tx, shop_id, "").await? {
        Some(id) => Some(fetch_shift(&mut tx, id).await?.for_user(&current)),
        None => None,
    };
    tx.commit().await?;
    Ok(Json(shift))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenShiftInput {
    opening_cash: i64,
}

pub async fn open_shift(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<OpenShiftInput>,
) -> AppResult<Json<ShiftDto>> {
    let opening_cash = check_money(body.opening_cash, "Tiền đầu ca không hợp lệ.")?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO cash_shifts (id, tenant_id, shop_id, opened_by, opening_cash) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(current.id)
    .bind(opening_cash)
    .execute(&mut *tx)
    .await
    .map_err(unique_as("Quán đang có ca mở. Chốt ca đó trước khi mở ca mới."))?;
    let entry = Entry::user(&current, "shift.open", "cash_shift", id, shop_name)
        .changes(json!({ "openingCash": opening_cash }));
    audit::record(&mut tx, &entry).await?;
    let shift = fetch_shift(&mut tx, id).await?.for_user(&current);
    tx.commit().await?;
    Ok(Json(shift))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseShiftInput {
    counted_cash: i64,
    note: Option<String>,
}

/// Chốt ca: tiền hệ thống tính = đầu ca + tiền mặt thu − tiền mặt hoàn trong ca; chênh lệch = đếm được − tính (Q20).
pub async fn close_shift(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<CloseShiftInput>,
) -> AppResult<Json<ShiftDto>> {
    let counted_cash = check_money(body.counted_cash, "Tiền đếm được không hợp lệ.")?;
    let note = validate::optional(body.note.as_deref())
        .map(|v| validate::normalize_text(v, 200, "", "Ghi chú tối đa 200 ký tự."))
        .transpose()
        .map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let shop_name = require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    // Khoá ca: khoản tiền đang ghi (giữ `FOR SHARE`) phải xong trước, khoản sau thấy ca đã đóng.
    let id = open_shift_id(&mut tx, shop_id, "FOR UPDATE")
        .await?
        .ok_or_else(|| bad("Quán chưa mở ca thu ngân."))?;
    let open = fetch_shift(&mut tx, id).await?;
    let expected = open.expected_cash.unwrap_or_default();
    let difference = counted_cash - expected;
    sqlx::query(
        "UPDATE cash_shifts SET closed_by = $2, closed_at = now(), counted_cash = $3, expected_cash = $4, \
           difference = $5, note = $6 WHERE id = $1",
    )
    .bind(id)
    .bind(current.id)
    .bind(counted_cash)
    .bind(expected)
    .bind(difference)
    .bind(&note)
    .execute(&mut *tx)
    .await?;
    let entry = Entry::user(&current, "shift.close", "cash_shift", id, shop_name).changes(json!({
        "openingCash": open.opening_cash,
        "cashIn": open.cash_in,
        "cashRefund": open.cash_refund,
        "expectedCash": expected,
        "countedCash": counted_cash,
        "difference": difference,
        "note": note,
    }));
    audit::record(&mut tx, &entry).await?;
    let shift = fetch_shift(&mut tx, id).await?.for_user(&current);
    tx.commit().await?;
    Ok(Json(shift))
}

#[derive(Deserialize)]
pub struct RangeQuery {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

/// Khoảng ngày làm việc `[from, to]`, mặc định hôm nay; tối đa `MAX_RANGE_DAYS` ngày.
async fn date_range(tx: &mut Tx, query: &RangeQuery) -> AppResult<(NaiveDate, NaiveDate)> {
    let today: NaiveDate = sqlx::query_scalar("SELECT business_date(now())")
        .fetch_one(&mut **tx)
        .await?;
    let from = query.from.unwrap_or(today);
    let to = query.to.unwrap_or(today);
    check_range(from, to).map_err(bad)?;
    Ok((from, to))
}

fn check_range(from: NaiveDate, to: NaiveDate) -> Result<(), &'static str> {
    if from > to {
        return Err("Ngày bắt đầu phải trước ngày kết thúc.");
    }
    if (to - from).num_days() >= MAX_RANGE_DAYS {
        return Err("Chỉ xem tối đa 31 ngày mỗi lần.");
    }
    Ok(())
}

/// Danh sách ca theo ngày làm việc lúc mở ca: Quản lý trở lên của quán.
pub async fn list_shifts(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(query): Query<RangeQuery>,
) -> AppResult<Json<Vec<ShiftDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Manage).await?;
    let (from, to) = date_range(&mut tx, &query).await?;
    let shifts: Vec<ShiftDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_SHIFT} WHERE s.shop_id = $1 AND business_date(s.opened_at) BETWEEN $2 AND $3 \
         ORDER BY s.opened_at DESC, s.id"
    )))
    .bind(shop_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(shifts))
}

// ----------------------------------------------------------------------
// Quyền xem đơn đã đóng (Q32).

/// Đơn mở: mọi người ở quán. Đơn đã đóng: Quản lý trở lên; Nhân viên chỉ đơn đóng từ lúc mở ca đang mở.
/// Gọi sau `require_shop`.
pub(crate) async fn check_can_view(tx: &mut Tx, current: &CurrentUser, order: &OrderHead) -> AppResult<()> {
    if order.status == "open" || is_manager(current) {
        return Ok(());
    }
    let in_shift: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM cash_shifts WHERE shop_id = $1 AND closed_at IS NULL AND opened_at <= $2)",
    )
    .bind(order.shop_id)
    .bind(order.closed_at)
    .fetch_one(&mut **tx)
    .await?;
    if in_shift {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

/// Lịch sử hoá đơn (đơn đã đóng: đã trả / đã huỷ / đã huỷ hoá đơn / đã gộp), kèm món và khoản thanh toán.
/// Quản lý trở lên: theo khoảng ngày làm việc của đơn (`from`, `to`). Nhân viên: đơn đóng trong ca đang mở (bỏ qua
/// `from` / `to`; chưa mở ca → rỗng).
pub async fn history(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(query): Query<RangeQuery>,
) -> AppResult<Json<Vec<OrderDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let mut orders: Vec<OrderDto> = if is_manager(&current) {
        let (from, to) = date_range(&mut tx, &query).await?;
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_ORDER} WHERE o.shop_id = $1 AND o.status <> 'open' AND o.business_date BETWEEN $2 AND $3 \
             ORDER BY o.closed_at DESC, o.id"
        )))
        .bind(shop_id)
        .bind(from)
        .bind(to)
        .fetch_all(&mut *tx)
        .await?
    } else {
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_ORDER} JOIN cash_shifts s ON s.shop_id = o.shop_id AND s.closed_at IS NULL \
             WHERE o.shop_id = $1 AND o.status <> 'open' AND o.closed_at >= s.opened_at \
             ORDER BY o.closed_at DESC, o.id"
        )))
        .bind(shop_id)
        .fetch_all(&mut *tx)
        .await?
    };
    attach_details(&mut tx, &mut orders).await?;
    tx.commit().await?;
    Ok(Json(orders))
}

// ----------------------------------------------------------------------
// Thanh toán.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayLine {
    /// `cash` | `transfer` | `delivery_app`.
    method: String,
    amount: i64,
    /// Tiền mặt: tiền khách đưa (mặc định = `amount`). Phương thức khác không gửi.
    received: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayInput {
    version: i32,
    payments: Vec<PayLine>,
}

/// Khoản đã kiểm: (phương thức, số tiền, tiền khách đưa, tiền thối).
#[derive(Debug, PartialEq, Eq)]
struct CheckedPayment {
    method: String,
    amount: i64,
    received: Option<i64>,
    change: Option<i64>,
}

/// Kiểm các khoản (hàm thuần): phương thức, số tiền, tiền khách đưa; tổng phải bằng đúng `due` (Q7).
/// `delivery_app` chỉ cho đơn giao hàng (Q33).
fn check_payments(lines: &[PayLine], due: i64, is_delivery: bool) -> Result<Vec<CheckedPayment>, String> {
    if lines.len() > MAX_PAYMENTS {
        return Err(format!("Tối đa {MAX_PAYMENTS} khoản mỗi lần thanh toán."));
    }
    let mut total: i64 = 0;
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        match line.method.as_str() {
            "cash" | "transfer" => {}
            "delivery_app" if is_delivery => {}
            "delivery_app" => return Err("Chỉ đơn giao hàng mới trả qua app giao hàng.".to_owned()),
            _ => return Err("Phương thức thanh toán không hợp lệ.".to_owned()),
        }
        if !(1..=MAX_MONEY).contains(&line.amount) {
            return Err("Số tiền mỗi khoản phải lớn hơn 0.".to_owned());
        }
        let (received, change) = if line.method == "cash" {
            let received = line.received.unwrap_or(line.amount);
            if received < line.amount || received > MAX_MONEY {
                return Err("Tiền khách đưa không được ít hơn số tiền của khoản tiền mặt.".to_owned());
            }
            (Some(received), Some(received - line.amount))
        } else {
            if line.received.is_some() {
                return Err("Chỉ khoản tiền mặt mới nhập tiền khách đưa.".to_owned());
            }
            (None, None)
        };
        total += line.amount;
        out.push(CheckedPayment {
            method: line.method.clone(),
            amount: line.amount,
            received,
            change,
        });
    }
    if total != due {
        return Err(format!(
            "Tổng các khoản ({total} đ) phải bằng đúng số tiền cần trả ({due} đ)."
        ));
    }
    Ok(out)
}

/// Thanh toán đơn đang mở bằng một hoặc nhiều khoản (Q7).
pub async fn pay(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<PayInput>,
) -> AppResult<Json<OrderDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, _) = lock_open(&mut tx, &current, id, body.version).await?;
    settle(&mut tx, &current, &order, &body.payments).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// Thu tiền cả đơn chưa có khoản nào (đơn đang mở đã khoá, hoặc đơn trả riêng vừa tạo trong transaction này): tại bàn
/// còn món chưa gửi → chặn; tại quầy / không bàn → trả xong tự gửi bếp (Q27). Ghi khoản tiền, trừ kho, đơn thành
/// `paid` với `paid_at`, `closed_by`. Lỗi thì cả transaction phải bỏ.
pub(crate) async fn settle(
    tx: &mut Tx,
    current: &CurrentUser,
    order: &OrderHead,
    payments: &[PayLine],
) -> AppResult<()> {
    let id = order.id;
    let (active_lines, new_lines, service_mode, total): (i64, i64, String, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM order_lines WHERE order_id = o.id AND status <> 'void'), \
           (SELECT count(*) FROM order_lines WHERE order_id = o.id AND status = 'new'), \
           s.service_mode, o.total \
         FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await?;
    if active_lines == 0 {
        return Err(bad("Đơn chưa có món."));
    }
    let auto_send = order.table_id.is_none() || service_mode == "counter";
    if new_lines > 0 && !auto_send {
        return Err(bad("Còn món chưa gửi bếp: gửi hoặc xoá món đó trước khi thanh toán."));
    }
    // Đơn mở chưa có khoản nào (thanh toán là một lần, xong thì đơn đóng): còn phải trả = tổng đơn.
    let payments = check_payments(payments, total, order.order_type == "delivery").map_err(|e| bad(&e))?;

    let shift_id = open_shift_id(tx, order.shop_id, "FOR SHARE").await?;
    if shift_id.is_none() && payments.iter().any(|p| p.method == "cash") {
        return Err(bad(NO_SHIFT));
    }
    for p in &payments {
        sqlx::query(
            "INSERT INTO payments (id, tenant_id, shop_id, order_id, shift_id, kind, method, amount, received, change, \
               created_by, created_at) \
             VALUES ($1, $2, $3, $4, $5, 'payment', $6, $7, $8, $9, $10, clock_timestamp())",
        )
        .bind(Uuid::new_v4())
        .bind(current.tenant_id)
        .bind(order.shop_id)
        .bind(id)
        .bind(shift_id)
        .bind(&p.method)
        .bind(p.amount)
        .bind(p.received)
        .bind(p.change)
        .bind(current.id)
        .execute(&mut **tx)
        .await?;
    }
    // Trừ kho theo công thức, cùng transaction (Q5, Q26): lỗi thì thanh toán không thành công.
    stock::deduct_for_order(tx, current, id, order.shop_id).await?;
    if new_lines > 0 {
        sqlx::query(
            "UPDATE order_lines SET status = 'sent', sent_at = now(), updated_at = now() \
             WHERE order_id = $1 AND status = 'new'",
        )
        .bind(id)
        .execute(&mut **tx)
        .await?;
    }
    sqlx::query(
        "UPDATE orders SET status = 'paid', paid_at = now(), closed_at = now(), closed_by = $2, \
           version = version + 1, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(current.id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

// ----------------------------------------------------------------------
// Hoàn tiền đơn đã trả: huỷ hoá đơn, trả lại món (`order_return.rs`).

/// Thông báo lỗi riêng của từng thao tác khi đơn không phải đã trả trong hôm nay.
pub(crate) struct PaidMessages {
    pub open: &'static str,
    pub merged: &'static str,
    pub other_day: &'static str,
}

/// Khoá đơn đã trả để hoàn tiền (Q9, Q34): Quản lý trở lên của quán, đơn `paid` đúng `version`, ngày làm việc của lúc
/// trả là hôm nay. Trả (đơn, tên quán).
pub(crate) async fn lock_paid(
    tx: &mut Tx,
    current: &CurrentUser,
    id: Uuid,
    version: i32,
    messages: &PaidMessages,
) -> AppResult<(OrderHead, String)> {
    let order = head(tx, id, true).await?;
    let shop_name = require_shop(tx, current, order.shop_id, ShopAccess::Work).await?;
    if !is_manager(current) {
        return Err(AppError::Forbidden);
    }
    match order.status.as_str() {
        "paid" => {}
        "open" => return Err(bad(messages.open)),
        "merged" => return Err(AppError::Conflict(messages.merged.to_owned())),
        _ => return Err(AppError::Conflict("Đơn đã huỷ.".to_owned())),
    }
    if order.version != version {
        return Err(AppError::Conflict(STALE.to_owned()));
    }
    let same_day: bool =
        sqlx::query_scalar("SELECT business_date(paid_at) = business_date(now()) FROM orders WHERE id = $1")
            .bind(id)
            .fetch_one(&mut **tx)
            .await?;
    if !same_day {
        return Err(bad(messages.other_day));
    }
    Ok((order, shop_name))
}

/// Khoản đã trả kèm số tiền: phần chưa hoàn (`refundable`) hoặc số hoàn lần này (`insert_refunds`).
#[derive(FromRow, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refundable {
    pub payment_id: Uuid,
    pub method: String,
    pub amount: i64,
}

/// Phần chưa hoàn của từng khoản đã trả, bỏ khoản đã hoàn hết. Gọi khi đang khoá đơn.
pub(crate) async fn refundable(tx: &mut Tx, order_id: Uuid) -> AppResult<Vec<Refundable>> {
    Ok(sqlx::query_as(
        "SELECT x.payment_id, x.method, x.amount FROM ( \
           SELECT p.id AS payment_id, p.method, p.created_at, (p.amount - COALESCE((SELECT SUM(r.amount) \
             FROM payments r WHERE r.order_id = p.order_id AND r.refund_of = p.id), 0))::bigint AS amount \
           FROM payments p WHERE p.order_id = $1 AND p.kind = 'payment') x \
         WHERE x.amount > 0 ORDER BY x.created_at, x.payment_id",
    )
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await?)
}

/// Ghi các khoản hoàn, cùng phương thức với khoản đã trả. Hoàn tiền mặt cần ca đang mở và trừ vào ca đó.
pub(crate) async fn insert_refunds(
    tx: &mut Tx,
    current: &CurrentUser,
    order: &OrderHead,
    refunds: &[Refundable],
) -> AppResult<()> {
    let shift_id = open_shift_id(tx, order.shop_id, "FOR SHARE").await?;
    if shift_id.is_none() && refunds.iter().any(|r| r.method == "cash") {
        return Err(bad(NO_SHIFT));
    }
    for r in refunds {
        sqlx::query(
            "INSERT INTO payments (id, tenant_id, shop_id, order_id, shift_id, kind, method, amount, refund_of, \
               created_by, created_at) \
             VALUES ($1, $2, $3, $4, $5, 'refund', $6, $7, $8, $9, clock_timestamp())",
        )
        .bind(Uuid::new_v4())
        .bind(current.tenant_id)
        .bind(order.shop_id)
        .bind(order.id)
        .bind(shift_id)
        .bind(&r.method)
        .bind(r.amount)
        .bind(r.payment_id)
        .bind(current.id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

const VOID_MESSAGES: PaidMessages = PaidMessages {
    open: "Đơn chưa thanh toán: dùng huỷ đơn thay vì huỷ hoá đơn.",
    merged: "Đơn đã gộp vào đơn khác, không có hoá đơn để huỷ.",
    other_day: "Chỉ huỷ được hoá đơn trả trong ngày làm việc hôm nay.",
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoidInput {
    version: i32,
    reason: Option<String>,
}

/// Huỷ hoá đơn đã trả (Q9, Q34): Quản lý trở lên, bắt buộc lý do, chỉ khi ngày làm việc của lúc trả là hôm nay.
/// Mỗi khoản đã trả sinh một khoản hoàn cùng phương thức đúng phần **chưa hoàn** (cả khoản, nếu đơn chưa từng trả lại
/// món); hoàn tiền mặt cần ca đang mở và trừ vào ca đó.
pub async fn void_order(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<VoidInput>,
) -> AppResult<Json<OrderDto>> {
    let reason = normalize_reason(body.reason.as_deref(), true)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name) = lock_paid(&mut tx, &current, id, body.version, &VOID_MESSAGES).await?;
    let paid = refundable(&mut tx, id).await?;
    insert_refunds(&mut tx, &current, &order, &paid).await?;
    // Cộng lại kho đúng số đơn còn đang trừ (Q19); đơn trả trước khi có kho thì không có gì để đảo.
    stock::reverse_order(&mut tx, &current, id).await?;
    let total: i64 = sqlx::query_scalar(
        "UPDATE orders SET status = 'voided', cancel_reason = $2, version = version + 1, updated_at = now() \
         WHERE id = $1 RETURNING total",
    )
    .bind(id)
    .bind(&reason)
    .fetch_one(&mut *tx)
    .await?;
    let refunds: Vec<_> = paid
        .iter()
        .map(|r| json!({ "method": r.method, "amount": r.amount }))
        .collect();
    let entry = order_entry(&current, "order.void", &order, &shop_name).changes(json!({
        "status": { "from": "paid", "to": "voided" },
        "total": total,
        "refunds": refunds,
        "reason": reason,
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_order(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

// ----------------------------------------------------------------------
// In hoá đơn.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintDto {
    /// Số lần đã in hoá đơn, kể cả lần này.
    pub receipt_prints: i32,
    /// Lần thứ hai trở đi: in kèm "IN LẠI" (Q29).
    pub reprint: bool,
}

/// Ghi một lần in hoá đơn của đơn đã trả. Không đổi `version` (in không sửa đơn). In lại ghi `order.reprint`.
/// Phiếu tạm tính của đơn đang mở không cần ghi.
pub async fn print_receipt(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<PrintDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let order = head(&mut tx, id, true).await?;
    let shop_name = require_shop(&mut tx, &current, order.shop_id, ShopAccess::Work).await?;
    check_can_view(&mut tx, &current, &order).await?;
    if order.status != "paid" {
        return Err(bad("Chỉ in hoá đơn của đơn đã thanh toán."));
    }
    let receipt_prints: i32 = sqlx::query_scalar(
        "UPDATE orders SET receipt_prints = receipt_prints + 1 WHERE id = $1 RETURNING receipt_prints",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let reprint = receipt_prints > 1;
    if reprint {
        let entry = order_entry(&current, "order.reprint", &order, &shop_name)
            .changes(json!({ "receiptPrints": receipt_prints }));
        audit::record(&mut tx, &entry).await?;
    }
    tx.commit().await?;
    Ok(Json(PrintDto {
        receipt_prints,
        reprint,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(method: &str, amount: i64, received: Option<i64>) -> PayLine {
        PayLine {
            method: method.to_owned(),
            amount,
            received,
        }
    }

    #[test]
    fn payments_must_match_due() {
        let ok = check_payments(
            &[line("cash", 30_000, Some(50_000)), line("transfer", 20_000, None)],
            50_000,
            false,
        )
        .unwrap();
        assert_eq!(ok[0].change, Some(20_000));
        assert_eq!(ok[0].received, Some(50_000));
        assert_eq!(ok[1].change, None);
        // Tiền mặt không nhập tiền khách đưa: đưa đúng, thối 0.
        let exact = check_payments(&[line("cash", 50_000, None)], 50_000, false).unwrap();
        assert_eq!(exact[0].change, Some(0));
        // Lệch tổng, khoản 0 / âm, đưa thiếu, phương thức lạ / app ở đơn không giao.
        assert!(check_payments(&[line("cash", 40_000, None)], 50_000, false)
            .unwrap_err()
            .contains("phải bằng"));
        assert!(check_payments(&[line("cash", 0, None)], 0, false).is_err());
        assert!(check_payments(&[line("cash", -1, None)], -1, false).is_err());
        assert!(check_payments(&[line("cash", 50_000, Some(40_000))], 50_000, false).is_err());
        assert!(check_payments(&[line("transfer", 50_000, Some(60_000))], 50_000, false).is_err());
        assert!(check_payments(&[line("card", 50_000, None)], 50_000, false).is_err());
        assert!(check_payments(&[line("delivery_app", 50_000, None)], 50_000, false).is_err());
        assert!(check_payments(&[line("delivery_app", 50_000, None)], 50_000, true).is_ok());
        // Đơn 0 đ: không cần khoản nào.
        assert!(check_payments(&[], 0, false).unwrap().is_empty());
        let many: Vec<PayLine> = (0..11).map(|_| line("transfer", 1, None)).collect();
        assert!(check_payments(&many, 11, false).is_err());
    }

    #[test]
    fn range_limits() {
        let d = |s: &str| s.parse::<NaiveDate>().unwrap();
        assert!(check_range(d("2026-12-01"), d("2026-12-01")).is_ok());
        assert!(check_range(d("2026-12-01"), d("2026-12-31")).is_ok());
        assert!(check_range(d("2026-12-01"), d("2027-01-01")).is_err());
        assert!(check_range(d("2026-12-02"), d("2026-12-01")).is_err());
    }
}
