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

## 8. Bàn giao T1 — backend gộp / tách / trả riêng (23/12/2026)
Code: `backend/src/routes/order_split.rs`, hàm chia tiền ở `backend/src/pricing.rs`, migration `20261225000000_orders_2b.sql`
(gồm cả phần của T2: `order_lines.returned`, chỉ mục thường `ix_payments_refund_of`).

### 8.1 API thật
| API | Thân | Trả về |
|---|---|---|
| `POST /api/orders/{id}/merge` | `{ version, fromOrderId, fromVersion }` | Đơn **đích** (`id`), có `mergedTables` |
| `POST /api/orders/{id}/split` | `{ version, lines: [{ lineId, quantity }], tableId }` hoặc `{ …, toOrderId, toVersion }` | Đơn **gốc** (`id`) sau khi tách. Đơn mới tìm trong danh sách đơn mở theo `splitFrom` |
| `POST /api/orders/{id}/split-preview` | `{ version, lines }` | `{ taken, remaining }`, mỗi phần `{ subtotal, discountAmount, total }`. Nhận đơn `open` và `paid` |
| `POST /api/orders/{id}/split-pay` | `{ version, lines, expectedTotal, payments }` (`payments` như `/pay`) | Đơn **mới** đã trả (để in). Đơn gốc phải tải lại để lấy `version` mới |

`OrderDto` thêm `mergedInto`, `mergedIntoCode`, `splitFrom`, `splitFromCode`, `mergedTables` (tên bàn, kể cả gộp nhiều bước); dòng món
thêm `returned`.

| Mã | Khi nào |
|---|---|
| 400 | Chưa chọn món, trùng `lineId`, số lượng ngoài 1…số của dòng, món đã huỷ, tách hết món; gộp với chính nó; đơn không phải tại chỗ (gộp, tách); một trong hai đơn đang giảm giá cả đơn (gộp, chuyển sang đơn đang mở); gửi cả hai / không gửi `tableId`, `toOrderId`; thiếu `toVersion`; bàn lạ / ngừng dùng, quán bán tại quầy. `split-pay`: mọi lỗi 400 của `/pay` (món được chọn chưa gửi ở đơn tại bàn, tổng khoản sai, chưa mở ca) |
| 404 | Đơn / quán không có quyền, đơn cửa hàng khác, hai đơn khác quán, món không thuộc đơn |
| 409 | `version` lệch ở một trong hai đơn, đơn đã đóng / đã gộp, bàn đang có đơn mở, tiền phần tách khác `expectedTotal` |

Nhật ký ghi vào đơn ở đường dẫn: `order.merge`, `order.split`, `order.split_pay` với `fromCode`, `toCode`, `items`, `amount` (tiền phần
chuyển), `total: { from, to }`; gộp / tách thêm `fromTable`, `toTable`.

### 8.2 Hàm dùng lại
- **T2**: `order_split::plan_for_order(tx, &head, &picks)` → `SplitPlan` (đã kiểm món, tính hai phần; tiền hoàn = `head.total − plan.rest.total`);
  `move_line(tx, &line, order_id)` với chính đơn gốc thì chỉ chia dòng và trả id dòng tách để đánh dấu `void` + `returned`;
  `set_order_discount(tx, id, plan.rest_discount)` rồi `orders::recalc_order`. `payments::settle` là phần thu tiền của `/pay`.
- **T2 phải sửa**: `void_order` vẫn hoàn toàn bộ và đảo toàn bộ (đúng cho đơn tách / trả riêng, sai khi đã trả lại món); mục "Món
  huỷ" của báo cáo Thất thoát phải loại dòng `returned`.
- **T3**: `mergeOrder`, `splitOrder`, `previewSplitOrder`, `splitPayOrder` ở `frontend/src/api/tenant.ts`; kiểu `OrderLinePick`,
  `OrderSplitPreview`. Số tiền QR = `taken.total`, nội dung = mã đơn gốc (Q10).
