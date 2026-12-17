# Plan: Giai đoạn 1 — Thực đơn + bàn

Trạng thái: **đã duyệt** (mặc định mục 8), đang làm trên nhánh `feat/menu`. Thuộc lộ trình [`fnb.md`](fnb.md) (đã duyệt). Nhánh `feat/menu` (tách từ `feat/auth-users`).
Mức **Lớn**: migration mới + quyền theo quán.

## 1. Kết quả khi xong
- Chủ quán dựng thực đơn: danh mục → món → size (giá) → nhóm tuỳ chọn (topping, đường, đá…).
- Mỗi quán bật / tắt món; đánh dấu **hết món hôm nay** (tự hết hiệu lực sang ngày mới theo múi giờ cửa hàng).
- Mỗi quán có khu vực và bàn.
- API `GET /api/shops/{shopId}/menu` trả nguyên thực đơn của quán trong một lần gọi — Giai đoạn 2 (gọi món) dùng trực tiếp.

## 2. Bảng (migration `20261218000000_menu.sql`)
Mọi bảng: `tenant_id NOT NULL`, `ENABLE` + `FORCE ROW LEVEL SECURITY`, policy `tenant_isolation`, `UNIQUE (tenant_id, id)`,
khoá ngoại theo cặp `(tenant_id, …)`, `created_at` / `updated_at`. Tên duy nhất so không phân biệt hoa thường (`lower(name)`).

| Bảng | Cột chính | Ràng buộc |
|---|---|---|
| `menu_categories` | `name`, `sort_order`, `active` | tên duy nhất trong cửa hàng |
| `menu_items` | `category_id`, `name`, `description`, `sort_order`, `active` | tên duy nhất trong cửa hàng |
| `item_variants` | `item_id`, `name` ("Mặc định", "M", "L"), `price` (đồng, `bigint`, 0–100.000.000), `sort_order`, `active` | mỗi món ≥ 1 size đang bán; tên duy nhất trong món |
| `option_groups` | `name` ("Topping"), `min_select`, `max_select`, `sort_order`, `active` | `0 ≤ min ≤ max`, `max ≥ 1` |
| `options` | `group_id`, `name`, `price_delta` (đồng, ≥ 0), `is_default`, `sort_order`, `active` | tên duy nhất trong nhóm |
| `item_option_groups` | `item_id`, `group_id`, `sort_order` | khoá chính `(item_id, group_id)` |
| `shop_items` | `shop_id`, `item_id`, `disabled` (quán không bán), `sold_out_on date` (hết món ngày đó) | khoá chính `(shop_id, item_id)`; **không có dòng = đang bán** |
| `areas` | `shop_id`, `name`, `sort_order` | tên duy nhất trong quán |
| `dining_tables` | `shop_id`, `area_id` (tuỳ chọn), `name`, `seats`, `sort_order`, `active` | tên duy nhất trong quán |

- **Không xoá cứng** món / size / tuỳ chọn / bàn: chỉ `active = false` (ngừng bán, ẩn). Đơn ở Giai đoạn 2 lưu bản chụp
  nên không phụ thuộc, nhưng công thức ở Giai đoạn 3 và báo cáo cần id cũ còn tồn tại.
- Quán mới tự bán toàn bộ thực đơn (không có dòng `shop_items`).

## 3. Quyền
| Việc | Chủ quán | Quản lý (quán được gán) | Nhân viên (quán được gán) |
|---|---|---|---|
| Xem thực đơn, bàn của quán | ✓ | ✓ | ✓ |
| Sửa danh mục, món, size, giá, tuỳ chọn | ✓ | — | — |
| Bật / tắt món theo quán | ✓ | ✓ | — |
| Đánh dấu / bỏ "hết món hôm nay" | ✓ | ✓ | ✓ |
| Sửa khu vực, bàn | ✓ | ✓ | — |

Thêm helper `CurrentUser::require_shop(tx, shop_id, min_role)`: kiểm quán thuộc cửa hàng (RLS) **và** người dùng là Chủ quán
hoặc được gán quán đó; sai → 404 (không lộ quán tồn tại). Mọi thay đổi ghi `audit_log` (`menu.*`, `shop_item.*`, `table.*`).

