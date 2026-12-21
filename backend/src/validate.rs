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

#[cfg(test)]
mod tests {
    use super::*;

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