- **T4**: đơn `merged` đã nằm trong lịch sử hoá đơn (nhãn "Đã gộp"); chưa có ô lọc riêng.

### 8.3 Điểm tự chốt
1. Trả riêng cho mọi loại đơn, gồm mang đi / giao hàng (đơn mới giữ kênh và mã kênh). Gộp và chuyển món chỉ cho đơn tại chỗ (Q4).
2. Đơn mới giữ tên / SĐT khách của đơn gốc. Khi gộp, tên khách của đơn nguồn chỉ được lấy nếu đơn đích chưa có.
3. Đơn trống vẫn gộp được (để giải phóng bàn). Đơn `merged` giữ `table_id` để hiện tên bàn; không chiếm bàn.
4. Giảm dòng theo % được làm tròn ở từng phần, nên mỗi dòng bị chia cũng có thể lệch 1 đ như giảm % cả đơn.

### 8.4 Giới hạn đã biết
Báo cáo Thất thoát tìm **người giảm giá** qua nhật ký theo cặp (đơn, dòng). Món / đơn đã giảm giá rồi bị gộp hoặc tách sang đơn khác vẫn
được tính đúng số tiền giảm, nhưng cột người giảm có thể trống. Đề nghị T2 xử lý khi sửa báo cáo này.

### 8.5 Kiểm
Migration chạy trên schema trống và trên DB có dữ liệu do bộ test cũ tạo. Chưa thử huỷ một hoá đơn được trả **trước** migration (phần
code đó không đổi).

## 9. Bàn giao T2 — backend trả lại món (23/12/2026)
Code: `backend/src/routes/order_return.rs` (mới), `payments.rs` (`lock_paid`, `refundable`, `insert_refunds` dùng chung với huỷ hoá
đơn), `routes/stock.rs` (`return_lines`, `reverse_order` theo số ròng), `reports.rs`, `reports_stock.rs`. Không migration, không dependency.

### 9.1 API thật
`POST /api/orders/{id}/return` → đơn sau khi trả lại (`OrderDto`, vẫn `paid`, `version` tăng):
```jsonc
{ "version": 5, "lines": [{ "lineId": "…", "quantity": 1 }], "reason": "Món nguội",
  "restock": false,                                      // mặc định false = đã làm, không cộng lại kho
  "refunds": [{ "paymentId": "…", "amount": 31500 }] }   // tiền hoàn 0 đ thì []
```
- Tiền hoàn = `order.total − remaining.total` của `split-preview` (**không** dùng `taken.total`: giảm theo % có thể lệch 1 đ).
- Phần trả lại: dòng `status = "void"`, `returned = true`, `voidReason`, `voidedBy`, `voidedAt`. Trả một phần dòng thì sinh dòng mới, dòng gốc
  giảm số lượng; trả cả dòng thì chính dòng đó đổi trạng thái. Dòng trả lại giữ giảm giá của món.
- Còn hoàn được của một khoản = `amount` của khoản đó − Σ khoản `refund` có `refundOf` trỏ tới nó (có sẵn trong `payments` của đơn).

| Mã | Khi nào |
|---|---|
| 400 | Thiếu lý do; đơn chưa trả; hoá đơn trả hôm trước; trả lại hết món (nhắc dùng huỷ hoá đơn, `split-preview` cũng báo vậy); chưa chọn / chọn trùng món, số lượng sai, món đã huỷ hoặc đã trả lại; khoản hoàn không thuộc đơn, trùng, ≤ 0, vượt phần chưa hoàn, tổng khác tiền hoàn; hoàn tiền mặt khi chưa mở ca |
| 403 | Nhân viên |
| 404 | Đơn / quán không có quyền, đơn cửa hàng khác, món không thuộc đơn |
| 409 | `version` lệch, đơn đã huỷ / đã huỷ hoá đơn / đã gộp |

