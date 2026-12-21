//! Phiếu kho (docs/plans/inventory.md mục 2, 5; Q8–Q10, Q13, Q20–Q22, Q27–Q29): nhập (`receipt`), huỷ / hao hụt
//! (`waste`), kiểm (`count`), chuyển quán (`transfer`).
//!
//! - Nháp: tạo / sửa / xoá tự do, chưa đụng kho. Mã `NK|HH|KK|CK-<mã quán>-yyyymmdd-001` cấp lúc tạo theo ngày làm việc.
//! - Hoàn tất: tính vào kho (biến động + tồn, cùng transaction), khoá phiếu. Kiểm kho lấy số máy lúc này (Q9).
//! - Huỷ phiếu đã hoàn tất: biến động `doc_reversal` đúng số đã ghi + lý do.
//! - Quyền: xem — ai làm ở quán (phiếu chuyển đã hoàn tất: cả quán nhận); tạo — Quản lý (Nhân viên chỉ nháp kiểm /
//!   huỷ); sửa / xoá nháp — người tạo hoặc Quản lý; hoàn tất / huỷ — Quản lý ở quán phiếu (chuyển: quán gửi, Q29).
//!   Thành tiền / giá trị chỉ Quản lý trở lên thấy (Q14).
use crate::audit::{self, Entry};
use crate::auth::{CurrentUser, MANAGER};
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::routes::audit_log::Page;
use crate::routes::orders::{is_manager, normalize_reason};
use crate::routes::shops::{require_shop, ShopAccess};
use crate::routes::stock::{Ledger, Source};
use crate::state::AppState;
use crate::stock;
use crate::validate::{self, bad};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const MAX_LINES: usize = 200;
const MAX_INPUT: i64 = 1_000_000_000;
const MAX_QUANTITY: i64 = 1_000_000_000_000;
const MAX_AMOUNT: i64 = 1_000_000_000_000;
const NOT_FOUND: &str = "Không tìm thấy phiếu kho.";
const REASONS: [&str; 5] = ["spoiled", "expired", "spilled", "remade", "other"];

// ----------------------------------------------------------------------
// DTO.

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct LineDto {
    pub id: Uuid,
    pub ingredient_id: Uuid,
    pub ingredient_name: String,
    pub base_unit: String,
    /// Đơn vị nhập chụp lúc ghi (`null`: đơn vị gốc) và hệ số.
    pub unit_name: Option<String>,
    pub unit_factor: i32,
    pub input_quantity: Option<i64>,
    /// Số lượng theo đơn vị gốc (`input_quantity × unit_factor`); phiếu kiểm: `null`.
    pub quantity: Option<i64>,
    /// Thành tiền dòng (phiếu nhập). Chỉ Quản lý trở lên.
    pub amount: Option<i64>,
    /// Phiếu kiểm: số đếm được; `expected` = số máy lúc hoàn tất.
    pub counted: Option<i64>,
    pub expected: Option<i64>,
    pub reason: Option<String>,
    pub note: Option<String>,
    /// Giá trị đã ghi vào kho của quán phiếu lúc hoàn tất (âm = xuất). Chỉ Quản lý trở lên.
    pub value: Option<i64>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StockDocDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub kind: String,
    pub code: String,
    pub business_date: NaiveDate,
    pub status: String,
    pub to_shop_id: Option<Uuid>,
    pub to_shop_name: Option<String>,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub supplier_invoice_no: Option<String>,
    pub supplier_invoice_date: Option<NaiveDate>,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_by: Option<Uuid>,
    pub completed_by_name: Option<String>,
    pub completed_at: Option<DateTime<Utc>>,
    pub cancelled_by: Option<Uuid>,
    pub cancelled_by_name: Option<String>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub cancel_reason: Option<String>,
    pub line_count: i64,
    /// Σ thành tiền (phiếu nhập). Chỉ Quản lý trở lên.
    pub total_amount: Option<i64>,
    /// Σ giá trị đã ghi (sau hoàn tất). Chỉ Quản lý trở lên.
    pub total_value: Option<i64>,
    /// Chỉ có khi xem một phiếu (không có trong danh sách).
    #[sqlx(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<LineDto>>,
}

