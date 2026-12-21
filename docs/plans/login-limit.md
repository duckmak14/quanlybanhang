# Plan: Giới hạn số lần đăng nhập sai

Trạng thái: **đã duyệt** (mặc định mục 4). Nhánh `feat/login-limit` (tách từ `main` @ `4774a1c`).
Mức **Lớn**: đụng đăng nhập (CLAUDE.md mục 5). Là việc còn thiếu ở CLAUDE.md mục 7, **cần xong trước khi mở ra Internet**.

## 1. Hiện trạng
- `POST /api/auth/login` (`routes/auth.rs`) và `POST /api/platform/auth/login` (`routes/platform.rs`): sai thì trả 401 và
  ghi `audit_log`, **không giới hạn** số lần thử. Chỉ bcrypt làm chậm (~100 ms / lần).
- Đổi mật khẩu (`auth.rs:274`, `platform.rs:148`) kiểm mật khẩu cũ, cũng không giới hạn.
- Server không biết IP người gọi: `main.rs` dùng `into_make_service`, chưa có `ConnectInfo`.

## 2. Kết quả khi xong
- Đoán mật khẩu một tài khoản từ một máy: sau **5 lần sai trong 15 phút**, máy đó bị chặn với tài khoản đó **15 phút**
  (đúng mật khẩu cũng bị từ chối trong lúc chặn).
- Một máy thử nhiều tài khoản: sau **30 lần sai trong 15 phút** (mọi tài khoản cộng lại), máy đó bị chặn đăng nhập 15 phút.
- Nhiều máy cùng dò một tài khoản: sau **50 lần sai trong 1 giờ**, tài khoản bị chặn đăng nhập 15 phút từ mọi máy.
- Bị chặn → HTTP **429**, `code = "too_many_attempts"`, thông báo "Bạn đã nhập sai quá nhiều lần. Thử lại sau N phút."
  Màn đăng nhập (cửa hàng và nền tảng) hiện đúng thông báo đó.
- Không lộ tài khoản có tồn tại hay không: tên đăng nhập không tồn tại cũng bị đếm và chặn y như tài khoản thật.

## 3. Thiết kế
- `src/throttle.rs` (mới): bộ đếm **trong bộ nhớ**, cửa sổ trượt theo khoá, thời gian truyền vào (hàm thuần → unit test).
  `std::sync::Mutex<HashMap<..>>`, **không thêm dependency**. Tối đa 100.000 khoá; dọn khoá hết hạn khi ghi.
  Nằm trong `AppState`.
- Khoá đếm (không lưu mật khẩu; tên đăng nhập đã chuẩn hoá, cắt 100 ký tự):
  | Khoá | Ngưỡng |
  |---|---|
  | `acct-ip:{tenant_code}:{username}:{ip}` | 5 / 15 phút → chặn 15 phút |
  | `ip:{ip}` | 30 / 15 phút → chặn 15 phút |
  | `acct:{tenant_code}:{username}` | 50 / 1 giờ → chặn 15 phút |
  Nền tảng dùng cùng ngưỡng với tiền tố `platform:` riêng.
- Thứ tự trong handler: kiểm chặn **trước** khi tra DB / bcrypt (đỡ tốn CPU) → nếu sai thì ghi nhận lần sai →
  đúng thì xoá khoá `acct-ip` của tài khoản đó.
- IP: `ConnectInfo<SocketAddr>` (đổi `main.rs` sang `into_make_service_with_connect_info`). Cấu hình mới
  `Security:TrustForwardedFor` (mặc định `false`); bật khi chạy sau reverse proxy → lấy IP **cuối cùng** trong
  `X-Forwarded-For`.
- Nhật ký: lúc một khoá bắt đầu bị chặn ghi `audit_log` hành động `login.throttled` vào cửa hàng (nếu mã cửa hàng tồn
  tại) hoặc `platform.login_throttled`; các lần bị từ chối trong lúc chặn **không** ghi từng dòng (tránh làm phình
  `audit_log`), chỉ `tracing::warn`.
- `AppError::TooManyAttempts { retry_after_secs }` → 429 + header `Retry-After`.
- Frontend: kiểu lỗi trong `types/api.ts` thêm `too_many_attempts`; form đăng nhập hiện `message` (kiểm form đang làm vậy).

## 4. Câu hỏi (mặc định ở ➡️)
1. **Lưu bộ đếm ở đâu?** Trong bộ nhớ (mất khi khởi động lại, chỉ đúng với **một** tiến trình app) hay bảng Postgres
   (cần migration, đúng cả khi chạy nhiều bản app). ➡️ **Trong bộ nhớ**: hiện chỉ chạy một container; khởi động lại
   mất bộ đếm là chấp nhận được. Đổi sang Postgres khi chạy nhiều bản (ghi vào `saas.md`).
2. **Ngưỡng** như bảng mục 3 (5 / 30 / 50, chặn 15 phút)? ➡️ **Đồng ý**.
3. **Chặn tạm hay khoá hẳn tài khoản** (`disabled_at`, cần chủ quán mở)? ➡️ **Chặn tạm, tự hết hạn**. Khoá hẳn để kẻ
   xấu khoá được tài khoản chủ quán bất cứ lúc nào.
4. **Có nút "mở chặn" cho chủ quán / nền tảng không?** ➡️ **Không** ở bản này (tự hết sau 15 phút; đặt lại mật khẩu
   không mở chặn). Thêm khi có nhu cầu thật.
5. **Áp cho đổi mật khẩu** (sai mật khẩu cũ)? ➡️ **Có**: khoá `chpw:{user_id}`, 5 / 15 phút → chặn 15 phút.
6. **Tin `X-Forwarded-For`?** ➡️ **Mặc định không**; `docker-compose.yml` không đổi. Khi đặt sau Nginx / Cloudflare
   thì bật `Security__TrustForwardedFor=true` (ghi vào README triển khai).
7. **Đếm sai khi mã cửa hàng không tồn tại?** ➡️ **Có**, chỉ vào khoá `ip:` (không có cửa hàng để ghi nhật ký).
8. **Đếm "đúng mật khẩu nhưng tài khoản bị khoá / cửa hàng ngừng"** là lần sai? ➡️ **Không** (mật khẩu đúng).

## 5. Kiểm
- Unit test `throttle.rs`: đủ ngưỡng thì chặn, hết hạn thì mở, cửa sổ trượt, xoá khi đúng, giới hạn số khoá.
- Test tích hợp `tests/api.rs`:
  - 5 lần sai → lần 6 (kể cả đúng mật khẩu) trả 429 có `Retry-After`; tài khoản khác cùng máy vẫn đăng nhập được.
  - Tên đăng nhập không tồn tại bị chặn y như tài khoản thật (cùng mã 429, cùng thông báo).
  - Đăng nhập đúng xoá bộ đếm `acct-ip`.
  - Nền tảng: tương tự; đổi mật khẩu: 5 lần sai mật khẩu cũ → 429.
  - Có dòng `login.throttled` trong `audit_log` đúng cửa hàng, không chứa mật khẩu.
- Đủ bộ kiểm ở CLAUDE.md mục 6 (backend + frontend).

## 6. Không làm ở bản này
CAPTCHA, xác thực 2 lớp, thông báo email khi bị dò, bộ đếm dùng chung nhiều bản app, dọn `audit_log` cũ.

## 7. Thực hiện
Một phiên phụ (worktree riêng, nhánh tách từ `feat/login-limit`), ước lượng nhỏ: ~1 file mới + sửa `auth.rs`,
`platform.rs`, `main.rs`, `error.rs`, `config.rs`, `state`, test, 1–2 file frontend.
