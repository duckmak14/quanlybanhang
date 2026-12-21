# Plan: Kiến trúc SaaS — cho các quán thuê phần mềm

Mức: **Lớn** — quyết định kiến trúc, ảnh hưởng mọi module. Chờ duyệt.
Mục tiêu: một hệ thống phục vụ nhiều khách thuê, tối ưu tốc độ và tài nguyên. Ngay từ đầu dữ liệu, đăng nhập và phân quyền
phải đúng mô hình cho thuê; các phần kinh doanh (gói cước, thanh toán, tự đăng ký) làm sau mà không phải sửa lõi.

## 1. Mô hình
```
Nền tảng (bạn) ── SuperAdmin / nhân viên hỗ trợ
   └── Tenant (khách thuê: một chủ / doanh nghiệp) ── gói dịch vụ, trạng thái, hạn dùng
         ├── Shop (quán / chi nhánh) ── kho, hoá đơn, ca làm riêng
         └── User (Chủ quán, Quản lý, Nhân viên) ── gán vào một hoặc nhiều Shop
```
- **Multi-tenant chung DB, chung bảng**: mọi bảng nghiệp vụ có `tenant_id` (bảng theo quán có thêm `shop_id`).
- Tài khoản nền tảng (`platform_users`) **tách bảng** khỏi tài khoản của tenant (`users`), đăng nhập ở trang quản trị
  riêng: lỗi phân quyền phía tenant không bao giờ mở được quyền nền tảng.

## 2. Bất biến (ghi vào CLAUDE.md của dự án)
1. `tenant_id` chỉ lấy từ phiên đăng nhập, **không bao giờ** từ body / query / header do client gửi.
2. Mọi truy vấn dữ liệu tenant chạy trong transaction đã `SET LOCAL app.tenant_id`; Postgres **RLS** bật trên mọi bảng có
   `tenant_id` → quên `WHERE` cũng không lộ dữ liệu. Ứng dụng kết nối bằng role DB **không** có `BYPASSRLS`.
3. Khoá duy nhất luôn kèm `tenant_id` (vd `UNIQUE (tenant_id, sku)`), không có mã trùng toàn hệ thống.
4. Tenant bị `suspended` / hết hạn: chặn đăng nhập và API (trừ xem trạng thái / gia hạn), **không xoá dữ liệu**.
5. SuperAdmin xem / sửa dữ liệu tenant (hỗ trợ khách) luôn ghi audit log kèm lý do.
6. Tiền lưu số nguyên (đồng), giờ lưu UTC, hiển thị theo múi giờ của tenant (mặc định UTC+7).

## 3. Làm ngay (giai đoạn 1, cùng phần đăng nhập)
| Việc | Ghi chú |
|---|---|
| Bảng `tenants`, `shops`, `users` (+ `user_shops`) | `tenants`: tên, mã (`code`, dùng làm subdomain sau này), `status` (`trial` / `active` / `suspended`), `plan`, `expires_at`, múi giờ |
| JWT mang `tenant_id`, `user_id`; mỗi request đọc lại user + trạng thái tenant | Như cách Alert-Aggregation đọc lại user (khoá / đổi quyền có hiệu lực ngay) |
| RLS + `SET LOCAL app.tenant_id` qua một hàm dùng chung `tenant_tx(...)` | Có test tích hợp: tenant A không đọc / sửa được dữ liệu tenant B |
| Trang quản trị nền tảng tối giản | SuperAdmin tạo tenant + quán đầu + tài khoản Chủ quán (mật khẩu tạm), khoá / mở tenant |
| `audit_log` có `tenant_id` | |

## 4. Để sau (không phải sửa lõi)
| Giai đoạn | Việc |
|---|---|
| 2 | Gói dịch vụ: giới hạn số quán / nhân viên / sản phẩm theo `plan`; nhắc hết hạn |
| 2 | Subdomain `<code>.tenmien.vn` cho từng khách (1 bản build, backend đọc `Host` → tenant) |
| 3 | Tự đăng ký dùng thử: khách tự tạo tenant + tài khoản Chủ quán, `trial` N ngày |
| 3 | Thu tiền thuê bao (VietQR / chuyển khoản, đối soát tay trước; cổng thanh toán sau) |
| 3 | Xuất toàn bộ dữ liệu của một tenant, xoá tenant theo yêu cầu (sau thời gian giữ) |
| 4 | Theo dõi: dung lượng / số request theo tenant, sao lưu tự động + thử khôi phục định kỳ |
| khi cần | Tách khách lớn sang DB riêng (dữ liệu đã gom theo `tenant_id` nên chuyển được) |

## 5. Hạ tầng gợi ý (ít tài nguyên)
- 1 VPS (2 vCPU / 2–4 GB RAM) chạy: backend Rust (phục vụ cả frontend tĩnh) + Postgres + reverse proxy (Caddy, tự cấp HTTPS
  cho wildcard subdomain). Ước tính đủ cho vài chục → vài trăm quán nhỏ; tăng tải thì tách Postgres ra máy riêng trước.
- Sao lưu Postgres hằng ngày ra nơi khác (`pg_dump` / WAL), giữ ≥ 7 ngày.
- **Sau reverse proxy** (Caddy / Nginx / Cloudflare): đặt `Security__TrustForwardedFor=true` cho app để giới hạn đăng
  nhập sai đếm theo IP thật (lấy IP **cuối cùng** trong `X-Forwarded-For`; proxy phải ghi / nối header này). Không bật
  khi app nhận kết nối thẳng từ Internet: client tự ghi được header. Mặc định `false`; `docker-compose.yml` không đặt.
  Proxy nhiều tầng (vd Cloudflare → Caddy) thì IP cuối là của tầng ngoài: cần proxy trong ghi IP thật vào cuối header.
- Bộ đếm đăng nhập sai nằm trong bộ nhớ của một tiến trình: chạy nhiều bản app sau load balancer thì chuyển sang bảng
  Postgres trước (xem `docs/plans/login-limit.md`).

## Câu hỏi (trả lời "Duyệt, dùng mặc định" để lấy hết mặc định)
1. **Nhân viên đăng nhập bằng gì?** Nhân viên quán thường không có / không muốn dùng email. — *Mặc định: **mã cửa hàng +
   tên đăng nhập + mật khẩu** (tên đăng nhập duy nhất trong tenant; khi có subdomain thì không cần gõ mã cửa hàng). Email
   / số điện thoại là trường tuỳ chọn để khôi phục mật khẩu sau này.*
2. **Một người làm cho 2 khách thuê khác nhau?** — *Mặc định: 2 tài khoản riêng (tài khoản thuộc một tenant), đơn giản và
   an toàn hơn.*
3. **Nhân viên gán theo quán?** — *Mặc định: có (`user_shops`); Chủ quán thấy mọi quán trong tenant.*
4. **Tên miền / thương hiệu:** — *Mặc định: chưa chốt; dùng `localhost` khi dev, đặt sau.*
5. **Thời điểm làm tự đăng ký + thu tiền:** — *Mặc định: sau khi xong MVP bán hàng + nhân sự và chạy thử thật ở 1–2 quán.*
