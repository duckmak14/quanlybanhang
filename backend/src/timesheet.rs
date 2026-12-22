//! Tính công (docs/plans/hr.md mục 3) — hàm thuần, không đụng DB, có unit test.
//!
//! - Khớp ca khi chấm vào (Q9): ca có `đầu ca − chấm sớm tối đa ≤ bây giờ < cuối ca`, gần giờ bắt đầu nhất.
//! - Muộn / sớm (Q10): trong du di tính 0, vượt du di tính **đủ** số phút muộn / sớm.
//! - Công (Q19–Q21): có ca — `min(ra, cuối ca) − max(vào, đầu ca) − nghỉ` + làm thêm đã duyệt; ngoài lịch đã duyệt —
//!   `ra − vào`; ngoài lịch chưa duyệt / chưa chấm ra — 0.
//! - Đơn nghỉ (Q13, Q24): số ngày, tách phần vượt phép năm thành không lương, chia ngày nghỉ theo khoảng ngày.
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use uuid::Uuid;

/// Lượt mở quá số giờ này thì khoá nút chấm ra, Quản lý sửa tay (Q23).
pub const MAX_OPEN_HOURS: i64 = 16;

/// Ca bắt đầu trước 12:00 (giờ địa phương) là ca sáng khi nghỉ nửa ngày (Q24).
pub const NOON_MINUTES: u16 = 12 * 60;

/// Giờ ca đã xếp (UTC).
#[derive(Clone, Copy, Debug)]
pub struct ShiftTimes {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub break_minutes: i32,
}

/// Ca có thể khớp khi chấm vào (đã lọc: cùng người, cùng quán, chưa có lượt hợp lệ, không nghỉ có đơn).
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub id: Uuid,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

/// Ca khớp với lần chấm vào lúc `now` (Q9): được vào sớm tối đa `early_checkin_minutes`, chưa hết ca; nhiều ca thì
/// lấy ca có giờ bắt đầu gần `now` nhất (bằng nhau thì ca sớm hơn). `None` = ngoài lịch.
pub fn match_shift(now: DateTime<Utc>, early_checkin_minutes: i64, candidates: &[Candidate]) -> Option<Uuid> {
    candidates
        .iter()
        .filter(|c| c.starts_at - Duration::minutes(early_checkin_minutes) <= now && now < c.ends_at)
        .min_by_key(|c| ((c.starts_at - now).num_seconds().abs(), c.starts_at))
        .map(|c| c.id)
}

/// Số phút trọn từ `from` đến `to` (làm tròn xuống; âm nếu `to` trước `from`).
fn minutes_between(from: DateTime<Utc>, to: DateTime<Utc>) -> i64 {
    (to - from).num_seconds().div_euclid(60)
}

fn beyond_grace(minutes: i64, grace: i64) -> i32 {
    if minutes > grace {
        i32::try_from(minutes).unwrap_or(i32::MAX)
    } else {
        0
    }
}

/// Phút muộn: vào sau đầu ca quá du di thì tính đủ số phút muộn, trong du di tính 0.
pub fn late_minutes(check_in: DateTime<Utc>, shift_start: DateTime<Utc>, grace: i64) -> i32 {
    beyond_grace(minutes_between(shift_start, check_in), grace)
}

/// Phút về sớm: ra trước cuối ca quá du di thì tính đủ số phút sớm, trong du di tính 0.
pub fn early_minutes(check_out: DateTime<Utc>, shift_end: DateTime<Utc>, grace: i64) -> i32 {
    beyond_grace(minutes_between(check_out, shift_end), grace)
}

/// Một lượt chấm công cần tính.
#[derive(Clone, Copy, Debug)]
pub struct Punch {
    pub check_in: DateTime<Utc>,
    pub check_out: Option<DateTime<Utc>>,
    /// `None` = ngoài lịch.
    pub shift: Option<ShiftTimes>,
    /// Ngoài lịch đã được Quản lý duyệt (Q21).
    pub approved: bool,
    /// Làm thêm sau ca đã duyệt (Q20), chỉ với lượt có ca.
    pub overtime_minutes: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Minutes {
    pub late: i32,
    pub early: i32,
    pub worked: i32,
}

/// Phút muộn / sớm / công của một lượt (`grace`: du di, phút).
pub fn compute(p: &Punch, grace: i64) -> Minutes {
    let clamp = |m: i64| i32::try_from(m.max(0)).unwrap_or(i32::MAX);
    match p.shift {
        Some(s) => {
            let late = late_minutes(p.check_in, s.starts_at, grace);
            let Some(out) = p.check_out else {
                return Minutes {
                    late,
                    early: 0,
                    worked: 0,
                };
            };
            let from = p.check_in.max(s.starts_at);
            let to = out.min(s.ends_at);
            let base = (minutes_between(from, to) - i64::from(s.break_minutes)).max(0);
            Minutes {
                late,
                early: early_minutes(out, s.ends_at, grace),
                worked: clamp(base + i64::from(p.overtime_minutes.max(0))),
            }
        }
        None => {
            let worked = match (p.approved, p.check_out) {
                (true, Some(out)) => clamp(minutes_between(p.check_in, out)),
                _ => 0,
            };
            Minutes {
                late: 0,
                early: 0,
                worked,
            }
        }
    }
}

/// IP người chấm có nằm ngoài danh sách IP của quán không (Q8). Danh sách rỗng = không kiểm (không bao giờ ngoài quán).
/// So dạng chuẩn (`::ffff:1.2.3.4` = `1.2.3.4`); IP không đọc được coi là ngoài quán.
pub fn off_site(ip: &str, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return false;
    }
    let Some(ip) = canonical_ip(ip) else {
        return true;
    };
    !allowed.iter().any(|a| canonical_ip(a).as_deref() == Some(ip.as_str()))
}

