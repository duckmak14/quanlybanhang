//! Trả lại món sau khi đã thanh toán, hoàn tiền một phần (docs/plans/orders-2b.md, việc T2, Q11–Q16).
//!
//! - Quản lý trở lên, bắt buộc lý do, chỉ trong ngày làm việc đã trả tiền; đơn vẫn `paid`.
//! - Chia đơn bằng `order_split::plan_for_order` như lúc tách; phần trả lại ở lại đơn thành dòng `void` + `returned`.
//! - Tiền hoàn = tổng đơn trước − tổng đơn sau, nên sau mọi lần trả lại: Σ đã trả − Σ đã hoàn = `total`.
//! - Kiểm khoản hoàn khi đang khoá đơn: hai yêu cầu song song không hoàn vượt số đã trả.
use crate::audit;
use crate::auth::CurrentUser;
use crate::db;
use crate::error::AppResult;
use crate::reports::allocate_discount;
use crate::routes::order_split::{move_line, plan_for_order, set_order_discount, LinePick};
use crate::routes::orders::{fetch_order, normalize_reason, order_entry, recalc_order, OrderDto};
use crate::routes::payments::{insert_refunds, lock_paid, refundable, PaidMessages, Refundable};
use crate::routes::stock::{self, ReturnedLine};
use crate::state::AppState;
use crate::validate::bad;
use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use uuid::Uuid;

const MESSAGES: PaidMessages = PaidMessages {
    open: "Đơn chưa thanh toán: dùng huỷ món thay vì trả lại món.",
    merged: "Đơn đã gộp vào đơn khác, không có món để trả lại.",
    other_day: "Chỉ trả lại món của hoá đơn trả trong ngày làm việc hôm nay.",
};

#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RefundInput {
    /// Khoản `payment` của đơn được hoàn; tiền hoàn cùng phương thức với khoản này.
    payment_id: Uuid,
    amount: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnInput {
    version: i32,
    lines: Vec<LinePick>,
    reason: Option<String>,
    /// `true`: món chưa làm, cộng lại kho. Mặc định `false`: món đã làm, kho không đổi (Q14).
    #[serde(default)]
    restock: bool,
    #[serde(default)]
    refunds: Vec<RefundInput>,
}

/// Kiểm các khoản hoàn (hàm thuần): mỗi khoản trỏ một khoản đã trả của đơn, không trùng, không vượt phần chưa hoàn;
/// tổng đúng bằng `due`. Trả khoản hoàn (khoản đã trả với `amount` = số hoàn lần này).
fn check_refunds(refunds: &[RefundInput], paid: &[Refundable], due: i64) -> Result<Vec<Refundable>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(refunds.len());
    for r in refunds {
        let Some(p) = paid.iter().find(|p| p.payment_id == r.payment_id) else {
            return Err("Khoản thanh toán cần hoàn không thuộc đơn này.".to_owned());
        };
        if !seen.insert(r.payment_id) {
            return Err("Khoản thanh toán bị chọn hoàn trùng.".to_owned());
        }
        if r.amount < 1 {
            return Err("Số tiền hoàn mỗi khoản phải lớn hơn 0.".to_owned());
        }
        if r.amount > p.amount {
            return Err(format!(
                "Số tiền hoàn ({} đ) vượt số còn hoàn được của khoản đã trả ({} đ).",
                r.amount, p.amount
            ));
        }
        out.push(Refundable {
            amount: r.amount,
            ..p.clone()
        });
    }
    // Mỗi khoản ≤ số đã trả nên cộng không tràn.
    let total: i64 = out.iter().map(|r| r.amount).sum();
    if total != due {
        return Err(format!(
            "Tổng các khoản hoàn ({total} đ) phải bằng đúng tiền hoàn ({due} đ)."
        ));
    }
    Ok(out)
}

/// Chia tiền hoàn cho các dòng trả lại theo tiền dòng (như chia giảm giá cả đơn); Σ luôn đúng bằng `refund`, kể cả khi
/// làm tròn % làm tiền hoàn lệch 1 đ so với tiền các dòng.
fn share_refund(refund: i64, line_totals: &[i64]) -> Vec<i64> {
    let mut shares = allocate_discount(refund, line_totals);
    let left = refund - shares.iter().sum::<i64>();
    if let Some(first) = shares.first_mut() {
        *first += left;
    }
    shares
}

