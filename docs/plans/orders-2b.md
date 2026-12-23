# Plan: Giai đoạn 2b — Gộp / tách bàn, tách hoá đơn, trả lại món

Trạng thái: **đã duyệt 23/12/2026** (Q1–Q16 theo mặc định). Nhánh `feat/orders-2b` (tách từ `main` @ `a303f99`). Nền: [`orders.md`](orders.md)
(Giai đoạn 2a), [`inventory.md`](inventory.md), [`reports.md`](reports.md). Thuộc lộ trình [`fnb.md`](fnb.md).

## 1. Câu hỏi cần chốt (➡️ là mặc định)
| # | Câu hỏi | Mặc định |
|---|---|---|
| Q1 | "Trả một phần món" nghĩa là gì? | ➡️ **Cả hai**: khách trả tiền riêng phần món của mình (tách hoá đơn) và khách trả lại vài món sau khi đã thanh toán (hoàn tiền một phần) |
| Q2 | Ai được gộp bàn, chuyển món, tách hoá đơn? | ➡️ Mọi người ở quán (như chuyển bàn hiện nay), có ghi nhật ký. Các thao tác này không làm giảm tổng tiền |
| Q3 | Gộp bàn 5 vào bàn 3 xong, bàn 5 thế nào? | ➡️ Bàn 5 về **trống**, đơn bàn 3 ghi "Gộp từ Bàn 5". Khách vẫn ngồi cả hai bàn thì nhân viên tự nhớ. (Khác: giữ bàn 5 ở trạng thái "đang ghép", thêm một bảng và nhiều việc hơn) |
| Q4 | Gộp được những đơn nào? | ➡️ Đơn tại chỗ đang mở, cùng quán, kể cả đơn tại quầy. Không gộp đơn mang đi / giao hàng |
| Q5 | Đơn có **giảm giá cả đơn** thì gộp / nhận thêm món từ đơn khác thế nào? | ➡️ **Chặn**, báo bỏ giảm giá trước; Quản lý đặt lại sau khi gộp. Tránh món mới tự nhiên được giảm mà không ai duyệt |
| Q6 | Tách bàn: chuyển món đi đâu? | ➡️ Sang **bàn trống** (tạo đơn mới) hoặc sang **bàn đang có đơn**. Chọn từng món và số lượng |
| Q7 | Tách hoá đơn tại cùng một bàn? | ➡️ Chọn món của một khách rồi **thu tiền luôn**: phần đó thành hoá đơn riêng đã trả, phần còn lại vẫn mở ở bàn. Giữ quy tắc "mỗi bàn một đơn mở". (Khác: nhiều hoá đơn cùng mở trên một bàn, phải sửa sơ đồ bàn, bếp và quy tắc Q22) |
| Q8 | Chia đều tiền cho N người? | ➡️ Có, nút "Chia đều" (2–10 người) trong màn thanh toán: một hoá đơn, N khoản trả; tiền lẻ dồn vào khoản đầu |
| Q9 | Giảm giá cả đơn khi tách? | ➡️ Theo %: hai đơn giữ nguyên %. Theo số tiền: chia theo tỷ lệ tiền món (công thức mục 3) |
| Q10 | Nội dung chuyển khoản khi trả riêng một phần? | ➡️ Mã đơn **gốc** (đơn mới chỉ có mã sau khi thu tiền); thu ngân đối chiếu bằng số tiền |
| Q11 | Ai được nhận trả lại món sau thanh toán, đến khi nào? | ➡️ **Quản lý trở lên**, bắt buộc lý do, chỉ trong ngày làm việc đã trả tiền (như huỷ hoá đơn) |
| Q12 | Hoàn bao nhiêu tiền? | ➡️ Đúng số khách đã trả cho món đó, tức là đã trừ phần giảm giá của món và của cả đơn |
| Q13 | Hoàn bằng cách nào? | ➡️ Theo phương thức khách đã trả, không quá số đã thu theo phương thức đó. Trả nhiều cách thì tự điền tiền mặt trước, sửa được. Tiền mặt trừ vào ca đang mở |
| Q14 | Nguyên liệu của món trả lại? | ➡️ Quản lý chọn cho từng lần: **"Đã làm" (mặc định, không cộng lại kho)** hoặc "Chưa làm" (cộng lại kho) |
| Q15 | Báo cáo tính món trả lại thế nào? | ➡️ Trừ thẳng khỏi doanh thu và món bán của ngày đó. Báo cáo Thất thoát có mục riêng "Món trả lại"; Food cost cộng giá vốn món đã làm bị trả vào giá vốn thực tế |
| Q16 | Trả lại hết mọi món? | ➡️ Chặn, dùng "Huỷ hoá đơn" có sẵn |

