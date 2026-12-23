//! Chuẩn hoá / kiểm tra dữ liệu nhập (hàm thuần, có unit test). Lỗi trả chuỗi tiếng Việt cho người dùng.
use crate::auth::{MANAGER, OWNER, STAFF};
use crate::error::AppError;
use uuid::Uuid;

/// Mật khẩu mới tối thiểu chừng này ký tự.
pub const MIN_PASSWORD_LEN: usize = 8;
const TEMP_PASSWORD_LEN: usize = 12;

pub fn bad(message: &str) -> AppError {
    AppError::BadRequest(message.to_owned())
}

/// Chữ thường, chữ số, `-`; 3–30 ký tự; không bắt đầu / kết thúc bằng `-` (dùng được làm subdomain).
pub fn normalize_tenant_code(code: &str) -> Result<String, &'static str> {
    let code = code.trim().to_lowercase();
    let valid = (3..=30).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !code.starts_with('-')
        && !code.ends_with('-');
    if valid {
        Ok(code)
    } else {
        Err("Mã cửa hàng gồm 3–30 ký tự: chữ thường không dấu, số, dấu gạch ngang.")
    }
}

/// Chữ thường, chữ số, `.`, `_`, `-`; 3–50 ký tự.
pub fn normalize_username(username: &str) -> Result<String, &'static str> {
    let username = username.trim().to_lowercase();
    let valid = (3..=50).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'));
    if valid {
        Ok(username)
    } else {
        Err("Tên đăng nhập gồm 3–50 ký tự: chữ thường không dấu, số, dấu chấm, gạch dưới, gạch ngang.")
    }
}

/// Bắt buộc, tối đa `max` ký tự.
pub fn normalize_text(
    value: &str,
    max: usize,
    empty: &'static str,
    too_long: &'static str,
) -> Result<String, &'static str> {
    let value = value.trim();
    match value.chars().count() {
        0 => Err(empty),
        n if n > max => Err(too_long),
        _ => Ok(value.to_owned()),
    }
}

pub fn normalize_name(name: &str) -> Result<String, &'static str> {
    normalize_text(name, 100, "Tên không được để trống.", "Tên tối đa 100 ký tự.")
}

/// Trường tuỳ chọn: chuỗi rỗng → `None`.
pub fn optional(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

pub fn normalize_email(email: &str) -> Result<String, &'static str> {
    let email = email.trim().to_lowercase();
    let valid = email.len() <= 254
        && !email.contains(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty() && !domain.contains('@'));
    if valid {
        Ok(email)
    } else {
        Err("Email không hợp lệ.")
    }
}

/// Giữ chữ số và `+` đầu; 8–15 chữ số.
pub fn normalize_phone(phone: &str) -> Result<String, &'static str> {
    let trimmed = phone.trim();
    let plus = trimmed.starts_with('+');
    let digits: String = trimmed.chars().filter(char::is_ascii_digit).collect();
    let only_allowed = trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '.' | '-' | '(' | ')'));
    if only_allowed && (8..=15).contains(&digits.len()) {
        Ok(if plus { format!("+{digits}") } else { digits })
    } else {
        Err("Số điện thoại không hợp lệ.")
    }
}

pub fn normalize_role(role: &str) -> Result<String, &'static str> {
    match role {
        OWNER | MANAGER | STAFF => Ok(role.to_owned()),
        _ => Err("Vai trò chỉ gồm Owner, Manager hoặc Staff."),
    }
}

/// Bỏ trùng, giữ thứ tự ổn định.
pub fn dedup_ids(ids: &[Uuid]) -> Vec<Uuid> {
    let mut ids = ids.to_vec();
    ids.sort();
    ids.dedup();
    ids
}

/// Mật khẩu mới của chính mình: đủ dài và khác mật khẩu hiện tại.
pub fn validate_new_password(current: &str, new: &str) -> Result<(), &'static str> {
    if new.chars().count() < MIN_PASSWORD_LEN {
        return Err("Mật khẩu mới tối thiểu 8 ký tự.");
    }
    if new == current {
        return Err("Mật khẩu mới phải khác mật khẩu hiện tại.");
    }
    Ok(())
}