## 4. API
| Method | Đường dẫn | Ai | Ghi chú |
|---|---|---|---|
| GET | `/api/shops/{shopId}/menu` | mọi người ở quán | Cây danh mục → món (size, nhóm tuỳ chọn, `disabled`, `soldOut`); chỉ mục đang bán; có `ETag` để máy bán hàng tải lại nhẹ |
| GET | `/api/menu` | Chủ quán | Toàn bộ thực đơn kể cả mục đã ngừng (màn quản lý) |
| POST / PUT | `/api/menu/categories[/{id}]` | Chủ quán | PUT thay toàn bộ |
| POST / PUT | `/api/menu/items[/{id}]` | Chủ quán | Body kèm danh sách size (thêm / sửa / ngừng theo id) và `optionGroupIds` theo thứ tự |
| POST / PUT | `/api/menu/option-groups[/{id}]` | Chủ quán | Body kèm danh sách tuỳ chọn |
| PATCH | `/api/shops/{shopId}/items/{itemId}` | Quản lý+ / mọi người (chỉ `soldOut`) | `{ disabled?, soldOut? }` |
| GET | `/api/shops/{shopId}/tables` | mọi người ở quán | Khu vực + bàn |
| POST / PUT | `/api/shops/{shopId}/areas[/{id}]`, `/api/shops/{shopId}/tables[/{id}]` | Quản lý+ | |
| GET | `/api/shops/{shopId}/items` | mọi người ở quán | Món + trạng thái ở quán (màn Món theo quán) |
| POST | `/api/shops/{shopId}/tables/reorder` | Quản lý+ | `{ kind: area \| table, ids[] }` |
| POST | `/api/menu/reorder` | Chủ quán | `{ kind, ids[] }` đặt lại thứ tự hiển thị |

`shopId` trong đường dẫn chỉ chọn quán **trong** cửa hàng của phiên; `tenant_id` vẫn chỉ lấy từ JWT (bất biến 2).

## 5. Giao diện
- **Thực đơn** (`/dashboard/menu`, Chủ quán): tab *Món* (lọc theo danh mục, dialog sửa món: size + giá, chọn nhóm tuỳ chọn),
  tab *Tuỳ chọn* (nhóm + tuỳ chọn + min / max), tab *Danh mục*. Sắp xếp bằng nút lên / xuống.
- **Món theo quán** (`/dashboard/shop-menu`, mọi người): chọn quán → danh sách món với công tắc *Bán ở quán này*
  (Quản lý+) và *Hết hôm nay* (mọi người); dùng tốt trên điện thoại.
- **Bàn** (`/dashboard/tables`, Quản lý+): chọn quán → khu vực → bàn (tên, số ghế).
- Giá hiển thị dạng `35.000 đ`; ô nhập giá chỉ nhận số nguyên.

## 6. Kiểm
- Test tích hợp (`backend/tests/api.rs`), chạy với `TEST_DATABASE_URL` thật:
  cách ly cửa hàng cho từng bảng mới; Quản lý không sửa được quán không được gán (404); Nhân viên chỉ đổi được `soldOut`;
  món phải có ≥ 1 size; min / max tuỳ chọn; `soldOut` hết hiệu lực sang ngày mới theo `timezone` của cửa hàng;
  `GET /shops/{id}/menu` không trả món đã ngừng / bị tắt.
- Unit test chuẩn hoá giá, tên, min / max. Frontend: lint, tsc, vitest, build; mở các màn ở 1280 và 390 px với backend thật.
- **Điều kiện trước**: cần Postgres để chạy test tích hợp (Giai đoạn 0) — chạy `psql -U postgres -f backend/scripts/dev-db.sql` một lần.

## 7. Chưa làm ở giai đoạn này
Ảnh món (cần lưu trữ file), giá riêng theo quán, nhập thực đơn từ Excel, combo, giá theo khung giờ (happy hour), công thức /
nguyên liệu (Giai đoạn 3).

## 8. Câu hỏi (trả lời "Duyệt, dùng mặc định" để lấy hết mặc định)
1. **Nhân viên được đánh dấu "hết món hôm nay"?** — *Mặc định: được, ở quán được gán, có ghi nhật ký (pha chế / bếp là
   người biết hết món đầu tiên).*
2. **Nhập thực đơn từ Excel** ở giai đoạn này? Cần thêm thư viện đọc `.xlsx` cho frontend. — *Mặc định: để sau; giai đoạn
   này nhập tay.*
3. **Tuỳ chọn có số lượng** (ví dụ "2 phần trân châu")? — *Mặc định: không, mỗi tuỳ chọn chọn một lần; muốn nhiều thì tạo
   tuỳ chọn "Trân châu x2".*
4. **Tuỳ chọn có giá khác theo size** (topping size L đắt hơn)? — *Mặc định: không, một giá cộng thêm cho mọi size.*
5. **Món không thuộc danh mục nào?** — *Mặc định: bắt buộc chọn danh mục (dễ hiển thị ở màn gọi món).*
6. **Mã món** (để gõ nhanh / in bếp)? — *Mặc định: chưa có; tìm theo tên không dấu.*