/// IP dạng chuẩn để lưu / so; `None` nếu không phải IP.
pub fn canonical_ip(ip: &str) -> Option<String> {
    ip.trim()
        .parse::<std::net::IpAddr>()
        .ok()
        .map(|ip| ip.to_canonical().to_string())
}

// ----------------------------------------------------------------------
// Đơn nghỉ.

/// Số ngày dạng "nửa ngày" (0,5 ngày = 1) để cộng trừ không sai số.
pub fn halves(days: f64) -> i64 {
    (days * 2.0).round() as i64
}

pub fn days_of(halves: i64) -> f64 {
    halves as f64 / 2.0
}

/// Số ngày của đơn: nửa ngày = 0,5; cả ngày = số ngày lịch từ `start` đến `end` (kể cả hai đầu).
pub fn leave_days(start: NaiveDate, end: NaiveDate, half: bool) -> f64 {
    if half {
        0.5
    } else {
        ((end - start).num_days() + 1) as f64
    }
}

/// Tách đơn phép năm (Q13): phần còn trong phép (`allowance − used`, không âm) là phép năm, phần vượt là không lương.
/// Trả `(phép năm, không lương)`.
pub fn split_annual(days: f64, allowance: f64, used: f64) -> (f64, f64) {
    let total = halves(days);
    let left = (halves(allowance) - halves(used)).max(0);
    let annual = total.min(left);
    (days_of(annual), days_of(total - annual))
}

/// Một đơn nghỉ đã duyệt, để chia số ngày theo khoảng.
#[derive(Clone, Copy, Debug)]
pub struct LeaveSpan<'a> {
    pub kind: &'a str,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub half: bool,
    /// Phần phép năm của đơn `annual`: tính vào các ngày đầu đơn, phần còn lại là không lương.
    pub annual_days: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LeaveTotals {
    pub annual: f64,
    pub unpaid: f64,
    pub sick: f64,
}

/// Số ngày phép năm / không lương / ốm của đơn rơi vào `[from, to]`.
pub fn leave_in_range(span: &LeaveSpan, from: NaiveDate, to: NaiveDate) -> LeaveTotals {
    let unit: i64 = if span.half { 1 } else { 2 };
    let mut budget = halves(span.annual_days);
    let (mut annual, mut unpaid, mut sick) = (0i64, 0i64, 0i64);
    let mut day = span.start;
    while day <= span.end {
        let inside = from <= day && day <= to;
        match span.kind {
            "annual" => {
                let a = unit.min(budget);
                budget -= a;
                if inside {
                    annual += a;
                    unpaid += unit - a;
                }
            }
            "unpaid" if inside => unpaid += unit,
            "sick" if inside => sick += unit,
            _ => {}
        }
        let Some(next) = day.succ_opt() else { break };
        day = next;
    }
    LeaveTotals {
        annual: days_of(annual),
        unpaid: days_of(unpaid),
        sick: days_of(sick),
    }
}

/// Tháng `YYYY-MM` → (ngày đầu, ngày cuối).
pub fn month_range(value: &str) -> Result<(NaiveDate, NaiveDate), &'static str> {
    const MSG: &str = "Tháng phải có dạng YYYY-MM.";
    let (y, m) = value.trim().split_once('-').ok_or(MSG)?;
    if y.len() != 4 || m.len() != 2 {
        return Err(MSG);
    }
    let (y, m): (i32, u32) = (y.parse().map_err(|_| MSG)?, m.parse().map_err(|_| MSG)?);
    if !(2000..=2100).contains(&y) {
        return Err(MSG);
    }
    let first = NaiveDate::from_ymd_opt(y, m, 1).ok_or(MSG)?;
    let next = if m == 12 {
        NaiveDate::from_ymd_opt(y + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(y, m + 1, 1)
    }
    .ok_or(MSG)?;
    Ok((first, next.pred_opt().ok_or(MSG)?))
}

