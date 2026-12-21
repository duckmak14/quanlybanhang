//! Giới hạn số lần đăng nhập / đổi mật khẩu sai (xem `docs/plans/login-limit.md`).
//!
//! - Bộ đếm **trong bộ nhớ** của tiến trình: khởi động lại thì mất, chạy nhiều bản app thì mỗi bản đếm riêng.
//! - Mỗi khoá (vd `acct-ip:{mã cửa hàng}:{tên đăng nhập}:{ip}`) giữ các mốc sai trong cửa sổ trượt; đủ ngưỡng thì chặn
//!   khoá đó một thời gian, hết thời gian tự mở. Không bao giờ lưu mật khẩu.
//! - Thời gian truyền vào (`now`) để unit test không phải chờ.
//! - Tối đa `MAX_KEYS` khoá: đầy thì dọn khoá đã hết hạn, vẫn đầy thì bỏ khoá sắp hết hạn sớm nhất.
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    /// Số lần sai trong `window` thì bắt đầu chặn.
    pub max: usize,
    pub window: Duration,
    pub block: Duration,
}

/// Một tài khoản từ một máy: 5 lần / 15 phút.
pub const ACCT_IP: Rule = Rule {
    max: 5,
    window: Duration::from_secs(15 * 60),
    block: Duration::from_secs(15 * 60),
};
/// Một máy, mọi tài khoản cộng lại: 30 lần / 15 phút.
pub const IP: Rule = Rule {
    max: 30,
    window: Duration::from_secs(15 * 60),
    block: Duration::from_secs(15 * 60),
};
/// Một tài khoản từ mọi máy: 50 lần / 1 giờ.
pub const ACCT: Rule = Rule {
    max: 50,
    window: Duration::from_secs(60 * 60),
    block: Duration::from_secs(15 * 60),
};
/// Sai mật khẩu hiện tại khi đổi mật khẩu: 5 lần / 15 phút.
pub const CHANGE_PASSWORD: Rule = ACCT_IP;

pub const MAX_KEYS: usize = 100_000;
/// Phần do người dùng nhập (mã cửa hàng, tên đăng nhập) cắt còn chừng này ký tự trước khi làm khoá.
pub const INPUT_MAX: usize = 100;

#[derive(Default)]
struct Entry {
    failures: VecDeque<Instant>,
    blocked_until: Option<Instant>,
    /// Sau mốc này khoá không còn tác dụng (lần sai cuối + cửa sổ, hoặc hết chặn), dọn được.
    expires_at: Option<Instant>,
}

impl Entry {
    fn blocked_for(&self, now: Instant) -> Option<Duration> {
        self.blocked_until.filter(|&until| until > now).map(|until| until - now)
    }

    fn expired(&self, now: Instant) -> bool {
        self.expires_at.is_none_or(|at| at <= now)
    }
}

pub struct Throttle {
    entries: Mutex<HashMap<String, Entry>>,
    max_keys: usize,
}

impl Default for Throttle {
    fn default() -> Self {
        Self::new(MAX_KEYS)
    }
}

