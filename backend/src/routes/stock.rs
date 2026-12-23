//! Tồn kho theo quán (docs/plans/inventory.md mục 3–5): xem tồn, thẻ kho, mức tồn tối thiểu (Q12), và sổ kho dùng
//! chung (`Ledger`) cho phiếu kho / thanh toán / huỷ hoá đơn.
//!
//! Mọi thay đổi tồn đi qua `Ledger`: khoá dòng `shop_stock` (tạo nếu chưa có) theo thứ tự (nguyên liệu, quán) trong
//! **một** câu lệnh để hai giao dịch song song không deadlock, tính giá vốn bằng `crate::stock`, rồi ghi
//! `stock_movements` (chỉ INSERT) + cập nhật `shop_stock` trong cùng transaction.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::routes::audit_log::Page;
use crate::routes::orders::is_manager;
use crate::routes::shops::{require_shop, ShopAccess};
use crate::state::AppState;
use crate::stock::{self as cost, Delta, SaleLine, Stock};
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use std::collections::{BTreeSet, HashMap};
use uuid::Uuid;

// ----------------------------------------------------------------------
// Sổ kho.

/// Tham chiếu của biến động: phiếu (`doc`) hoặc đơn + dòng món (`sale`, `sale_reversal`).
#[derive(Clone, Copy)]
pub(crate) enum Source {
    Doc(Uuid),
    Order { order_id: Uuid, line_id: Uuid },
}

struct Movement {
    shop_id: Uuid,
    ingredient_id: Uuid,
    kind: &'static str,
    delta: Delta,
    source: Source,
}

/// Các dòng tồn đã khoá trong transaction, cùng biến động chờ ghi. Gọi `save` trước khi commit.
pub(crate) struct Ledger {
    rows: HashMap<(Uuid, Uuid), Stock>,
    movements: Vec<Movement>,
}

impl Ledger {
    /// Tạo (nếu chưa có) rồi khoá các dòng tồn `(quán, nguyên liệu)`, theo thứ tự (nguyên liệu, quán).
    pub(crate) async fn lock(
        tx: &mut Tx,
        tenant_id: Uuid,
        keys: impl IntoIterator<Item = (Uuid, Uuid)>,
    ) -> AppResult<Self> {
        let keys: BTreeSet<(Uuid, Uuid)> = keys.into_iter().collect();
        let (shops, ingredients): (Vec<Uuid>, Vec<Uuid>) = keys.iter().copied().unzip();
        let mut ledger = Self {
            rows: HashMap::new(),
            movements: Vec::new(),
        };
        if keys.is_empty() {
            return Ok(ledger);
        }
        sqlx::query(
            "INSERT INTO shop_stock (tenant_id, shop_id, ingredient_id) \
             SELECT $1, k.shop_id, k.ingredient_id FROM unnest($2::uuid[], $3::uuid[]) AS k (shop_id, ingredient_id) \
             ORDER BY k.ingredient_id, k.shop_id \
             ON CONFLICT DO NOTHING",
        )
        .bind(tenant_id)
        .bind(&shops)
        .bind(&ingredients)
        .execute(&mut **tx)
        .await?;
        let rows: Vec<(Uuid, Uuid, i64, i64, i64)> = sqlx::query_as(
            "SELECT shop_id, ingredient_id, quantity, value, last_cost_per_k FROM shop_stock \
             WHERE (shop_id, ingredient_id) IN (SELECT * FROM unnest($1::uuid[], $2::uuid[])) \
             ORDER BY ingredient_id, shop_id FOR UPDATE",
        )
        .bind(&shops)
        .bind(&ingredients)
        .fetch_all(&mut **tx)
        .await?;
        for (shop_id, ingredient_id, quantity, value, last_cost_per_k) in rows {
            ledger.rows.insert(
                (shop_id, ingredient_id),
                Stock {
                    quantity,
                    value,
                    last_cost_per_k,
                },
            );
        }
        Ok(ledger)
    }

    /// Dòng tồn đã khoá. Gọi với khoá không có trong `lock` là lỗi lập trình.
    pub(crate) fn stock(&mut self, shop_id: Uuid, ingredient_id: Uuid) -> &mut Stock {
        self.rows
            .get_mut(&(shop_id, ingredient_id))
            .expect("dòng tồn phải được khoá trước")
    }

