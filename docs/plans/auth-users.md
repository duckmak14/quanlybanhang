# Plan: Chép đăng nhập + quản lý người dùng từ Alert-Aggregation

Mức: **Lớn** (auth / JWT / quyền / migration) — chờ duyệt trước khi code.
Phụ thuộc: kiến trúc SaaS multi-tenant ở [`saas.md`](saas.md); mục 3 "Làm ngay" của file đó làm cùng plan này.

## Bối cảnh
- Stack theo Alert-Aggregation (đã ghi vào `docs/PLAN.md`):
  **backend Rust** (axum 0.8 + sqlx 0.9 + Postgres + JWT HS256 + bcrypt), **frontend Next.js 16 + React 19 + MUI**
  (khung `core-fe`), docker-compose cho dev.
- Alert-Aggregation **không có tự đăng ký**: Admin tạo tài khoản, cấp mật khẩu tạm, người dùng bắt buộc đổi ở lần
  đăng nhập đầu. Tài khoản Admin đầu tiên được seed từ cấu hình `Admin:Email` / `Admin:Password`.

## Có gì ở nguồn (đã đọc)
| Phần | Backend | Frontend |
|---|---|---|
| Lõi | `config.rs`, `db.rs` (seed admin), `error.rs`, `state.rs`, `main.rs`, `routes/mod.rs` | khung `core-fe`: `components`, `theme`, `layouts`, `locales`, `routes`, `hooks`, `utils` |
| Đăng nhập | `auth.rs` (JWT, `CurrentUser` / `SessionUser`, thu hồi phiên qua `tokens_valid_after`), `routes/auth.rs` (login, me, đổi mật khẩu) | `auth/` (context JWT, guard), `sections/auth/` (login, đổi mật khẩu) |
| Quản lý user | `routes/users.rs`: list / tạo / sửa (tên, quyền, khoá) / đặt lại mật khẩu tạm; chặn tự hạ quyền Admin cuối | `sections/user/`, `app/dashboard/users` |
| Tuỳ chọn | TOTP 2 lớp (`totp.rs`, `routes/totp.rs`), Token API (`routes/tokens.rs`), Audit log (`audit.rs`, `routes/audit_log.rs`), liên kết Telegram | `totp-dialog`, `api-token-dialog`, `sections/audit`, `telegram-link-dialog` |

## Việc sẽ làm
1. Nhánh `feat/auth-users`. Dựng `backend/` (crate `qlbh-api`) chỉ với phần lõi + auth + users (+ các mục tuỳ chọn được duyệt),
   bỏ hết alert / webhook / messenger / Telegram / metrics.
2. Gộp migration thành **một file init mới** cho bảng `users` (+ `audit_log`, `totp_recovery_codes`,
   `personal_access_tokens` nếu giữ), không chép chuỗi migration lịch sử của nguồn.
3. Đổi vai trò theo `docs/PLAN.md` (xem câu 2). Kiểm quyền: `require_admin` → `require_role(...)`.
   Thêm `tenants`, `shops`, `user_shops`, `platform_users`, RLS theo `saas.md`; đăng nhập bằng mã cửa hàng + tên đăng nhập.
4. Dựng `frontend/` từ frontend nguồn: giữ khung + màn login, đổi mật khẩu, quản lý user, popover tài khoản; bỏ các màn
   alert / integration / route / snapshot / destination; dashboard để trang trống chờ module sau.
5. `docker-compose.yml` (Postgres + BE + FE), `.gitignore`, `CLAUDE.md` gốc + `backend/CLAUDE.md` + `frontend/CLAUDE.md`
   viết lại cho dự án này. Không chép `node_modules`, `target`, `.next`, `.env.local`.
6. Kiểm: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`; `pnpm lint`, `tsc --noEmit`, `pnpm test`;
   chạy thật với Postgres docker: seed admin → đăng nhập → tạo user → đăng nhập user, đổi mật khẩu tạm → khoá user.

## Câu hỏi (trả lời "Duyệt, dùng mặc định" để lấy hết mặc định)
1. **Tự đăng ký?** Nguồn không có. — *Mặc định: không tự đăng ký; Chủ quán tạo tài khoản cho nhân viên (đúng với phần
   mềm quán).* Nếu cần màn "Đăng ký" công khai thì nói, tôi sẽ thêm (mức Vừa riêng).
2. **Vai trò:** — *Mặc định: đổi `Admin` / `User` thành 3 vai trò `Owner` (Chủ quán), `Manager` (Quản lý), `Staff`
   (Nhân viên); hiển thị tiếng Việt. Chỉ `Owner` quản lý tài khoản; luật "không tự hạ / khoá Owner cuối cùng" giữ nguyên.*
3. **Đăng nhập bằng gì?** Nguồn dùng email. — *Theo `saas.md` câu 1: mã cửa hàng + tên đăng nhập; email tuỳ chọn.*
4. **TOTP 2 lớp:** — *Mặc định: bỏ ở bước này* (nhân viên quán ít dùng; chép lại sau được).
5. **Token API (PAT):** — *Mặc định: bỏ.*
6. **Audit log** (ghi đăng nhập, tạo / sửa / khoá user): — *Mặc định: giữ* (cần cho chấm công, sửa tay có lý do sau này).
7. **Liên kết Telegram:** — *Mặc định: bỏ.*
8. **Tên dự án / crate / issuer JWT:** — *Mặc định: `quanlybanhang`, crate `qlbh-api`, issuer `quanlybanhang`.*
9. **Repo GitHub:** thư mục hiện chưa có commit / remote. — *Mặc định: chỉ commit cục bộ trên `feat/auth-users`, chưa push.*
10. **Nhiều quán:** — *Theo `saas.md`: multi-tenant chung DB chung bảng, `tenant_id` + `shop_id`, RLS, tài khoản nền
    tảng (SuperAdmin) tách bảng.*
11. **Frontend chạy ra sao:** Next.js chạy server Node tốn khoảng 100–200 MB RAM. — *Mặc định: build tĩnh
    (`output: 'export'`), backend Rust phục vụ luôn file tĩnh và `/api` trên cùng một cổng → chỉ 1 tiến trình Rust
    (~10–30 MB) + Postgres. Đổi lại: không dùng được tính năng chạy phía server của Next (rewrites, SSR); các màn đều
    gọi API từ trình duyệt như hiện nay nên không mất gì.*