/// 12 ký tự, bỏ các ký tự dễ nhầm (0/O, 1/l/I). Lấy từ phần ngẫu nhiên của hai UUID v4 (bỏ byte phiên bản / biến thể).
pub fn generate_temporary_password() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789";
    [Uuid::new_v4(), Uuid::new_v4()]
        .iter()
        .flat_map(|u| {
            u.as_bytes()
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 6 && *i != 8)
                .map(|(_, b)| *b)
                .collect::<Vec<_>>()
        })
        .take(TEMP_PASSWORD_LEN)
        .map(|b| ALPHABET[b as usize % ALPHABET.len()] as char)
        .collect()
}

pub struct OwnerChange {
    /// Chủ quán đang sửa chính mình.
    pub self_change: bool,
    /// Người bị sửa đang là Owner hoạt động.
    pub is_active_owner: bool,
    pub stays_owner: bool,
    pub stays_enabled: bool,
    /// Số Owner đang hoạt động trong cửa hàng (kể cả người bị sửa).
    pub active_owners: usize,
}

/// Không tự khoá / tự bỏ quyền Chủ quán; cửa hàng luôn còn ít nhất một Chủ quán đang hoạt động.
pub fn check_owner_change(c: &OwnerChange) -> Result<(), &'static str> {
    let loses_owner = !c.stays_owner || !c.stays_enabled;
    if c.self_change && loses_owner {
        return Err("Không thể tự khoá hoặc tự bỏ quyền Chủ quán của mình.");
    }
    if c.is_active_owner && loses_owner && c.active_owners <= 1 {
        return Err("Cửa hàng phải còn ít nhất một Chủ quán đang hoạt động.");
    }
    Ok(())
}

/// Giá / tiền cộng thêm: số nguyên đồng, 0–100.000.000.
pub fn check_price(price: i64) -> Result<i64, &'static str> {
    if (0..=100_000_000).contains(&price) {
        Ok(price)
    } else {
        Err("Giá phải từ 0 đến 100.000.000 đ.")
    }
}

/// Mô tả tuỳ chọn, tối đa 500 ký tự; rỗng → `None`.
pub fn normalize_description(value: Option<&str>) -> Result<Option<String>, &'static str> {
    optional(value)
        .map(|v| normalize_text(v, 500, "", "Mô tả tối đa 500 ký tự."))
        .transpose()
}

/// Số tuỳ chọn được chọn trong một nhóm: `0 ≤ min ≤ max`, `1 ≤ max ≤ 20`.
pub fn check_select_range(min: i32, max: i32) -> Result<(), &'static str> {
    if min < 0 || !(1..=20).contains(&max) {
        return Err("Số lựa chọn tối thiểu từ 0, tối đa từ 1 đến 20.");
    }
    if min > max {
        return Err("Số lựa chọn tối thiểu không được lớn hơn tối đa.");
    }
    Ok(())
}

/// Số ghế của bàn: 1–100.
pub fn check_seats(seats: i32) -> Result<i32, &'static str> {
    if (1..=100).contains(&seats) {
        Ok(seats)
    } else {
        Err("Số ghế từ 1 đến 100.")
    }
}

/// Mã quán: 1–6 ký tự `A-Z0-9`, tự viết hoa.
pub fn normalize_shop_code(code: &str) -> Result<String, &'static str> {
    let code = code.trim().to_uppercase();
    if (1..=6).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
        Ok(code)
    } else {
        Err("Mã quán gồm 1–6 ký tự: chữ không dấu, số.")
    }
}

/// Lời chào cuối hoá đơn, tối đa 200 ký tự.
pub fn normalize_receipt_footer(value: &str) -> Result<String, &'static str> {
    normalize_text(
        value,
        200,
        "Lời chào không được để trống.",
        "Lời chào tối đa 200 ký tự.",
    )
}

/// Mã BIN ngân hàng (VietQR): đúng 6 chữ số.
pub fn normalize_bank_bin(value: &str) -> Result<String, &'static str> {
    let value = value.trim();
    if value.len() == 6 && value.bytes().all(|b| b.is_ascii_digit()) {
        Ok(value.to_owned())
    } else {
        Err("Mã ngân hàng (BIN) gồm đúng 6 chữ số.")
    }
}

