//! Tính lương tháng của một người (docs/plans/payroll.md mục 3) — hàm thuần, không đụng DB, có unit test.
//!
//! - Tiền là đồng nguyên; mỗi dòng nhân trước, chia sau bằng `i128`, làm tròn xuống (Q14).
//! - Mức lương, phụ cấp có lịch sử: mỗi ngày dùng mức của đoạn chứa ngày đó (Q3).
//! - Giờ công lấy nguyên `worked` của bảng công (Q20), không tính lại ở đây.
//! - Người lương tháng / chưa có mức lương vẫn có dòng `regular` 0 đ, `rate` trống theo từng quán: chỉ để xem giờ công và
//!   chia chi phí theo quán (Q4, Q15).
use crate::timesheet::{self, LeaveSpan};
use chrono::{Datelike, NaiveDate};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// Ngày phép không có ca: 8 giờ / ngày, nửa ngày 4 giờ (Q7).
const HALF_DAY_MINUTES: i64 = 240;
/// Số phút của một ngày công chuẩn (Q5).
const DAY_MINUTES: i64 = 480;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayKind {
    Hourly,
    Monthly,
}

impl PayKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PayKind::Hourly => "hourly",
            PayKind::Monthly => "monthly",
        }
    }
}

/// Cài đặt lương của cửa hàng.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub standard_workdays: i64,
    /// Hệ số làm thêm × 100 (1,5 → 150).
    pub overtime_percent: i64,
    pub late_penalty: i64,
    pub absence_penalty: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub from: NaiveDate,
    pub kind: PayKind,
    pub amount: i64,
}

/// Một lượt chấm hợp lệ (chưa huỷ) trong tháng.
#[derive(Clone, Copy, Debug)]
pub struct Punch {
    pub date: NaiveDate,
    pub shop_id: Uuid,
    pub worked: i64,
    pub overtime: i64,
    pub late: bool,
    pub early: bool,
}

/// Một ca đã xếp trong tháng.
#[derive(Clone, Copy, Debug)]
pub struct Shift {
    pub date: NaiveDate,
    /// `cuối − đầu − nghỉ giữa ca`.
    pub minutes: i64,
    /// Bắt đầu trước 12:00 giờ địa phương.
    pub morning: bool,
    /// Đơn nghỉ đã đánh dấu ca.
    pub leave_id: Option<Uuid>,
    /// Có lượt chấm hợp lệ.
    pub attended: bool,
    /// Vắng không phép (cùng định nghĩa với bảng công).
    pub absent: bool,
}

/// Đơn nghỉ đã duyệt có ngày rơi vào tháng (giữ nguyên cả đơn để chia đúng phần phép năm).
#[derive(Clone, Debug)]
pub struct Leave {
    pub id: Uuid,
    pub kind: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// `None`: cả ngày; `Some(true)`: buổi sáng.
    pub half: Option<bool>,
    pub annual_days: f64,
}

#[derive(Clone, Debug)]
pub struct Allowance {
    pub type_id: Uuid,
    pub name: String,
    pub per_workday: bool,
    /// 0 = dừng từ `from`.
    pub amount: i64,
    pub from: NaiveDate,
}

