//! Màn Bếp / Bar (docs/plans/orders.md, việc T4, Q3, Q16, Q28): món đã gửi theo trạm, đánh dấu xong, hoàn tác 30 phút.
//!
//! - Mọi người ở quán (`require_shop`, `Work`).
//! - Chỉ đơn `open` / `paid`: huỷ đơn (`cancelled`) / huỷ hoá đơn (`voided`) giữ nguyên trạng thái dòng món (T2), nên
//!   phải lọc theo trạng thái đơn. Đơn gộp (`merged`) không còn món chờ: món đã chuyển sang đơn đích.
//! - Đánh dấu xong **không** gửi / không tăng `version` của đơn: bếp không tranh với thu ngân (Q4). Trạng thái món
//!   không đổi tiền, không đổi việc sửa được của đơn; màn Bán hàng tự tải lại nên vẫn thấy món xong.
//! - Khoá đơn `FOR SHARE` khi đổi trạng thái món: chờ thao tác đang khoá đơn (`FOR UPDATE`: huỷ món, trả tiền, huỷ đơn)
//!   xong rồi mới kiểm, các máy bếp không chặn nhau.
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::routes::orders::{LineOption, NOT_FOUND};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::validate::bad;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use std::collections::HashMap;
use uuid::Uuid;

/// Món xong trong khoảng này còn hiện ở "Vừa xong" và còn hoàn tác được (Q28).
const UNDO_SQL: &str = "now() - interval '30 minutes'";
const LINE_NOT_FOUND: &str = "Không tìm thấy món trong đơn.";

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct KitchenLine {
    pub id: Uuid,
    pub order_id: Uuid,
    pub item_name: String,
    pub variant_name: String,
    #[sqlx(json)]
    pub options: Vec<LineOption>,
    pub quantity: i32,
    pub note: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
    pub done_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct KitchenOrder {
    pub id: Uuid,
    pub code: String,
    pub number: i32,
    /// `dine_in` | `takeaway` | `delivery`.
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub order_type: String,
    pub table_name: Option<String>,
    pub area_name: Option<String>,
    pub channel: Option<String>,
    pub channel_ref: Option<String>,
    pub customer_note: Option<String>,
    #[sqlx(skip)]
    pub lines: Vec<KitchenLine>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitchenDto {
    /// Giờ server, để máy bếp tính thời gian chờ không lệch theo đồng hồ của máy.
    pub now: DateTime<Utc>,
    /// Món chờ (`sent`) gom theo đơn; đơn có món gửi sớm nhất đứng trước, món trong đơn theo giờ gửi.
    pub pending: Vec<KitchenOrder>,
    /// Món xong trong 30 phút gần nhất, gom theo đơn; đơn có món xong gần nhất đứng trước.
    pub done: Vec<KitchenOrder>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitchenQuery {
    station_id: Option<Uuid>,
}

const SELECT_LINE: &str = "SELECT l.id, l.order_id, l.item_name, l.variant_name, l.options, l.quantity, l.note, \
      l.sent_at, l.done_at \
    FROM order_lines l JOIN orders o ON o.id = l.order_id";

/// Gom dòng theo đơn, giữ thứ tự xuất hiện đầu tiên của đơn trong `lines`.
async fn group_by_order(tx: &mut Tx, lines: Vec<KitchenLine>) -> AppResult<Vec<KitchenOrder>> {
    let mut ids: Vec<Uuid> = Vec::new();
    let mut by_order: HashMap<Uuid, Vec<KitchenLine>> = HashMap::new();
    for line in lines {
        if !by_order.contains_key(&line.order_id) {
            ids.push(line.order_id);
        }
        by_order.entry(line.order_id).or_default().push(line);
    }
    let heads: Vec<KitchenOrder> = sqlx::query_as(
        "SELECT o.id, o.code, o.number, o.type, t.name AS table_name, a.name AS area_name, o.channel, o.channel_ref, \
           o.customer_note \
         FROM orders o \
         LEFT JOIN dining_tables t ON t.id = o.table_id \
         LEFT JOIN areas a ON a.id = t.area_id \
         WHERE o.id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?;
    let mut heads: HashMap<Uuid, KitchenOrder> = heads.into_iter().map(|h| (h.id, h)).collect();
    Ok(ids
        .into_iter()
        .filter_map(|id| {
            let mut order = heads.remove(&id)?;
            order.lines = by_order.remove(&id).unwrap_or_default();
            Some(order)
        })
        .collect())
}

/// Món đã gửi tới trạm của quán (đơn `open` / `paid`) và món vừa xong để hoàn tác.
pub async fn list(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(query): Query<KitchenQuery>,
) -> AppResult<Json<KitchenDto>> {
    let station_id = query.station_id.ok_or_else(|| bad("Cần chọn trạm (stationId)."))?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let station: Option<Uuid> = sqlx::query_scalar("SELECT id FROM stations WHERE id = $1")
        .bind(station_id)
        .fetch_optional(&mut *tx)
        .await?;
    if station.is_none() {
        return Err(AppError::NotFound("Không tìm thấy trạm.".to_owned()));
    }
    let now: DateTime<Utc> = sqlx::query_scalar("SELECT now()").fetch_one(&mut *tx).await?;

    let pending: Vec<KitchenLine> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_LINE} WHERE l.station_id = $1 AND l.status = 'sent' AND o.shop_id = $2 \
           AND o.status IN ('open', 'paid') \
         ORDER BY l.sent_at, l.created_at, l.id"
    )))
    .bind(station_id)
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    // Món xong 30 phút gần nhất. Không có index theo `done_at` (cần migration): giới hạn đơn đã trả trong hai ngày
    // làm việc gần nhất để chỉ đọc đơn mới; đơn trả từ trước đó không thể còn món vừa xong.
    let done: Vec<KitchenLine> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_LINE} WHERE l.station_id = $1 AND l.status = 'done' AND l.done_at > {UNDO_SQL} AND o.shop_id = $2 \
           AND (o.status = 'open' OR (o.status = 'paid' AND o.business_date >= business_date(now()) - 1)) \
         ORDER BY l.done_at DESC, l.id"
    )))
    .bind(station_id)
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    let pending = group_by_order(&mut tx, pending).await?;
    let done = group_by_order(&mut tx, done).await?;
    tx.commit().await?;
    Ok(Json(KitchenDto { now, pending, done }))
}

