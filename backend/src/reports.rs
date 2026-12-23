//! Báo cáo (docs/plans/reports.md, Giai đoạn 6a): phần chung cho mọi route báo cáo (kỳ, quyền, phạm vi quán) và hàm
//! thuần công thức (có unit test). Route ở `routes/reports.rs` (bán hàng) và `routes/reports_stock.rs` (kho).
//!
//! - Kỳ `[from, to]` là **ngày kinh doanh** (`business_date`: múi giờ + mốc đổi ngày của cửa hàng), cả hai đầu tính,
//!   tối đa `MAX_RANGE_DAYS` ngày. Kỳ trước: cùng độ dài, liền trước `from`.
//! - Quyền: Nhân viên bị chặn (403). `shopId` bỏ trống = mọi quán người đó xem được (Chủ quán: mọi quán; Quản lý: quán
//!   được gán); có `shopId` thì `require_shop` (quán không được gán → 404).
//! - Mọi truy vấn chạy trong `db::tenant_tx` (RLS); lọc quán bằng `shop_id = ANY($1)` với danh sách của `Scope`.
use crate::auth::CurrentUser;
use crate::db::Tx;
use crate::error::AppResult;
use crate::routes::shops::{require_shop, ShopAccess};
use crate::validate::bad;
use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Kỳ báo cáo dài nhất (ngày).
pub const MAX_RANGE_DAYS: i64 = 366;

/// Tham số chung của mọi route báo cáo. `granularity` (timeline), `group_by` (items): route khác bỏ qua.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReportQuery {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub shop_id: Option<Uuid>,
    pub granularity: Option<String>,
    pub group_by: Option<String>,
}

/// Khoảng ngày kinh doanh `[from, to]`, cả hai đầu tính.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

impl Period {
    /// Kiểm kỳ: đủ `from` / `to`, `from ≤ to`, tối đa `MAX_RANGE_DAYS` ngày.
    pub fn parse(from: Option<NaiveDate>, to: Option<NaiveDate>) -> Result<Period, &'static str> {
        let (Some(from), Some(to)) = (from, to) else {
            return Err("Thiếu kỳ báo cáo (from, to).");
        };
        if from > to {
            return Err("Ngày bắt đầu phải trước ngày kết thúc.");
        }
        let period = Period { from, to };
        if period.days() > MAX_RANGE_DAYS {
            return Err("Kỳ báo cáo tối đa 366 ngày.");
        }
        Ok(period)
    }

    /// Số ngày của kỳ.
    pub fn days(&self) -> i64 {
        (self.to - self.from).num_days() + 1
    }

    /// Kỳ liền trước, cùng độ dài: kết thúc ngay trước `from`.
    pub fn previous(&self) -> Period {
        let to = self.from - Days::new(1);
        let from = self.from - Days::new(self.days() as u64);
        Period { from, to }
    }
}

/// Kỳ + kỳ trước + danh sách quán được xem.
pub struct Scope {
    pub period: Period,
    pub previous: Period,
    /// Quán trong phạm vi báo cáo (sắp theo tên). Rỗng khi người dùng chưa được gán quán nào.
    pub shop_ids: Vec<Uuid>,
}

/// Quyền + kỳ + phạm vi quán cho một route báo cáo. Gọi trong transaction đã đặt tenant.
pub async fn scope(tx: &mut Tx, current: &CurrentUser, query: &ReportQuery) -> AppResult<Scope> {
    current.require_manager()?;
    let period = Period::parse(query.from, query.to).map_err(bad)?;
    let shop_ids = match query.shop_id {
        Some(id) => {
            require_shop(tx, current, id, ShopAccess::Manage).await?;
            vec![id]
        }
        None => {
            sqlx::query_scalar(
                "SELECT s.id FROM shops s WHERE $2 \
                   OR EXISTS (SELECT 1 FROM user_shops us WHERE us.shop_id = s.id AND us.user_id = $1) \
                 ORDER BY s.name, s.id",
            )
            .bind(current.id)
            .bind(current.is_owner())
            .fetch_all(&mut **tx)
            .await?
        }
    };
    Ok(Scope {
        period,
        previous: period.previous(),
        shop_ids,
    })
}

/// Thay đổi so với kỳ trước, % làm tròn 1 chữ số thập phân. Kỳ trước bằng 0 → `None` (không hiện %).
pub fn change_percent(current: i64, previous: i64) -> Option<f64> {
    if previous == 0 {
        return None;
    }
    let pct = (current - previous) as f64 * 100.0 / previous as f64;
    Some((pct * 10.0).round() / 10.0)
}

/// Trung bình mỗi đơn, làm tròn về đồng (nửa lên); không có đơn → 0.
pub fn average(total: i64, count: i64) -> i64 {
    if count <= 0 {
        return 0;
    }
    ((2 * total as i128 + count as i128) / (2 * count as i128)) as i64
}