Nhật ký `order.return`: `items`, `amount` (tiền hoàn), `total { from, to }`, `restock`, `refunds [{ method, amount }]`, `reason`, `lineRefunds
[{ lineId, amount }]` (báo cáo Thất thoát đọc lại, không hiện ở dòng tóm tắt).
Frontend: `returnOrderItems` (`api/tenant.ts`), `endpoints.orders.returnItems`, kiểu `RefundInput`.

### 9.2 Kho
Với mỗi (dòng, nguyên liệu) của phần trả lại, `N` = Σ `sale` + `sale_reversal` đang có của dòng, trả `q` trong `Q` suất còn lại:
- Phần đảo = `N × q ÷ Q` (số lượng và giá trị, làm tròn về 0); `q = Q` thì lấy trọn `N` nên không để lẻ.
- Ghi `sale_reversal` = −phần đảo trên dòng gốc. "Đã làm": ghi tiếp `sale` = phần đảo trên dòng `returned`; **không tính lại dòng tồn**,
  vì đảo rồi ghi lại khi tồn ≤ 0 sẽ làm sai giá gần nhất. "Chưa làm": cộng lại tồn như khi huỷ hoá đơn.
- Đơn trả trước khi có kho, món chưa có công thức: không ghi gì.
- Huỷ hoá đơn: đảo đúng `N` ≠ 0 của từng cặp và hoàn phần chưa hoàn của từng khoản; khoản đã hoàn hết thì bỏ qua (tiền mặt đã hoàn hết thì
  không cần ca). Đơn chưa từng trả lại món: `N` chính là biến động `sale`, kết quả như trước.

### 9.3 Trường báo cáo mới (cho T4)
- `losses.returnedLines`: `[{ orderId, orderCode, shopId, shopName, itemName, variantName, quantity, amount, restock, reason, userId, userName, at }]`.
  `amount` = **tiền đã hoàn** của dòng (Σ = tiền hoàn), theo ngày trả lại; vẫn hiện khi hoá đơn sau đó bị huỷ (đơn huỷ chỉ tính phần còn lại,
  không trùng). `voidedLines` nay chỉ là món huỷ lúc phục vụ.
- `losses.byUser[]`: thêm `returnedLines`, `returnedLinesAmount`. Biểu đồ và `users` trong `losses-tab.tsx` cần cộng thêm số này.
- `food-cost.summary.returnedCost`; `actualCost`, `actualRatio`, `actualGrossProfit` đã gồm. Thẻ "Thực tế − công thức" ở `cost-tabs.tsx` nay
  = huỷ + kiểm kê + trả lại, và biểu đồ công thức → thực tế cần thêm cột này.
- Đẳng thức có test: Σ thanh toán ròng = Σ món = Σ theo giờ = doanh thu; xuất bán ở báo cáo Kho = `theoreticalCost + partialCost +
  returnedCost` (khi mọi biến động cùng kỳ).

### 9.4 Người giảm giá sau khi gộp / tách (mục 8.4) — đã xử lý, không migration
Đơn: tìm ngược `split_from`, lấy lần giảm gần nhất trước lúc tách. Món chuyển cả dòng: theo id dòng ở mọi đơn. Món bị tách một phần: theo dòng
cùng gốc (`created_at`, món, người gọi) có cùng kiểu và lý do giảm. Còn để trống khi hai người giảm cùng kiểu, cùng lý do trước và sau khi tách
(không đoán), hoặc dòng gốc đã bị xoá khi chưa gửi bếp.

### 9.5 Điểm tự chốt
1. Giá vốn trả lại tính theo số đã ghi, kể cả món thiếu giá một phần (giống phiếu huỷ hàng); không vào giá vốn từng món.
2. Mỗi khoản đã trả chỉ xuất hiện một lần trong `refunds`.
3. Phần còn lại sau khi tách / trả lại không bao giờ nhiều hơn đơn cũ: món giảm % cộng giảm cả đơn theo số tiền có thể lệch 1 đ do làm tròn,
   khi đó giảm giá cả đơn được tăng 1 đ. Sửa trong `plan_split` nên áp cả cho tách / trả riêng của T1.