/// Số tài khoản: 4–19 ký tự chữ / số (bỏ khoảng trắng, tự viết hoa).
pub fn normalize_bank_account_no(value: &str) -> Result<String, &'static str> {
    let value: String = value
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if (4..=19).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
        Ok(value)
    } else {
        Err("Số tài khoản gồm 4–19 ký tự chữ không dấu hoặc số.")
    }
}

pub fn normalize_bank_account_name(value: &str) -> Result<String, &'static str> {
    normalize_text(
        value,
        100,
        "Tên chủ tài khoản không được để trống.",
        "Tên chủ tài khoản tối đa 100 ký tự.",
    )
}

/// Tài khoản nhận tiền dùng được khi có cả mã ngân hàng và số tài khoản; không nhập gì cũng được.
pub fn check_bank_account(bin: Option<&str>, account_no: Option<&str>) -> Result<(), &'static str> {
    if bin.is_some() == account_no.is_some() {
        Ok(())
    } else {
        Err("Tài khoản nhận tiền cần cả mã ngân hàng và số tài khoản.")
    }
}

/// Chế độ phục vụ của quán: `table` (tại bàn), `counter` (tại quầy), `both`.
pub fn normalize_service_mode(value: &str) -> Result<String, &'static str> {
    match value {
        "table" | "counter" | "both" => Ok(value.to_owned()),
        _ => Err("Chế độ phục vụ chỉ gồm table, counter hoặc both."),
    }
}

/// Mốc đổi ngày làm việc: 0–12 giờ.
pub fn check_day_start_hour(hour: i16) -> Result<i16, &'static str> {
    if (0..=12).contains(&hour) {
        Ok(hour)
    } else {
        Err("Mốc đổi ngày từ 0 đến 12 giờ.")
    }
}

/// Đơn vị gốc của nguyên liệu (Q15): `g`, `ml`, `pcs`.
pub fn normalize_base_unit(value: &str) -> Result<String, &'static str> {
    match value {
        "g" | "ml" | "pcs" => Ok(value.to_owned()),
        _ => Err("Đơn vị gốc chỉ gồm g, ml hoặc pcs."),
    }
}

/// Tên đơn vị nhập ("bao", "thùng"): 1–30 ký tự.
pub fn normalize_unit_name(value: &str) -> Result<String, &'static str> {
    normalize_text(
        value,
        30,
        "Tên đơn vị không được để trống.",
        "Tên đơn vị tối đa 30 ký tự.",
    )
}

/// Hệ số đơn vị nhập so với đơn vị gốc: số nguyên 2–1.000.000.000.
pub fn check_unit_factor(factor: i64) -> Result<i32, &'static str> {
    if (2..=1_000_000_000).contains(&factor) {
        Ok(factor as i32)
    } else {
        Err("Hệ số đơn vị phải là số nguyên từ 2 đến 1.000.000.000.")
    }
}

/// Lượng nguyên liệu trong một dòng công thức (đơn vị gốc): 1–1.000.000.000.
pub fn check_recipe_quantity(quantity: i64) -> Result<i64, &'static str> {
    if (1..=1_000_000_000).contains(&quantity) {
        Ok(quantity)
    } else {
        Err("Lượng trong công thức phải là số nguyên từ 1 đến 1.000.000.000 (đơn vị gốc).")
    }
}

/// Mức tồn tối thiểu (đơn vị gốc): 0–1.000.000.000.000.
pub fn check_min_quantity(quantity: i64) -> Result<i64, &'static str> {
    if (0..=1_000_000_000_000).contains(&quantity) {
        Ok(quantity)
    } else {
        Err("Mức tồn tối thiểu phải từ 0 đến 1.000.000.000.000.")
    }
}

/// Ghi chú ngắn tuỳ chọn, tối đa 200 ký tự; rỗng → `None`.
pub fn normalize_note(value: Option<&str>) -> Result<Option<String>, &'static str> {
    optional(value)
        .map(|v| normalize_text(v, 200, "", "Ghi chú tối đa 200 ký tự."))
        .transpose()
}

// ----------------------------------------------------------------------
// Nhân sự (docs/plans/hr.md).

