//! Báo cáo (docs/plans/reports.md mục 2): công thức thuần, có unit test. Truy vấn ở `routes/reports*.rs`.
//!
//! Phần chung + báo cáo bán hàng do T1 viết; phần **kho + food cost** (T2) ở cuối file, tách bằng tiêu đề riêng.

// ----------------------------------------------------------------------
// Kho + food cost (T2, plan mục 2 "Food cost", "Kho nhập – xuất – tồn").

use serde::Serialize;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Tổng biến động của một (quán, nguyên liệu, loại), trước kỳ (`before`) hoặc trong kỳ.
pub struct MovementSum {
    pub shop_id: Uuid,
    pub ingredient_id: Uuid,
    pub kind: String,
    pub before: bool,
    pub quantity: i64,
    pub value: i64,
}

/// Số lượng (đơn vị gốc) + giá trị (đồng).
#[derive(Serialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct QtyValue {
    pub quantity: i64,
    pub value: i64,
}

impl QtyValue {
    fn add(&mut self, quantity: i64, value: i64) {
        self.quantity += quantity;
        self.value += value;
    }

    fn is_zero(&self) -> bool {
        self.quantity == 0 && self.value == 0
    }
}

/// Nhập – xuất – tồn của một (quán, nguyên liệu) trong kỳ. Mỗi cột là **tổng có dấu** của biến động (xuất là số âm);
/// `closing = opening + Σ các cột`.
#[derive(Serialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StockFlow {
    pub opening: QtyValue,
    pub receipt: QtyValue,
    pub transfer_in: QtyValue,
    /// `sale` + `sale_reversal` (huỷ hoá đơn cộng lại).
    pub sale: QtyValue,
    pub waste: QtyValue,
    pub count: QtyValue,
    pub transfer_out: QtyValue,
    /// Huỷ phiếu đã hoàn tất (mọi loại phiếu).
    pub doc_reversal: QtyValue,
    pub closing: QtyValue,
}

impl StockFlow {
    fn is_zero(&self) -> bool {
        [
            self.opening,
            self.receipt,
            self.transfer_in,
            self.sale,
            self.waste,
            self.count,
            self.transfer_out,
            self.doc_reversal,
            self.closing,
        ]
        .iter()
        .all(QtyValue::is_zero)
    }
}

/// Gom biến động thành nhập – xuất – tồn theo (quán, nguyên liệu). Bỏ dòng mọi cột bằng 0.
pub fn stock_flows(sums: &[MovementSum]) -> BTreeMap<(Uuid, Uuid), StockFlow> {
    let mut flows: BTreeMap<(Uuid, Uuid), StockFlow> = BTreeMap::new();
    for s in sums {
        let flow = flows.entry((s.shop_id, s.ingredient_id)).or_default();
        flow.closing.add(s.quantity, s.value);
        if s.before {
            flow.opening.add(s.quantity, s.value);
            continue;
        }
        let column = match s.kind.as_str() {
            "receipt" => &mut flow.receipt,
            "transfer_in" => &mut flow.transfer_in,
            "sale" | "sale_reversal" => &mut flow.sale,
            "waste" => &mut flow.waste,
            "count" => &mut flow.count,
            "transfer_out" => &mut flow.transfer_out,
            // `doc_reversal` (và loại lạ, nếu có): vẫn vào tồn cuối, hiện ở cột huỷ phiếu.
            _ => &mut flow.doc_reversal,
        };
        column.add(s.quantity, s.value);
    }
    flows.retain(|_, f| !f.is_zero());
    flows
}

/// Tổng **giá trị** các cột của nhiều dòng (số lượng khác đơn vị nên không cộng).
#[derive(Serialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StockFlowValues {
    pub opening: i64,
    pub receipt: i64,
    pub transfer_in: i64,
    pub sale: i64,
    pub waste: i64,
    pub count: i64,
    pub transfer_out: i64,
    pub doc_reversal: i64,
    pub closing: i64,
}

pub fn stock_flow_values<'a>(flows: impl IntoIterator<Item = &'a StockFlow>) -> StockFlowValues {
    let mut t = StockFlowValues::default();
    for f in flows {
        t.opening += f.opening.value;
        t.receipt += f.receipt.value;
        t.transfer_in += f.transfer_in.value;
        t.sale += f.sale.value;
        t.waste += f.waste.value;
        t.count += f.count.value;
        t.transfer_out += f.transfer_out.value;
        t.doc_reversal += f.doc_reversal.value;
        t.closing += f.closing.value;
    }
    t
}

