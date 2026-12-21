# CLAUDE.md — Quản lý bán hàng (SaaS)

Phần mềm quản lý quán (bán hàng, kho, nhân sự) cho nhiều cửa hàng thuê dùng chung. Kế hoạch: [`docs/PLAN.md`](docs/PLAN.md),
kiến trúc SaaS: [`docs/plans/saas.md`](docs/plans/saas.md) — **đọc trước khi thêm bảng / API mới**.
Luật chung (ngôn ngữ, mức duyệt, git, mẫu bàn giao) ở `~/.claude/CLAUDE.md`. Quy ước riêng: `backend/CLAUDE.md`,
`frontend/CLAUDE.md`. Giữ file này < 100 dòng.

## 1. Kiến trúc
```
Trình duyệt ──► backend Rust (:5000) ──► PostgreSQL (RLS theo tenant)
                 ├─ /api/*        API (axum + sqlx + JWT)
                 └─ /*            frontend Next.js đã build tĩnh (Static:Root)
```
| Thư mục | Nội dung |
|---|---|
| `backend/` | Rust: axum 0.8 + sqlx 0.9 + Postgres + JWT, crate `qlbh-api` (lib + bin) |
| `frontend/` | Next.js 16 + React 19 + MUI (khung `core-fe`), `output: 'export'` khi build |
| `docs/` | Kế hoạch, plan theo việc (`docs/plans/`) |
| `Dockerfile`, `docker-compose.yml` | Một image (FE tĩnh + BE); compose: Postgres + app |

Nền lấy từ dự án Alert-Aggregation (auth, quản lý user, audit log), đã đổi sang multi-tenant.

## 2. Chạy
```bash
docker compose up -d --build     # http://localhost:5000 ; trang nền tảng /platform (admin / admin12345)
# Không Docker: Postgres cài sẵn → psql -U postgres -f backend/scripts/dev-db.sql (một lần), rồi xem backend/CLAUDE.md
```

## 3. Bất biến — không được phá
1. **Cách ly tenant**: mọi truy cập bảng có `tenant_id` đi qua `db::tenant_tx` / `db::set_tenant` (RLS đọc
   `app.tenant_id`). Không tự lọc `tenant_id` thay cho RLS; không thêm đường đọc / ghi bảng tenant ngoài transaction đó.
2. `tenant_id` chỉ lấy từ phiên đăng nhập (JWT `tid`), **không bao giờ** từ body / query / header client gửi.
3. Bảng mới có `tenant_id` phải: `ENABLE` + `FORCE ROW LEVEL SECURITY` + policy `tenant_isolation`, khoá duy nhất kèm
   `tenant_id`, khoá ngoại tới bảng tenant khác dùng cặp `(tenant_id, id)`. Thêm test cách ly trong `backend/tests/api.rs`.
4. App chạy bằng role Postgres **không** superuser / BYPASSRLS (app tự kiểm khi khởi động).
5. Token cửa hàng (`aud = tenant`) và token nền tảng (`aud = platform`) không dùng lẫn. Tài khoản nền tảng ở bảng riêng.
6. Nền tảng thao tác dữ liệu cửa hàng → ghi `audit_log` vào cửa hàng đó (đặt lại mật khẩu: bắt buộc `reason`).
7. Cửa hàng `suspended` / hết hạn: chặn đăng nhập và API, **không xoá dữ liệu**.
8. Mật khẩu chỉ lưu bcrypt; mật khẩu tạm trả đúng một lần; không log / không ghi nhật ký mật khẩu, token.
9. Tiền lưu số nguyên (đồng), giờ lưu UTC, hiển thị theo múi giờ của tenant.

## 4. Thay đổi xuyên hai phần
Thêm / đổi API sửa đủ bộ trong cùng nhánh: route backend (`backend/src/routes/`) → `frontend/src/types/api.ts` →
`endpoints` trong `frontend/src/utils/axios.ts` → hook trong `frontend/src/api/{tenant,platform}.ts`.
JSON backend dùng camelCase; kiểu TS phải khớp đúng tên trường.

## 5. Mức duyệt riêng
Ngoài bảng chung, các việc sau luôn là mức **Lớn** (file plan trong `docs/plans/`, chờ duyệt):
- Migration mới (app tự migrate khi khởi động).
- Đăng nhập, JWT, quyền, RLS / cách ly tenant, trang nền tảng.

## 6. Kiểm
- Backend: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (test tích hợp cần
  `TEST_DATABASE_URL`, không có thì tự bỏ qua — **bỏ qua không phải là qua**).
- Frontend: `pnpm lint`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build`.
- "Chưa thử" lúc bàn giao luôn nêu: nhiều cửa hàng thật, máy in / máy tại quầy thật, tải thật.

## 7. Lưu ý đã biết
- Giới hạn đăng nhập / đổi mật khẩu sai (`src/throttle.rs`) đếm **trong bộ nhớ** một tiến trình: chạy nhiều bản app
  thì phải chuyển sang Postgres. Sau reverse proxy phải bật `Security__TrustForwardedFor=true`, không thì mọi người
  dùng chung IP của proxy (xem `docs/plans/saas.md` mục 5).
- Chưa có dọn `audit_log` cũ.