/// Trả lại món của đơn đã thanh toán. Trả đơn sau khi trả lại (vẫn `paid`).
pub async fn return_lines(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<ReturnInput>,
) -> AppResult<Json<OrderDto>> {
    let reason = normalize_reason(body.reason.as_deref(), true)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (order, shop_name) = lock_paid(&mut tx, &current, id, body.version, &MESSAGES).await?;
    let plan = plan_for_order(&mut tx, &order, &body.lines).await?;
    let refund = order.total - plan.rest.total;
    let paid = refundable(&mut tx, id).await?;
    let refunds = check_refunds(&body.refunds, &paid, refund).map_err(|e| bad(&e))?;
    insert_refunds(&mut tx, &current, &order, &refunds).await?;

    let mut returned = Vec::with_capacity(plan.lines.len());
    for line in &plan.lines {
        returned.push(ReturnedLine {
            from: line.line_id,
            to: move_line(&mut tx, line, id).await?,
            quantity: line.quantity,
            of: line.of,
        });
    }
    let ids: Vec<Uuid> = returned.iter().map(|l| l.to).collect();
    sqlx::query(
        "UPDATE order_lines SET status = 'void', returned = true, void_reason = $2, voided_by = $3, \
           voided_at = now(), updated_at = now() WHERE id = ANY($1)",
    )
    .bind(&ids)
    .bind(&reason)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    stock::return_lines(&mut tx, &current, id, &returned, body.restock).await?;
    set_order_discount(&mut tx, id, plan.rest_discount).await?;
    recalc_order(&mut tx, id).await?;

    let dto = fetch_order(&mut tx, id).await?;
    // Tiền hoàn của từng dòng ghi vào nhật ký để báo cáo Thất thoát đọc lại (`routes/reports.rs`).
    let totals: Vec<i64> = ids
        .iter()
        .map(|id| dto.lines.iter().find(|l| l.id == *id).map_or(0, |l| l.line_total))
        .collect();
    let line_refunds: Vec<_> = ids
        .iter()
        .zip(share_refund(refund, &totals))
        .map(|(id, amount)| json!({ "lineId": id, "amount": amount }))
        .collect();
    let refunds: Vec<_> = refunds
        .iter()
        .map(|r| json!({ "method": r.method, "amount": r.amount }))
        .collect();
    let entry = order_entry(&current, "order.return", &order, &shop_name).changes(json!({
        "items": plan.items,
        "amount": refund,
        "total": { "from": order.total, "to": dto.total },
        "restock": body.restock,
        "refunds": refunds,
        "reason": reason,
        "lineRefunds": line_refunds,
    }));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(dto))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paid(id: u128, method: &str, amount: i64) -> Refundable {
        Refundable {
            payment_id: Uuid::from_u128(id),
            method: method.to_owned(),
            amount,
        }
    }

    fn refund(id: u128, amount: i64) -> RefundInput {
        RefundInput {
            payment_id: Uuid::from_u128(id),
            amount,
        }
    }

    #[test]
    fn refunds_must_match_due_and_payments() {
        let p = [paid(1, "cash", 50_000), paid(2, "transfer", 20_000)];
        let ok = check_refunds(&[refund(1, 30_000), refund(2, 1_500)], &p, 31_500).unwrap();
        assert_eq!(ok, vec![paid(1, "cash", 30_000), paid(2, "transfer", 1_500)]);
        let err = |r: &[RefundInput], due| check_refunds(r, &p, due).unwrap_err();
        assert!(err(&[refund(1, 30_000)], 31_500).contains("phải bằng"));
        assert!(err(&[refund(2, 20_001)], 20_001).contains("vượt"));
        assert!(err(&[refund(9, 100)], 100).contains("không thuộc"));
        assert!(err(&[refund(1, 50), refund(1, 50)], 100).contains("trùng"));
        assert!(err(&[refund(1, 0)], 0).contains("lớn hơn 0"));
        assert!(err(&[refund(1, -5), refund(2, 5)], 0).contains("lớn hơn 0"));
        // Số cực lớn không làm tràn phép cộng.
        assert!(err(&[refund(1, i64::MAX), refund(2, i64::MAX)], 10).contains("vượt"));
        // Tiền hoàn 0 đ: không có khoản nào.
        assert!(check_refunds(&[], &p, 0).unwrap().is_empty());
    }

    #[test]
    fn refund_shares_add_up() {
        assert_eq!(share_refund(31_500, &[35_000]), vec![31_500]);
        assert_eq!(share_refund(100, &[1, 1, 1]), vec![98, 1, 1]);
        assert_eq!(
            share_refund(10_000, &[30_000, 30_000, 30_000]),
            vec![3_334, 3_333, 3_333]
        );
        // Lệch 1 đ do làm tròn %, hoặc dòng 0 đ.
        assert_eq!(share_refund(101, &[100]), vec![101]);
        assert_eq!(share_refund(1, &[0, 0]), vec![1, 0]);
        assert_eq!(share_refund(0, &[0]), vec![0]);
    }
}
