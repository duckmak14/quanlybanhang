# Plan: Lộ trình cho quán đồ ăn đồ uống (F&B)

Trạng thái: **đã duyệt** (dùng mặc định cho mọi câu hỏi mục 5). Thay các mục "Sản phẩm", "POS", "Lộ trình" của [`../PLAN.md`](../PLAN.md).
Nền đã có (nhánh `feat/auth-users`): cửa hàng (tenant) → nhiều quán (shop), tài khoản Chủ quán / Quản lý / Nhân viên,
RLS theo tenant, nhật ký. Mọi bảng mới theo bất biến ở [`../../CLAUDE.md`](../../CLAUDE.md) mục 3.

## 1. Khác gì so với bán lẻ
| Bán lẻ | Đồ ăn đồ uống |
|---|---|
| Bán đúng mặt hàng nhập về | Bán **món**; kho là **nguyên liệu**, nối bằng **công thức (định lượng)** |
| Một giá / mặt hàng | Món có **size** (M / L) và **tuỳ chọn** (topping, đường, đá) cộng giá |
| Hoá đơn tạo xong là trả tiền | **Đơn mở** theo bàn, gọi thêm nhiều lần, báo bếp / bar, trả tiền sau (hoặc trả trước khi mang đi) |
| Quét mã vạch | Chạm chọn món theo danh mục, ghi chú "ít đá, ít ngọt" |

## 2. Lộ trình đề xuất
Đổi thứ tự so với PLAN.md: **bán hàng trước, kho nguyên liệu sau**. Lý do: quán dùng được sớm (gọi món, thu tiền,
báo cáo doanh thu); đơn đã lưu đủ món + size + tuỳ chọn nên khi bật công thức sẽ trừ kho được từ thời điểm đó.

| # | Giai đoạn | Nội dung chính | Bảng mới (đều có `tenant_id`) |
|---|---|---|---|
| 0 | Đóng phần nền | Chạy test tích hợp với Postgres thật; giới hạn đăng nhập sai; thử Docker | — |
| 1 | **Thực đơn + bàn** | Danh mục, món, size, nhóm tuỳ chọn; bật / tắt món theo quán; khu vực, bàn | `menu_categories`, `menu_items`, `item_variants`, `option_groups`, `options`, `item_option_groups`, `shop_items`, `areas`, `dining_tables` |
| 2 | **Gọi món + thanh toán** | Đơn tại bàn / mang đi / giao hàng; gọi thêm, chuyển / gộp / tách bàn; báo bếp; huỷ món; giảm giá; tiền mặt / VietQR; in hoá đơn; ca thu ngân | `orders`, `order_lines`, `payments`, `cash_shifts` |
| 3 | **Nguyên liệu + kho** | Nguyên liệu, quy đổi đơn vị, nhà cung cấp; nhập (giá vốn bình quân), huỷ / hao hụt, kiểm kho, chuyển quán; công thức theo size và tuỳ chọn; trừ kho khi thanh toán | `ingredients`, `suppliers`, `stock_docs`, `stock_doc_lines`, `stock_movements`, `stock_balances`, `recipes` |
| 4 | Nhân sự | Hồ sơ, ca làm, chấm công (giới hạn wifi quán), đơn nghỉ | theo PLAN.md |
| 5 | Lương | Theo giờ theo ca + phụ cấp, thưởng, phạt, ứng → bảng lương tháng | theo PLAN.md |
| 6 | Báo cáo | Doanh thu theo ngày / giờ / quán, món bán chạy, tiền theo phương thức, chi phí nguyên liệu (food cost) theo công thức so với thực tế kiểm kho | — |

Mỗi giai đoạn 1–5 là việc mức **Lớn** (có migration): một file plan riêng `docs/plans/<giai-đoạn>.md`, một nhánh
`feat/<giai-đoạn>`, chờ duyệt trước khi code.

## 3. Nguyên tắc thiết kế xuyên suốt
1. **Đơn lưu bản chụp**: dòng đơn lưu tên món, size, tuỳ chọn, đơn giá **tại lúc bán**. Sửa thực đơn không đổi đơn cũ.
2. **Kho chỉ ghi thêm**: mọi thay đổi tồn là một dòng `stock_movements` (nhập, bán, huỷ, kiểm kho, chuyển); tồn hiện tại
   (`stock_balances`) tính từ đó. Trừ kho khi bán lưu **số lượng đã trừ** (từ công thức lúc đó), sửa công thức không
   đổi lịch sử.