    pub(crate) fn push(
        &mut self,
        shop_id: Uuid,
        ingredient_id: Uuid,
        kind: &'static str,
        delta: Delta,
        source: Source,
    ) {
        self.movements.push(Movement {
            shop_id,
            ingredient_id,
            kind,
            delta,
            source,
        });
    }

    /// Ghi biến động (theo thứ tự đã thêm) và lưu dòng tồn.
    pub(crate) async fn save(self, tx: &mut Tx, current: &CurrentUser) -> AppResult<()> {
        if !self.movements.is_empty() {
            let n = self.movements.len();
            let mut cols = (
                Vec::with_capacity(n),
                Vec::with_capacity(n),
                Vec::with_capacity(n),
                Vec::with_capacity(n),
                Vec::with_capacity(n),
                Vec::with_capacity(n),
            );
            let (mut doc_ids, mut order_ids, mut line_ids) = (Vec::new(), Vec::new(), Vec::new());
            for m in &self.movements {
                cols.0.push(Uuid::new_v4());
                cols.1.push(m.shop_id);
                cols.2.push(m.ingredient_id);
                cols.3.push(m.kind);
                cols.4.push(m.delta.quantity);
                cols.5.push(m.delta.value);
                let (doc, order, line) = match m.source {
                    Source::Doc(id) => (Some(id), None, None),
                    Source::Order { order_id, line_id } => (None, Some(order_id), Some(line_id)),
                };
                doc_ids.push(doc);
                order_ids.push(order);
                line_ids.push(line);
            }
            // `clock_timestamp()` theo từng dòng: thẻ kho xếp theo thứ tự ghi.
            sqlx::query(
                "INSERT INTO stock_movements (id, tenant_id, shop_id, ingredient_id, kind, quantity_delta, value_delta, \
                   doc_id, order_id, order_line_id, created_by, created_at) \
                 SELECT k.id, $1, k.shop_id, k.ingredient_id, k.kind, k.q, k.v, k.doc_id, k.order_id, k.line_id, $2, \
                   clock_timestamp() \
                 FROM unnest($3::uuid[], $4::uuid[], $5::uuid[], $6::text[], $7::bigint[], $8::bigint[], $9::uuid[], \
                   $10::uuid[], $11::uuid[]) WITH ORDINALITY \
                   AS k (id, shop_id, ingredient_id, kind, q, v, doc_id, order_id, line_id, n) \
                 ORDER BY k.n",
            )
            .bind(current.tenant_id)
            .bind(current.id)
            .bind(&cols.0)
            .bind(&cols.1)
            .bind(&cols.2)
            .bind(&cols.3)
            .bind(&cols.4)
            .bind(&cols.5)
            .bind(&doc_ids)
            .bind(&order_ids)
            .bind(&line_ids)
            .execute(&mut **tx)
            .await?;
        }
        let mut shops = Vec::with_capacity(self.rows.len());
        let mut ingredients = Vec::with_capacity(self.rows.len());
        let (mut q, mut v, mut c) = (Vec::new(), Vec::new(), Vec::new());
        for ((shop_id, ingredient_id), s) in &self.rows {
            shops.push(*shop_id);
            ingredients.push(*ingredient_id);
            q.push(s.quantity);
            v.push(s.value);
            c.push(s.last_cost_per_k);
        }
        sqlx::query(
            "UPDATE shop_stock s SET quantity = k.q, value = k.v, last_cost_per_k = k.c, updated_at = now() \
             FROM unnest($1::uuid[], $2::uuid[], $3::bigint[], $4::bigint[], $5::bigint[]) \
               AS k (shop_id, ingredient_id, q, v, c) \
             WHERE s.shop_id = k.shop_id AND s.ingredient_id = k.ingredient_id",
        )
        .bind(&shops)
        .bind(&ingredients)
        .bind(&q)
        .bind(&v)
        .bind(&c)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }
}

// ----------------------------------------------------------------------
// Trừ / đảo kho theo đơn (docs/plans/inventory.md mục 4).

