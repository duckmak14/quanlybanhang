//! Tính tiền đơn hàng (docs/plans/orders.md mục 2.2): hàm thuần, có unit test. Tiền là số nguyên đồng.
//!
//! - Đơn giá = giá size + Σ tiền cộng của tuỳ chọn.
//! - Dòng = đơn giá × số lượng − giảm dòng.
//! - Đơn = Σ dòng chưa huỷ − giảm cả đơn.
//! - Giảm % làm tròn về đồng (nửa lên); giảm không vượt quá số tiền được giảm (không bao giờ âm).
use chrono::NaiveDate;
use serde::Serialize;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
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

// ----------------------------------------------------------------------
// Chia dòng / giảm giá cả đơn (docs/plans/orders-2b.md mục 3): dùng chung cho tách, trả riêng và trả lại món.

/// Hai cột `discount_kind`, `discount_value` để ghi DB.
pub fn discount_columns(discount: Option<Discount>) -> (Option<&'static str>, Option<i64>) {
    match discount {
        Some(Discount::Percent(p)) => (Some("percent"), Some(p)),
        Some(Discount::Amount(a)) => (Some("amount"), Some(a)),
        None => (None, None),
    }
}

/// Giảm theo số tiền; 0 đ là không giảm.
fn amount_or_none(amount: i64) -> Option<Discount> {
    (amount > 0).then_some(Discount::Amount(amount))
}

/// `⌊amount × part ÷ whole⌋`, không tràn số; `whole` ≤ 0 → 0.
fn share(amount: i64, part: i64, whole: i64) -> i64 {
    if whole <= 0 {
        return 0;
    }
    // Kết quả ≤ `amount` khi `part` ≤ `whole` nên luôn vừa i64.
    i64::try_from(i128::from(amount) * i128::from(part.min(whole)) / i128::from(whole)).unwrap_or(amount)
}

/// Một phần của dòng sau khi chia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinePart {
    pub discount: Option<Discount>,
    pub amounts: LineAmounts,
}

/// Tách `taken` suất khỏi dòng `quantity` suất (0 < `taken` < `quantity`): trả (phần tách, phần còn lại).
/// Giảm theo %: hai phần giữ nguyên %. Giảm theo số tiền: chia số đã thực giảm theo số lượng, làm tròn xuống ở phần
/// tách, phần còn lại nhận phần dư nên tổng hai phần đúng bằng dòng cũ.
pub fn split_line(unit_price: i64, quantity: i32, taken: i32, discount: Option<Discount>) -> (LinePart, LinePart) {
    let (taken_discount, rest_discount) = match discount {
        Some(Discount::Amount(_)) => {
            let actual = line_amounts(unit_price, quantity, discount).discount_amount;
            let part = share(actual, i64::from(taken), i64::from(quantity));
            (amount_or_none(part), amount_or_none(actual - part))
        }
        other => (other, other),
    };
    let part = |quantity, discount| LinePart {
        discount,
        amounts: line_amounts(unit_price, quantity, discount),
    };
    (part(taken, taken_discount), part(quantity - taken, rest_discount))
}