3. **Không xoá chứng từ**: đơn đã thanh toán, phiếu kho đã hoàn tất chỉ huỷ bằng thao tác đảo ngược, có lý do, ghi nhật ký.
4. **Huỷ món đã báo bếp / giảm giá vượt ngưỡng** cần Quản lý trở lên, bắt buộc lý do (chống thất thoát).
5. **Theo quán**: đơn, bàn, ca thu ngân, tồn kho gắn `shop_id`; nhân viên chỉ thấy quán được gán (đã có `user_shops`).
6. Tiền số nguyên (đồng); số lượng nguyên liệu số nguyên theo đơn vị nhỏ nhất (g, ml, cái) để không sai số.
7. Màn gọi món ưu tiên **máy tính bảng / điện thoại**, chạm lớn, ít bước; thực đơn tải một lần, chạy nhanh khi mạng chậm.

## 4. Giai đoạn 1 chi tiết (thực đơn + bàn) — bước tiếp theo
- **Món**: tên, danh mục, mô tả, thứ tự hiển thị, đang bán / ngừng bán. Mọi món có ít nhất một size
  (món không có size dùng size "Mặc định"); giá đặt theo size.
- **Nhóm tuỳ chọn** dùng lại giữa nhiều món: ví dụ "Topping" (chọn 0–3, mỗi cái +5.000đ), "Đường" (chọn đúng 1:
  0% / 50% / 100%, +0đ). Có số chọn tối thiểu / tối đa.
- **Theo quán**: thực đơn chung của cửa hàng; mỗi quán bật / tắt món (hết món tạm thời: tắt nhanh trong ngày).
- **Khu vực + bàn** theo quán: tên, số ghế, thứ tự; quán chỉ bán mang đi thì không cần bàn.
- **Quyền**: Chủ quán sửa thực đơn; Quản lý bật / tắt món và sửa bàn ở quán của mình; Nhân viên chỉ xem.
- **Màn hình**: Thực đơn (danh mục → món → size / tuỳ chọn), Bàn (theo khu vực), nhập thực đơn từ Excel.
- **Kiểm**: test cách ly tenant cho từng bảng mới; test quyền Quản lý chỉ sửa quán được gán.

## 5. Câu hỏi (trả lời "Duyệt, dùng mặc định" để lấy hết mặc định)
1. **Thứ tự**: Thực đơn + bàn → Gọi món + thanh toán → Nguyên liệu + kho → Nhân sự → Lương → Báo cáo?
   — *Mặc định: đúng thứ tự này.*
2. **Mô hình quán**: ngồi bàn trả sau (nhà hàng, quán nhậu), gọi tại quầy trả trước (cafe, trà sữa), hay cả hai?
   — *Mặc định: cả hai, cấu hình theo quán.*
3. **Giá theo quán**: các quán của một cửa hàng có giá khác nhau không? — *Mặc định: giá chung; giá riêng theo quán làm sau.*
4. **Ảnh món**: — *Mặc định: chưa có ở giai đoạn 1 (cần chỗ lưu file); thêm khi có lưu trữ ảnh.*
5. **Báo bếp / bar**: in phiếu bếp, màn hình bếp, hay chỉ gọi miệng? — *Mặc định: in phiếu qua trình duyệt ở máy
   thu ngân; màn hình bếp và nhiều máy in (bếp riêng, bar riêng) làm sau — trình duyệt không tự chọn máy in được,
   cần ứng dụng cầu nối nhỏ.*
6. **Grab / ShopeeFood / Be**: — *Mặc định: loại đơn "giao hàng" có ghi kênh, nhập tay; không nối API ở MVP.*
7. **Tồn kho âm** (bán khi kho ghi hết): — *Mặc định: cho phép, cảnh báo; kiểm kho điều chỉnh lại.*
8. **VAT / phí phục vụ trên hoá đơn**: — *Mặc định: chưa làm ở MVP; hoá đơn điện tử để sau.*
9. **Hệ thống Core CMS (CiCi) đang dùng**: — *Mặc định: phần mềm mới độc lập, không chuyển dữ liệu.*