/// Thanh toán (Q5, Q26): trừ kho theo công thức size × số lượng + Σ công thức tuỳ chọn × số lượng của mọi dòng món
/// chưa huỷ; một biến động `sale` cho mỗi (dòng món, nguyên liệu). Món chưa có công thức không trừ (Q7).
pub(crate) async fn deduct_for_order(
    tx: &mut Tx,
    current: &CurrentUser,
    order_id: Uuid,
    shop_id: Uuid,
) -> AppResult<()> {
    let rows: Vec<(Uuid, Uuid, i32, Vec<Uuid>)> = sqlx::query_as(
        "SELECT id, variant_id, quantity, \
           ARRAY(SELECT (e->>'optionId')::uuid FROM jsonb_array_elements(options) e) \
         FROM order_lines WHERE order_id = $1 AND status <> 'void' ORDER BY created_at, id",
    )
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await?;
    let lines: Vec<SaleLine> = rows
        .into_iter()
        .map(|(id, variant_id, quantity, option_ids)| SaleLine {
            id,
            variant_id,
            quantity: i64::from(quantity),
            option_ids,
        })
        .collect();
    let variant_ids: Vec<Uuid> = lines.iter().map(|l| l.variant_id).collect();
    let option_ids: Vec<Uuid> = lines.iter().flat_map(|l| l.option_ids.iter().copied()).collect();
    let recipe_rows: Vec<(Option<Uuid>, Option<Uuid>, Uuid, i64)> = sqlx::query_as(
        "SELECT variant_id, option_id, ingredient_id, quantity FROM recipe_lines \
         WHERE variant_id = ANY($1) OR option_id = ANY($2) ORDER BY sort_order, id",
    )
    .bind(&variant_ids)
    .bind(&option_ids)
    .fetch_all(&mut **tx)
    .await?;
    let mut variant_recipes: HashMap<Uuid, Vec<(Uuid, i64)>> = HashMap::new();
    let mut option_recipes: HashMap<Uuid, Vec<(Uuid, i64)>> = HashMap::new();
    for (variant, option, ingredient, quantity) in recipe_rows {
        if let Some(v) = variant {
            variant_recipes.entry(v).or_default().push((ingredient, quantity));
        } else if let Some(o) = option {
            option_recipes.entry(o).or_default().push((ingredient, quantity));
        }
    }
    let usage = cost::sale_usage(&lines, &variant_recipes, &option_recipes);
    if usage.is_empty() {
        return Ok(());
    }
    let mut ledger = Ledger::lock(
        tx,
        current.tenant_id,
        usage.iter().map(|(_, ingredient, _)| (shop_id, *ingredient)),
    )
    .await?;
    for (line_id, ingredient_id, quantity) in usage {
        let delta = ledger.stock(shop_id, ingredient_id).issue(quantity);
        ledger.push(
            shop_id,
            ingredient_id,
            "sale",
            delta,
            Source::Order { order_id, line_id },
        );
    }
    ledger.save(tx, current).await
}

/// Số ròng đơn đang trừ kho của từng (dòng món, nguyên liệu): Σ `sale` + `sale_reversal`, bỏ cặp đã về 0.
#[derive(FromRow)]
struct NetSale {
    shop_id: Uuid,
    ingredient_id: Uuid,
    line_id: Uuid,
    quantity: i64,
    value: i64,
}

/// Theo thứ tự ghi lần đầu. Gọi khi đang khoá đơn.
async fn net_sales(tx: &mut Tx, order_id: Uuid) -> AppResult<Vec<NetSale>> {
    Ok(sqlx::query_as(
        "SELECT shop_id, ingredient_id, order_line_id AS line_id, SUM(quantity_delta)::bigint AS quantity, \
           SUM(value_delta)::bigint AS value \
         FROM stock_movements WHERE order_id = $1 AND kind IN ('sale', 'sale_reversal') \
         GROUP BY shop_id, ingredient_id, order_line_id \
         HAVING SUM(quantity_delta) <> 0 OR SUM(value_delta) <> 0 \
         ORDER BY MIN(created_at), order_line_id, ingredient_id",
    )
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await?)
}

