//! Tính giá vốn kho (docs/plans/inventory.md mục 3): hàm thuần, không đụng DB. Route đọc / khoá dòng `shop_stock`,
//! gọi các hàm ở đây để ra `(quantity_delta, value_delta)`, ghi `stock_movements` rồi lưu lại dòng tồn.
//!
//! - Số lượng theo đơn vị gốc, tiền là đồng (số nguyên); phép nhân / chia qua `i128`, làm tròn nửa xa số 0.
//! - Giá vốn bình quân gia quyền: `value / quantity`. `last_cost_per_k` (đồng / 1.000 đơn vị gốc) dùng khi tồn ≤ 0 (Q17).
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

/// Dòng tồn của một (quán, nguyên liệu).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stock {
    pub quantity: i64,
    pub value: i64,
    pub last_cost_per_k: i64,
}

/// Một biến động: số lượng + giá trị cộng vào tồn (âm = xuất).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delta {
    pub quantity: i64,
    pub value: i64,
}

impl Delta {
    /// Phần của `part` suất trong `whole` suất, làm tròn về 0 (phần dư ở lại); lấy hết thì trọn vẹn, không để lẻ.
    pub fn portion(self, part: i32, whole: i32) -> Self {
        if part >= whole {
            return self;
        }
        let share = |v: i64| (i128::from(v) * i128::from(part) / i128::from(whole)) as i64;
        Self {
            quantity: share(self.quantity),
            value: share(self.value),
        }
    }
}

/// `round(a × b / c)`, nửa xa số 0. `c > 0`.
fn mul_div(a: i64, b: i64, c: i64) -> i64 {
    let n = a as i128 * b as i128;
    let c = c as i128;
    let q = if n >= 0 {
        (2 * n + c) / (2 * c)
    } else {
        -((-2 * n + c) / (2 * c))
    };
    q as i64
}

impl Stock {
    /// Cộng biến động vào tồn; tồn > 0 thì cập nhật giá gần nhất theo bình quân (không âm).
    fn apply(&mut self, delta: Delta) {
        self.quantity += delta.quantity;
        self.value += delta.value;
        if self.quantity > 0 {
            self.last_cost_per_k = mul_div(self.value, 1000, self.quantity).max(0);
        }
    }

    /// Giá trị của `q` đơn vị tính theo giá gần nhất.
    fn at_last_cost(&self, q: i64) -> i64 {
        mul_div(q, self.last_cost_per_k, 1000)
    }

    /// Nhập `q > 0` đơn vị với thành tiền `amount`. Tồn > 0: cộng đúng `amount`. Tồn ≤ 0 (Q17): giá trị mới =
    /// `amount × tồn mới / q` (giá vốn = giá lô) và giá gần nhất = giá lô.
    pub fn receive(&mut self, q: i64, amount: i64) -> Delta {
        let delta = if self.quantity > 0 {
            Delta {
                quantity: q,
                value: amount,
            }
        } else {
            let new_quantity = self.quantity + q;
            Delta {
                quantity: q,
                value: mul_div(amount, new_quantity, q) - self.value,
            }
        };
        let was_positive = self.quantity > 0;
        self.apply(delta);
        if !was_positive && self.quantity <= 0 {
            // Vẫn âm sau khi nhập: lần xuất sau tính theo giá lô này.
            self.last_cost_per_k = mul_div(amount, 1000, q).max(0);
        }
        delta
    }

    /// Xuất `q > 0` đơn vị (bán, huỷ, chuyển đi, kiểm thiếu). Phần có tồn tính theo bình quân (ra hết thì lấy trọn
    /// `value`, không để dư lẻ); phần vượt tồn tính theo giá gần nhất.
    pub fn issue(&mut self, q: i64) -> Delta {
        let out = if self.quantity >= q {
            if self.quantity == q {
                self.value
            } else {
                mul_div(self.value, q, self.quantity)
            }
        } else if self.quantity > 0 {
            self.value + self.at_last_cost(q - self.quantity)
        } else {
            self.at_last_cost(q)
        };
        let delta = Delta {
            quantity: -q,
            value: -out,
        };
        self.apply(delta);
        delta
    }

    /// Kiểm thừa `q > 0` đơn vị: cộng theo giá gần nhất.
    pub fn surplus(&mut self, q: i64) -> Delta {
        let delta = Delta {
            quantity: q,
            value: self.at_last_cost(q),
        };
        self.apply(delta);
        delta
    }