/// Khoá chia sẻ đơn của quán người dùng được làm việc; đơn đã huỷ / huỷ hoá đơn → 409.
async fn lock_for_kitchen(tx: &mut Tx, current: &CurrentUser, id: Uuid) -> AppResult<()> {
    let order: (Uuid, String) = sqlx::query_as("SELECT shop_id, status FROM orders WHERE id = $1 FOR SHARE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound(NOT_FOUND.to_owned()))?;
    require_shop(tx, current, order.0, ShopAccess::Work).await?;
    if order.1 == "merged" {
        return Err(AppError::Conflict(
            "Đơn đã gộp vào đơn khác. Tải lại màn Bếp.".to_owned(),
        ));
    }
    if order.1 != "open" && order.1 != "paid" {
        return Err(AppError::Conflict("Đơn đã huỷ.".to_owned()));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct DoneInput {
    done: bool,
}

/// `done: true`: món `sent` → `done`. `done: false` (hoàn tác): món `done` → `sent`, chỉ trong 30 phút sau khi xong.
/// Không cần / không đổi `version` của đơn.
pub async fn set_line_done(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((id, line_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<DoneInput>,
) -> AppResult<StatusCode> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    lock_for_kitchen(&mut tx, &current, id).await?;
    let sql = if body.done {
        "UPDATE order_lines SET status = 'done', done_at = now(), updated_at = now() \
         WHERE id = $1 AND order_id = $2 AND status = 'sent'"
            .to_owned()
    } else {
        format!(
            "UPDATE order_lines SET status = 'sent', done_at = NULL, updated_at = now() \
             WHERE id = $1 AND order_id = $2 AND status = 'done' AND done_at > {UNDO_SQL}"
        )
    };
    let changed = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(line_id)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if changed == 0 {
        let status: String = sqlx::query_scalar("SELECT status FROM order_lines WHERE id = $1 AND order_id = $2")
            .bind(line_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound(LINE_NOT_FOUND.to_owned()))?;
        let message = match (body.done, status.as_str()) {
            (true, "done") => "Món đã xong rồi.",
            (false, "done") => "Món xong quá 30 phút, không hoàn tác được.",
            (false, "sent") => "Món chưa xong.",
            _ => "Món chưa gửi bếp hoặc đã huỷ.",
        };
        return Err(AppError::Conflict(message.to_owned()));
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderDoneInput {
    station_id: Uuid,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderDoneDto {
    /// Số món vừa đánh dấu xong.
    pub done: u64,
}

/// Xong cả đơn: mọi món `sent` của đơn ở trạm đã chọn → `done`. Không còn món chờ → 409.
pub async fn set_order_done(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<OrderDoneInput>,
) -> AppResult<Json<OrderDoneDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    lock_for_kitchen(&mut tx, &current, id).await?;
    let done = sqlx::query(
        "UPDATE order_lines SET status = 'done', done_at = now(), updated_at = now() \
         WHERE order_id = $1 AND station_id = $2 AND status = 'sent'",
    )
    .bind(id)
    .bind(body.station_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if done == 0 {
        return Err(AppError::Conflict("Đơn không còn món chờ ở trạm này.".to_owned()));
    }
    tx.commit().await?;
    Ok(Json(OrderDoneDto { done }))
}