#[derive(Clone, Debug)]
pub struct Adjustment {
    pub amount: i64,
    pub reason: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Advance {
    pub on: NaiveDate,
    pub amount: i64,
}

/// Số liệu một người trong tháng.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub hired_on: Option<NaiveDate>,
    pub left_on: Option<NaiveDate>,
    /// Tài khoản đã khoá từ trong tháng trở về trước.
    pub disabled: bool,
    pub rates: Vec<Rate>,
    pub punches: Vec<Punch>,
    pub shifts: Vec<Shift>,
    pub leaves: Vec<Leave>,
    /// Theo thứ tự hiển thị của loại phụ cấp.
    pub allowances: Vec<Allowance>,
    pub adjustments: Vec<Adjustment>,
    pub advances: Vec<Advance>,
    /// Ứng còn nợ từ phiếu đã chốt của tháng trước (Q25).
    pub previous_debt: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Giá trị của `payslip_lines.kind`.
    pub kind: &'static str,
    pub label: String,
    pub shop_id: Option<Uuid>,
    pub quantity: Option<f64>,
    pub unit: Option<&'static str>,
    /// Đơn giá để hiển thị; số tiền đúng là `amount`.
    pub rate: Option<i64>,
    /// Có dấu.
    pub amount: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Payslip {
    /// Kiểu lương cuối tháng (hoặc ngày làm cuối); `None` = chưa có mức lương.
    pub pay_kind: Option<PayKind>,
    /// Chưa có mức lương, hoặc có công / ngày phép rơi vào ngày chưa có mức lương.
    pub no_rate: bool,
    pub worked_minutes: i64,
    pub overtime_minutes: i64,
    pub gross: i64,
    pub deductions: i64,
    pub advances: i64,
    pub carried_debt: i64,
    pub net: i64,
    pub lines: Vec<Line>,
    /// Có ngày phép năm trong tháng.
    has_annual_leave: bool,
}

/// Ngày đầu, ngày cuối của tháng.
pub type Month = (NaiveDate, NaiveDate);

/// ⌊ a × b ÷ c ⌋ với a, b ≥ 0, c > 0.
fn mul_div(a: i64, b: i64, c: i64) -> i64 {
    to_i64(i128::from(a) * i128::from(b) / i128::from(c))
}

fn to_i64(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn days(from: NaiveDate, to: NaiveDate) -> i64 {
    ((to - from).num_days() + 1).max(0)
}

/// Các đoạn `(từ, đến, chỉ số dòng)` phủ `[from, to]`; `starts` đã xếp tăng dần.
fn segments(starts: &[NaiveDate], (from, to): Month) -> Vec<(NaiveDate, NaiveDate, usize)> {
    let mut out = Vec::new();
    for (i, start) in starts.iter().enumerate() {
        let end = starts
            .get(i + 1)
            .and_then(|next| next.pred_opt())
            .map_or(to, |e| e.min(to));
        let start = (*start).max(from);
        if start <= end {
            out.push((start, end, i));
        }
    }
    out
}

/// Thêm khoảng ngày vào nhãn khi tháng có nhiều mức.
fn with_range(label: &str, (from, to): Month, whole: bool) -> String {
    if whole {
        label.to_owned()
    } else {
        format!("{label} ({} – {})", from.format("%d/%m"), to.format("%d/%m"))
    }
}

/// `(số lượng, đơn vị)` của khoản cố định tháng: đủ tháng = 1 tháng, không thì số ngày.
fn month_quantity(days: i64, month_days: i64) -> (Option<f64>, Option<&'static str>) {
    if days == month_days {
        (Some(1.0), Some("month"))
    } else {
        (Some(days as f64), Some("day"))
    }
}

/// Phút phép năm được trả của đơn `l` trong ngày `day` (`annual`: số nửa ngày phép năm của ngày đó): giờ các ca bị nghỉ;
/// không có ca nào thuộc phần nghỉ thì 4 giờ / nửa ngày. Ca vẫn đi làm đã tính công nên không trả thêm. Ngày chỉ có một
/// nửa là phép năm (đơn bị tách): một nửa giờ ca.
fn annual_minutes(l: &Leave, day: NaiveDate, annual: i64, shifts: &[Shift]) -> i64 {
    let mut covered = shifts
        .iter()
        .filter(|s| {
            s.date == day
                && match s.leave_id {
                    Some(id) => id == l.id,
                    None => l.half.is_none_or(|morning| morning == s.morning),
                }
        })
        .peekable();
    if covered.peek().is_none() {
        return HALF_DAY_MINUTES * annual;
    }
    let minutes: i64 = covered.filter(|s| !s.attended).map(|s| s.minutes).sum();
    let unit = if l.half.is_some() { 1 } else { 2 };
    minutes * annual / unit
}

/// Số liệu gom theo một đoạn mức lương.
#[derive(Default)]
struct SegmentTotals {
    /// Theo quán: (phút thường, phút làm thêm).
    by_shop: BTreeMap<Uuid, (i64, i64)>,
    annual_minutes: i64,
    /// Ngày trừ lương tháng, tính bằng nửa ngày.
    deduct_halves: i64,
}

/// Tính phiếu lương. Luôn trả phiếu; có đưa vào bảng lương hay không: `has_payslip`.
pub fn compute(month: Month, settings: &Settings, input: &Input) -> Payslip {
    let (from, to) = month;
    let month_days = days(from, to);
    // Khoảng làm việc trong tháng (Q23).
    let work_from = input.hired_on.map_or(from, |d| d.max(from));
    let work_to = input.left_on.map_or(to, |d| d.min(to));
    let employed = (work_from, work_to);

    let mut rates = input.rates.clone();
    rates.sort_by_key(|r| r.from);
    let starts: Vec<NaiveDate> = rates.iter().map(|r| r.from).collect();
    let rate_on = |day: NaiveDate| starts.partition_point(|s| *s <= day).checked_sub(1);
    let rate_segments = segments(&starts, month);

    // Chỉ số `None`: ngày chưa có mức lương.
    let mut totals: BTreeMap<Option<usize>, SegmentTotals> = BTreeMap::new();
    let (mut worked, mut overtime, mut lateness) = (0, 0, 0);
    let mut workdays: BTreeSet<NaiveDate> = BTreeSet::new();
    for p in &input.punches {
        lateness += i64::from(p.late) + i64::from(p.early);
        if p.worked <= 0 {
            continue;
        }
        // Lượt chưa chấm ra có công 0 dù đã nhập làm thêm.
        let extra = p.overtime.clamp(0, p.worked);
        worked += p.worked;
        overtime += extra;
        workdays.insert(p.date);
        let shop = totals
            .entry(rate_on(p.date))
            .or_default()
            .by_shop
            .entry(p.shop_id)
            .or_default();
        shop.0 += p.worked - extra;
        shop.1 += extra;
    }

    // Nghỉ và vắng: chỉ các ngày thuộc khoảng làm việc.
    let mut absences = 0;
    let mut has_annual_leave = false;
    for day in work_from.iter_days().take_while(|d| *d <= work_to) {
        let (mut annual, mut unpaid, mut annual_paid) = (0, 0, 0);
        for l in input.leaves.iter().filter(|l| l.start <= day && day <= l.end) {
            let span = LeaveSpan {
                kind: &l.kind,
                start: l.start,
                end: l.end,
                half: l.half.is_some(),
                annual_days: l.annual_days,
            };
            let t = timesheet::leave_in_range(&span, day, day);
            let a = timesheet::halves(t.annual);
            annual += a;
            unpaid += timesheet::halves(t.unpaid) + timesheet::halves(t.sick);
            if a > 0 {
                annual_paid += annual_minutes(l, day, a, &input.shifts);
            }
        }
        has_annual_leave |= annual > 0;
        let absent = input.shifts.iter().filter(|s| s.absent && s.date == day).count() as i64;
        absences += absent;
        if absent > 0 {
            unpaid += 2;
        }
        if annual > 0 || unpaid > 0 {
            let t = totals.entry(rate_on(day)).or_default();
            t.annual_minutes += annual_paid;
            // Một ngày trừ tối đa một ngày, và không trừ vào phần phép năm (Q22).
            t.deduct_halves += unpaid.min(2 - annual).max(0);
        }
    }

    let pay_kind = rate_on(if work_from <= work_to { work_to } else { to }).map(|i| rates[i].kind);
    let unrated = totals.remove(&None).unwrap_or_default();
    let no_rate = pay_kind.is_none() || !unrated.by_shop.is_empty() || unrated.annual_minutes > 0;

    let mut lines: Vec<Line> = Vec::new();
    let mut deductions: Vec<Line> = Vec::new();
    let hours_only = |label: String, by_shop: &BTreeMap<Uuid, (i64, i64)>| -> Vec<Line> {
        by_shop
            .iter()
            .filter(|(_, m)| m.0 > 0)
            .map(|(shop, (regular, _))| Line {
                kind: "regular",
                label: label.clone(),
                shop_id: Some(*shop),
                quantity: Some(*regular as f64),
                unit: Some("minute"),
                rate: None,
                amount: 0,
            })
            .collect()
    };
    let multiplier = match settings.overtime_percent {
        100 => String::new(),
        p => format!(" × {}", format_percent(p)),
    };

    // Trừ ngày không vượt tổng lương cơ bản của tháng: tính lương cơ bản mọi đoạn trước.
    let base_of = |&(start, end, i): &(NaiveDate, NaiveDate, usize)| {
        let count = days(start.max(employed.0), end.min(employed.1));
        let amount = match rates[i].kind {
            PayKind::Monthly => mul_div(rates[i].amount, count, month_days),
            PayKind::Hourly => 0,
        };
        (count, amount)
    };
    let mut deductible: i64 = rate_segments.iter().map(|s| base_of(s).1).sum();
    for segment in &rate_segments {
        let &(start, end, i) = segment;
        let rate = rates[i];
        let whole = rate_segments.len() == 1;
        let label = |text: &str| with_range(text, (start, end), whole);
        let t = totals.remove(&Some(i)).unwrap_or_default();
        // Đơn giá giờ làm thêm trước hệ số = `amount ÷ divisor` mỗi phút.
        let minute_divisor = match rate.kind {
            PayKind::Hourly => 60,
            PayKind::Monthly => settings.standard_workdays * DAY_MINUTES,
        };
        match rate.kind {
            PayKind::Hourly => {
                for (shop, (regular, _)) in t.by_shop.iter().filter(|(_, m)| m.0 > 0) {
                    lines.push(Line {
                        kind: "regular",
                        label: label("Giờ công"),
                        shop_id: Some(*shop),
                        quantity: Some(*regular as f64),
                        unit: Some("minute"),
                        rate: Some(rate.amount),
                        amount: mul_div(*regular, rate.amount, 60),
                    });
                }
            }
            PayKind::Monthly => {
                let (count, amount) = base_of(segment);
                if count > 0 {
                    let (quantity, unit) = month_quantity(count, month_days);
                    lines.push(Line {
                        kind: "base",
                        label: label("Lương tháng"),
                        shop_id: None,
                        quantity,
                        unit,
                        rate: Some(rate.amount),
                        amount,
                    });
                }
                lines.extend(hours_only(label("Giờ công (đã gồm trong lương tháng)"), &t.by_shop));
                let cut = mul_div(rate.amount, t.deduct_halves, 2 * settings.standard_workdays).min(deductible);
                deductible -= cut;
                if cut > 0 {
                    deductions.push(Line {
                        kind: "day_deduction",
                        label: label("Trừ ngày nghỉ không lương, ốm, vắng"),
                        shop_id: None,
                        quantity: Some(timesheet::days_of(t.deduct_halves)),
                        unit: Some("day"),
                        rate: Some(rate.amount / settings.standard_workdays),
                        amount: -cut,
                    });
                }
            }
        }
        for (shop, (_, extra)) in t.by_shop.iter().filter(|(_, m)| m.1 > 0) {
            let per = |minutes: i64| {
                to_i64(
                    i128::from(minutes) * i128::from(rate.amount) * i128::from(settings.overtime_percent)
                        / (i128::from(minute_divisor) * 100),
                )
            };
            lines.push(Line {
                kind: "overtime",
                label: label(&format!("Làm thêm{multiplier}")),
                shop_id: Some(*shop),
                quantity: Some(*extra as f64),
                unit: Some("minute"),
                rate: Some(per(60)),
                amount: per(*extra),
            });
        }
        if rate.kind == PayKind::Hourly && t.annual_minutes > 0 {
            lines.push(Line {
                kind: "paid_leave",
                label: label("Phép năm"),
                shop_id: None,
                quantity: Some(t.annual_minutes as f64),
                unit: Some("minute"),
                rate: Some(rate.amount),
                amount: mul_div(t.annual_minutes, rate.amount, 60),
            });
        }
    }
    // Ngày chưa có mức lương: chỉ ghi giờ, không ra tiền (Q26).
    let mut unrated_hours = unrated.by_shop;
    for minutes in unrated_hours.values_mut() {
        minutes.0 += std::mem::take(&mut minutes.1);
    }
    lines.extend(hours_only("Giờ công chưa có mức lương".to_owned(), &unrated_hours));

    lines.extend(allowance_lines(month, employed, &input.allowances, &workdays));

    // Chưa có mức lương: phiếu chỉ có phụ cấp / điều chỉnh / ứng (Q26), không phạt.
    if pay_kind.is_some() {
        for (kind, label, count, rate) in [
            ("late_penalty", "Phạt đi muộn / về sớm", lateness, settings.late_penalty),
            (
                "absence_penalty",
                "Phạt vắng không phép",
                absences,
                settings.absence_penalty,
            ),
        ] {
            if count > 0 && rate > 0 {
                deductions.push(Line {
                    kind,
                    label: label.to_owned(),
                    shop_id: None,
                    quantity: Some(count as f64),
                    unit: Some("time"),
                    rate: Some(rate),
                    amount: -mul_div(count, rate, 1),
                });
            }
        }
    }
    lines.extend(deductions);
    lines.extend(input.adjustments.iter().map(|a| Line {
        kind: "adjustment",
        label: format!("{}: {}", if a.amount > 0 { "Thưởng" } else { "Khấu trừ" }, a.reason),
        shop_id: None,
        quantity: None,
        unit: None,
        rate: None,
        amount: a.amount,
    }));

    let gross: i64 = lines.iter().map(|l| l.amount.max(0)).sum();
    let deducted: i64 = lines.iter().map(|l| (-l.amount).max(0)).sum();
    let before_advance = (gross - deducted).max(0);
    let advances = input.previous_debt + input.advances.iter().map(|a| a.amount).sum::<i64>();

    let advance_line = |kind, label, amount: i64| Line {
        kind,
        label,
        shop_id: None,
        quantity: None,
        unit: None,
        rate: None,
        amount: -amount,
    };
    if input.previous_debt > 0 {
        let previous = from.pred_opt().unwrap_or(from);
        let label = format!("Ứng còn nợ tháng {:02}/{}", previous.month(), previous.year());
        lines.push(advance_line("advance_debt", label, input.previous_debt));
    }
    for a in &input.advances {
        let label = format!("Ứng lương ngày {}", a.on.format("%d/%m/%Y"));
        lines.push(advance_line("advance", label, a.amount));
    }

    Payslip {
        pay_kind,
        no_rate,
        worked_minutes: worked,
        overtime_minutes: overtime,
        gross,
        deductions: deducted,
        advances,
        carried_debt: (advances - before_advance).max(0),
        net: (before_advance - advances).max(0),
        lines,
        has_annual_leave,
    }
}

/// Phụ cấp (Q8): mỗi loại, mỗi đoạn mức một dòng; đoạn 0 đ = đã dừng, không có dòng.
fn allowance_lines(month: Month, employed: Month, all: &[Allowance], workdays: &BTreeSet<NaiveDate>) -> Vec<Line> {
    let month_days = days(month.0, month.1);
    let mut out = Vec::new();
    let mut seen: BTreeSet<Uuid> = BTreeSet::new();
    for first in all {
        if !seen.insert(first.type_id) {
            continue;
        }
        let mut items: Vec<&Allowance> = all.iter().filter(|a| a.type_id == first.type_id).collect();
        items.sort_by_key(|a| a.from);
        let starts: Vec<NaiveDate> = items.iter().map(|a| a.from).collect();
        let parts = segments(&starts, month);
        for &(start, end, i) in &parts {
            let a = items[i];
            let (count, quantity, unit, amount) = if a.per_workday {
                let n = workdays.range(start..=end).count() as i64;
                (n, Some(n as f64), Some("day"), mul_div(a.amount, n, 1))
            } else {
                let n = days(start.max(employed.0), end.min(employed.1));
                let (quantity, unit) = month_quantity(n, month_days);
                (n, quantity, unit, mul_div(a.amount, n, month_days))
            };
            if count > 0 && a.amount > 0 {
                out.push(Line {
                    kind: "allowance",
                    label: with_range(&a.name, (start, end), parts.len() == 1),
                    shop_id: None,
                    quantity,
                    unit,
                    rate: Some(a.amount),
                    amount,
                });
            }
        }
    }
    out
}

/// 150 → `1,5`; 125 → `1,25`; 200 → `2`.
fn format_percent(percent: i64) -> String {
    let text = format!("{},{:02}", percent / 100, percent % 100);
    text.trim_end_matches('0').trim_end_matches(',').to_owned()
}

/// Đã nghỉ việc hoặc bị khoá tài khoản tính tới cuối tháng.
pub fn is_gone(month: Month, input: &Input) -> bool {
    input.disabled || input.left_on.is_some_and(|d| d <= month.1)
}

/// Có phiếu trong tháng không (Q18): có công, phép năm, điều chỉnh, ứng hoặc nợ ứng. Người còn làm thì chỉ cần có khoản
/// được trả (lương tháng, phụ cấp) dù không chấm công; người đã nghỉ / bị khoá thì không.
pub fn has_payslip(month: Month, input: &Input, slip: &Payslip) -> bool {
    slip.worked_minutes > 0
        || slip.has_annual_leave
        || slip.advances > 0
        || !input.adjustments.is_empty()
        || (slip.gross > 0 && !is_gone(month, input))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP: Uuid = Uuid::from_u128(1);
    const SHOP_2: Uuid = Uuid::from_u128(2);

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    /// Tháng 12/2026: 31 ngày.
    fn dec() -> Month {
        (d("2026-12-01"), d("2026-12-31"))
    }

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, n).unwrap()
    }