/// Chia giảm giá cả đơn `discount` cho các dòng theo tỷ lệ `line_totals` (Q6): dòng `i` nhận
/// `floor(D × lᵢ / Σl)`, phần dư dồn vào dòng có `lᵢ` lớn nhất (bằng nhau → dòng đứng trước; gọi với dòng xếp theo
/// thứ tự tạo). Σ kết quả = `min(D, Σl)` nên Σ (lᵢ − phần chia) = doanh thu đơn.
pub fn allocate_discount(discount: i64, line_totals: &[i64]) -> Vec<i64> {
    let sum: i128 = line_totals.iter().map(|&l| l.max(0) as i128).sum();
    let mut shares = vec![0i64; line_totals.len()];
    if discount <= 0 || sum == 0 {
        return shares;
    }
    let discount = (discount as i128).min(sum);
    let mut given: i128 = 0;
    for (share, &l) in shares.iter_mut().zip(line_totals) {
        let s = discount * l.max(0) as i128 / sum;
        *share = s as i64;
        given += s;
    }
    let largest = line_totals
        .iter()
        .enumerate()
        .fold(0, |best, (i, &l)| if l > line_totals[best] { i } else { best });
    shares[largest] += (discount - given) as i64;
    shares
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn period_checks_and_previous() {
        assert!(Period::parse(None, Some(d("2026-12-01"))).is_err());
        assert!(Period::parse(Some(d("2026-12-02")), Some(d("2026-12-01"))).is_err());
        let one = Period::parse(Some(d("2026-12-01")), Some(d("2026-12-01"))).unwrap();
        assert_eq!(one.days(), 1);
        assert_eq!(
            one.previous(),
            Period {
                from: d("2026-11-30"),
                to: d("2026-11-30")
            }
        );
        let month = Period::parse(Some(d("2026-12-01")), Some(d("2026-12-31"))).unwrap();
        assert_eq!(
            month.previous(),
            Period {
                from: d("2026-10-31"),
                to: d("2026-11-30")
            }
        );
        // 366 ngày (năm nhuận 2028) được, 367 thì không.
        assert!(Period::parse(Some(d("2028-01-01")), Some(d("2028-12-31"))).is_ok());
        assert!(Period::parse(Some(d("2027-01-01")), Some(d("2028-01-02"))).is_err());
    }

    #[test]
    fn change_and_average() {
        assert_eq!(change_percent(150, 100), Some(50.0));
        assert_eq!(change_percent(0, 100), Some(-100.0));
        assert_eq!(change_percent(100, 0), None);
        assert_eq!(change_percent(1, 3), Some(-66.7));
        assert_eq!(average(100, 3), 33);
        assert_eq!(average(5, 2), 3);
        assert_eq!(average(100, 0), 0);
    }

    #[test]
    fn allocates_order_discount() {
        // Chia lẻ: 10.000 cho 3 dòng bằng nhau → 3.333 ×3, dư 1 vào dòng đầu (bằng nhau → dòng tạo trước).
        assert_eq!(allocate_discount(10000, &[30000, 30000, 30000]), vec![3334, 3333, 3333]);
        // Tỷ lệ, phần dư vào dòng lớn nhất.
        let shares = allocate_discount(1000, &[10000, 20000, 40000]);
        assert_eq!(shares, vec![142, 285, 573]);
        assert_eq!(shares.iter().sum::<i64>(), 1000);
        // Một dòng nhận hết.
        assert_eq!(allocate_discount(5000, &[30000]), vec![5000]);
        // Không giảm / không có tiền.
        assert_eq!(allocate_discount(0, &[100, 200]), vec![0, 0]);
        assert_eq!(allocate_discount(100, &[0, 0]), vec![0, 0]);
        // Giảm 100%: mỗi dòng về 0.
        assert_eq!(allocate_discount(300, &[100, 200]), vec![100, 200]);
        assert!(allocate_discount(7, &[]).is_empty());
    }
}

// ----------------------------------------------------------------------
// Kho + food cost (T2, plan mục 2 "Food cost", "Kho nhập – xuất – tồn"; route `routes/reports_stock.rs`).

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
    /// `sale` + `sale_reversal` (huỷ hoá đơn, trả lại món cộng lại).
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
    /// Có nguyên liệu xuất với giá trị 0 (giá vốn bình quân 0 / chưa có ở quán lúc bán): giá vốn chỉ là một phần.
    pub partial: bool,
}