/// Chia giảm giá cả đơn khi tách phần có tiền món `taken_subtotal` khỏi đơn có tiền món `subtotal` (trước khi tách):
/// trả (giảm của phần tách, giảm của phần còn lại). Theo %: giữ nguyên %. Theo số tiền: chia số đã thực giảm theo tỷ
/// lệ tiền món, làm tròn xuống ở phần tách; phần nào ra 0 đ thì bỏ giảm giá.
pub fn split_order_discount(
    discount: Option<Discount>,
    subtotal: i64,
    taken_subtotal: i64,
) -> (Option<Discount>, Option<Discount>) {
    match discount {
        Some(d @ Discount::Amount(_)) => {
            let actual = d.amount_on(subtotal);
            let part = share(actual, taken_subtotal, subtotal);
            (amount_or_none(part), amount_or_none(actual - part))
        }
        other => (other, other),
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
    fn split_line_example() {
        // 3 × 30.000 giảm 10.000, tách 1 (mục 3): 26.667 + 53.333 = 80.000.
        let (a, b) = split_line(30_000, 3, 1, Some(Discount::Amount(10_000)));
        assert_eq!(a.discount, Some(Discount::Amount(3_333)));
        assert_eq!((a.amounts.line_total, b.amounts.line_total), (26_667, 53_333));
        assert_eq!(b.discount, Some(Discount::Amount(6_667)));
        // Theo %: giữ nguyên %.
        let (a, b) = split_line(30_000, 3, 1, Some(Discount::Percent(10)));
        assert_eq!((a.amounts.line_total, b.amounts.line_total), (27_000, 54_000));
        assert_eq!(
            (a.discount, b.discount),
            (Some(Discount::Percent(10)), Some(Discount::Percent(10)))
        );
        // Phần tách ra 0 đ giảm: bỏ giảm giá ở phần đó.
        let (a, b) = split_line(30_000, 3, 1, Some(Discount::Amount(2)));
        assert_eq!((a.discount, b.discount), (None, Some(Discount::Amount(2))));
        // Giảm nhập quá tiền dòng: chia số đã thực giảm, hai phần đều 0 đ.
        let (a, b) = split_line(30_000, 3, 2, Some(Discount::Amount(MAX_DISCOUNT_AMOUNT)));
        assert_eq!((a.amounts.line_total, b.amounts.line_total), (0, 0));
        assert_eq!(a.discount, Some(Discount::Amount(60_000)));
    }

    #[test]
    fn split_line_keeps_total() {
        for unit in [0, 1, 7, 333, 29_999] {
            for quantity in 2..=12 {
                for discount in [1, 2, 10, 9_999, 50_000, 999_999] {
                    let discount = Some(Discount::Amount(discount));
                    let whole = line_amounts(unit, quantity, discount).line_total;
                    for taken in 1..quantity {
                        let (a, b) = split_line(unit, quantity, taken, discount);
                        assert_eq!(a.amounts.line_total + b.amounts.line_total, whole);
                        assert!(a.amounts.line_total >= 0 && b.amounts.line_total >= 0);
                    }
                    // Chia từng suất một tới suất cuối: tổng vẫn đúng.
                    let (mut sum, mut rest) = (0, discount);
                    for left in (2..=quantity).rev() {
                        let (a, b) = split_line(unit, left, 1, rest);
                        sum += a.amounts.line_total;
                        rest = b.discount;
                    }
                    assert_eq!(sum + line_amounts(unit, 1, rest).line_total, whole);
                }
            }
        }
    }

    #[test]
    fn split_order_discount_example() {
        // 2 trà 35.000 + 1 cơm 60.000 = 130.000, giảm 13.000; tách 1 trà (mục 3): 3.500 + 9.500.
        let (a, b) = split_order_discount(Some(Discount::Amount(13_000)), 130_000, 35_000);
        assert_eq!((a, b), (Some(Discount::Amount(3_500)), Some(Discount::Amount(9_500))));
        assert_eq!(
            split_order_discount(Some(Discount::Percent(10)), 130_000, 35_000),
            (Some(Discount::Percent(10)), Some(Discount::Percent(10)))
        );
        assert_eq!(split_order_discount(None, 130_000, 35_000), (None, None));
        // Phần tách 0 đ (món đã giảm hết): không giảm; phần còn lại giữ cả.
        assert_eq!(
            split_order_discount(Some(Discount::Amount(5_000)), 60_000, 0),
            (None, Some(Discount::Amount(5_000)))
        );
        // Đơn 0 đ: không có gì để chia. Số lớn không tràn.
        assert_eq!(split_order_discount(Some(Discount::Amount(5_000)), 0, 0), (None, None));
        let big = 4_000_000_000_000_000;
        assert_eq!(
            split_order_discount(Some(Discount::Amount(MAX_DISCOUNT_AMOUNT)), big, big / 2),
            (
                Some(Discount::Amount(MAX_DISCOUNT_AMOUNT / 2)),
                Some(Discount::Amount(MAX_DISCOUNT_AMOUNT / 2))
            )
        );
    }

    #[test]
    fn split_order_discount_keeps_total() {
        for subtotal in [1, 3, 99, 130_001] {
            for taken in [0, 1, subtotal / 3, subtotal / 2, subtotal] {
                for d in [1, 7, 13_000, 500_000] {
                    let d = Some(Discount::Amount(d));
                    let total = |s: i64, d| order_amounts(&[(s, false)], d).total;
                    let (a, b) = split_order_discount(d, subtotal, taken);
                    assert_eq!(total(taken, a) + total(subtotal - taken, b), total(subtotal, d));
                }
                // Theo %: lệch tối đa 1 đ do làm tròn.
                for p in [1, 33, 50, 100] {
                    let d = Discount::Percent(p);
                    let parts = d.amount_on(taken) + d.amount_on(subtotal - taken);
                    assert!((parts - d.amount_on(subtotal)).abs() <= 1);
                }
            }
        }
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