/// Huỷ hoá đơn đã trả (Q19): đảo số ròng đơn còn đang trừ bằng `sale_reversal`. Đơn chưa từng trả lại món thì đó đúng
/// là các biến động `sale` đã ghi; đơn trả trước khi có kho (không có biến động) thì không làm gì.
pub(crate) async fn reverse_order(tx: &mut Tx, current: &CurrentUser, order_id: Uuid) -> AppResult<()> {
    let sales = net_sales(tx, order_id).await?;
    if sales.is_empty() {
        return Ok(());
    }
    let mut ledger = Ledger::lock(
        tx,
        current.tenant_id,
        sales.iter().map(|s| (s.shop_id, s.ingredient_id)),
    )
    .await?;
    for s in sales {
        let delta = ledger.stock(s.shop_id, s.ingredient_id).reverse(Delta {
            quantity: s.quantity,
            value: s.value,
        });
        let source = Source::Order {
            order_id,
            line_id: s.line_id,
        };
        ledger.push(s.shop_id, s.ingredient_id, "sale_reversal", delta, source);
    }
    ledger.save(tx, current).await
}

/// Món khách trả lại: `quantity` trong `of` suất của dòng `from`, nay là dòng `to` (= `from` khi trả cả dòng).
pub(crate) struct ReturnedLine {
    pub from: Uuid,
    pub to: Uuid,
    pub quantity: i32,
    pub of: i32,
}

/// Kho khi trả lại món đã thanh toán (docs/plans/orders-2b.md mục 3): đảo phần trả lại trên dòng gốc theo số ròng đang
/// trừ (trả nốt cả dòng thì lấy trọn phần dư). `restock = false` (món đã làm): ghi lại `sale` đúng số đó trên dòng trả
/// lại, tồn không đổi. Món không có biến động (chưa có công thức, đơn trả trước khi có kho) thì không ghi gì.
pub(crate) async fn return_lines(
    tx: &mut Tx,
    current: &CurrentUser,
    order_id: Uuid,
    lines: &[ReturnedLine],
    restock: bool,
) -> AppResult<()> {
    let mut parts = Vec::new();
    for s in net_sales(tx, order_id).await? {
        if let Some(line) = lines.iter().find(|l| l.from == s.line_id) {
            let net = Delta {
                quantity: s.quantity,
                value: s.value,
            };
            parts.push((s.shop_id, s.ingredient_id, line, net.portion(line.quantity, line.of)));
        }
    }
    if parts.is_empty() {
        return Ok(());
    }
    let mut ledger = Ledger::lock(tx, current.tenant_id, parts.iter().map(|p| (p.0, p.1))).await?;
    for (shop_id, ingredient_id, line, part) in parts {
        let source = |line_id| Source::Order { order_id, line_id };
        let back = if restock {
            ledger.stock(shop_id, ingredient_id).reverse(part)
        } else {
            // Đảo rồi ghi lại đúng số đó: không chạm dòng tồn, vì tính qua lại khi tồn ≤ 0 sẽ làm sai giá gần nhất.
            Delta {
                quantity: -part.quantity,
                value: -part.value,
            }
        };
        ledger.push(shop_id, ingredient_id, "sale_reversal", back, source(line.from));
        if !restock {
            ledger.push(shop_id, ingredient_id, "sale", part, source(line.to));
        }
    }
    ledger.save(tx, current).await
}

// ----------------------------------------------------------------------
// Xem tồn, thẻ kho.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockRowDto {
    pub ingredient_id: Uuid,
    pub name: String,
    pub base_unit: String,
    pub active: bool,
    /// Đơn vị gốc; âm được (bán khi hết, Q17).
    pub quantity: i64,
    pub min_quantity: Option<i64>,
    #[sqlx(skip)]
    pub below_min: bool,
    /// Giá trị tồn (đồng): chỉ Quản lý trở lên (Q14).
    pub value: Option<i64>,
    /// Giá vốn (đồng / 1.000 đơn vị gốc): bình quân khi tồn > 0, giá gần nhất khi tồn ≤ 0. Chỉ Quản lý trở lên.
    pub avg_cost_per_k: Option<i64>,
}

