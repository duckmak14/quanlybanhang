# Kế hoạch: Phần mềm quản lý quán + nhân sự

## Mục tiêu
1. **Nhân sự**: hồ sơ nhân viên, ca làm, chấm công, ngày nghỉ, tính lương tháng.
2. **Bán hàng**: sản phẩm, nhập hàng, xuất hàng, tồn kho, tạo hoá đơn thanh toán (POS).

## Phạm vi đề xuất (MVP)

### Chung
- Đăng nhập, phân quyền 3 vai trò: **Chủ quán** (toàn quyền), **Quản lý** (duyệt nghỉ, nhập/xuất kho), **Nhân viên** (bán hàng, chấm công, xem lương của mình).

### Module Bán hàng & Kho
| Chức năng | Nội dung |
|---|---|
| Sản phẩm | Tên, mã / mã vạch, danh mục, đơn vị tính, giá vốn, giá bán, ảnh |
| Nhà cung cấp | Danh bạ, công nợ phải trả |
| Phiếu nhập | Nhập từ NCC, cập nhật tồn kho và giá vốn (bình quân gia quyền) |
| Phiếu xuất | Xuất huỷ / hỏng, dùng nội bộ, trả NCC |
| Kiểm kho | Đếm thực tế, tự tạo phiếu điều chỉnh chênh lệch |
| POS / Hoá đơn | Chọn món / quét mã, giảm giá, thanh toán tiền mặt / chuyển khoản (QR VietQR), in hoá đơn máy in nhiệt 58/80mm; bán là trừ kho |
| Báo cáo | Doanh thu theo ngày / tháng, lãi gộp, hàng bán chạy, hàng sắp hết |

### Module Nhân sự & Lương
| Chức năng | Nội dung |
|---|---|
| Nhân viên | Hồ sơ, chức vụ, ngày vào làm, mức lương |
| Ca làm | Mẫu ca (sáng / chiều / tối), xếp lịch theo tuần |
| Chấm công | Nhân viên check-in / check-out; quản lý sửa tay có ghi lý do |
| Nghỉ | Gửi đơn nghỉ, quản lý duyệt; phân biệt nghỉ có lương / không lương |
| Lương | Theo giờ hoặc ngày công hoặc cố định tháng, + phụ cấp, thưởng, phạt (đi muộn), trừ ứng lương → bảng lương tháng, chốt và đánh dấu đã trả |

## Kỹ thuật đề xuất
- Web app chạy trên trình duyệt (máy tính tại quầy + điện thoại).
- Stack theo Alert-Aggregation: **backend Rust** (axum + sqlx), **PostgreSQL**, **frontend Next.js + MUI** build tĩnh do
  backend phục vụ; giao diện tiếng Việt, tiền VND, giờ UTC+7.
- Thiết kế **SaaS multi-tenant** (nhiều quán thuê dùng chung một hệ thống): xem [`plans/saas.md`](plans/saas.md).
- Dữ liệu tiền lưu số nguyên (đồng); mọi thay đổi kho đi qua bảng giao dịch kho (không sửa tồn trực tiếp).

## Lộ trình
1. Khung dự án + đăng nhập + phân quyền
2. Sản phẩm, nhập / xuất / tồn kho
3. POS + hoá đơn + in
4. Nhân viên, ca, chấm công, nghỉ
5. Tính lương
6. Báo cáo

## Câu hỏi (trả lời "Duyệt, dùng mặc định" để lấy hết mặc định)
1. **Loại quán?** — *Đã chọn: đồ ăn đồ uống (bàn, món, size / topping, công thức trừ nguyên liệu). Lộ trình chi tiết: [`plans/fnb.md`](plans/fnb.md); các mục "Sản phẩm", "POS", "Lộ trình" ở trên được thay bằng file đó.*
2. **Chạy ở đâu?** Cloud (xem từ xa, cần internet) hay máy tính tại quán (chạy được khi mất mạng)? — *Mặc định: cloud.*
3. **Số cửa hàng / kho?** — *Mặc định: 1 cửa hàng, 1 kho.*
4. **Cách tính lương chính?** Theo giờ / theo ngày công / cố định tháng? — *Mặc định: theo giờ theo ca, có phụ cấp, thưởng, phạt, ứng lương.*
5. **Chấm công bằng gì?** Nhân viên tự bấm trên điện thoại / máy tại quầy hay quản lý nhập tay? — *Mặc định: bấm trên máy tại quầy hoặc điện thoại, giới hạn theo wifi quán.*
6. **Ngày phép có lương?** — *Mặc định: có, số ngày phép / năm cấu hình theo nhân viên; nghỉ quá phép tính không lương.*
7. **Hoá đơn điện tử (VAT, gửi cơ quan thuế)?** — *Mặc định: chưa làm ở MVP, chỉ in hoá đơn bán lẻ.*
8. **Làm module nào trước?** — *Mặc định: Bán hàng & Kho trước, Nhân sự sau.*
9. **Hệ thống hiện có:** Tôi thấy bạn đang kết nối một hệ thống Core CMS (cửa hàng CiCi Accessories) đã có các mảng này. Phần mềm mới sẽ **thay thế** nó, **chạy song song**, hay dùng cho **quán khác**? Có cần chuyển dữ liệu (sản phẩm, nhân viên) sang không? — *Mặc định: phần mềm độc lập, không chuyển dữ liệu.*
10. **Stack:** — *Đã chọn: Rust (axum + sqlx) + PostgreSQL + Next.js tĩnh, multi-tenant (xem `plans/saas.md`).*