/// Food cost theo món. Dòng "đã có giá vốn" = giá vốn ≠ 0 **và** mọi nguyên liệu đều có giá. Dòng không có (chưa có
/// công thức lúc bán, nguyên liệu chưa có giá) hoặc thiếu một phần cộng vào `missing_cost_quantity`, không tính vào
/// `cost` / tỷ lệ; dòng thiếu một phần còn đếm riêng ở `partial_cost_quantity` / `partial_cost`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FoodCostItem {
    pub item_id: Uuid,
    pub quantity: i64,
    pub revenue: i64,
    pub costed_revenue: i64,
    pub cost: i64,
    pub missing_cost_quantity: i64,
    /// Phần của `missing_cost_quantity` có công thức nhưng thiếu giá một số nguyên liệu.
    pub partial_cost_quantity: i64,
    pub partial_cost_revenue: i64,
    /// Giá vốn đã ghi của các dòng thiếu một phần (không vào `cost`, không vào tỷ lệ).
    pub partial_cost: i64,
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
        if l.cost != 0 && !l.partial {
            item.costed_revenue += l.revenue;
            item.cost += l.cost;
        } else {
            item.missing_cost_quantity += l.quantity;
            if l.cost != 0 {
                item.partial_cost_quantity += l.quantity;
                item.partial_cost_revenue += l.revenue;
                item.partial_cost += l.cost;
            }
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
    /// Phần của `missing_cost_revenue` thuộc dòng có công thức nhưng thiếu giá một số nguyên liệu.
    pub partial_cost_revenue: i64,
    /// Giá vốn đã ghi của các dòng thiếu một phần (không vào giá vốn / tỷ lệ / lãi gộp).
    pub partial_cost: i64,
    pub theoretical_cost: i64,
    pub waste_cost: i64,
    pub count_cost: i64,
    /// Giá vốn món đã làm bị khách trả lại sau khi thanh toán (kể cả món thiếu giá một phần, như huỷ hàng).
    pub returned_cost: i64,
    /// `theoretical_cost + waste_cost + count_cost + returned_cost`.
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
        partial_cost_revenue: items.iter().map(|i| i.partial_cost_revenue).sum(),
        partial_cost: items.iter().map(|i| i.partial_cost).sum(),
        theoretical_cost,
        waste_cost,
        count_cost,
        returned_cost: 0,
        actual_cost,
        theoretical_ratio: cost_ratio(theoretical_cost, costed_revenue),
        actual_ratio: cost_ratio(actual_cost, costed_revenue),
        gross_profit: revenue - theoretical_cost,
        actual_gross_profit: revenue - actual_cost,
    }
}

impl FoodCostSummary {
    /// Cộng giá vốn món đã làm bị trả lại vào giá vốn thực tế (Q15 của docs/plans/orders-2b.md).
    pub fn with_returned_cost(mut self, cost: i64) -> Self {
        self.returned_cost += cost;
        self.actual_cost += cost;
        self.actual_ratio = cost_ratio(self.actual_cost, self.costed_revenue);
        self.actual_gross_profit -= cost;
        self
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
            partial: false,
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
        assert_eq!((s.partial_cost_revenue, s.partial_cost), (0, 0));
    }

    #[test]
    fn food_cost_partial_lines_are_missing_and_excluded_from_ratio() {
        // Món 1: một ly đủ giá, một ly thiếu giá ly nhựa (giá vốn 800 chỉ là một phần), một ly chưa có công thức.
        let mut partial = line(1, 1, 30000, 800);
        partial.partial = true;
        let items = food_cost_items(&[line(1, 1, 30000, 3000), partial, line(1, 1, 30000, 0)]);
        let i = &items[0];
        assert_eq!(
            (i.quantity, i.revenue, i.costed_revenue, i.cost),
            (3, 90000, 30000, 3000)
        );
        assert_eq!((i.missing_cost_quantity, i.partial_cost_quantity), (2, 1));
        assert_eq!((i.partial_cost_revenue, i.partial_cost), (30000, 800));
        let s = food_cost_summary(&items, 0, 0);
        assert_eq!(s.missing_cost_revenue, 60000);
        assert_eq!((s.partial_cost_revenue, s.partial_cost), (30000, 800));
        assert_eq!(s.theoretical_cost, 3000);
        assert_eq!(s.theoretical_ratio, Some(0.1));
        // Lãi gộp: phần chưa có / thiếu giá vốn tính giá vốn 0 đ.
        assert_eq!(s.gross_profit, 87000);
    }

    #[test]
    fn returned_cost_only_raises_actual() {
        let s = food_cost_summary(&food_cost_items(&[line(1, 1, 30000, 3000)]), -1000, 0).with_returned_cost(3000);
        assert_eq!((s.theoretical_cost, s.returned_cost, s.actual_cost), (3000, 3000, 7000));
        assert_eq!((s.theoretical_ratio, s.actual_ratio), (Some(0.1), Some(0.2333)));
        assert_eq!((s.gross_profit, s.actual_gross_profit), (27000, 23000));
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