4. Trả lại món không đổi `paidAt`, `closedBy`, số lần in; bếp tự hết thấy món trả lại.

### 9.6 Kiểm
Test ở `backend/tests/api.rs` (mục "Trả lại món"): ví dụ mục 3, 9 kiểu giảm giá × trả từng suất rồi huỷ hoá đơn, ca / ngày / trạng thái, tồn
âm, huỷ hoá đơn không trả lại món, chạy song song, cách ly, người giảm giá. **Chưa thử**: hoá đơn tạo thật trước migration 2b (chỉ thử đơn
có dữ liệu giống hệt), máy in / máy tại quầy, tải thật.

## 10. Bàn giao T3 — màn bán hàng (23/12/2026)
Chỉ frontend, không đổi `types/api.ts`, `axios.ts`, `api/tenant.ts`. Hàm thuần: `sections/pos/split.ts`, `splitEvenly` ở
`sections/checkout/utils.ts` (có test); hộp thoại: `sections/pos/split-dialogs.tsx`.

### 10.1 Dùng lại cho T4 (trả lại món)
| Thứ | Cách dùng |
|---|---|
| `LinePicker` (`split-dialogs.tsx`) | Hộp chọn món + số lượng: `lines`, `value` (`LinePicks`: id dòng → số lượng), `onChange`, `lineLock?(line)` trả lý do khoá dòng. Tự ẩn dòng `void` (gồm món đã trả lại) |
| `validPicks`, `pickError` (`split.ts`) | Lọc lựa chọn theo đơn hiện tại thành `OrderLinePick[]`; báo lỗi chưa chọn / chọn hết đơn (Q16) |
| `useSplitPreview(order, picks, enabled)` | Tiền hai phần từ server theo `version` + món chọn, có `error`, `retry`. Nhận cả đơn đã trả; tiền hoàn = `order.total − preview.remaining.total` |
| `QuantityStepper` (thêm `min`), `useSubmitting`, `FreeTables` (`dialogs.tsx`) | Nút tăng / giảm; khoá chống gửi hai lần; lưới bàn trống |
| `PaymentDialog` thêm `charge?: { total, title, pay }` | Thu một phần đơn bằng màn thanh toán có sẵn |
| `ReceiptJob.partial`, `partialOrder` | Phiếu tạm tính của phần đã chọn, ghi "PHẦN TRẢ RIÊNG" |

### 10.2 Điểm tự chốt
1. Lý do khoá nút hiện thành chữ dưới các nút (điện thoại không rê chuột được), kèm gợi ý khi rê như các nút cũ.
2. Đơn đang giảm giá cả đơn vẫn mở được "Tách / chuyển món", chỉ khoá phần "Đơn đang mở". Đơn **đích** đang giảm giá hiện mờ kèm lý do.
3. Trả riêng ở đơn tại bàn: món chưa gửi bếp bị khoá trong hộp chọn (Q27). Đơn không có bàn thì chọn được, trả xong server tự gửi.
4. Lúc thu tiền trả riêng, món, số tiền và `version` giữ cố định theo lần xem trước. Gặp 409 thì về bước chọn món.
5. Trả riêng mất kết nối rồi thử lại gặp 409: lần trước có thể đã thu, nên bỏ lựa chọn cũ và nhắc xem màn Hoá đơn. Lỗi khác giữ nguyên lựa chọn.
6. "Chia đều" thay các khoản đang nhập, giữ phương thức theo thứ tự; dùng được cả khi trả riêng. Sửa số tiền sau đó vẫn được.
7. Thẻ bàn và đầu đơn hiện "Gộp từ Bàn 5"; đầu đơn hiện thêm "Tách từ Q1-…".

