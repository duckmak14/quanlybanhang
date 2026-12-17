//! Tính tiền đơn hàng (docs/plans/orders.md mục 2.2): hàm thuần, có unit test. Tiền là số nguyên đồng.
//!
//! - Đơn giá = giá size + Σ tiền cộng của tuỳ chọn.
//! - Dòng = đơn giá × số lượng − giảm dòng.
//! - Đơn = Σ dòng chưa huỷ − giảm cả đơn.
//! - Giảm % làm tròn về đồng (nửa lên); giảm không vượt quá số tiền được giảm (không bao giờ âm).
use chrono::NaiveDate;

/// Giảm tiền tối đa nhập được (đồng).
pub const MAX_DISCOUNT_AMOUNT: i64 = 1_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Discount {
    /// 1–100 %.
    Percent(i64),
    /// Số tiền (đồng), ≥ 1.
    Amount(i64),
}

impl Discount {
    /// Từ cột / JSON (`percent` | `amount`, giá trị).
    pub fn parse(kind: &str, value: i64) -> Result<Self, &'static str> {
        match kind {
            "percent" if (1..=100).contains(&value) => Ok(Self::Percent(value)),
            "percent" => Err("Giảm theo % phải từ 1 đến 100."),
            "amount" if (1..=MAX_DISCOUNT_AMOUNT).contains(&value) => Ok(Self::Amount(value)),
            "amount" => Err("Số tiền giảm phải từ 1 đến 1.000.000.000 đ."),
            _ => Err("Kiểu giảm giá không hợp lệ."),
        }
    }

    /// Đọc lại từ DB (đã kiểm lúc ghi); dữ liệu lạ coi như không giảm.
    pub fn from_columns(kind: Option<&str>, value: Option<i64>) -> Option<Self> {
        Self::parse(kind?, value?).ok()
    }

    /// Số tiền giảm trên `base` (≥ 0): % làm tròn nửa lên, không vượt `base`.
    pub fn amount_on(self, base: i64) -> i64 {
        let base = base.max(0);
        let raw = match self {
            Self::Percent(p) => (base * p + 50) / 100,
            Self::Amount(a) => a,
        };
        raw.clamp(0, base)
    }
}

/// Đơn giá của một dòng.
pub fn unit_price(variant_price: i64, option_deltas: &[i64]) -> i64 {
    variant_price + option_deltas.iter().sum::<i64>()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineAmounts {
    pub discount_amount: i64,
    pub line_total: i64,
}

pub fn line_amounts(unit_price: i64, quantity: i32, discount: Option<Discount>) -> LineAmounts {
    let gross = unit_price * i64::from(quantity);
    let discount_amount = discount.map_or(0, |d| d.amount_on(gross));
    LineAmounts {
        discount_amount,
        line_total: gross - discount_amount,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderAmounts {
    pub subtotal: i64,
    pub discount_amount: i64,
    pub total: i64,
}

/// `lines`: (thành tiền dòng, đã huỷ?).
pub fn order_amounts(lines: &[(i64, bool)], discount: Option<Discount>) -> OrderAmounts {
    let subtotal: i64 = lines.iter().filter(|(_, void)| !void).map(|(t, _)| t).sum();
    let discount_amount = discount.map_or(0, |d| d.amount_on(subtotal));
    OrderAmounts {
        subtotal,
        discount_amount,
        total: subtotal - discount_amount,
    }
}

/// Mã đơn `<mã quán>-<yyyymmdd>-<số ≥ 4 chữ số>` (Q10).
pub fn order_code(shop_code: &str, business_date: NaiveDate, number: i32) -> String {
    format!("{shop_code}-{}-{number:04}", business_date.format("%Y%m%d"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_price_adds_options() {
        assert_eq!(unit_price(35_000, &[]), 35_000);
        assert_eq!(unit_price(35_000, &[5_000, 0, 7_000]), 47_000);
    }

    #[test]
    fn percent_rounds_half_up() {
        // 12.345 × 10% = 1.234,5 → 1.235.
        assert_eq!(Discount::Percent(10).amount_on(12_345), 1_235);
        // 12.344 × 10% = 1.234,4 → 1.234.
        assert_eq!(Discount::Percent(10).amount_on(12_344), 1_234);
        assert_eq!(Discount::Percent(100).amount_on(35_000), 35_000);
        assert_eq!(Discount::Percent(33).amount_on(0), 0);
    }

    #[test]
    fn discount_never_negative() {
        assert_eq!(Discount::Amount(50_000).amount_on(35_000), 35_000);
        assert_eq!(line_amounts(10_000, 2, Some(Discount::Amount(99_999))).line_total, 0);
        let o = order_amounts(&[(20_000, false)], Some(Discount::Amount(30_000)));
        assert_eq!((o.discount_amount, o.total), (20_000, 0));
    }

    #[test]
    fn line_and_order_totals() {
        let l = line_amounts(47_000, 3, Some(Discount::Percent(10)));
        assert_eq!(
            l,
            LineAmounts {
                discount_amount: 14_100,
                line_total: 126_900
            }
        );
        assert_eq!(line_amounts(47_000, 3, None).line_total, 141_000);
        // Dòng đã huỷ không tính.
        let o = order_amounts(
            &[(126_900, false), (35_000, true), (45_000, false)],
            Some(Discount::Percent(5)),
        );
        assert_eq!(
            o,
            OrderAmounts {
                subtotal: 171_900,
                discount_amount: 8_595,
                total: 163_305
            }
        );
        assert_eq!(
            order_amounts(&[], None),
            OrderAmounts {
                subtotal: 0,
                discount_amount: 0,
                total: 0
            }
        );
    }

    #[test]
    fn parse_discount() {
        assert_eq!(Discount::parse("percent", 15), Ok(Discount::Percent(15)));
        assert_eq!(Discount::parse("amount", 5_000), Ok(Discount::Amount(5_000)));
        assert!(Discount::parse("percent", 0).is_err());
        assert!(Discount::parse("percent", 101).is_err());
        assert!(Discount::parse("amount", 0).is_err());
        assert!(Discount::parse("free", 1).is_err());
        assert_eq!(Discount::from_columns(None, None), None);
        assert_eq!(
            Discount::from_columns(Some("amount"), Some(7)),
            Some(Discount::Amount(7))
        );
    }

    #[test]
    fn order_code_format() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        assert_eq!(order_code("Q1", d, 42), "Q1-20261218-0042");
        assert_eq!(order_code("ABC123", d, 12_345), "ABC123-20261218-12345");
    }
}