    fn settings() -> Settings {
        Settings {
            standard_workdays: 26,
            overtime_percent: 100,
            late_penalty: 0,
            absence_penalty: 0,
        }
    }

    fn rate(from: &str, kind: PayKind, amount: i64) -> Rate {
        Rate {
            from: d(from),
            kind,
            amount,
        }
    }

    fn punch(n: u32, worked: i64, overtime: i64) -> Punch {
        Punch {
            date: day(n),
            shop_id: SHOP,
            worked,
            overtime,
            late: false,
            early: false,
        }
    }

    fn shift(n: u32, minutes: i64) -> Shift {
        Shift {
            date: day(n),
            minutes,
            morning: true,
            leave_id: None,
            attended: false,
            absent: false,
        }
    }

    fn absent(n: u32) -> Shift {
        Shift {
            absent: true,
            ..shift(n, 240)
        }
    }

    fn leave(kind: &str, from: u32, to: u32, annual_days: f64) -> Leave {
        Leave {
            id: Uuid::from_u128(u128::from(from) + 100),
            kind: kind.to_owned(),
            start: day(from),
            end: day(to),
            half: None,
            annual_days,
        }
    }

    fn half(kind: &str, on: u32, morning: bool, annual_days: f64) -> Leave {
        Leave {
            half: Some(morning),
            ..leave(kind, on, on, annual_days)
        }
    }