impl StockDocDto {
    fn for_user(mut self, current: &CurrentUser) -> Self {
        if !is_manager(current) {
            self.total_amount = None;
            self.total_value = None;
            for line in self.lines.iter_mut().flatten() {
                line.amount = None;
                line.value = None;
            }
        }
        self
    }
}

const SELECT_DOC: &str = "SELECT d.id, d.shop_id, s.name AS shop_name, d.kind, d.code, d.business_date, d.status, \
      d.to_shop_id, ts.name AS to_shop_name, d.supplier_id, sp.name AS supplier_name, d.supplier_invoice_no, \
      d.supplier_invoice_date, d.note, d.created_by, cu.display_name AS created_by_name, d.created_at, d.updated_at, \
      d.completed_by, pu.display_name AS completed_by_name, d.completed_at, d.cancelled_by, \
      xu.display_name AS cancelled_by_name, d.cancelled_at, d.cancel_reason, \
      (SELECT count(*) FROM stock_doc_lines l WHERE l.doc_id = d.id) AS line_count, \
      (SELECT SUM(l.amount)::bigint FROM stock_doc_lines l WHERE l.doc_id = d.id) AS total_amount, \
      (SELECT SUM(l.value)::bigint FROM stock_doc_lines l WHERE l.doc_id = d.id) AS total_value \
    FROM stock_docs d \
    JOIN shops s ON s.id = d.shop_id \
    LEFT JOIN shops ts ON ts.id = d.to_shop_id \
    LEFT JOIN suppliers sp ON sp.id = d.supplier_id \
    JOIN users cu ON cu.id = d.created_by \
    LEFT JOIN users pu ON pu.id = d.completed_by \
    LEFT JOIN users xu ON xu.id = d.cancelled_by";

async fn fetch_doc(tx: &mut Tx, current: &CurrentUser, id: Uuid) -> AppResult<StockDocDto> {
    let mut doc: StockDocDto = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_DOC} WHERE d.id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound(NOT_FOUND.to_owned()))?;
    let lines: Vec<LineDto> = sqlx::query_as(
        "SELECT l.id, l.ingredient_id, i.name AS ingredient_name, i.base_unit, l.unit_name, l.unit_factor, \
           l.input_quantity, l.quantity, l.amount, l.counted, l.expected, l.reason, l.note, l.value \
         FROM stock_doc_lines l JOIN ingredients i ON i.id = l.ingredient_id \
         WHERE l.doc_id = $1 ORDER BY l.sort_order, l.id",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    doc.lines = Some(lines);
    Ok(doc.for_user(current))
}

#[derive(FromRow)]
struct DocHead {
    id: Uuid,
    shop_id: Uuid,
    kind: String,
    code: String,
    status: String,
    to_shop_id: Option<Uuid>,
    created_by: Uuid,
}