/// Giờ địa phương `HH:MM` (00:00–23:59) → số phút từ 0 giờ.
pub fn parse_hhmm(value: &str) -> Result<u16, &'static str> {
    const MSG: &str = "Giờ phải có dạng HH:MM (00:00–23:59).";
    let (h, m) = value.trim().split_once(':').ok_or(MSG)?;
    let two_digits = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
    if !two_digits(h) || !two_digits(m) {
        return Err(MSG);
    }
    let (h, m): (u16, u16) = (h.parse().map_err(|_| MSG)?, m.parse().map_err(|_| MSG)?);
    if h > 23 || m > 59 {
        return Err(MSG);
    }
    Ok(h * 60 + m)
}

/// Số phút từ 0 giờ → `HH:MM`.
pub fn format_hhmm(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Độ dài ca (phút) từ giờ bắt đầu / kết thúc địa phương; kết thúc ≤ bắt đầu = qua nửa đêm (Q5). Bằng nhau → lỗi.
pub fn shift_minutes(start: u16, end: u16) -> Result<u16, &'static str> {
    match (end + 1440 - start) % 1440 {
        0 => Err("Giờ kết thúc phải khác giờ bắt đầu."),
        n => Ok(n),
    }
}

/// Nghỉ giữa ca 0–240 phút và ngắn hơn ca.
pub fn check_break_minutes(break_minutes: i64, shift_minutes: u16) -> Result<i16, &'static str> {
    if !(0..=240).contains(&break_minutes) {
        return Err("Nghỉ giữa ca từ 0 đến 240 phút.");
    }
    if break_minutes >= i64::from(shift_minutes) {
        return Err("Nghỉ giữa ca phải ngắn hơn ca.");
    }
    Ok(break_minutes as i16)
}

pub fn normalize_shift_name(value: &str) -> Result<String, &'static str> {
    normalize_text(value, 50, "Tên ca không được để trống.", "Tên ca tối đa 50 ký tự.")
}

/// Ngày `YYYY-MM-DD`.
pub fn parse_date(value: &str) -> Result<chrono::NaiveDate, &'static str> {
    chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").map_err(|_| "Ngày phải có dạng YYYY-MM-DD.")
}

/// IP công cộng của quán (Q8, Q32): tối đa 5, IPv4 / IPv6, bỏ trùng; lưu dạng chuẩn.
pub fn normalize_allowed_ips(values: &[String]) -> Result<Vec<String>, &'static str> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let ip: std::net::IpAddr = value.trim().parse().map_err(|_| "IP không hợp lệ.")?;
        let ip = ip.to_string();
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    if out.len() > 5 {
        return Err("Mỗi quán tối đa 5 IP.");
    }
    Ok(out)
}

/// Du di muộn / sớm: 0–60 phút.
pub fn check_late_grace(minutes: i16) -> Result<i16, &'static str> {
    if (0..=60).contains(&minutes) {
        Ok(minutes)
    } else {
        Err("Du di từ 0 đến 60 phút.")
    }
}

/// Chấm vào sớm tối đa: 0–240 phút.
pub fn check_early_checkin(minutes: i16) -> Result<i16, &'static str> {
    if (0..=240).contains(&minutes) {
        Ok(minutes)
    } else {
        Err("Chấm vào sớm tối đa từ 0 đến 240 phút.")
    }
}

/// Số ngày phép: bội của 0,5, từ 0 đến `max`.
pub fn check_leave_days(days: f64, max: f64) -> Result<f64, &'static str> {
    if days.is_finite() && (0.0..=max).contains(&days) && (days * 2.0).fract() == 0.0 {
        Ok(days)
    } else if max <= 60.0 {
        Err("Phép năm mặc định từ 0 đến 60 ngày, bước 0,5.")
    } else {
        Err("Số ngày phép từ 0 đến 366, bước 0,5.")
    }
}

/// Giới tính trong hồ sơ: `male`, `female`, `other`.
pub fn normalize_gender(value: &str) -> Result<String, &'static str> {
    match value {
        "male" | "female" | "other" => Ok(value.to_owned()),
        _ => Err("Giới tính chỉ gồm male, female hoặc other."),
    }
}