    fn allowance(per_workday: bool, amount: i64, from: &str) -> Allowance {
        Allowance {
            type_id: Uuid::from_u128(9),
            name: "Ăn trưa".to_owned(),
            per_workday,
            amount,
            from: d(from),
        }
    }

    fn hourly(amount: i64) -> Input {
        Input {
            rates: vec![rate("2026-01-01", PayKind::Hourly, amount)],
            ..Input::default()
        }
    }

    fn monthly(amount: i64) -> Input {
        Input {
            rates: vec![rate("2026-01-01", PayKind::Monthly, amount)],
            ..Input::default()
        }
    }

    /// Số tiền các dòng cùng loại.
    fn amounts(slip: &Payslip, kind: &str) -> Vec<i64> {
        slip.lines.iter().filter(|l| l.kind == kind).map(|l| l.amount).collect()
    }

    // ------------------------------------------------------------------
    // Ví dụ mục 3 của plan.

    #[test]
    fn example_1_hourly_with_overtime_leave_allowance_penalty_advance() {
        let mut punches: Vec<Punch> = (1..=20).map(|n| punch(n, 480, 6)).collect();
        for p in &mut punches[..3] {
            p.late = true;
        }
        let input = Input {
            punches,
            shifts: vec![shift(21, 480)],
            leaves: vec![leave("annual", 21, 21, 1.0)],
            allowances: vec![allowance(true, 30_000, "2026-01-01")],
            advances: vec![Advance {
                on: day(10),
                amount: 1_000_000,
            }],
            ..hourly(25_000)
        };
        let s = Settings {
            overtime_percent: 150,
            late_penalty: 20_000,
            ..settings()
        };
        let slip = compute(dec(), &s, &input);
        assert_eq!((slip.worked_minutes, slip.overtime_minutes), (9_600, 120));
        assert_eq!(amounts(&slip, "regular"), [3_950_000]);
        assert_eq!(amounts(&slip, "overtime"), [75_000]);
        assert_eq!(amounts(&slip, "paid_leave"), [200_000]);
        assert_eq!(amounts(&slip, "allowance"), [600_000]);
        assert_eq!(amounts(&slip, "late_penalty"), [-60_000]);
        assert_eq!(amounts(&slip, "advance"), [-1_000_000]);
        assert_eq!((slip.gross, slip.deductions), (4_825_000, 60_000));
        assert_eq!((slip.advances, slip.net, slip.carried_debt), (1_000_000, 3_765_000, 0));
        assert_eq!((slip.pay_kind, slip.no_rate), (Some(PayKind::Hourly), false));
    }