async fn doc_head(tx: &mut Tx, id: Uuid) -> AppResult<DocHead> {
    sqlx::query_as(
        "SELECT id, shop_id, kind, code, status, to_shop_id, created_by FROM stock_docs WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound(NOT_FOUND.to_owned()))
}

/// Xem phiếu: làm ở quán phiếu; phiếu chuyển đã hoàn tất / huỷ: cả người làm ở quán nhận.
async fn require_view(tx: &mut Tx, current: &CurrentUser, doc: &DocHead) -> AppResult<()> {
    match require_shop(tx, current, doc.shop_id, ShopAccess::Work).await {
        Ok(_) => Ok(()),
        Err(AppError::NotFound(_)) if doc.status != "draft" && doc.to_shop_id.is_some() => {
            let to_shop = doc.to_shop_id.unwrap_or_default();
            require_shop(tx, current, to_shop, ShopAccess::Work)
                .await
                .map(|_| ())
                .map_err(|_| AppError::NotFound(NOT_FOUND.to_owned()))
        }
        Err(AppError::NotFound(_)) => Err(AppError::NotFound(NOT_FOUND.to_owned())),
        Err(e) => Err(e),
    }
}

/// Sửa / xoá nháp: người tạo (còn làm ở quán) hoặc Quản lý ở quán. Trả tên quán.
async fn require_edit(tx: &mut Tx, current: &CurrentUser, doc: &DocHead) -> AppResult<String> {
    let shop_name = require_shop(tx, current, doc.shop_id, ShopAccess::Work).await?;
    if doc.created_by != current.id && !current.is_owner() && current.role != MANAGER {
        return Err(AppError::Forbidden);
    }
    if doc.status != "draft" {
        return Err(AppError::Conflict(
            "Phiếu đã hoàn tất: không sửa / xoá được, chỉ huỷ phiếu.".to_owned(),
        ));
    }
    Ok(shop_name)
}

fn doc_entry(current: &CurrentUser, action: &'static str, doc: &DocHead, shop_name: &str) -> Entry {
    Entry::user(
        current,
        action,
        "stock_doc",
        doc.id,
        format!("{} · {shop_name}", doc.code),
    )
}

// ----------------------------------------------------------------------
// Kiểm đầu vào.

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LineInput {
    ingredient_id: Uuid,
    /// Đơn vị nhập của nguyên liệu (`null`: đơn vị gốc). Không dùng cho phiếu kiểm.
    unit_id: Option<Uuid>,
    /// Nhập / huỷ / chuyển: số lượng theo đơn vị đã chọn.
    input_quantity: Option<i64>,
    /// Nhập: thành tiền dòng (đồng).
    amount: Option<i64>,
    /// Kiểm: số đếm được (đơn vị gốc).
    counted: Option<i64>,
    /// Huỷ: `spoiled` | `expired` | `spilled` | `remade` | `other` (`other` bắt buộc `note`).
    reason: Option<String>,
    note: Option<String>,
}

/// Dòng đã kiểm theo loại phiếu (chưa đổi đơn vị).
#[derive(Debug, PartialEq, Eq)]
struct CheckedLine {
    ingredient_id: Uuid,
    unit_id: Option<Uuid>,
    input_quantity: Option<i64>,
    amount: Option<i64>,
    counted: Option<i64>,
    reason: Option<String>,
    note: Option<String>,
}

/// Kiểm một dòng theo loại phiếu (hàm thuần): trường bắt buộc / không được có, khoảng giá trị.
fn check_line(kind: &str, line: &LineInput) -> Result<CheckedLine, &'static str> {
    let note = validate::normalize_note(line.note.as_deref())?;
    let reason = validate::optional(line.reason.as_deref()).map(str::to_owned);
    let input = |required: bool| -> Result<Option<i64>, &'static str> {
        match line.input_quantity {
            Some(q) if (1..=MAX_INPUT).contains(&q) => Ok(Some(q)),
            Some(_) => Err("Số lượng mỗi dòng từ 1 đến 1.000.000.000."),
            None if required => Err("Dòng phiếu thiếu số lượng."),
            None => Ok(None),
        }
    };
    let mut out = CheckedLine {
        ingredient_id: line.ingredient_id,
        unit_id: line.unit_id,
        input_quantity: None,
        amount: None,
        counted: None,
        reason: None,
        note: None,
    };
    match kind {
        "receipt" => {
            out.input_quantity = input(true)?;
            match line.amount {
                Some(a) if (0..=MAX_AMOUNT).contains(&a) => out.amount = Some(a),
                Some(_) => return Err("Thành tiền không hợp lệ."),
                None => return Err("Dòng phiếu nhập thiếu thành tiền."),
            }
            if line.counted.is_some() || reason.is_some() || note.is_some() {
                return Err("Dòng phiếu nhập chỉ có số lượng và thành tiền.");
            }
        }
        "waste" => {
            out.input_quantity = input(true)?;
            let reason = reason.ok_or("Dòng phiếu huỷ cần lý do.")?;
            if !REASONS.contains(&reason.as_str()) {
                return Err("Lý do huỷ không hợp lệ.");
            }
            if reason == "other" && note.is_none() {
                return Err("Lý do \"Khác\" cần ghi chú.");
            }
            if line.amount.is_some() || line.counted.is_some() {
                return Err("Dòng phiếu huỷ chỉ có số lượng, lý do, ghi chú.");
            }
            out.reason = Some(reason);
            out.note = note;
        }
        "transfer" => {
            out.input_quantity = input(true)?;
            if line.amount.is_some() || line.counted.is_some() || reason.is_some() || note.is_some() {
                return Err("Dòng phiếu chuyển chỉ có số lượng.");
            }
        }
        "count" => {
            match line.counted {
                Some(c) if (0..=MAX_QUANTITY).contains(&c) => out.counted = Some(c),
                Some(_) => return Err("Số đếm được không hợp lệ."),
                None => return Err("Dòng phiếu kiểm thiếu số đếm được."),
            }
            if line.unit_id.is_some() || input(false)?.is_some() || line.amount.is_some() || reason.is_some() {
                return Err("Dòng phiếu kiểm chỉ có số đếm được (đơn vị gốc) và ghi chú.");
            }
            out.note = note;
        }
        _ => return Err("Loại phiếu không hợp lệ."),
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocInput {
    /// Phiếu chuyển: quán nhận.
    to_shop_id: Option<Uuid>,
    /// Phiếu nhập: nhà cung cấp (không bắt buộc), số / ngày hoá đơn NCC.
    supplier_id: Option<Uuid>,
    supplier_invoice_no: Option<String>,
    supplier_invoice_date: Option<NaiveDate>,
    note: Option<String>,
    #[serde(default)]
    lines: Vec<LineInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDocInput {
    kind: String,
    #[serde(flatten)]
    doc: DocInput,
}

struct CheckedHeader {
    to_shop_id: Option<Uuid>,
    supplier_id: Option<Uuid>,
    supplier_invoice_no: Option<String>,
    supplier_invoice_date: Option<NaiveDate>,
    note: Option<String>,
}

/// Dòng sẵn sàng ghi: đã đổi đơn vị.
struct ResolvedLine {
    checked: CheckedLine,
    unit_name: Option<String>,
    unit_factor: i32,
    quantity: Option<i64>,
}

/// Kiểm đầu phiếu + dòng, đối chiếu quán nhận / NCC / nguyên liệu / đơn vị trong DB (RLS: chỉ của cửa hàng này).
async fn check_doc(
    tx: &mut Tx,
    kind: &str,
    shop_id: Uuid,
    input: &DocInput,
) -> AppResult<(CheckedHeader, Vec<ResolvedLine>)> {
    let note = validate::optional(input.note.as_deref())
        .map(|v| validate::normalize_text(v, 500, "", "Ghi chú tối đa 500 ký tự."))
        .transpose()
        .map_err(bad)?;
    let invoice_no = validate::optional(input.supplier_invoice_no.as_deref())
        .map(|v| validate::normalize_text(v, 50, "", "Số hoá đơn NCC tối đa 50 ký tự."))
        .transpose()
        .map_err(bad)?;
    if kind == "transfer" {
        let to_shop = input
            .to_shop_id
            .ok_or_else(|| bad("Phiếu chuyển cần chọn quán nhận."))?;
        if to_shop == shop_id {
            return Err(bad("Quán nhận phải khác quán gửi."));
        }
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM shops WHERE id = $1)")
            .bind(to_shop)
            .fetch_one(&mut **tx)
            .await?;
        if !exists {
            return Err(bad("Quán nhận không tồn tại."));
        }
    } else if input.to_shop_id.is_some() {
        return Err(bad("Chỉ phiếu chuyển mới chọn quán nhận."));
    }
    if kind == "receipt" {
        if let Some(supplier) = input.supplier_id {
            let active: Option<bool> = sqlx::query_scalar("SELECT active FROM suppliers WHERE id = $1")
                .bind(supplier)
                .fetch_optional(&mut **tx)
                .await?;
            match active {
                None => return Err(bad("Nhà cung cấp không tồn tại.")),
                Some(false) => return Err(bad("Nhà cung cấp đã ngừng giao dịch.")),
                Some(true) => {}
            }
        }
    } else if input.supplier_id.is_some() || invoice_no.is_some() || input.supplier_invoice_date.is_some() {
        return Err(bad("Chỉ phiếu nhập mới có nhà cung cấp / hoá đơn NCC."));
    }

    if input.lines.len() > MAX_LINES {
        return Err(bad("Tối đa 200 dòng mỗi phiếu."));
    }
    let checked: Vec<CheckedLine> = input
        .lines
        .iter()
        .map(|l| check_line(kind, l))
        .collect::<Result<_, _>>()
        .map_err(bad)?;
    let mut seen = HashSet::new();
    if !checked.iter().all(|l| seen.insert(l.ingredient_id)) {
        return Err(bad("Mỗi nguyên liệu chỉ một dòng trong phiếu."));
    }
    let ids: Vec<Uuid> = checked.iter().map(|l| l.ingredient_id).collect();
    let actives: HashMap<Uuid, bool> =
        sqlx::query_as::<_, (Uuid, bool)>("SELECT id, active FROM ingredients WHERE id = ANY($1)")
            .bind(&ids)
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .collect();
    let unit_ids: Vec<Uuid> = checked.iter().filter_map(|l| l.unit_id).collect();
    let units: HashMap<Uuid, (Uuid, String, i32)> = sqlx::query_as::<_, (Uuid, Uuid, String, i32)>(
        "SELECT id, ingredient_id, name, factor FROM ingredient_units WHERE id = ANY($1)",
    )
    .bind(&unit_ids)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .map(|(id, ingredient, name, factor)| (id, (ingredient, name, factor)))
    .collect();

    let mut lines = Vec::with_capacity(checked.len());
    for line in checked {
        match actives.get(&line.ingredient_id) {
            None => return Err(bad("Nguyên liệu không tồn tại.")),
            Some(false) => return Err(bad("Nguyên liệu đã ngừng dùng: không thêm vào phiếu được.")),
            Some(true) => {}
        }
        let (unit_name, unit_factor) = match line.unit_id {
            None => (None, 1),
            Some(unit) => match units.get(&unit) {
                Some((ingredient, name, factor)) if *ingredient == line.ingredient_id => (Some(name.clone()), *factor),
                _ => return Err(bad("Đơn vị không thuộc nguyên liệu này.")),
            },
        };
        let quantity = match line.input_quantity {
            Some(q) => {
                let base = q * i64::from(unit_factor);
                if base > MAX_QUANTITY {
                    return Err(bad("Số lượng quy ra đơn vị gốc quá lớn."));
                }
                Some(base)
            }
            None => None,
        };
        lines.push(ResolvedLine {
            checked: line,
            unit_name,
            unit_factor,
            quantity,
        });
    }
    let header = CheckedHeader {
        to_shop_id: input.to_shop_id,
        supplier_id: input.supplier_id,
        supplier_invoice_no: invoice_no,
        supplier_invoice_date: input.supplier_invoice_date,
        note,
    };
    Ok((header, lines))
}

async fn insert_lines(tx: &mut Tx, tenant_id: Uuid, doc_id: Uuid, lines: &[ResolvedLine]) -> AppResult<()> {
    for (i, line) in lines.iter().enumerate() {
        let c = &line.checked;
        sqlx::query(
            "INSERT INTO stock_doc_lines (id, tenant_id, doc_id, ingredient_id, unit_name, unit_factor, input_quantity, \
               quantity, amount, counted, reason, note, sort_order) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(doc_id)
        .bind(c.ingredient_id)
        .bind(&line.unit_name)
        .bind(line.unit_factor)
        .bind(c.input_quantity)
        .bind(line.quantity)
        .bind(c.amount)
        .bind(c.counted)
        .bind(&c.reason)
        .bind(&c.note)
        .bind(i as i32)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

// ----------------------------------------------------------------------
// Handler.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    kind: Option<String>,
    status: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
}

/// Phiếu của quán (kể cả phiếu chuyển đến đã hoàn tất / huỷ), mới nhất trước. Ai làm ở quán cũng xem được.
pub async fn list(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Page<StockDocDto>>> {
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(50).clamp(1, 200);
    let kind = validate::optional(q.kind.as_deref());
    let status = validate::optional(q.status.as_deref());
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, ShopAccess::Work).await?;
    const FILTER: &str = "(d.shop_id = $1 OR (d.to_shop_id = $1 AND d.status <> 'draft')) \
       AND ($2::text IS NULL OR d.kind = $2) AND ($3::text IS NULL OR d.status = $3)";
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM stock_docs d WHERE {FILTER}"
    )))
    .bind(shop_id)
    .bind(kind)
    .bind(status)
    .fetch_one(&mut *tx)
    .await?;
    let items: Vec<StockDocDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_DOC} WHERE {FILTER} ORDER BY d.created_at DESC, d.id DESC LIMIT $4 OFFSET $5"
    )))
    .bind(shop_id)
    .bind(kind)
    .bind(status)
    .bind(page_size)
    .bind((page - 1) * page_size)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let items = items.into_iter().map(|d| d.for_user(&current)).collect();
    Ok(Json(Page { items, total }))
}