**Không làm ở 2b:** đổi món (= trả lại + đơn mới), trả lại món của hôm trước, gộp đơn khác quán, nhiều hoá đơn cùng mở trên một
bàn, hoàn tác gộp (dùng tách bàn), PIN Quản lý.

## 2. Dữ liệu — migration `20261225000000_orders_2b.sql`
Không có bảng mới, nên không thêm policy RLS; khoá ngoại mới đều kèm `tenant_id`.

| Bảng | Thay đổi |
|---|---|
| `orders` | `status` thêm `merged`; cột `merged_into` (đơn đích, có khi và chỉ khi `status = 'merged'`), `split_from` (đơn gốc khi tách). Khoá ngoại `(tenant_id, shop_id, …)` nên luôn cùng quán |
| `order_lines` | `returned BOOLEAN NOT NULL DEFAULT false`: dòng `void` do trả lại sau thanh toán, phân biệt với huỷ món lúc đang phục vụ. `CHECK (NOT returned OR status = 'void')` |
| `payments` | Bỏ chỉ mục duy nhất `ux_payments_refund_of` (một khoản nay hoàn được nhiều lần), thay bằng chỉ mục thường. "Σ hoàn ≤ đã trả" kiểm ở server khi đang khoá đơn |

Dữ liệu cũ không phải chuyển đổi. Báo cáo lọc theo `paid` / `voided` / `cancelled` nên đơn `merged` tự không bị tính hai lần.

## 3. Quy tắc và công thức
**Chia một dòng** (tách `q` trong `Q` suất; hàm thuần trong `pricing.rs`, dùng chung cho tách và trả lại):
- Giảm dòng theo %: hai phần giữ nguyên %.
- Giảm dòng theo số tiền `A` (số đã thực giảm): phần tách `⌊A × q ÷ Q⌋`, phần còn lại nhận phần dư.
- Ví dụ 3 × 30.000 đ giảm 10.000 đ, tách 1: phần tách 30.000 − 3.333 = 26.667 đ; còn lại 60.000 − 6.667 = 53.333 đ; cộng 80.000 đ.

**Chia giảm giá cả đơn** `D` (số đã thực giảm), `S` = tiền món trước khi tách, `s` = tiền món phần tách:
- Theo số tiền: phần tách `⌊D × s ÷ S⌋`, đơn gốc giữ phần còn lại; tổng hai đơn đúng bằng đơn cũ. Phần nào ra 0 đ thì bỏ giảm giá.
- Theo %: mỗi đơn tính lại trên tiền món của mình; do làm tròn, tổng có thể lệch tối đa 1 đ.
- Ví dụ 2 trà 35.000 + 1 cơm 60.000 = 130.000, giảm 13.000; tách 1 trà: phần tách 35.000 − 3.500 = 31.500 đ; còn lại
  95.000 − 9.500 = 85.500 đ; cộng 117.000 đ.

**Trả lại món**: đơn được chia như trên, phần trả lại thành dòng `void` + `returned`. **Tiền hoàn = tổng đơn trước − tổng đơn sau**.
Ví dụ trên, đã trả 117.000 đ, khách trả lại 1 trà: hoàn 31.500 đ, hoá đơn còn 85.500 đ. Sau mọi lần trả lại vẫn đúng:
Σ đã trả − Σ đã hoàn = `total`, nên báo cáo doanh thu và phương thức thanh toán tiếp tục khớp nhau.

**Gộp**: khoá hai đơn theo thứ tự `id` (tránh khoá chéo), kiểm `version` cả hai. Dòng chưa huỷ chuyển sang đơn đích, giữ
nguyên trạng thái bếp và giờ gửi, nên màn Bếp tự hiện bàn mới. Dòng đã huỷ ở lại đơn nguồn để truy vết. Đơn nguồn thành
`merged`, tiền 0 đ, bàn được giải phóng.

**Tách**: đơn gốc phải còn ít nhất một món. Đơn mới lấy số thứ tự mới của ngày hiện tại, ghi `split_from`. Trả riêng: món
được chọn phải đã gửi bếp nếu là đơn tại bàn (Q27 của 2a); tạo đơn + thu tiền + trừ kho trong **một** transaction, lỗi thì
không có gì thay đổi.