impl Throttle {
    pub fn new(max_keys: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            max_keys: max_keys.max(1),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        // Mutex bị "poison" chỉ khi một luồng panic lúc đang giữ: dữ liệu vẫn dùng được.
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Thời gian còn bị chặn lâu nhất trong các khoá (`None`: không khoá nào đang bị chặn).
    pub fn blocked_for(&self, keys: &[&str], now: Instant) -> Option<Duration> {
        let entries = self.lock();
        keys.iter()
            .filter_map(|k| entries.get(*k).and_then(|e| e.blocked_for(now)))
            .max()
    }

    /// Ghi một lần sai. Trả `true` nếu chính lần này làm khoá bắt đầu bị chặn.
    pub fn fail(&self, key: &str, rule: Rule, now: Instant) -> bool {
        let mut entries = self.lock();
        if !entries.contains_key(key) && entries.len() >= self.max_keys {
            make_room(&mut entries, self.max_keys, now);
        }
        let entry = entries.entry(key.to_owned()).or_default();
        if entry.blocked_for(now).is_some() {
            return false;
        }
        entry.blocked_until = None;
        while entry
            .failures
            .front()
            .is_some_and(|&t| now.saturating_duration_since(t) >= rule.window)
        {
            entry.failures.pop_front();
        }
        entry.failures.push_back(now);
        if entry.failures.len() >= rule.max {
            entry.failures.clear();
            entry.blocked_until = Some(now + rule.block);
            entry.expires_at = Some(now + rule.block);
            true
        } else {
            entry.expires_at = Some(now + rule.window);
            false
        }
    }

    /// Đúng mật khẩu: xoá bộ đếm của khoá.
    pub fn clear(&self, key: &str) {
        self.lock().remove(key);
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn make_room(entries: &mut HashMap<String, Entry>, max_keys: usize, now: Instant) {
    entries.retain(|_, e| !e.expired(now));
    if entries.len() < max_keys {
        return;
    }
    // Vẫn đầy (đang bị dò từ rất nhiều nơi): bỏ khoá sắp hết hạn sớm nhất; khoá đang bị chặn thường hết hạn muộn
    // hơn nên được giữ.
    if let Some(key) = entries.iter().min_by_key(|(_, e)| e.expires_at).map(|(k, _)| k.clone()) {
        entries.remove(&key);
    }
}

/// Lỗi 429 cho thời gian còn bị chặn (làm tròn lên giây).
pub fn too_many(remaining: Duration) -> AppError {
    let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    AppError::TooManyAttempts {
        retry_after_secs: secs.max(1),
    }
}

/// Số phút hiện cho người dùng (làm tròn lên, tối thiểu 1).
pub fn minutes(retry_after_secs: u64) -> u64 {
    retry_after_secs.div_ceil(MINUTE.as_secs()).max(1)
}

/// Cắt phần người dùng nhập trước khi đưa vào khoá.
pub fn clip(input: &str) -> String {
    input.chars().take(INPUT_MAX).collect()
}

/// Ba khoá đếm của một lần đăng nhập (bảng ở mục 3 của plan).
pub struct LoginKeys {
    pub acct_ip: String,
    pub ip: String,
    pub acct: String,
}

impl LoginKeys {
    /// `prefix`: `""` (cửa hàng) hoặc `"platform:"`; `account`: `{mã cửa hàng}:{tên đăng nhập}` hoặc tên đăng nhập.
    pub fn new(prefix: &str, account: &str, ip: &str) -> Self {
        Self {
            acct_ip: format!("{prefix}acct-ip:{account}:{ip}"),
            ip: format!("{prefix}ip:{ip}"),
            acct: format!("{prefix}acct:{account}"),
        }
    }

    pub fn all(&self) -> [&str; 3] {
        [&self.acct_ip, &self.ip, &self.acct]
    }

    /// Ghi lần sai vào cả ba khoá; trả các phạm vi (`acct_ip`, `ip`, `acct`) vừa bắt đầu bị chặn.
    pub fn fail(&self, throttle: &Throttle, now: Instant) -> Vec<&'static str> {
        [
            ("acct_ip", self.acct_ip.as_str(), ACCT_IP),
            ("ip", self.ip.as_str(), IP),
            ("acct", self.acct.as_str(), ACCT),
        ]
        .into_iter()
        .filter(|(_, key, rule)| throttle.fail(key, *rule, now))
        .map(|(scope, _, _)| scope)
        .collect()
    }
}

/// IP người gọi để làm khoá đếm.
///
/// - Mặc định lấy địa chỉ TCP (`ConnectInfo`, có khi `main.rs` dùng `into_make_service_with_connect_info`).
/// - `Security:TrustForwardedFor = true` (chạy sau reverse proxy): lấy IP **cuối cùng** trong `X-Forwarded-For`
///   (do proxy gần nhất thêm; các IP trước đó client tự ghi được nên không tin). Không có header thì về `ConnectInfo`.
/// - Không có cả hai (test tích hợp gọi router trực tiếp): `"unknown"` — mọi yêu cầu chung một khoá IP.
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if state.trust_forwarded_for
            && let Some(ip) = parts
                .headers
                .get_all("x-forwarded-for")
                .iter()
                .filter_map(|v| v.to_str().ok())
                .flat_map(|v| v.split(','))
                .map(str::trim)
                .rfind(|s| !s.is_empty())
        {
            return Ok(Self(clip(ip)));
        }
        let ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(addr)| addr.ip().to_string())
            .unwrap_or_else(|| "unknown".to_owned());
        Ok(Self(ip))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: Rule = Rule {
        max: 3,
        window: Duration::from_secs(60),
        block: Duration::from_secs(120),
    };

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn blocks_at_threshold_then_expires() {
        let t = Throttle::new(10);
        let t0 = Instant::now();
        assert!(!t.fail("k", RULE, t0));
        assert!(!t.fail("k", RULE, t0 + secs(1)));
        assert_eq!(t.blocked_for(&["k"], t0 + secs(2)), None);
        assert!(t.fail("k", RULE, t0 + secs(2)));
        assert_eq!(t.blocked_for(&["k"], t0 + secs(2)), Some(secs(120)));
        assert_eq!(t.blocked_for(&["other", "k"], t0 + secs(62)), Some(secs(60)));
        // Lần sai trong lúc chặn không kéo dài chặn, không báo "bắt đầu chặn" lần nữa.
        assert!(!t.fail("k", RULE, t0 + secs(100)));
        assert_eq!(t.blocked_for(&["k"], t0 + secs(122)), None);
        // Hết chặn: đếm lại từ đầu.
        assert!(!t.fail("k", RULE, t0 + secs(122)));
        assert!(!t.fail("k", RULE, t0 + secs(123)));
        assert!(t.fail("k", RULE, t0 + secs(124)));
    }