/// Tạo phiếu nháp, cấp mã theo ngày làm việc. Quản lý: mọi loại; Nhân viên: chỉ kiểm / huỷ (Q13).
pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
    Json(body): Json<CreateDocInput>,
) -> AppResult<Json<StockDocDto>> {
    let kind = body.kind.as_str();
    let prefix = stock::doc_prefix(kind).ok_or_else(|| bad("Loại phiếu không hợp lệ."))?;
    let access = if matches!(kind, "count" | "waste") {
        ShopAccess::Work
    } else {
        ShopAccess::Manage
    };
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    require_shop(&mut tx, &current, shop_id, access).await?;
    let (header, lines) = check_doc(&mut tx, kind, shop_id, &body.doc).await?;
    let shop_code: String = sqlx::query_scalar("SELECT code FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_one(&mut *tx)
        .await?;
    let (business_date, number): (NaiveDate, i32) = sqlx::query_as(
        "INSERT INTO stock_doc_counters (tenant_id, shop_id, kind, business_date, last_no) \
         VALUES ($1, $2, $3, business_date(now()), 1) \
         ON CONFLICT (tenant_id, shop_id, kind, business_date) \
           DO UPDATE SET last_no = stock_doc_counters.last_no + 1 \
         RETURNING business_date, last_no",
    )
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(kind)
    .fetch_one(&mut *tx)
    .await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO stock_docs (id, tenant_id, shop_id, kind, business_date, code, to_shop_id, supplier_id, \
           supplier_invoice_no, supplier_invoice_date, note, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(shop_id)
    .bind(kind)
    .bind(business_date)
    .bind(stock::doc_code(prefix, &shop_code, business_date, number))
    .bind(header.to_shop_id)
    .bind(header.supplier_id)
    .bind(&header.supplier_invoice_no)
    .bind(header.supplier_invoice_date)
    .bind(&header.note)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    insert_lines(&mut tx, current.tenant_id, id, &lines).await?;
    let dto = fetch_doc(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

pub async fn get_doc(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<StockDocDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let doc = doc_head(&mut tx, id).await?;
    require_view(&mut tx, &current, &doc).await?;
    let dto = fetch_doc(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// Sửa phiếu nháp: thay toàn bộ đầu phiếu và dòng (trường thiếu = trống). Loại phiếu không đổi.
pub async fn update(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DocInput>,
) -> AppResult<Json<StockDocDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let doc = doc_head(&mut tx, id).await?;
    require_edit(&mut tx, &current, &doc).await?;
    let (header, lines) = check_doc(&mut tx, &doc.kind, doc.shop_id, &body).await?;
    sqlx::query(
        "UPDATE stock_docs SET to_shop_id = $2, supplier_id = $3, supplier_invoice_no = $4, \
           supplier_invoice_date = $5, note = $6, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(header.to_shop_id)
    .bind(header.supplier_id)
    .bind(&header.supplier_invoice_no)
    .bind(header.supplier_invoice_date)
    .bind(&header.note)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM stock_doc_lines WHERE doc_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_lines(&mut tx, current.tenant_id, id, &lines).await?;
    let dto = fetch_doc(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

/// Xoá hẳn phiếu nháp (Q28: chưa đụng kho), có nhật ký.
pub async fn delete(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let doc = doc_head(&mut tx, id).await?;
    let shop_name = require_edit(&mut tx, &current, &doc).await?;
    let lines: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_doc_lines WHERE doc_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM stock_docs WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let entry = doc_entry(&current, "stock_doc.delete", &doc, &shop_name)
        .changes(json!({ "kind": doc.kind, "code": doc.code, "lines": lines }));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(FromRow)]
struct DocLine {
    id: Uuid,
    ingredient_id: Uuid,
    quantity: Option<i64>,
    amount: Option<i64>,
    counted: Option<i64>,
}

/// Hoàn tất phiếu nháp: ghi vào kho (Q21: tính lúc hoàn tất), khoá phiếu. Quản lý ở quán phiếu (chuyển: quán gửi).
pub async fn complete(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<StockDocDto>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let doc = doc_head(&mut tx, id).await?;
    let shop_name = require_shop(&mut tx, &current, doc.shop_id, ShopAccess::Manage).await?;
    if doc.status != "draft" {
        return Err(AppError::Conflict("Phiếu đã hoàn tất hoặc đã huỷ.".to_owned()));
    }
    let lines: Vec<DocLine> = sqlx::query_as(
        "SELECT id, ingredient_id, quantity, amount, counted FROM stock_doc_lines WHERE doc_id = $1 \
         ORDER BY sort_order, id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    if lines.is_empty() {
        return Err(bad("Phiếu chưa có dòng nào."));
    }
    let shop = doc.shop_id;
    let to_shop = doc.to_shop_id;
    let keys = lines
        .iter()
        .flat_map(|l| std::iter::once((shop, l.ingredient_id)).chain(to_shop.map(|t| (t, l.ingredient_id))));
    let mut ledger = Ledger::lock(&mut tx, current.tenant_id, keys.collect::<Vec<_>>()).await?;
    let source = Source::Doc(id);
    let mut total_value: i64 = 0;
    for line in &lines {
        let ing = line.ingredient_id;
        let q = line.quantity.unwrap_or_default();
        let mut expected = None;
        let value = match doc.kind.as_str() {
            "receipt" => {
                let d = ledger.stock(shop, ing).receive(q, line.amount.unwrap_or_default());
                ledger.push(shop, ing, "receipt", d, source);
                d.value
            }
            "waste" => {
                let d = ledger.stock(shop, ing).issue(q);
                ledger.push(shop, ing, "waste", d, source);
                d.value
            }
            "count" => {
                let st = ledger.stock(shop, ing);
                expected = Some(st.quantity);
                match st.count(line.counted.unwrap_or_default()) {
                    Some(d) => {
                        ledger.push(shop, ing, "count", d, source);
                        d.value
                    }
                    None => 0,
                }
            }
            _ => {
                // Chuyển (Q10): xuất ở quán gửi theo giá vốn bình quân, nhập ở quán nhận đúng giá trị đó.
                let to = to_shop.ok_or_else(|| AppError::Internal(anyhow::anyhow!("phiếu chuyển thiếu quán nhận")))?;
                let out = ledger.stock(shop, ing).issue(q);
                ledger.push(shop, ing, "transfer_out", out, source);
                let inn = ledger.stock(to, ing).receive(q, -out.value);
                ledger.push(to, ing, "transfer_in", inn, source);
                out.value
            }
        };
        total_value += value;
        sqlx::query("UPDATE stock_doc_lines SET value = $2, expected = $3 WHERE id = $1")
            .bind(line.id)
            .bind(value)
            .bind(expected)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE stock_docs SET status = 'done', completed_by = $2, completed_at = now(), updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    ledger.save(&mut tx, &current).await?;
    let entry = doc_entry(&current, "stock_doc.complete", &doc, &shop_name).changes(json!({
        "kind": doc.kind,
        "code": doc.code,
        "lines": lines.len(),
        "totalValue": total_value,
        "toShopId": to_shop,
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_doc(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[derive(Deserialize)]
pub struct CancelInput {
    reason: Option<String>,
}

/// Huỷ phiếu đã hoàn tất (Q8): biến động `doc_reversal` đúng số lượng + giá trị đã ghi (cả quán nhận nếu là phiếu
/// chuyển), bắt buộc lý do. Quản lý ở quán phiếu.
pub async fn cancel(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<CancelInput>,
) -> AppResult<Json<StockDocDto>> {
    let reason = normalize_reason(body.reason.as_deref(), true)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let doc = doc_head(&mut tx, id).await?;
    let shop_name = require_shop(&mut tx, &current, doc.shop_id, ShopAccess::Manage).await?;
    match doc.status.as_str() {
        "done" => {}
        "draft" => return Err(bad("Phiếu nháp chưa tính vào kho: xoá phiếu thay vì huỷ.")),
        _ => return Err(AppError::Conflict("Phiếu đã huỷ.".to_owned())),
    }
    let recorded: Vec<(Uuid, Uuid, i64, i64)> = sqlx::query_as(
        "SELECT shop_id, ingredient_id, quantity_delta, value_delta FROM stock_movements \
         WHERE doc_id = $1 AND kind <> 'doc_reversal' ORDER BY created_at, id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let mut ledger = Ledger::lock(
        &mut tx,
        current.tenant_id,
        recorded.iter().map(|m| (m.0, m.1)).collect::<Vec<_>>(),
    )
    .await?;
    for (shop_id, ingredient_id, quantity, value) in recorded {
        let d = ledger
            .stock(shop_id, ingredient_id)
            .reverse(stock::Delta { quantity, value });
        ledger.push(shop_id, ingredient_id, "doc_reversal", d, Source::Doc(id));
    }
    sqlx::query(
        "UPDATE stock_docs SET status = 'cancelled', cancelled_by = $2, cancelled_at = now(), cancel_reason = $3, \
           updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(current.id)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    ledger.save(&mut tx, &current).await?;
    let entry = doc_entry(&current, "stock_doc.cancel", &doc, &shop_name).changes(json!({
        "kind": doc.kind,
        "code": doc.code,
        "status": { "from": "done", "to": "cancelled" },
        "reason": reason,
    }));
    audit::record(&mut tx, &entry).await?;
    let dto = fetch_doc(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> LineInput {
        LineInput {
            ingredient_id: Uuid::nil(),
            unit_id: None,
            input_quantity: None,
            amount: None,
            counted: None,
            reason: None,
            note: None,
        }
    }

    #[test]
    fn lines_by_kind() {
        let receipt = LineInput {
            input_quantity: Some(2),
            amount: Some(50_000),
            ..line()
        };
        assert!(check_line("receipt", &receipt).is_ok());
        assert!(check_line(
            "receipt",
            &LineInput {
                amount: None,
                ..receipt.clone()
            }
        )
        .is_err());
        assert!(check_line(
            "receipt",
            &LineInput {
                amount: Some(-1),
                ..receipt.clone()
            }
        )
        .is_err());
        assert!(check_line(
            "receipt",
            &LineInput {
                input_quantity: Some(0),
                ..receipt.clone()
            }
        )
        .is_err());
        assert!(check_line("transfer", &receipt).is_err());

        let waste = LineInput {
            input_quantity: Some(5),
            reason: Some("spilled".to_owned()),
            ..line()
        };
        assert_eq!(check_line("waste", &waste).unwrap().reason.as_deref(), Some("spilled"));
        let other = LineInput {
            reason: Some("other".to_owned()),
            ..waste.clone()
        };
        assert!(check_line("waste", &other).is_err());
        let other_noted = LineInput {
            note: Some("rơi vỡ".to_owned()),
            ..other
        };
        assert_eq!(
            check_line("waste", &other_noted).unwrap().note.as_deref(),
            Some("rơi vỡ")
        );
        assert!(check_line(
            "waste",
            &LineInput {
                reason: Some("lost".to_owned()),
                ..waste.clone()
            }
        )
        .is_err());
        assert!(check_line("waste", &LineInput { reason: None, ..waste }).is_err());

        let count = LineInput {
            counted: Some(0),
            ..line()
        };
        assert_eq!(check_line("count", &count).unwrap().counted, Some(0));
        assert!(check_line(
            "count",
            &LineInput {
                counted: None,
                ..line()
            }
        )
        .is_err());
        assert!(check_line(
            "count",
            &LineInput {
                input_quantity: Some(1),
                ..count.clone()
            }
        )
        .is_err());
        assert!(check_line(
            "count",
            &LineInput {
                unit_id: Some(Uuid::nil()),
                ..count
            }
        )
        .is_err());

        let transfer = LineInput {
            input_quantity: Some(1),
            ..line()
        };
        assert!(check_line("transfer", &transfer).is_ok());
        assert!(check_line("other", &transfer).is_err());
    }
}