/// Một dòng món đã bán (đơn `paid` trong kỳ, dòng không huỷ): doanh thu **sau** chia giảm giá đơn (Q6) và giá vốn
/// theo công thức đã ghi lúc thanh toán (`−Σ value_delta` của `sale` + `sale_reversal` của dòng).
pub struct SoldLine {
    pub item_id: Uuid,
    pub quantity: i64,
    pub revenue: i64,
    pub cost: i64,
}

/// Food cost theo món. Dòng có giá vốn ≠ 0 là "đã có giá vốn"; dòng không có (chưa có công thức lúc bán, hoặc
/// nguyên liệu chưa có giá) cộng vào `missing_cost_quantity` và không tính vào tỷ lệ.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FoodCostItem {
    pub item_id: Uuid,
    pub quantity: i64,
    pub revenue: i64,
    pub costed_revenue: i64,
    pub cost: i64,
    pub missing_cost_quantity: i64,
}

/// Gom dòng theo món, xếp doanh thu giảm dần (bằng nhau: theo id để ổn định).
pub fn food_cost_items(lines: &[SoldLine]) -> Vec<FoodCostItem> {
    let mut items: BTreeMap<Uuid, FoodCostItem> = BTreeMap::new();
    for l in lines {
        let item = items.entry(l.item_id).or_insert_with(|| FoodCostItem {
            item_id: l.item_id,
            ..Default::default()
        });
        item.quantity += l.quantity;
        item.revenue += l.revenue;
        if l.cost != 0 {
            item.costed_revenue += l.revenue;
            item.cost += l.cost;
        } else {
            item.missing_cost_quantity += l.quantity;
        }
    }
    let mut items: Vec<FoodCostItem> = items.into_values().collect();
    items.sort_by(|a, b| b.revenue.cmp(&a.revenue).then(a.item_id.cmp(&b.item_id)));
    items
}

/// Tỷ lệ `cost / revenue`, làm tròn 4 chữ số thập phân (0,1131 = 11,31 %). Doanh thu ≤ 0 → không có tỷ lệ.
pub fn cost_ratio(cost: i64, revenue: i64) -> Option<f64> {
    if revenue <= 0 {
        return None;
    }
    Some((cost as f64 / revenue as f64 * 10_000.0).round() / 10_000.0)
}

/// Tổng food cost (Q7). `waste_delta` / `count_delta`: Σ `value_delta` trong kỳ của phiếu huỷ / kiểm (kể cả dòng đảo
/// khi huỷ phiếu đó) — âm là mất. `actual = theoretical − waste_delta − count_delta` (kiểm thừa làm giảm).
#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FoodCostSummary {
    pub revenue: i64,
    pub costed_revenue: i64,
    pub missing_cost_revenue: i64,
    pub theoretical_cost: i64,
    pub waste_cost: i64,
    pub count_cost: i64,
    pub actual_cost: i64,
    pub theoretical_ratio: Option<f64>,
    pub actual_ratio: Option<f64>,
    /// Doanh thu − giá vốn theo công thức.
    pub gross_profit: i64,
    /// Doanh thu − giá vốn thực tế.
    pub actual_gross_profit: i64,
}

pub fn food_cost_summary(items: &[FoodCostItem], waste_delta: i64, count_delta: i64) -> FoodCostSummary {
    let revenue: i64 = items.iter().map(|i| i.revenue).sum();
    let costed_revenue: i64 = items.iter().map(|i| i.costed_revenue).sum();
    let theoretical_cost: i64 = items.iter().map(|i| i.cost).sum();
    let waste_cost = -waste_delta;
    let count_cost = -count_delta;
    let actual_cost = theoretical_cost + waste_cost + count_cost;
    FoodCostSummary {
        revenue,
        costed_revenue,
        missing_cost_revenue: revenue - costed_revenue,
        theoretical_cost,
        waste_cost,
        count_cost,
        actual_cost,
        theoretical_ratio: cost_ratio(theoretical_cost, costed_revenue),
        actual_ratio: cost_ratio(actual_cost, costed_revenue),
        gross_profit: revenue - theoretical_cost,
        actual_gross_profit: revenue - actual_cost,
    }
}

