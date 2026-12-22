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
use serde::Deserialize;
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