/// Đơn nghỉ không vắt qua hai năm (phép tính theo năm dương lịch).
pub fn same_year(start: NaiveDate, end: NaiveDate) -> bool {
    start.year() == end.year()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2027, 1, 4, h, m, 0).unwrap()
    }

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn shift(start: DateTime<Utc>, end: DateTime<Utc>, break_minutes: i32) -> ShiftTimes {
        ShiftTimes {
            starts_at: start,
            ends_at: end,
            break_minutes,
        }
    }

    #[test]
    fn matches_nearest_shift_within_early_window() {
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        let c = [
            Candidate {
                id: id1,
                starts_at: at(7, 0),
                ends_at: at(11, 0),
            },
            Candidate {
                id: id2,
                starts_at: at(11, 0),
                ends_at: at(15, 0),
            },
        ];
        // Sớm 60 phút: 06:00 khớp ca 7h, 05:59 chưa khớp.
        assert_eq!(match_shift(at(6, 0), 60, &c), Some(id1));
        assert_eq!(match_shift(at(5, 59), 60, &c), None);
        // 10:30: đang trong ca 7h, nhưng ca 11h gần hơn → chọn ca 11h (sớm 30 phút).
        assert_eq!(match_shift(at(10, 30), 60, &c), Some(id2));
        // 09:00: ca 11h còn quá sớm (> 60 phút) → ca 7h (muộn).
        assert_eq!(match_shift(at(9, 0), 60, &c), Some(id1));
        // Hết ca rồi → ngoài lịch.
        assert_eq!(match_shift(at(15, 0), 60, &c), None);
        // Không cho vào sớm.
        assert_eq!(match_shift(at(6, 59), 0, &c), None);
    }

    #[test]
    fn late_and_early_with_grace() {
        assert_eq!(late_minutes(at(8, 5), at(8, 0), 5), 0);
        assert_eq!(late_minutes(at(8, 6), at(8, 0), 5), 6);
        assert_eq!(late_minutes(at(7, 50), at(8, 0), 5), 0);
        assert_eq!(early_minutes(at(11, 55), at(12, 0), 5), 0);
        assert_eq!(early_minutes(at(11, 40), at(12, 0), 5), 20);
        assert_eq!(early_minutes(at(12, 30), at(12, 0), 5), 0);
        // Giây lẻ không tính.
        let in_ = at(8, 6) - Duration::seconds(1);
        assert_eq!(late_minutes(in_, at(8, 0), 5), 0);
        assert_eq!(late_minutes(at(8, 1), at(8, 0), 0), 1);
    }

    #[test]
    fn worked_scheduled_counts_inside_shift_minus_break() {
        let s = shift(at(8, 0), at(17, 0), 60);
        let p = Punch {
            check_in: at(7, 30),
            check_out: Some(at(17, 40)),
            shift: Some(s),
            approved: false,
            overtime_minutes: 0,
        };
        // Đến sớm, về muộn không cộng: 9 giờ − 1 giờ nghỉ.
        assert_eq!(
            compute(&p, 5),
            Minutes {
                late: 0,
                early: 0,
                worked: 480
            }
        );
        // Muộn 20, về sớm 30.
        let p2 = Punch {
            check_in: at(8, 20),
            check_out: Some(at(16, 30)),
            ..p
        };
        assert_eq!(
            compute(&p2, 5),
            Minutes {
                late: 20,
                early: 30,
                worked: 430
            }
        );
        // Làm thêm đã duyệt cộng vào công.
        let p3 = Punch {
            overtime_minutes: 40,
            ..p
        };
        assert_eq!(compute(&p3, 5).worked, 520);
        // Chưa chấm ra: chỉ có phút muộn.
        let p4 = Punch { check_out: None, ..p2 };
        assert_eq!(
            compute(&p4, 5),
            Minutes {
                late: 20,
                early: 0,
                worked: 0
            }
        );
        // Làm ít hơn phút nghỉ: không âm.
        let p5 = Punch {
            check_in: at(8, 0),
            check_out: Some(at(8, 30)),
            ..p
        };
        assert_eq!(compute(&p5, 5).worked, 0);
    }

    #[test]
    fn worked_overnight_shift() {
        let start = Utc.with_ymd_and_hms(2027, 1, 4, 22, 0, 0).unwrap();
        let end = Utc.with_ymd_and_hms(2027, 1, 5, 6, 0, 0).unwrap();
        let p = Punch {
            check_in: start + Duration::minutes(10),
            check_out: Some(end - Duration::minutes(3)),
            shift: Some(shift(start, end, 30)),
            approved: false,
            overtime_minutes: 0,
        };
        assert_eq!(
            compute(&p, 5),
            Minutes {
                late: 10,
                early: 0,
                worked: 480 - 10 - 3 - 30
            }
        );
    }

    #[test]
    fn unscheduled_needs_approval() {
        let p = Punch {
            check_in: at(9, 0),
            check_out: Some(at(12, 15)),
            shift: None,
            approved: false,
            overtime_minutes: 0,
        };
        assert_eq!(
            compute(&p, 5),
            Minutes {
                late: 0,
                early: 0,
                worked: 0
            }
        );
        let ok = Punch { approved: true, ..p };
        assert_eq!(compute(&ok, 5).worked, 195);
        let open = Punch { check_out: None, ..ok };
        assert_eq!(compute(&open, 5).worked, 0);
    }

    #[test]
    fn off_site_compares_canonical_ips() {
        let allowed = vec!["203.0.113.5".to_owned(), "2001:db8::1".to_owned()];
        assert!(!off_site("1.2.3.4", &[]));
        assert!(!off_site("203.0.113.5", &allowed));
        assert!(!off_site("::ffff:203.0.113.5", &allowed));
        assert!(!off_site("2001:0db8:0:0::1", &allowed));
        assert!(off_site("203.0.113.6", &allowed));
        assert!(off_site("unknown", &allowed));
        assert_eq!(canonical_ip(" ::ffff:10.0.0.1 ").as_deref(), Some("10.0.0.1"));
        assert_eq!(canonical_ip("x"), None);
    }

    #[test]
    fn leave_days_and_split() {
        assert_eq!(leave_days(date("2027-03-01"), date("2027-03-03"), false), 3.0);
        assert_eq!(leave_days(date("2027-03-01"), date("2027-03-01"), true), 0.5);
        // Còn 2 ngày, xin 3 → 2 phép năm + 1 không lương.
        assert_eq!(split_annual(3.0, 12.0, 10.0), (2.0, 1.0));
        assert_eq!(split_annual(0.5, 12.0, 12.0), (0.0, 0.5));
        assert_eq!(split_annual(1.0, 12.0, 11.5), (0.5, 0.5));
        assert_eq!(split_annual(2.0, 12.0, 0.0), (2.0, 0.0));
        // Đã dùng quá phép (Chủ quán giảm phép sau đó): không âm.
        assert_eq!(split_annual(1.0, 2.0, 5.0), (0.0, 1.0));
    }

    #[test]
    fn leave_in_range_splits_by_day() {
        let span = LeaveSpan {
            kind: "annual",
            start: date("2027-01-30"),
            end: date("2027-02-02"),
            half: false,
            annual_days: 3.0,
        };
        // 4 ngày, 3 phép năm ở các ngày đầu: 30, 31/1 phép năm; 1/2 phép năm, 2/2 không lương.
        let jan = leave_in_range(&span, date("2027-01-01"), date("2027-01-31"));
        assert_eq!(
            jan,
            LeaveTotals {
                annual: 2.0,
                unpaid: 0.0,
                sick: 0.0
            }
        );
        let feb = leave_in_range(&span, date("2027-02-01"), date("2027-02-28"));
        assert_eq!(
            feb,
            LeaveTotals {
                annual: 1.0,
                unpaid: 1.0,
                sick: 0.0
            }
        );
        let half = LeaveSpan {
            kind: "annual",
            start: date("2027-02-03"),
            end: date("2027-02-03"),
            half: true,
            annual_days: 0.0,
        };
        assert_eq!(
            leave_in_range(&half, date("2027-02-01"), date("2027-02-28")).unpaid,
            0.5
        );
        let sick = LeaveSpan {
            kind: "sick",
            start: date("2027-02-27"),
            end: date("2027-03-02"),
            half: false,
            annual_days: 0.0,
        };
        assert_eq!(leave_in_range(&sick, date("2027-02-01"), date("2027-02-28")).sick, 2.0);
        let unpaid = LeaveSpan { kind: "unpaid", ..sick };
        assert_eq!(
            leave_in_range(&unpaid, date("2027-03-01"), date("2027-03-31")).unpaid,
            2.0
        );
    }

    #[test]
    fn parses_month() {
        assert_eq!(month_range("2027-02"), Ok((date("2027-02-01"), date("2027-02-28"))));
        assert_eq!(month_range("2028-02"), Ok((date("2028-02-01"), date("2028-02-29"))));
        assert_eq!(month_range("2027-12"), Ok((date("2027-12-01"), date("2027-12-31"))));
        for bad in ["2027-13", "2027-1", "27-01", "x", "2027-00"] {
            assert!(month_range(bad).is_err(), "{bad}");
        }
        assert!(same_year(date("2027-01-01"), date("2027-12-31")));
        assert!(!same_year(date("2027-12-31"), date("2028-01-01")));
    }
}