    #[test]
    fn sliding_window_drops_old_failures() {
        let t = Throttle::new(10);
        let t0 = Instant::now();
        t.fail("k", RULE, t0);
        t.fail("k", RULE, t0 + secs(30));
        // Lần đầu đã ra khỏi cửa sổ 60 giây: mới 2 lần trong cửa sổ.
        assert!(!t.fail("k", RULE, t0 + secs(61)));
        assert!(t.fail("k", RULE, t0 + secs(62)));
    }

    #[test]
    fn keys_are_independent_and_clear_resets() {
        let t = Throttle::new(10);
        let t0 = Instant::now();
        t.fail("a", RULE, t0);
        t.fail("a", RULE, t0);
        t.fail("b", RULE, t0);
        t.clear("a");
        assert!(!t.fail("a", RULE, t0));
        assert!(!t.fail("a", RULE, t0));
        assert!(t.fail("a", RULE, t0));
        assert_eq!(t.blocked_for(&["b"], t0), None);
    }

    #[test]
    fn key_count_is_bounded() {
        let t = Throttle::new(3);
        let t0 = Instant::now();
        // "blocked" bị chặn (hết hạn muộn nhất) phải được giữ khi bảng đầy.
        for _ in 0..3 {
            t.fail("blocked", RULE, t0);
        }
        t.fail("x1", RULE, t0);
        t.fail("x2", RULE, t0 + secs(1));
        assert_eq!(t.len(), 3);
        t.fail("x3", RULE, t0 + secs(2));
        assert_eq!(t.len(), 3);
        assert!(t.blocked_for(&["blocked"], t0 + secs(2)).is_some());
        // Hết hạn thì dọn khi cần chỗ.
        t.fail("y", RULE, t0 + secs(200));
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn retry_after_rounds_up() {
        let AppError::TooManyAttempts { retry_after_secs } = too_many(Duration::from_millis(1500)) else {
            panic!()
        };
        assert_eq!(retry_after_secs, 2);
        assert_eq!(minutes(1), 1);
        assert_eq!(minutes(60), 1);
        assert_eq!(minutes(61), 2);
        assert_eq!(minutes(900), 15);
    }
}