    #[test]
    fn example_2_monthly_with_day_deduction_and_overtime() {
        let input = Input {
            punches: vec![punch(1, 540, 60)],
            shifts: vec![absent(10)],
            leaves: vec![leave("unpaid", 3, 3, 0.0), half("unpaid", 5, true, 0.0)],
            ..monthly(7_800_000)
        };
        let slip = compute(dec(), &settings(), &input);
        assert_eq!(amounts(&slip, "base"), [7_800_000]);
        assert_eq!(amounts(&slip, "day_deduction"), [-750_000]);
        assert_eq!(amounts(&slip, "overtime"), [37_500]);
        assert_eq!(slip.net, 7_087_500);
        // Giờ công theo quán vẫn có trên phiếu, không ra tiền.
        let hours = slip.lines.iter().find(|l| l.kind == "regular").unwrap();
        assert_eq!((hours.quantity, hours.rate, hours.amount), (Some(480.0), None, 0));
    }

    #[test]
    fn example_3_hired_mid_month() {
        let input = Input {
            hired_on: Some(day(16)),
            ..monthly(7_800_000)
        };
        let slip = compute(dec(), &settings(), &input);
        assert_eq!((slip.gross, slip.net), (4_025_806, 4_025_806));
        assert_eq!((slip.lines[0].quantity, slip.lines[0].unit), (Some(16.0), Some("day")));
    }