## 11. Bàn giao T4 — màn trả lại món, báo cáo (23/12/2026)
Chỉ frontend, không đổi API / kiểu DTO. Hộp thoại: `sections/invoice/return-dialog.tsx`; hàm thuần (có test) ở `sections/checkout/utils.ts`
(`refundables`, `suggestRefunds`, `refundError`, `toRefundInputs`, `voidRefundText`, `canReturnItems`), `sections/reports/utils.ts`
(`userLossAmount`), `sections/reports/cost-utils.ts` (`costBreakdown`).

### 11.1 Đã làm
| Màn | Nội dung |
|---|---|
| Hoá đơn › Trả lại món | Quản lý trở lên, hoá đơn `paid` trả trong ngày làm việc hôm nay. Bước 1: món + số lượng, lý do, đã làm / chưa làm, chia tiền hoàn; bước 2: xác nhận rồi gửi |
| Hoá đơn, bản in | Mục "MÓN TRẢ LẠI", các khoản hoàn, "TỔNG CÒN LẠI" và "Thực thu". Màn chi tiết liệt kê riêng "Khách trả lại sau khi thanh toán" và "Huỷ lúc phục vụ" (có giờ, lý do; không in) |
| Huỷ hoá đơn | Hộp thoại nói đúng phần **chưa hoàn**, theo phương thức, và số đã hoàn trước đó |
| Đơn gộp / tách | Ô lọc "Đã gộp"; dòng "Đã gộp vào Q1-…", "Gộp từ Bàn 5", "Tách từ Q1-…"; đơn đã gộp có nút "Xem đơn" nhận gộp khi đơn đó nằm trong danh sách đang xem |
| Thất thoát | Thẻ, danh sách và CSV "Món trả lại"; bảng theo người thêm 2 cột; biểu đồ thêm phần trả lại (người chỉ có món trả lại cũng hiện) |
| Food cost | "Thực tế − công thức" = huỷ + kiểm kê + trả lại; biểu đồ thêm cột "Trả lại". CSV theo từng món nên không có giá vốn trả lại |

### 11.2 Điểm tự chốt
1. Một khoản đã trả: không hiện ô chia. Nhiều khoản: điền sẵn tiền mặt trước (Q13), sửa được; đổi món / số lượng thì điền lại.
2. Sang bước xác nhận, món, số tiền và `version` giữ cố định. Mất kết nối rồi bấm lại vẫn gửi đúng `version` cũ, nên nếu lần trước đã ghi
   thì server trả 409, không hoàn hai lần. Khi tải lại thấy hoá đơn đã đổi thì khoá nút gửi; quay lại thì phải chọn món từ đầu.
3. Chọn hết món: nhắc dùng huỷ hoá đơn, kèm nút mở thẳng hộp huỷ. Chưa mở ca mà hoàn tiền mặt: nút "Mở ca" ngay trong hộp thoại.
4. Bản in không ghi tiền từng món trả lại: tiền hoàn đã trừ giảm giá cả đơn nên khác tiền món, chỉ ghi các khoản hoàn.

### 11.3 Kiểm
Bấm thử trên app thật (DB `qlbh_ui_orders2b`, cửa hàng `t4demo2`): ví dụ mục 3 (hoàn 31.500, còn 85.500) chia 2 khoản; giảm % món + % đơn; trả
một phần, cả dòng; đã làm / chưa làm; hoàn 0 đ; hoàn app giao hàng; trả lại rồi huỷ hoá đơn (thực thu 0 đ); bấm ba lần chỉ gửi một; mất
phản hồi sau khi server đã ghi; 409; chưa mở ca; 375 px; hai báo cáo và CSV. Nhân viên: không có nút trả lại / huỷ, gọi thẳng API → 403; gộp, tách,
trả riêng dùng được. Trả riêng đơn giao hàng: đơn mới giữ kênh, trả qua app được. **Chưa thử**: máy in / máy tại quầy thật (hộp thoại in được
giả lập, chỉ kiểm nội dung phiếu), nhiều cửa hàng thật, tải thật.