    /// Kiểm kho: số đếm được so với số máy hiện tại. Trả `None` khi khớp (không ghi biến động).
    pub fn count(&mut self, counted: i64) -> Option<Delta> {
        let diff = counted - self.quantity;
        match diff.cmp(&0) {
            std::cmp::Ordering::Greater => Some(self.surplus(diff)),
            std::cmp::Ordering::Less => Some(self.issue(-diff)),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// Đảo ngược một biến động đã ghi (huỷ đơn / huỷ phiếu, Q19): đúng số lượng + giá trị, ngược dấu.
    pub fn reverse(&mut self, recorded: Delta) -> Delta {
        let delta = Delta {
            quantity: -recorded.quantity,
            value: -recorded.value,
        };
        self.apply(delta);
        delta
    }
}

/// Tiền tố mã phiếu theo loại.
pub fn doc_prefix(kind: &str) -> Option<&'static str> {
    match kind {
        "receipt" => Some("NK"),
        "waste" => Some("HH"),
        "count" => Some("KK"),
        "transfer" => Some("CK"),
        _ => None,
    }
}

/// Mã phiếu `NK-Q1-20261222-001` (Q27).
pub fn doc_code(prefix: &str, shop_code: &str, business_date: NaiveDate, number: i32) -> String {
    format!("{prefix}-{shop_code}-{}-{number:03}", business_date.format("%Y%m%d"))
}

/// Dòng món cần trừ kho: (id dòng, size, số lượng, các tuỳ chọn).
pub struct SaleLine {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub quantity: i64,
    pub option_ids: Vec<Uuid>,
}

/// Lượng nguyên liệu mỗi dòng món dùng (Q6, Q7): công thức size × số lượng + Σ công thức tuỳ chọn × số lượng, gom
/// theo nguyên liệu. Món / tuỳ chọn chưa có công thức không sinh gì. Trả theo thứ tự (dòng, nguyên liệu) ổn định.
pub fn sale_usage(
    lines: &[SaleLine],
    variant_recipes: &HashMap<Uuid, Vec<(Uuid, i64)>>,
    option_recipes: &HashMap<Uuid, Vec<(Uuid, i64)>>,
) -> Vec<(Uuid, Uuid, i64)> {
    let mut out = Vec::new();
    for line in lines {
        let mut per_ingredient: BTreeMap<Uuid, i64> = BTreeMap::new();
        let recipes = std::iter::once(variant_recipes.get(&line.variant_id))
            .chain(line.option_ids.iter().map(|o| option_recipes.get(o)))
            .flatten();
        for recipe in recipes {
            for (ingredient, q) in recipe {
                *per_ingredient.entry(*ingredient).or_default() += q * line.quantity;
            }
        }
        out.extend(
            per_ingredient
                .into_iter()
                .map(|(ingredient, q)| (line.id, ingredient, q)),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock(quantity: i64, value: i64, last_cost_per_k: i64) -> Stock {
        Stock {
            quantity,
            value,
            last_cost_per_k,
        }
    }

    #[test]
    fn rounding() {
        assert_eq!(mul_div(10, 1, 4), 3); // 2,5 → 3
        assert_eq!(mul_div(-10, 1, 4), -3);
        assert_eq!(mul_div(10, 1, 3), 3);
        assert_eq!(mul_div(i64::MAX / 2, 4, 4), i64::MAX / 2);
    }

    #[test]
    fn receive_and_average() {
        let mut s = Stock::default();
        // 1.000 g giá 30.000 đ → 30 đ/g.
        assert_eq!(
            s.receive(1000, 30_000),
            Delta {
                quantity: 1000,
                value: 30_000
            }
        );
        assert_eq!(s, stock(1000, 30_000, 30_000));
        // Nhập thêm 1.000 g giá 40.000: bình quân 35 đ/g.
        assert_eq!(s.receive(1000, 40_000).value, 40_000);
        assert_eq!(s, stock(2000, 70_000, 35_000));
    }

    #[test]
    fn issue_proportional_and_exhaust() {
        let mut s = stock(3, 100, 33_333);
        // 1/3 của 100 = 33,3 → 33; còn 2 đơn vị 67 đ.
        assert_eq!(
            s.issue(1),
            Delta {
                quantity: -1,
                value: -33
            }
        );
        assert_eq!(s.issue(1).value, -34); // 67 / 2 = 33,5 → 34
                                           // Ra hết: lấy trọn phần còn lại, không dư lẻ.
        assert_eq!(s.issue(1).value, -33);
        assert_eq!((s.quantity, s.value), (0, 0));
    }

    #[test]
    fn negative_stock_uses_last_cost() {
        let mut s = stock(100, 3000, 30_000);
        // Xuất 150: 100 có tồn (3.000 đ) + 50 âm theo 30 đ → 1.500 đ.
        assert_eq!(
            s.issue(150),
            Delta {
                quantity: -150,
                value: -4500
            }
        );
        assert_eq!(s, stock(-50, -1500, 30_000));
        // Xuất tiếp khi âm: theo giá gần nhất.
        assert_eq!(s.issue(10).value, -300);
        assert_eq!(s, stock(-60, -1800, 30_000));
        // Chưa nhập bao giờ: giá 0.
        let mut empty = Stock::default();
        assert_eq!(empty.issue(5), Delta { quantity: -5, value: 0 });
    }

    #[test]
    fn receive_after_negative_takes_batch_price() {
        let mut s = stock(-60, -1800, 30_000);
        // Nhập 100 giá 4.000 (40 đ/g): tồn mới 40, giá trị = 4.000 × 40 / 100 = 1.600.
        assert_eq!(
            s.receive(100, 4000),
            Delta {
                quantity: 100,
                value: 3400
            }
        );
        assert_eq!(s, stock(40, 1600, 40_000));
        // Nhập vẫn chưa đủ bù âm: giá gần nhất = giá lô.
        let mut s = stock(-100, -3000, 30_000);
        s.receive(50, 2500);
        assert_eq!((s.quantity, s.value, s.last_cost_per_k), (-50, -2500, 50_000));
        // Nhập đúng bằng phần âm: tồn 0, giá trị 0.
        let mut s = stock(-10, -300, 30_000);
        assert_eq!(s.receive(10, 400).value, 300);
        assert_eq!((s.quantity, s.value, s.last_cost_per_k), (0, 0, 40_000));
    }

    #[test]
    fn count_surplus_and_shortage() {
        let mut s = stock(1000, 35_000, 35_000);
        assert_eq!(s.count(1000), None);
        // Thiếu 100: xuất theo bình quân.
        assert_eq!(
            s.count(900),
            Some(Delta {
                quantity: -100,
                value: -3500
            })
        );
        // Thừa 50: cộng theo giá gần nhất (35 đ).
        assert_eq!(
            s.count(950),
            Some(Delta {
                quantity: 50,
                value: 1750
            })
        );
        assert_eq!(s, stock(950, 33_250, 35_000));
        // Kiểm khi đang âm: thừa so với số máy.
        let mut s = stock(-20, -600, 30_000);
        assert_eq!(
            s.count(0),
            Some(Delta {
                quantity: 20,
                value: 600
            })
        );
        assert_eq!((s.quantity, s.value), (0, 0));
    }

    #[test]
    fn reverse_restores_exactly() {
        let mut s = stock(3, 100, 33_333);
        let before = s;
        let d = s.issue(1);
        s.reverse(d);
        assert_eq!((s.quantity, s.value), (before.quantity, before.value));
        // Đảo phiếu nhập sau khi đã bán bớt: có thể âm, vẫn đúng số đã ghi.
        let mut s = Stock::default();
        let receipt = s.receive(100, 5000);
        s.issue(80);
        assert_eq!(
            s.reverse(receipt),
            Delta {
                quantity: -100,
                value: -5000
            }
        );
        assert_eq!((s.quantity, s.value), (-80, -4000));
        // Giá gần nhất không bao giờ âm.
        let mut s = stock(10, 100, 10_000);
        s.reverse(Delta {
            quantity: 0,
            value: 500,
        });
        assert_eq!(s.last_cost_per_k, 0);
    }

    #[test]
    fn portions_add_up() {
        let d = |quantity, value| Delta { quantity, value };
        // 3 suất, 100 đ: trả từng suất 33 + 33 + phần dư 34.
        assert_eq!(d(-300, -100).portion(1, 3), d(-100, -33));
        assert_eq!(d(-200, -67).portion(1, 2), d(-100, -33));
        assert_eq!(d(-100, -34).portion(1, 1), d(-100, -34));
        // Giá 0; giá trị 1 đ ở lại dòng gốc.
        assert_eq!(d(-10, 0).portion(1, 2), d(-5, 0));
        assert_eq!(d(-2, -1).portion(1, 2), d(-1, 0));
    }

    #[test]
    fn codes() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        assert_eq!(doc_code("NK", "Q1", d, 1), "NK-Q1-20261222-001");
        assert_eq!(doc_code("CK", "Q1", d, 1234), "CK-Q1-20261222-1234");
        assert_eq!(doc_prefix("waste"), Some("HH"));
        assert_eq!(doc_prefix("x"), None);
    }

    #[test]
    fn usage_by_size_and_options() {
        let (milk, tea, pearl_ing) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let (size_m, size_l, opt_pearl, opt_sugar) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let variants = HashMap::from([(size_m, vec![(milk, 100), (tea, 5)])]);
        let options = HashMap::from([(opt_pearl, vec![(pearl_ing, 30), (milk, 10)])]);
        let (l1, l2) = (Uuid::new_v4(), Uuid::new_v4());
        let lines = [
            SaleLine {
                id: l1,
                variant_id: size_m,
                quantity: 2,
                option_ids: vec![opt_pearl, opt_sugar],
            },
            // Size chưa có công thức, tuỳ chọn có: chỉ trừ phần tuỳ chọn.
            SaleLine {
                id: l2,
                variant_id: size_l,
                quantity: 3,
                option_ids: vec![opt_pearl],
            },
        ];
        let mut got = sale_usage(&lines, &variants, &options);
        got.sort();
        let mut want = vec![
            (l1, milk, 220),
            (l1, tea, 10),
            (l1, pearl_ing, 60),
            (l2, milk, 30),
            (l2, pearl_ing, 90),
        ];
        want.sort();
        assert_eq!(got, want);
        let none = [SaleLine {
            id: l1,
            variant_id: size_l,
            quantity: 1,
            option_ids: vec![],
        }];
        assert!(sale_usage(&none, &variants, &options).is_empty());
    }
}
