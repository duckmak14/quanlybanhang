# CLAUDE.md — backend (qlbh-api, Rust)

Nạp khi Claude làm việc trong `backend/`. Bất biến ở `../CLAUDE.md` mục 3 áp dụng đầy đủ.

## Cấu trúc
| File | Vai trò |
|---|---|
| `src/db.rs` | `tenant_tx` / `set_tenant` (RLS), `ensure_rls_enforced`, seed tài khoản nền tảng |
| `src/auth.rs` | JWT (`aud` tenant / platform), extractor `SessionUser` / `CurrentUser` / `PlatformSession` / `PlatformUser` |
| `src/routes/` | `auth` (cửa hàng), `users`, `shops` (+ `require_shop`: quyền theo quán; cấu hình quán), `stations` (trạm), `tenant` (cài đặt cửa hàng), `menu`, `tables`, `orders` (đơn hàng), `order_split` (gộp bàn, tách / chuyển món, trả riêng; `plan_split` tính tiền hai phần), `order_return` (trả lại món sau thanh toán: hoàn tiền một phần, kho; dùng `payments::lock_paid` / `insert_refunds`), `payments` (thanh toán, ca thu ngân, lịch sử hoá đơn), `kitchen`, `ingredients` (nguyên liệu + đơn vị nhập, nhà cung cấp), `recipes` (công thức theo size / tuỳ chọn), `stock` (tồn, thẻ kho, mức tối thiểu; `Ledger` khoá + ghi sổ kho, trừ / đảo kho theo đơn), `stock_docs` (phiếu kho nhập / huỷ / kiểm / chuyển), `employees` (hồ sơ nhân sự — lọc CCCD / STK ở server, `/me/profile`, phép năm), `work_shifts` (ca mẫu, lịch làm `/shops/{id}/work-shifts` — khác `/shops/{id}/shifts` là ca thu ngân; chồng giờ kiểm sau khi khoá dòng `users`; sửa giờ ca tính lại công), `attendance` (chấm vào / ra giờ server, IP → `offSite`, một lượt mở nhờ chỉ mục duy nhất → 409; Quản lý thêm / sửa / huỷ lượt có lý do, không sửa công của mình; `recompute`), `leave` (đơn nghỉ, tách vượt phép, đánh dấu `shifts.leave_request_id`), `timesheets` (bảng công tháng, vắng tính khi đọc), `reports` (báo cáo bán hàng), `reports_stock` (báo cáo food cost, kho nhập – xuất – tồn), `pay_inputs` (lương, chỉ Chủ quán: mức lương, phụ cấp, thưởng / phạt tay, ứng), `payroll` (bảng lương tháng: nháp tính khi đọc, chốt chụp `payslips`, mở lại, đã trả; `/me/payslips`), `payroll_lock` (tháng đã chốt → 409; khoá dòng `tenants`: nhập `FOR SHARE`, chốt `FOR NO KEY UPDATE`), `audit_log`, `platform`; ghép router + phục vụ frontend tĩnh ở `mod.rs` |
| `src/audit.rs` | `Entry`, `record` (cùng transaction), `diff` không bao giờ chứa bí mật |
| `src/validate.rs` | Chuẩn hoá đầu vào (hàm thuần, có unit test) |
| `src/pricing.rs` | Tính tiền đơn, chia dòng / giảm giá khi tách, mã đơn (hàm thuần, có unit test) |
| `src/stock.rs` | Giá vốn kho (nhập / xuất / kiểm / đảo, tồn âm), mã phiếu, lượng dùng theo công thức (hàm thuần, có unit test) |
| `src/timesheet.rs` | Tính công: khớp ca, muộn / sớm có du di, công, IP ngoài quán, ngày nghỉ / tách phép (hàm thuần, có unit test) |
| `src/payroll.rs` | Tính lương một người / tháng: dòng phiếu, ứng, nợ ứng, ai có phiếu (hàm thuần, có unit test; công thức `docs/plans/payroll.md` mục 3 + 9.1) |
| `src/reports.rs` | Báo cáo: kỳ (≤ 366 ngày, kỳ trước), quyền + phạm vi quán (`scope`), chia giảm giá đơn, so sánh kỳ (hàm thuần, có unit test), công thức kho + food cost ở cuối file (T2, `docs/plans/reports.md` mục 9); route ở `routes/reports.rs` (bán hàng), `routes/reports_stock.rs` (kho) |
| `src/config.rs` | `appsettings.json` (+ `appsettings.{APP_ENVIRONMENT}.json`), env ghi đè với `__` thay `:` |
| `migrations/` | Migration sqlx, tự chạy khi khởi động (`Database__RunMigrations=false` để tắt) |
| `tests/api.rs` | Test tích hợp qua router với Postgres thật: cách ly tenant, quyền, khoá cửa hàng |
| `scripts/dev-db.sql` | Tạo role `qlbh` (không superuser) + DB `qlbh`, `qlbh_test` |

## Lệnh
```bash
psql -U postgres -f scripts/dev-db.sql          # một lần, nếu dùng Postgres cài sẵn
# PowerShell: $env:Jwt__Secret='dev-only-secret-change-me-0123456789abcdef'; $env:Platform__Username='admin'; $env:Platform__Password='admin12345'
cargo run                                         # :5000; Static__Root=../frontend/out để phục vụ cả frontend
TEST_DATABASE_URL=postgres://qlbh:qlbh@localhost:5432/qlbh_test cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

## Quy ước
- Comment, log, thông báo lỗi trả cho người dùng: **tiếng Việt**.
- Lỗi API luôn qua `AppError`; frontend đọc `message` (và `code`: `must_change_password`, `tenant_inactive`, `user_disabled`).
  Không trả chi tiết lỗi nội bộ (`Internal` → "Lỗi hệ thống.").
- Truy vấn dùng `sqlx::query` / `query_as` dạng chuỗi, không dùng macro kiểm tra lúc compile — build không cần DB.
- Handler cửa hàng: extractor `CurrentUser` → `db::tenant_tx(&state.pool, current.tenant_id)` → truy vấn → `audit::record`
  → commit. Id của cửa hàng khác tự thành 404 nhờ RLS.
- Migration: **thêm file mới** `YYYYMMDDHHMMSS_<tên>.sql`, không sửa migration đã có.
- Chỉ `/api/...` được bỏ dấu `/` cuối (`routes::trim_api_trailing_slash`); trang tĩnh cần giữ dấu `/` cuối.
- Dockerfile ở gốc repo; giữ `USER 1001`.

## Kiểm theo loại thay đổi
| Loại | Bằng chứng tối thiểu |
|---|---|
| Bảng / truy vấn dữ liệu tenant | `cargo test` có `TEST_DATABASE_URL` + test cách ly mới (tenant A không đọc / sửa được B) |
| Migration | Chạy trên DB trống **và** DB đã có dữ liệu |
| API | Shape JSON khớp `frontend/src/types/api.ts` |
| Mọi thay đổi | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` |