/// Tồn của mọi nguyên liệu (kể cả đã ngừng: xem `active`) ở quán. Ai làm ở quán cũng xem được; giá trị / giá vốn chỉ
/// Quản lý trở lên.
pub async fn list(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> AppResult<Json<Vec<StockRowDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let mut rows: Vec<StockRowDto> = sqlx::query_as(
        "SELECT i.id AS ingredient_id, i.name, i.base_unit, i.active, COALESCE(s.quantity, 0) AS quantity, \
           s.min_quantity, COALESCE(s.value, 0) AS value, COALESCE(s.last_cost_per_k, 0) AS avg_cost_per_k \
         FROM ingredients i LEFT JOIN shop_stock s ON s.ingredient_id = i.id AND s.shop_id = $1 \
         ORDER BY i.sort_order, lower(i.name), i.id",
    )
    .bind(shop_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let manager = is_manager(&current);
    for row in &mut rows {
        row.below_min = row.min_quantity.is_some_and(|min| row.quantity < min);
        if !manager {
            row.value = None;
            row.avg_cost_per_k = None;
        }
    }
    Ok(Json(rows))
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MovementDto {
    pub id: Uuid,
    /// `receipt` | `sale` | `sale_reversal` | `waste` | `count` | `transfer_out` | `transfer_in` | `doc_reversal`.
    pub kind: String,
    pub quantity_delta: i64,
    /// Tồn (số lượng) sau biến động này.
    pub balance: i64,
    /// Chỉ Quản lý trở lên.
    pub value_delta: Option<i64>,
    /// Giá trị tồn sau biến động này. Chỉ Quản lý trở lên.
    pub value_balance: Option<i64>,
    pub doc_id: Option<Uuid>,
    pub doc_code: Option<String>,
    pub doc_kind: Option<String>,
    pub order_id: Option<Uuid>,
    pub order_code: Option<String>,
    pub created_by: Uuid,
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageQuery {
    page: Option<i64>,
    page_size: Option<i64>,
}

/// Thẻ kho của một nguyên liệu ở quán: biến động mới nhất trước, kèm tồn sau mỗi biến động.
pub async fn movements(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((shop_id, ingredient_id)): Path<(Uuid, Uuid)>,
    Query(q): Query<PageQuery>,
) -> AppResult<Json<Page<MovementDto>>> {
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(50).clamp(1, 200);
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ingredients WHERE id = $1)")
        .bind(ingredient_id)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Err(AppError::NotFound("Không tìm thấy nguyên liệu.".to_owned()));
    }
    let total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM stock_movements WHERE shop_id = $1 AND ingredient_id = $2")
            .bind(shop_id)
            .bind(ingredient_id)
            .fetch_one(&mut *tx)
            .await?;
    let mut items: Vec<MovementDto> = sqlx::query_as(
        "SELECT m.id, m.kind, m.quantity_delta, m.balance, m.value_delta, m.value_balance, m.doc_id, \
           d.code AS doc_code, d.kind AS doc_kind, m.order_id, o.code AS order_code, m.created_by, \
           u.display_name AS created_by_name, m.created_at \
         FROM ( \
           SELECT *, (SUM(quantity_delta) OVER w)::bigint AS balance, (SUM(value_delta) OVER w)::bigint AS value_balance \
           FROM stock_movements WHERE shop_id = $1 AND ingredient_id = $2 \
           WINDOW w AS (ORDER BY created_at, id) \
         ) m \
         JOIN users u ON u.id = m.created_by \
         LEFT JOIN stock_docs d ON d.id = m.doc_id \
         LEFT JOIN orders o ON o.id = m.order_id \
         ORDER BY m.created_at DESC, m.id DESC LIMIT $3 OFFSET $4",
    )
    .bind(shop_id)
    .bind(ingredient_id)
    .bind(page_size)
    .bind((page - 1) * page_size)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    if !is_manager(&current) {
        for m in &mut items {
            m.value_delta = None;
            m.value_balance = None;
        }
    }
    Ok(Json(Page { items, total }))
}

// ----------------------------------------------------------------------
// Mức tồn tối thiểu (T1).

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