#[cfg(test)]
mod stock_tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn sum(shop: u128, ingredient: u128, kind: &str, before: bool, quantity: i64, value: i64) -> MovementSum {
        MovementSum {
            shop_id: id(shop),
            ingredient_id: id(ingredient),
            kind: kind.to_owned(),
            before,
            quantity,
            value,
        }
    }

    fn qv(quantity: i64, value: i64) -> QtyValue {
        QtyValue { quantity, value }
    }

    #[test]
    fn flows_split_by_kind_and_closing_adds_up() {
        let flows = stock_flows(&[
            sum(1, 10, "receipt", true, 500, 15000),
            sum(1, 10, "sale", true, -100, -3000),
            sum(1, 10, "receipt", false, 2000, 60000),
            sum(1, 10, "sale", false, -300, -9000),
            sum(1, 10, "sale_reversal", false, 100, 3000),
            sum(1, 10, "waste", false, -300, -9000),
            sum(1, 10, "count", false, -50, -1500),
            sum(1, 10, "transfer_out", false, -450, -13500),
            sum(1, 10, "doc_reversal", false, 300, 9000),
            sum(2, 10, "transfer_in", false, 450, 13500),
        ]);
        let f = flows[&(id(1), id(10))];
        assert_eq!(f.opening, qv(400, 12000));
        assert_eq!(f.receipt, qv(2000, 60000));
        assert_eq!(f.sale, qv(-200, -6000));
        assert_eq!(f.waste, qv(-300, -9000));
        assert_eq!(f.count, qv(-50, -1500));
        assert_eq!(f.transfer_out, qv(-450, -13500));
        assert_eq!(f.doc_reversal, qv(300, 9000));
        assert_eq!(f.transfer_in, qv(0, 0));
        assert_eq!(f.closing, qv(1700, 51000));
        let g = flows[&(id(2), id(10))];
        assert_eq!(g.transfer_in, qv(450, 13500));
        assert_eq!(g.closing, qv(450, 13500));
        let t = stock_flow_values(flows.values());
        assert_eq!(t.closing, 64500);
        assert_eq!(t.transfer_in + t.transfer_out, 0);
    }

    #[test]
    fn flows_skip_all_zero_rows_but_keep_movement_that_nets_out() {
        let flows = stock_flows(&[
            sum(1, 10, "sale", false, -100, -3000),
            sum(1, 10, "sale_reversal", false, 100, 3000),
            sum(1, 11, "receipt", false, 100, 2000),
            sum(1, 11, "sale", false, -100, -2000),
        ]);
        // Bán rồi huỷ trong kỳ: mọi cột 0 → bỏ. Nhập rồi bán hết: cột khác 0 → giữ, tồn cuối 0.
        assert!(!flows.contains_key(&(id(1), id(10))));
        assert_eq!(flows[&(id(1), id(11))].closing, qv(0, 0));
    }

    #[test]
    fn flows_only_opening() {
        let flows = stock_flows(&[sum(1, 10, "receipt", true, 10, 100)]);
        let f = flows[&(id(1), id(10))];
        assert_eq!(f.opening, f.closing);
        assert_eq!(f.receipt, qv(0, 0));
    }

    fn line(item: u128, quantity: i64, revenue: i64, cost: i64) -> SoldLine {
        SoldLine {
            item_id: id(item),
            quantity,
            revenue,
            cost,
        }
    }

    #[test]
    fn food_cost_flags_lines_without_cost() {
        let items = food_cost_items(&[
            line(1, 2, 63636, 7200),
            line(1, 1, 36364, 0),
            line(2, 1, 30000, 3000),
            line(3, 4, 0, 0),
        ]);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].item_id, id(1));
        assert_eq!(
            (
                items[0].quantity,
                items[0].revenue,
                items[0].costed_revenue,
                items[0].cost
            ),
            (3, 100000, 63636, 7200)
        );
        assert_eq!(items[0].missing_cost_quantity, 1);
        assert_eq!(items[2].item_id, id(3));
        assert_eq!(items[2].missing_cost_quantity, 4);

        let s = food_cost_summary(&items, -9000, -1300);
        assert_eq!(s.revenue, 130000);
        assert_eq!(s.costed_revenue, 93636);
        assert_eq!(s.missing_cost_revenue, 36364);
        assert_eq!(s.theoretical_cost, 10200);
        assert_eq!(s.waste_cost, 9000);
        assert_eq!(s.count_cost, 1300);
        assert_eq!(s.actual_cost, 20500);
        assert_eq!(s.theoretical_ratio, Some(0.1089));
        assert_eq!(s.actual_ratio, Some(0.2189));
        assert_eq!(s.gross_profit, 119800);
        assert_eq!(s.actual_gross_profit, 109500);
    }

    #[test]
    fn count_surplus_lowers_actual_cost_and_empty_has_no_ratio() {
        let s = food_cost_summary(&[], 0, 200);
        assert_eq!(s.actual_cost, -200);
        assert_eq!(s.theoretical_ratio, None);
        assert_eq!(s.actual_ratio, None);
        assert_eq!(cost_ratio(7200, 63636), Some(0.1131));
        assert_eq!(cost_ratio(1, 0), None);
    }
}