**Kho khi trả lại**: ghi `sale_reversal` cho phần trả lại trên dòng gốc. "Đã làm" thì ghi tiếp `sale` cùng số lượng và giá trị
trên dòng `returned`, để tồn không đổi mà giá vốn đi theo món trả lại. Lần chia cuối lấy trọn phần dư, không để lẻ.

**Phải sửa kèm (nếu không sẽ sai tiền / kho):** `void_order` hiện hoàn **toàn bộ** khoản đã trả và đảo **toàn bộ** biến động
`sale`. Khi đơn đã từng trả lại món, nó phải hoàn phần **còn lại** và đảo số **ròng**.

## 4. API
Đều gửi `version`; lệch → 409. Đơn quán khác / cửa hàng khác → 404. Trả về `OrderDto`, thêm `mergedInto`, `mergedIntoCode`,
`splitFrom`, `splitFromCode`, `mergedTables`; dòng món thêm `returned`.

| Method | Đường dẫn | Nội dung | Quyền |
|---|---|---|---|
| POST | `/api/orders/{id}/merge` | `{ version, fromOrderId, fromVersion }`: gộp đơn kia vào đơn này | Mọi người ở quán |
| POST | `/api/orders/{id}/split` | `{ version, lines: [{ lineId, quantity }], tableId }` (bàn trống) hoặc `{ …, toOrderId, toVersion }` | Mọi người ở quán |
| POST | `/api/orders/{id}/split-pay` | `{ version, lines, expectedTotal, payments }`: tách và thu tiền luôn. Tiền khác `expectedTotal` → 409 | Mọi người ở quán |
| POST | `/api/orders/{id}/split-preview` | `{ version, lines }` → tiền phần tách và phần còn lại; dùng cho trả riêng và trả lại món, không ghi gì | Mọi người ở quán |
| POST | `/api/orders/{id}/return` | `{ version, lines, reason, restock, refunds: [{ paymentId, amount }] }` | Quản lý trở lên |

Nhật ký: `order.merge`, `order.split`, `order.split_pay`, `order.return` (ghi mã cả hai đơn, món, số lượng, tiền, lý do).

## 5. Màn hình
- **Bán hàng**: nút "Gộp bàn", "Tách / chuyển món", "Trả riêng" trong đơn; hộp chọn món kèm số lượng và tiền xem trước.
- **Thanh toán**: nút "Chia đều"; mỗi khoản chuyển khoản một mã QR đúng số tiền.
- **Lịch sử hoá đơn**: nút "Trả lại món" (Quản lý trở lên); đơn gộp hiện "Đã gộp vào Q1-…"; đơn tách hiện đơn gốc.
- **Hoá đơn in**: món trả lại ghi riêng kèm tiền hoàn; in lại sau khi trả lại ghi "IN LẠI" như cũ.
- **Báo cáo**: Thất thoát thêm "Món trả lại"; Food cost thêm dòng "Giá vốn món trả lại".

## 6. Việc con (mỗi việc một phiên, worktree riêng, tách từ `feat/orders-2b`)
| Việc | Nội dung | Phụ thuộc |
|---|---|---|
| **T1** Backend gộp / tách | Migration, hàm chia tiền, `merge`, `split`, `split-pay`, `split-preview`, kiểu TS + hook | — |
| **T2** Backend trả lại món | `return`, sửa `void_order` + đảo kho ròng, báo cáo Thất thoát / Food cost | T1 |
| **T3** Màn bán hàng | Gộp, tách, trả riêng, chia đều | T1, chạy song song T2 |
| **T4** Màn trả lại món | Lịch sử hoá đơn, hoá đơn in, báo cáo | T2, T3 |

Sau T4: hỏi trước khi gộp `main`, rồi viết tài liệu Drive (cập nhật bảng `orders`, `order_lines`, `payments`; chức năng gộp bàn,
tách bàn, trả riêng, chia đều, trả lại món mỗi cái một tài liệu).

## 7. Kiểm
- Unit test chia tiền: Σ hai phần = ban đầu với giảm theo số tiền, chia nhiều lần, số lẻ, giảm 100%.
- Tích hợp: gộp / tách giữ tổng tiền; hai máy gộp chéo cùng lúc không treo; `version` lệch → 409; trả riêng lỗi thì không đổi gì;
  trả lại nhiều lần rồi huỷ hoá đơn thì tiền và kho về đúng 0; hoàn vượt số đã trả bị chặn; báo cáo khớp; cách ly cửa hàng.
- Migration chạy trên DB trống và DB có dữ liệu; đơn đã trả trước 2b vẫn huỷ và trả lại món được.