    #[test]
    fn example_4_rate_change_mid_month() {
        let input = Input {
            rates: vec![
                rate("2026-12-16", PayKind::Hourly, 25_000),
                rate("2026-01-01", PayKind::Hourly, 20_000),
            ],
            punches: vec![punch(15, 600, 0), punch(16, 600, 0)],
            ..Input::default()
        };
        let slip = compute(dec(), &settings(), &input);
        assert_eq!(amounts(&slip, "regular"), [200_000, 250_000]);
        assert_eq!(slip.lines[0].label, "Giờ công (01/12 – 15/12)");
        assert_eq!(slip.lines[1].label, "Giờ công (16/12 – 31/12)");
    }

    #[test]
    fn example_5_advance_over_pay_becomes_debt() {
        let input = Input {
            advances: vec![Advance {
                on: day(5),
                amount: 2_500_000,
            }],
            ..monthly(2_000_000)
        };
        let slip = compute(dec(), &settings(), &input);
        assert_eq!((slip.net, slip.carried_debt), (0, 500_000));
        // Tháng sau: dòng "ứng còn nợ".
        let next = Input {
            previous_debt: slip.carried_debt,
            ..monthly(2_000_000)
        };
        let slip = compute((d("2027-01-01"), d("2027-01-31")), &settings(), &next);
        assert_eq!(amounts(&slip, "advance_debt"), [-500_000]);
        assert_eq!(slip.lines.last().unwrap().label, "Ứng còn nợ tháng 12/2026");
        assert_eq!((slip.advances, slip.net, slip.carried_debt), (500_000, 1_500_000, 0));
    }

    // ------------------------------------------------------------------
    // Biên.

    #[test]
    fn rounds_down_per_line_and_splits_by_shop() {
        let input = Input {
            punches: vec![
                punch(1, 61, 0),
                Punch {
                    shop_id: SHOP_2,
                    ..punch(2, 61, 0)
                },
            ],
            ..hourly(25_001)
        };
        let slip = compute(dec(), &settings(), &input);
        // 61 × 25.001 ÷ 60 = 25.417,68…: mỗi quán một dòng, làm tròn xuống từng dòng.
        assert_eq!(amounts(&slip, "regular"), [25_417, 25_417]);
        assert_eq!(slip.gross, 50_834);
        assert_eq!(
            (slip.lines[0].shop_id, slip.lines[1].shop_id),
            (Some(SHOP), Some(SHOP_2))
        );
    }

    #[test]
    fn overtime_multiplier_and_open_punch() {
        // Lượt chưa chấm ra: công 0 thì làm thêm đã nhập cũng chưa tính, giờ thường không âm.
        let input = Input {
            punches: vec![punch(1, 0, 40), punch(2, 100, 7)],
            ..hourly(10_001)
        };
        let one = compute(dec(), &settings(), &input);
        assert_eq!((one.worked_minutes, one.overtime_minutes), (100, 7));
        assert_eq!(amounts(&one, "overtime"), [1_166]);
        assert_eq!(amounts(&one, "regular"), [15_501]);
        let s = Settings {
            overtime_percent: 125,
            ..settings()
        };
        let more = compute(dec(), &s, &input);
        // 7 × 10.001 × 1,25 ÷ 60 = 1.458,47…
        assert_eq!(amounts(&more, "overtime"), [1_458]);
        assert!(more.lines.iter().any(|l| l.label == "Làm thêm × 1,25"));
        assert_eq!((format_percent(200), format_percent(150)), ("2".into(), "1,5".into()));
    }