/// CMND 9 số hoặc CCCD 12 số (bỏ khoảng trắng).
pub fn normalize_id_number(value: &str) -> Result<String, &'static str> {
    let value: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    if matches!(value.len(), 9 | 12) && value.bytes().all(|b| b.is_ascii_digit()) {
        Ok(value)
    } else {
        Err("Số CCCD gồm 12 chữ số (CMND cũ: 9 chữ số).")
    }
}

pub fn normalize_job_title(value: &str) -> Result<String, &'static str> {
    normalize_text(
        value,
        100,
        "Chức danh không được để trống.",
        "Chức danh tối đa 100 ký tự.",
    )
}

pub fn normalize_person_name(value: &str) -> Result<String, &'static str> {
    normalize_text(value, 100, "Tên không được để trống.", "Tên tối đa 100 ký tự.")
}

pub fn normalize_profile_note(value: &str) -> Result<String, &'static str> {
    normalize_text(value, 500, "Ghi chú không được để trống.", "Ghi chú tối đa 500 ký tự.")
}

// ----------------------------------------------------------------------
// Lương (docs/plans/payroll.md).

/// Trần một khoản tiền lương / phụ cấp / thưởng / ứng (đồng): chặn gõ nhầm.
pub const MAX_PAY_AMOUNT: i64 = 1_000_000_000;

/// Kiểu lương: `hourly` (đ / giờ), `monthly` (đ / tháng).
pub fn normalize_pay_kind(value: &str) -> Result<&'static str, &'static str> {
    match value {
        "hourly" => Ok("hourly"),
        "monthly" => Ok("monthly"),
        _ => Err("Kiểu lương chỉ gồm hourly hoặc monthly."),
    }
}

/// Cách tính phụ cấp: `monthly` (cố định tháng), `per_workday` (đ × ngày đi làm).
pub fn normalize_allowance_basis(value: &str) -> Result<&'static str, &'static str> {
    match value {
        "monthly" => Ok("monthly"),
        "per_workday" => Ok("per_workday"),
        _ => Err("Cách tính phụ cấp chỉ gồm monthly hoặc per_workday."),
    }
}

pub fn normalize_allowance_name(value: &str) -> Result<String, &'static str> {
    normalize_text(
        value,
        50,
        "Tên phụ cấp không được để trống.",
        "Tên phụ cấp tối đa 50 ký tự.",
    )
}

/// Số tiền dương, tối đa 1 tỷ đồng.
pub fn check_pay_amount(amount: i64) -> Result<i64, &'static str> {
    if (1..=MAX_PAY_AMOUNT).contains(&amount) {
        Ok(amount)
    } else {
        Err("Số tiền phải từ 1 đến 1.000.000.000 đ.")
    }
}

/// Thưởng (dương) / phạt (âm): khác 0, tối đa 1 tỷ đồng mỗi chiều.
pub fn check_adjustment_amount(amount: i64) -> Result<i64, &'static str> {
    if amount != 0 && (-MAX_PAY_AMOUNT..=MAX_PAY_AMOUNT).contains(&amount) {
        Ok(amount)
    } else {
        Err("Số tiền phải khác 0 và không quá 1.000.000.000 đ.")
    }
}

/// Ngày hiệu lực / ngày ứng `YYYY-MM-DD`, năm 2000–2100 (cùng khoảng với `timesheet::month_range`).
pub fn parse_pay_date(value: &str) -> Result<chrono::NaiveDate, &'static str> {
    use chrono::Datelike;
    let date = parse_date(value)?;
    if (2000..=2100).contains(&date.year()) {
        Ok(date)
    } else {
        Err("Năm phải từ 2000 đến 2100.")
    }
}

/// Công chuẩn / tháng: 1–31 ngày.
pub fn check_standard_workdays(days: i16) -> Result<i16, &'static str> {
    if (1..=31).contains(&days) {
        Ok(days)
    } else {
        Err("Công chuẩn từ 1 đến 31 ngày.")
    }
}

/// Hệ số làm thêm: 1–5, tối đa 2 chữ số thập phân.
pub fn check_overtime_multiplier(value: f64) -> Result<f64, &'static str> {
    let hundredths = value * 100.0;
    if (1.0..=5.0).contains(&value) && (hundredths - hundredths.round()).abs() < 1e-6 {
        Ok(value)
    } else {
        Err("Hệ số làm thêm từ 1 đến 5, tối đa 2 chữ số thập phân.")
    }
}