    #[test]
    fn left_mid_month_prorates_and_ignores_days_after() {
        let input = Input {
            left_on: Some(day(15)),
            punches: vec![punch(2, 480, 0)],
            shifts: vec![absent(20)],
            leaves: vec![leave("unpaid", 25, 26, 0.0)],
            allowances: vec![allowance(false, 310_000, "2026-01-01")],
            ..monthly(6_200_000)
        };
        let s = Settings {
            absence_penalty: 50_000,
            ..settings()
        };
        let slip = compute(dec(), &s, &input);
        assert_eq!(amounts(&slip, "base"), [3_000_000]);
        assert_eq!(amounts(&slip, "allowance"), [150_000]);
        // Vắng / nghỉ sau ngày nghỉ việc: không trừ, không phạt.
        assert_eq!(slip.deductions, 0);
        // Vào rồi nghỉ ngoài tháng: không có ngày nào.
        let gone = Input {
            left_on: Some(d("2026-11-30")),
            ..monthly(6_200_000)
        };
        assert_eq!(compute(dec(), &s, &gone).gross, 0);
    }

    #[test]
    fn monthly_rate_change_and_kind_change() {
        let input = Input {
            rates: vec![
                rate("2026-01-01", PayKind::Monthly, 6_000_000),
                rate("2026-12-11", PayKind::Monthly, 8_000_000),
                rate("2026-12-21", PayKind::Hourly, 30_000),
            ],
            punches: vec![punch(5, 480, 0), punch(21, 60, 0)],
            shifts: vec![absent(12)],
            leaves: vec![leave("sick", 3, 3, 0.0)],
            ..Input::default()
        };
        let slip = compute(dec(), &settings(), &input);
        // 10 ngày + 10 ngày; ngày trừ dùng mức của ngày đó.
        assert_eq!(amounts(&slip, "base"), [1_935_483, 2_580_645]);
        assert_eq!(amounts(&slip, "day_deduction"), [-230_769, -307_692]);
        assert_eq!(amounts(&slip, "regular"), [0, 30_000]);
        assert_eq!(slip.pay_kind, Some(PayKind::Hourly));
    }

    #[test]
    fn day_deduction_never_exceeds_base() {
        let input = Input {
            leaves: vec![leave("unpaid", 1, 31, 0.0)],
            ..monthly(7_800_000)
        };
        let slip = compute(dec(), &settings(), &input);
        assert_eq!(amounts(&slip, "day_deduction"), [-7_800_000]);
        assert_eq!(slip.net, 0);
    }

    #[test]
    fn one_day_is_deducted_at_most_once() {
        // Sáng không lương + ca chiều vắng: một ngày, không phải 1,5; hai ca vắng cùng ngày: một ngày, phạt hai lần.
        let input = Input {
            shifts: vec![absent(3), absent(4), absent(4)],
            leaves: vec![half("unpaid", 3, true, 0.0)],
            ..monthly(7_800_000)
        };
        let s = Settings {
            absence_penalty: 10_000,
            ..settings()
        };
        let slip = compute(dec(), &s, &input);
        assert_eq!(amounts(&slip, "day_deduction"), [-600_000]);
        assert_eq!(amounts(&slip, "absence_penalty"), [-30_000]);
        // Sáng phép năm (có lương) + chiều vắng: chỉ trừ nửa ngày.
        let input = Input {
            shifts: vec![absent(3)],
            leaves: vec![half("annual", 3, true, 0.5)],
            ..monthly(7_800_000)
        };
        assert_eq!(
            amounts(&compute(dec(), &settings(), &input), "day_deduction"),
            [-150_000]
        );
    }

    #[test]
    fn paid_leave_minutes() {
        let minutes = |leaves: Vec<Leave>, shifts: Vec<Shift>| {
            let input = Input {
                leaves,
                shifts,
                ..hourly(60)
            };
            // 60 đ / giờ: 1 đ = 1 phút.
            compute(dec(), &settings(), &input).gross
        };
        // Không có ca: 8 giờ / ngày, nửa ngày 4 giờ.
        assert_eq!(minutes(vec![leave("annual", 1, 2, 2.0)], vec![]), 960);
        assert_eq!(minutes(vec![half("annual", 1, true, 0.5)], vec![]), 240);
        // Có ca: đúng giờ ca; ca đã đi làm không trả thêm.
        assert_eq!(
            minutes(vec![leave("annual", 1, 1, 1.0)], vec![shift(1, 300), shift(1, 200)]),
            500
        );
        let worked = Shift {
            attended: true,
            ..shift(1, 300)
        };
        assert_eq!(minutes(vec![leave("annual", 1, 1, 1.0)], vec![worked]), 0);
        // Nửa ngày sáng: ca chiều không thuộc phần nghỉ.
        let pm = Shift {
            morning: false,
            ..shift(1, 300)
        };
        assert_eq!(
            minutes(vec![half("annual", 1, true, 0.5)], vec![shift(1, 200), pm]),
            200
        );
        // Ca đã đánh dấu bằng đơn khác không tính cho đơn này.
        let other = Shift {
            leave_id: Some(Uuid::from_u128(5)),
            ..shift(1, 200)
        };
        assert_eq!(minutes(vec![half("annual", 1, true, 0.5)], vec![other]), 240);
        // Đơn 3 ngày bị tách 1,5 phép + 1,5 không lương: ngày đầu đủ, ngày hai một nửa, ngày ba không.
        assert_eq!(
            minutes(
                vec![leave("annual", 1, 3, 1.5)],
                vec![shift(1, 400), shift(2, 400), shift(3, 400)]
            ),
            600
        );
        // Đơn vắt từ tháng trước: phép năm đã dùng hết ở các ngày đầu đơn.
        let mut across = leave("annual", 1, 2, 2.0);
        across.start = d("2026-11-30");
        assert_eq!(minutes(vec![across], vec![]), 480);
        assert_eq!(
            minutes(vec![leave("sick", 1, 1, 0.0), leave("unpaid", 2, 2, 0.0)], vec![]),
            0
        );
    }