/// Tiền phạt mỗi lần: 0 (tắt) đến 100.000.000 đ.
pub fn check_penalty(amount: i64) -> Result<i64, &'static str> {
    if (0..=100_000_000).contains(&amount) {
        Ok(amount)
    } else {
        Err("Tiền phạt phải từ 0 đến 100.000.000 đ.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payroll_inputs() {
        assert_eq!(check_pay_amount(1), Ok(1));
        assert_eq!(check_pay_amount(MAX_PAY_AMOUNT), Ok(MAX_PAY_AMOUNT));
        assert!(check_pay_amount(0).is_err());
        assert!(check_pay_amount(MAX_PAY_AMOUNT + 1).is_err());
        assert_eq!(check_adjustment_amount(-50_000), Ok(-50_000));
        assert!(check_adjustment_amount(0).is_err());
        assert!(check_adjustment_amount(i64::MIN).is_err());
        assert!(parse_pay_date("2026-12-01").is_ok());
        for bad in ["1999-12-31", "2101-01-01", "2026-02-30", "01/12/2026", ""] {
            assert!(parse_pay_date(bad).is_err(), "{bad}");
        }
        for ok in [1.0, 1.5, 1.1, 2.55, 5.0] {
            assert_eq!(check_overtime_multiplier(ok), Ok(ok));
        }
        for bad in [0.99, 5.01, 1.555, f64::NAN] {
            assert!(check_overtime_multiplier(bad).is_err(), "{bad}");
        }
        assert!(check_standard_workdays(0).is_err());
        assert!(check_standard_workdays(32).is_err());
        assert!(check_penalty(-1).is_err());
        assert!(normalize_pay_kind("daily").is_err());
        assert!(normalize_allowance_basis("daily").is_err());
    }

    #[test]
    fn hr_inputs() {
        assert_eq!(parse_hhmm("07:30"), Ok(450));
        assert_eq!(parse_hhmm("23:59"), Ok(1439));
        for bad in ["7:30", "24:00", "12:60", "", "ab:cd", "12:3"] {
            assert!(parse_hhmm(bad).is_err(), "{bad}");
        }
        assert_eq!(format_hhmm(450), "07:30");
        assert_eq!(shift_minutes(420, 900), Ok(480));
        // Qua nửa đêm: 22:00 → 06:00.
        assert_eq!(shift_minutes(1320, 360), Ok(480));
        assert!(shift_minutes(600, 600).is_err());
        assert_eq!(check_break_minutes(30, 480), Ok(30));
        assert!(check_break_minutes(480, 480).is_err());
        assert!(check_break_minutes(-1, 480).is_err());
        assert!(check_break_minutes(241, 600).is_err());
        assert_eq!(
            normalize_allowed_ips(&[" 1.2.3.4 ".to_owned(), "1.2.3.4".to_owned(), "2001:DB8::1".to_owned()]),
            Ok(vec!["1.2.3.4".to_owned(), "2001:db8::1".to_owned()])
        );
        assert!(normalize_allowed_ips(&["1.2.3".to_owned()]).is_err());
        let six: Vec<String> = (1..=6).map(|i| format!("10.0.0.{i}")).collect();
        assert!(normalize_allowed_ips(&six).is_err());
        assert_eq!(check_leave_days(12.5, 60.0), Ok(12.5));
        assert!(check_leave_days(12.3, 60.0).is_err());
        assert!(check_leave_days(61.0, 60.0).is_err());
        assert!(check_leave_days(-0.5, 366.0).is_err());
        assert!(check_leave_days(f64::NAN, 366.0).is_err());
        assert_eq!(normalize_id_number("0012 3456 7890"), Ok("001234567890".to_owned()));
        assert!(normalize_id_number("12345").is_err());
        assert!(normalize_gender("nam").is_err());
        assert!(parse_date("2026-02-30").is_err());
        assert!(check_late_grace(61).is_err());
        assert!(check_early_checkin(241).is_err());
    }

    #[test]
    fn inventory_inputs() {
        for unit in ["g", "ml", "pcs"] {
            assert_eq!(normalize_base_unit(unit), Ok(unit.to_owned()));
        }
        for bad in ["kg", "G", "", "l"] {
            assert!(normalize_base_unit(bad).is_err(), "{bad}");
        }
        assert_eq!(normalize_unit_name(" bao "), Ok("bao".to_owned()));
        assert!(normalize_unit_name(" ").is_err());
        assert!(normalize_unit_name(&"a".repeat(31)).is_err());
        assert_eq!(check_unit_factor(25_000), Ok(25_000));
        for bad in [0, 1, -5, 1_000_000_001] {
            assert!(check_unit_factor(bad).is_err(), "{bad}");
        }
        assert_eq!(check_recipe_quantity(1), Ok(1));
        assert!(check_recipe_quantity(0).is_err());
        assert!(check_recipe_quantity(1_000_000_001).is_err());
        assert_eq!(check_min_quantity(0), Ok(0));
        assert!(check_min_quantity(-1).is_err());
        assert_eq!(normalize_note(Some("  ")), Ok(None));
        assert_eq!(normalize_note(Some(" giao sáng ")), Ok(Some("giao sáng".to_owned())));
        assert!(normalize_note(Some(&"a".repeat(201))).is_err());
    }

    #[test]
    fn shop_settings() {
        assert_eq!(normalize_shop_code(" q1 "), Ok("Q1".to_owned()));
        assert_eq!(normalize_shop_code("ABC123"), Ok("ABC123".to_owned()));
        for bad in ["", "ABCDEFG", "Q-1", "Q 1", "QUÁN"] {
            assert!(normalize_shop_code(bad).is_err(), "{bad}");
        }
        assert_eq!(normalize_bank_bin(" 970436 "), Ok("970436".to_owned()));
        for bad in ["97043", "9704361", "97043a"] {
            assert!(normalize_bank_bin(bad).is_err(), "{bad}");
        }
        assert_eq!(normalize_bank_account_no("0011 0012 345"), Ok("00110012345".to_owned()));
        assert_eq!(normalize_bank_account_no("vcb123"), Ok("VCB123".to_owned()));
        for bad in ["123", "12345678901234567890", "12-345"] {
            assert!(normalize_bank_account_no(bad).is_err(), "{bad}");
        }
        assert!(normalize_bank_account_name(&"A".repeat(101)).is_err());
        assert!(normalize_receipt_footer(&"a".repeat(201)).is_err());
        assert!(normalize_receipt_footer("Cảm ơn quý khách!").is_ok());
        assert!(check_bank_account(None, None).is_ok());
        assert!(check_bank_account(Some("970436"), Some("123456")).is_ok());
        assert!(check_bank_account(Some("970436"), None).is_err());
        assert!(check_bank_account(None, Some("123456")).is_err());
        for mode in ["table", "counter", "both"] {
            assert!(normalize_service_mode(mode).is_ok());
        }
        assert!(normalize_service_mode("Both").is_err());
        assert_eq!(check_day_start_hour(0), Ok(0));
        assert_eq!(check_day_start_hour(12), Ok(12));
        assert!(check_day_start_hour(13).is_err());
        assert!(check_day_start_hour(-1).is_err());
    }

    #[test]
    fn tenant_code() {
        assert_eq!(normalize_tenant_code("  Cafe-Ha-Noi1 "), Ok("cafe-ha-noi1".to_owned()));
        for bad in ["", "ab", "-abc", "abc-", "cà-phê", "a b c", "a_b_c", &"a".repeat(31)] {
            assert!(normalize_tenant_code(bad).is_err(), "{bad}");
        }
        assert!(normalize_tenant_code(&"a".repeat(30)).is_ok());
    }

    #[test]
    fn username() {
        assert_eq!(normalize_username(" An.Nguyen_1 "), Ok("an.nguyen_1".to_owned()));
        for bad in ["", "an", "an nguyen", "nguyễn", "a@b", &"a".repeat(51)] {
            assert!(normalize_username(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn name_email_phone() {
        assert_eq!(normalize_name("  Nguyễn An "), Ok("Nguyễn An".to_owned()));
        assert!(normalize_name("   ").is_err());
        assert!(normalize_name(&"ằ".repeat(101)).is_err());
        assert!(normalize_name(&"ằ".repeat(100)).is_ok());

        assert_eq!(normalize_email(" An@Example.COM "), Ok("an@example.com".to_owned()));
        for bad in ["abc", "@x.vn", "a@", "a b@x.vn", "a@b@c"] {
            assert!(normalize_email(bad).is_err(), "{bad}");
        }

        assert_eq!(normalize_phone("0912 345 678"), Ok("0912345678".to_owned()));
        assert_eq!(normalize_phone("+84 912-345-678"), Ok("+84912345678".to_owned()));
        for bad in ["1234567", "09123x4567", "+1234567890123456"] {
            assert!(normalize_phone(bad).is_err(), "{bad}");
        }

        assert_eq!(optional(Some("  ")), None);
        assert_eq!(optional(Some(" a ")), Some("a"));
    }

    #[test]
    fn role() {
        for r in [OWNER, MANAGER, STAFF] {
            assert_eq!(normalize_role(r), Ok(r.to_owned()));
        }
        assert!(normalize_role("owner").is_err());
        assert!(normalize_role("SuperAdmin").is_err());
    }

    #[test]
    fn temporary_password_shape() {
        let a = generate_temporary_password();
        assert_eq!(a.chars().count(), TEMP_PASSWORD_LEN);
        assert_ne!(a, generate_temporary_password());
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() && !"0O1lI".contains(c)));
        assert!(validate_new_password("x", &a).is_ok());
    }

    #[test]
    fn new_password_rules() {
        assert_eq!(
            validate_new_password("old-password", "short"),
            Err("Mật khẩu mới tối thiểu 8 ký tự.")
        );
        // Đếm theo ký tự, không theo byte.
        assert!(validate_new_password("old", "mậtkhẩu").is_err());
        assert!(validate_new_password("old", "mậtkhẩu1").is_ok());
        assert!(validate_new_password("same-password", "same-password").is_err());
    }

    fn change(
        self_change: bool,
        is_active_owner: bool,
        stays_owner: bool,
        stays_enabled: bool,
        n: usize,
    ) -> OwnerChange {
        OwnerChange {
            self_change,
            is_active_owner,
            stays_owner,
            stays_enabled,
            active_owners: n,
        }
    }

    #[test]
    fn owner_guards() {
        // Tự khoá / tự hạ quyền.
        assert!(check_owner_change(&change(true, true, true, false, 3)).is_err());
        assert!(check_owner_change(&change(true, true, false, true, 3)).is_err());
        // Tự đổi tên: được.
        assert!(check_owner_change(&change(true, true, true, true, 1)).is_ok());
        // Chủ quán cuối cùng.
        assert!(check_owner_change(&change(false, true, false, true, 1)).is_err());
        assert!(check_owner_change(&change(false, true, true, false, 1)).is_err());
        // Còn Chủ quán khác: được.
        assert!(check_owner_change(&change(false, true, false, true, 2)).is_ok());
        // Khoá nhân viên khi chỉ có một Chủ quán: được.
        assert!(check_owner_change(&change(false, false, false, false, 1)).is_ok());
    }

    #[test]
    fn dedup() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        assert_eq!(dedup_ids(&[a, b, a]).len(), 2);
    }

    #[test]
    fn menu_values() {
        assert_eq!(check_price(0), Ok(0));
        assert_eq!(check_price(35_000), Ok(35_000));
        assert!(check_price(-1).is_err());
        assert!(check_price(100_000_001).is_err());
        assert_eq!(normalize_description(Some("  ")), Ok(None));
        assert_eq!(normalize_description(Some(" Ngọt ")), Ok(Some("Ngọt".to_owned())));
        assert!(normalize_description(Some(&"a".repeat(501))).is_err());
        assert!(check_select_range(0, 3).is_ok());
        assert!(check_select_range(1, 1).is_ok());
        assert!(check_select_range(2, 1).is_err());
        assert!(check_select_range(0, 0).is_err());
        assert!(check_select_range(-1, 2).is_err());
        assert!(check_select_range(0, 21).is_err());
        assert!(check_seats(0).is_err());
        assert_eq!(check_seats(4), Ok(4));
    }
}