    #[test]
    fn no_rate_has_only_allowances_and_adjustments() {
        let input = Input {
            punches: vec![Punch {
                late: true,
                ..punch(1, 480, 30)
            }],
            allowances: vec![allowance(true, 30_000, "2026-12-01")],
            adjustments: vec![Adjustment {
                amount: 100_000,
                reason: "Tết".to_owned(),
            }],
            ..Input::default()
        };
        let s = Settings {
            late_penalty: 20_000,
            ..settings()
        };
        let slip = compute(dec(), &s, &input);
        assert_eq!((slip.pay_kind, slip.no_rate), (None, true));
        assert_eq!((slip.gross, slip.deductions, slip.net), (130_000, 0, 130_000));
        assert_eq!(slip.lines[0].quantity, Some(480.0));
        assert!(has_payslip(dec(), &input, &slip));
        // Có mức từ 10/12 nhưng có công ngày 1: phần trước đó không ra tiền, vẫn cảnh báo.
        let late_rate = Input {
            rates: vec![rate("2026-12-10", PayKind::Hourly, 60_000)],
            punches: vec![punch(1, 60, 0), punch(10, 60, 0)],
            ..Input::default()
        };
        let slip = compute(dec(), &settings(), &late_rate);
        assert_eq!((slip.no_rate, slip.gross), (true, 60_000));
        assert_eq!(slip.pay_kind, Some(PayKind::Hourly));
    }

    #[test]
    fn allowance_history_and_stop() {
        let input = Input {
            punches: vec![punch(1, 60, 0), punch(1, 60, 0), punch(12, 60, 0), punch(25, 60, 0)],
            allowances: vec![
                allowance(true, 10_000, "2026-01-01"),
                allowance(true, 20_000, "2026-12-10"),
                allowance(true, 0, "2026-12-20"),
            ],
            ..hourly(1)
        };
        let slip = compute(dec(), &settings(), &input);
        // Hai lượt cùng ngày = một ngày đi làm (Q24); từ 20/12 đã dừng.
        assert_eq!(amounts(&slip, "allowance"), [10_000, 20_000]);
        let input = Input {
            hired_on: Some(day(16)),
            allowances: vec![allowance(false, 500_000, "2026-01-01")],
            ..Input::default()
        };
        assert_eq!(compute(dec(), &settings(), &input).gross, 258_064);
    }

    #[test]
    fn deductions_over_gross_keep_net_zero() {
        let input = Input {
            punches: vec![punch(1, 60, 0)],
            adjustments: vec![Adjustment {
                amount: -500_000,
                reason: "Vỡ đồ".to_owned(),
            }],
            advances: vec![Advance {
                on: day(2),
                amount: 100_000,
            }],
            ..hourly(20_000)
        };
        let slip = compute(dec(), &settings(), &input);
        assert_eq!((slip.gross, slip.deductions), (20_000, 500_000));
        // Khấu trừ vượt lương không thành nợ; chỉ khoản ứng thành nợ.
        assert_eq!((slip.net, slip.carried_debt), (0, 100_000));
    }

    #[test]
    fn who_has_a_payslip() {
        let has = |input: &Input| has_payslip(dec(), input, &compute(dec(), &settings(), input));
        let active = monthly(5_000_000);
        assert!(has(&active), "lương tháng, còn làm, không chấm công");
        assert!(!has(&hourly(20_000)), "theo giờ, không có công");
        assert!(!has(&Input::default()));
        let disabled = Input {
            disabled: true,
            ..active.clone()
        };
        assert!(!has(&disabled), "bị khoá, không có công");
        let left = Input {
            left_on: Some(day(15)),
            ..active
        };
        assert!(!has(&left), "nghỉ việc, không có công");
        for input in [
            Input {
                punches: vec![punch(1, 60, 0)],
                ..disabled.clone()
            },
            Input {
                leaves: vec![leave("annual", 1, 1, 1.0)],
                ..left
            },
            Input {
                previous_debt: 1,
                ..Input::default()
            },
        ] {
            assert!(has(&input));
        }
    }
}
