# Plan: Giai đoạn 2a — Gọi món + thanh toán

Trạng thái: **đã duyệt** (quyết định Q1–Q34 qua phiên hỏi đáp, ngày 2026-12-18; dùng mặc định mọi câu).
Thuộc lộ trình [`fnb.md`](fnb.md). Nền: [`menu.md`](menu.md) (Giai đoạn 1). Nhánh gốc: `feat/orders` (tách từ `feat/menu`).
Mọi bảng mới theo bất biến ở [`../../CLAUDE.md`](../../CLAUDE.md) mục 3 (RLS, khoá ngoại cặp `(tenant_id, …)`, test cách ly).

Việc được chia thành các việc con **T1–T6** (mục 6), mỗi việc một phiên làm việc và một nhánh riêng.

## 1. Quyết định đã chốt
| # | Chủ đề | Quyết định |
|---|---|---|
| Q1 | Phạm vi | Chia **2a** (tài liệu này) và **2b**: gộp / tách bàn, tách hoá đơn, trả một phần món |
| Q2 | Thiết bị | Thu ngân tại quầy + chạy bàn gọi bằng điện thoại, cùng một web app |
| Q3 | Báo bếp | **Màn Bếp / Bar** trên web (tablet ở quầy pha chế); in phiếu bếp là tuỳ chọn |
| Q4 | Đồng bộ | Tự tải lại 3–5 giây + **số phiên bản đơn** (`version`): sửa trên bản cũ → 409, tải lại. Chưa WebSocket |
| Q5 | Mất mạng | Cần mạng; mất mạng báo rõ, giữ đơn đang nhập trên màn hình để gửi lại |
| Q6 | Chuyển khoản | VietQR theo tài khoản quán, nội dung = mã đơn; thu ngân tự xác nhận. Webhook ngân hàng để sau |
| Q7 | Nhiều cách trả | Một đơn nhiều khoản thanh toán; tiền mặt nhập tiền khách đưa, tự tính tiền thối; không làm tròn |
| Q8 | Quyền duyệt | Giảm giá, huỷ món đã gửi: tài khoản **Quản lý trở lên** đang đăng nhập. Chưa có PIN |
| Q9 | Sau thanh toán | Đơn đã trả bị khoá; Quản lý+ **huỷ cả hoá đơn** trong ngày làm việc, bắt buộc lý do |
| Q10 | Mã đơn | `<mã quán>-<yyyymmdd>-<số 4 chữ số>`, ví dụ `Q1-20261218-0042`; tại quầy in thêm `#42` |
| Q11–Q14 | Triển khai | Giữ code multi-tenant; mặc định chung một hệ thống; gói riêng = app + DB riêng dựng bằng script |
| Q15 | Trạm | Trạm theo cửa hàng (mặc định **Bếp**, **Bar**), gán cho **danh mục** |
| Q16 | Trạng thái món | `new` (chưa gửi) → `sent` (đã gửi) → `done` (xong); `void` (đã huỷ, có lý do) |
| Q17 | Món hết | Món hết hôm nay / bị tắt / ngừng: không gọi được, server kiểm lại |
| Q18 | Giá | **Server tính giá** từ thực đơn và lưu bản chụp; bỏ qua mọi giá client gửi |
| Q19 | Ghi chú | Ghi chú tự do mỗi dòng, ≤ 100 ký tự |
| Q20 | Ca thu ngân | Một ca mở mỗi quán; phải có ca mới thu tiền mặt; chốt ca ghi chênh lệch, không chặn |
| Q21 | Giao hàng | Ghi kênh (`grab`, `shopeefood`, `be`, `other`) + mã đơn của kênh; giá theo thực đơn |
| Q22 | Bàn | Tối đa **một đơn mở mỗi bàn**; chuyển bàn chỉ sang bàn trống |
| Q23 | Ngày làm việc | Mốc đổi ngày theo cửa hàng, **mặc định 4:00**; áp cho mã đơn, "hết hôm nay", huỷ hoá đơn trong ngày |
| Q24 | Cấp số | Cấp lúc **tạo đơn**; đơn huỷ giữ số (dãy số có thể nhảy, không trùng) |
| Q25 | Huỷ | Món `new`: ai cũng xoá. Món `sent` / `done` (kể cả giảm số lượng): Quản lý+, lý do. Huỷ đơn chưa trả: chưa có món đã gửi → ai cũng huỷ; ngược lại Quản lý+, lý do |
| Q26 | Giảm giá | % hoặc số tiền, theo dòng hoặc cả đơn (tối đa một giảm cả đơn); Quản lý+, bắt buộc lý do |
| Q27 | Trả khi còn món chưa gửi | Tại bàn: chặn, nhắc gửi / xoá. Tại quầy: trả xong tự gửi bếp |
| Q28 | Màn Bếp / Bar | Theo trạm; món `sent` gom theo đơn / bàn; đổi màu khi chờ > 10 phút; "vừa xong" 30 phút để hoàn tác |
| Q29 | In | Hộp thoại in trình duyệt, khổ 58 / 80 mm lưu theo máy; phiếu tạm tính + hoá đơn (kèm VietQR nếu còn nợ); in lại ghi "IN LẠI" + nhật ký; in im lặng: Chrome `--kiosk-printing` |
| Q30 | Cấu hình quán | Mã quán ngắn, SĐT, lời chào cuối hoá đơn, tài khoản nhận tiền, chế độ phục vụ (tại bàn / tại quầy / cả hai) |
| Q31 | Khách | Một ô "tên / SĐT khách" tự do, tuỳ chọn; chưa có danh bạ khách |
| Q32 | Xem đơn | Đơn đang mở: mọi người ở quán. Lịch sử hoá đơn: Quản lý+; Nhân viên chỉ thấy hoá đơn của ca đang mở |
| Q33 | App giao hàng | Phương thức thứ ba `delivery_app`, không tính vào tiền mặt ca; báo cáo theo kênh để đối soát |
| Q34 | Hoàn tiền | Huỷ hoá đơn → khoản hoàn theo đúng phương thức đã trả. Tiền mặt trừ vào ca đang mở; chuyển khoản / app chỉ ghi nhận, quán tự trả ngoài hệ thống |

**Để sau (không làm ở 2a):** gộp / tách bàn, tách hoá đơn, trả một phần món (2b); PIN Quản lý; WebSocket; webhook ngân hàng;
giá theo kênh / theo quán; khuyến mãi tự động; danh bạ khách; gán trạm cho từng món; trừ kho (Giai đoạn 3).

## 2. Dữ liệu
### 2.1 Thay đổi bảng có sẵn (T1)
- `tenants.day_start_hour SMALLINT NOT NULL DEFAULT 4` (0–12). Hàm SQL `business_date(ts timestamptz) RETURNS date`
  = `((ts AT TIME ZONE timezone) - day_start_hour giờ)::date` của tenant `app_tenant_id()`. `menu.rs` đổi `TODAY_SQL` sang
  `business_date(now())`.
- `shops`: `code` (1–6 ký tự `A-Z0-9`, duy nhất trong cửa hàng; quán có sẵn đặt `Q1`, `Q2`… theo thứ tự tạo), `phone`,
  `receipt_footer`, `bank_bin` (mã BIN VietQR), `bank_account_no`, `bank_account_name`,
  `service_mode` (`table` | `counter` | `both`, mặc định `both`).
- Bảng mới `stations` (trạm: tên, thứ tự, đang dùng); migration tạo "Bếp" và "Bar" cho mọi cửa hàng có sẵn, tạo cửa hàng mới
  cũng tạo hai trạm này. `menu_categories.station_id NOT NULL` (danh mục có sẵn gán "Bar").
- `dining_tables`: thêm `UNIQUE (tenant_id, shop_id, id)` để đơn trỏ bàn cùng quán.

Chi tiết T1 đã làm (migration `20261219000000_orders_foundation.sql`), các việc sau dựa vào:
- Danh mục tạo không gửi `stationId` → trạm đang dùng đứng đầu (theo `sort_order`); sửa không gửi → giữ nguyên.
  Chỉ gán được trạm đang dùng. Không ngừng được trạm còn danh mục đang dùng trỏ tới (400).
- Mã quán tự cấp: `Q<n>` nhỏ nhất chưa dùng trong cửa hàng; nhập tay được viết hoa, trùng → 409.
- Tài khoản nhận tiền: có cả `bankBin` (6 số) và `bankAccountNo` (4–19 chữ / số), hoặc không có gì.
  Lời chào hoá đơn ≤ 200 ký tự. `PATCH /api/shops/{id}`: chuỗi rỗng ở trường tuỳ chọn là xoá.
- `business_date(ts)` trả NULL ngoài transaction đã đặt cửa hàng. Nhật ký: `station.create` / `station.update`,
  `tenant.update_settings`.

Chi tiết T2 đã làm (migration `20261220000000_orders.sql`, `routes/orders.rs`, `pricing.rs`), các việc sau dựa vào:
- `order_counters` khoá chính `(tenant_id, shop_id, business_date)` (bất biến: khoá kèm `tenant_id`). Số đơn ≥ 4 chữ số
  (quá 9999 thì thành 5 chữ số, không cắt). `orders` / `order_lines` trỏ `shops`, `users` không `CASCADE`.
- Đơn `dine_in` có thể **không có bàn** (ăn tại chỗ, gọi ở quầy); quán `service_mode = counter` không nhận đơn theo bàn;
  bàn ngừng dùng không chọn được. `channel` chỉ ở đơn `delivery`; `channelRef` ≤ 50, `customerNote` ≤ 100 ký tự.
- `POST /api/shops/{id}/orders` nhận luôn `lines` (gọi món khi tạo); đơn mới có `version = 1`, mỗi thao tác sửa +1.
  `GET …/orders` chỉ nhận `status=open` (lịch sử là T3), trả kèm món. `GET /api/orders/{id}` đơn đã đóng: Quản lý+.
- Món bị chặn (400, kèm tên món): món / danh mục ngừng, tắt ở quán, hết hôm nay, size ngừng / không thuộc món. Nhóm
  tuỳ chọn không còn tuỳ chọn đang dùng thì không bắt buộc (giống thực đơn quán). Tối đa 50 món mỗi lần gọi.
- `PATCH …/lines/{lineId}` (món `new`): `quantity`, `note` (`''` là xoá), `variantId`, `optionIds`; đổi size / tuỳ chọn
  thì tính lại giá theo thực đơn hiện tại. `DELETE` gửi `?version=`. `send` khi không có món mới → 400.
- Huỷ món (`…/void`) chỉ cho món `sent` / `done`; `quantity` nhỏ hơn số lượng = huỷ một phần, phần huỷ tách thành dòng
  `void` riêng. Lý do ≤ 200 ký tự.
- Giảm giá: `percent` 1–100 (số nguyên), `amount` 1–1.000.000.000 đ; vượt số tiền được giảm thì cắt bằng (không âm).
  Giảm dòng tính trên đơn giá × số lượng; giảm đơn tính trên Σ dòng (đã trừ giảm dòng). `kind: null` = bỏ giảm
  (Quản lý+, không cần lý do). Dòng `void` không giảm được.
- Chuyển bàn: mọi người ở quán (Q22 không giới hạn quyền), chỉ đơn `dine_in`; trùng bàn đang có đơn mở → 409.
- Huỷ đơn: dòng món giữ nguyên trạng thái → **T4** màn bếp phải lọc đơn `status IN ('open', 'paid')`.
- Nhật ký: `order.line_void`, `order.discount`, `order.move`, `order.cancel` (huỷ đơn luôn ghi). Không ghi tạo đơn /
  thêm món. Lỗi: version lệch hoặc đơn đã đóng → 409; thiếu quyền → 403; đơn của quán không được gán → 404.

Chi tiết T3 đã làm (migration `20261221000000_payments.sql`, `routes/payments.rs`), các việc sau dựa vào:
- `orders` thêm `receipt_prints` và `UNIQUE (tenant_id, shop_id, id)`; `payments` có thêm `shop_id` (khoá ngoại tới đơn
  và ca cùng quán) và `refund_of` (khoản hoàn trỏ khoản đã trả, mỗi khoản hoàn tối đa một lần).
- Thanh toán là **một lần, trả đủ**: tổng các khoản = đúng `amountDue` (= `total` của đơn mở), tối đa 10 khoản, mỗi khoản
  1 đ – 1.000 tỷ đ. Đơn không còn món (trừ món huỷ) → 400. Đơn 0 đ (giảm 100%) trả với danh sách khoản rỗng.
- Tiền mặt: `received` tuỳ chọn, mặc định = `amount` (thối 0); ít hơn `amount` → 400; phương thức khác không nhận
  `received`. `delivery_app` chỉ cho đơn `delivery`. Mọi khoản ghi `shift_id` của ca đang mở nếu có (để báo cáo theo ca);
  tiền mặt không có ca → 400.
- Còn món `new`: đơn có bàn và quán không ở chế độ `counter` → 400; đơn không bàn, hoặc quán `counter` → trả xong tự gửi.
- Ca: `GET …/shift` trả ca đang mở hoặc `null`. Nhân viên không thấy `expectedCash`, `difference`, tổng thu / hoàn (nhận
  `null`, kể cả ở kết quả chốt ca của chính mình — đếm "mù"). Ca có tổng theo phương thức: `cashIn`, `cashRefund`,
  `transferIn`, `transferRefund`, `deliveryAppIn`, `deliveryAppRefund`. Tiền đầu ca / đếm được 0 – 1.000 tỷ đ, ghi chú
  chốt ca ≤ 200 ký tự. Chốt khi chưa có ca → 400. Khoá: ghi khoản tiền giữ `FOR SHARE` trên ca, chốt ca `FOR UPDATE`.
- Huỷ hoá đơn: chỉ đơn `paid` (đơn mở → 400, đã huỷ → 409); "trong ngày làm việc" = `business_date(paid_at)` bằng hôm
  nay. Lý do lưu ở `cancel_reason`; ai / lúc nào huỷ xem ở nhật ký `order.void`. Hoàn chuyển khoản / app không cần ca.
- In: `POST …/prints` chỉ cho đơn `paid` (phiếu tạm tính của đơn mở không ghi), không đổi `version`; trả
  `{ receiptPrints, reprint }`. Ai xem được đơn thì in được.
- Xem đơn đã đóng (`GET /api/orders/{id}`, in): Nhân viên chỉ khi đơn đóng (`closed_at`) từ lúc mở ca đang mở.
  Lịch sử Quản lý+: lọc theo `business_date` của đơn, `from` / `to` mặc định hôm nay, tối đa 31 ngày; trả kèm món và
  khoản. `GET …/shifts` lọc theo ngày làm việc lúc mở ca, cùng giới hạn.
- Nhật ký: `shift.open`, `shift.close` (kèm tính / đếm / chênh lệch), `order.void`, `order.reprint`. Không ghi thanh toán.

Chi tiết T4 đã làm (`routes/kitchen.rs`, `sections/kitchen/`, không migration), các điểm tự chốt:
- `GET /api/shops/{id}/kitchen?stationId=` (thiếu → 400, trạm không thuộc cửa hàng → 404) trả `{ now, pending, done }`:
  `pending` = món `sent` của đơn `open` / `paid` theo đơn (đơn có món gửi sớm nhất trước); `done` = món xong trong 30 phút,
  đơn xong gần nhất trước. Mỗi đơn: `code`, `number`, `type`, `tableName`, `areaName`, `channel`, `channelRef`,
  `customerNote` và chỉ món của trạm đó. `now` là giờ server: máy bếp tính thời gian chờ theo đó, không theo đồng hồ máy.
- `POST /api/orders/{id}/lines/{lineId}/done` `{ done }` → 204. Sai trạng thái / quá 30 phút / đơn đã huỷ → 409.
  Thêm **xong cả đơn**: `POST /api/orders/{id}/done` `{ stationId }` → `{ done: số món }`, không còn món chờ → 409.
  Hoàn tác chỉ từng món.
- **Không tăng `version`**: trạng thái món không đổi tiền hay việc sửa đơn. Nếu tăng, thu ngân sẽ bị 409 mỗi lần bếp báo
  xong. Màn Bán hàng tự tải lại 4 giây nên vẫn thấy món xong. Khoá đơn `FOR SHARE` để chờ thao tác đang khoá đơn (huỷ
  món, trả tiền, huỷ đơn); các máy bếp không chặn nhau. Không ghi nhật ký (như thêm món).
- Không thêm index: món chờ dùng `ix_order_lines_station_sent` có sẵn. "Vừa xong" chưa có index theo `done_at`, nên chỉ
  đọc đơn mở và đơn đã trả trong hai ngày làm việc gần nhất. Khi dữ liệu lớn, cần migration index
  `(station_id, done_at) WHERE status = 'done'` (cần chủ dự án duyệt).
- Giao diện: chọn quán (dùng chung lựa chọn với các màn khác) và trạm (`localStorage` `kitchenStationId`); hai tab
  "Chờ làm" / "Vừa xong". Chạm vào món là báo xong, không hỏi lại, vì hoàn tác được. Nút "Xong cả đơn" chỉ hiện khi
  đơn có từ 2 món. Viền thẻ và số phút đổi màu đỏ khi chờ từ 10 phút.

### 2.2 Bảng mới
| Bảng | Việc | Cột chính / ràng buộc |
|---|---|---|
| `order_counters` | T2 | `(shop_id, business_date)` khoá chính, `last_no`; cấp số bằng `INSERT … ON CONFLICT DO UPDATE … RETURNING` |
| `orders` | T2 | `shop_id`, `business_date`, `number`, `code`, `type` (`dine_in`/`takeaway`/`delivery`), `table_id`, `channel`, `channel_ref`, `customer_note`, `status` (`open`/`paid`/`cancelled`/`voided`), `version`, `subtotal`, `discount_kind`/`discount_value`/`discount_amount`/`discount_reason`, `total`, `cancel_reason`, `opened_by`, `closed_by`, `paid_at`. Duy nhất `(shop_id, business_date, number)`; **một đơn mở mỗi bàn**: `UNIQUE (table_id) WHERE status = 'open'` |
| `order_lines` | T2 | `order_id`, `item_id`, `variant_id`, `station_id`, bản chụp `item_name`, `variant_name`, `options` (jsonb: nhóm, tuỳ chọn, tiền cộng), `unit_price`, `quantity` (1–99), `note`, giảm giá dòng (`discount_kind`/`value`/`amount`/`reason`), `line_total`, `status`, `sent_at`, `done_at`, `void_reason`, `voided_by`, `created_by` |
| `cash_shifts` | T3 | `shop_id`, `opened_by`/`opened_at`/`opening_cash`, `closed_by`/`closed_at`/`counted_cash`/`expected_cash`/`difference`/`note`; **một ca mở mỗi quán**: `UNIQUE (shop_id) WHERE closed_at IS NULL` |
| `payments` | T3 | `order_id`, `shift_id` (bắt buộc với tiền mặt), `kind` (`payment`/`refund`), `method` (`cash`/`transfer`/`delivery_app`), `amount` (> 0), `received`, `change`, `created_by` |

Tiền: `BIGINT` đồng. Tính tiền là **hàm thuần có unit test** (Rust): đơn giá = size + Σ tuỳ chọn; dòng = đơn giá × số lượng −
giảm dòng; đơn = Σ dòng chưa huỷ − giảm cả đơn. Giảm % làm tròn về đồng (nửa lên), không bao giờ âm.

## 3. API (tóm tắt; chi tiết do từng việc chốt, giữ đúng các quyết định trên)
| Việc | Đường dẫn |
|---|---|
| T1 | `PATCH /api/shops/{id}` (thêm các trường mục 2.1), `GET/POST/PUT /api/stations[/{id}]`, `PATCH /api/tenant` (`dayStartHour`, Chủ quán), danh mục nhận `stationId` |
| T2 | `GET /api/shops/{id}/orders?status=open`, `POST /api/shops/{id}/orders`, `GET /api/orders/{id}`, `POST /api/orders/{id}/lines`, `PATCH`/`DELETE /api/orders/{id}/lines/{lineId}` (chỉ món `new`), `POST /api/orders/{id}/send`, `POST /api/orders/{id}/lines/{lineId}/void`, `POST /api/orders/{id}/discount`, `POST /api/orders/{id}/move`, `POST /api/orders/{id}/cancel`. Mọi thao tác sửa gửi `version` |
| T3 | `GET /api/shops/{id}/shift`, `POST /api/shops/{id}/shift/open`, `POST /api/shops/{id}/shift/close`, `GET /api/shops/{id}/shifts` (Quản lý+), `POST /api/orders/{id}/pay`, `POST /api/orders/{id}/void` (huỷ hoá đơn), `POST /api/orders/{id}/prints`, `GET /api/shops/{id}/orders/history` |
| T4 | `GET /api/shops/{id}/kitchen?stationId=`, `POST /api/orders/{id}/lines/{lineId}/done` (`{ done: bool }`), `POST /api/orders/{id}/done` (`{ stationId }`, xong cả đơn) |
| T6 | `POST /api/orders/{id}/customer` (`{ version, customerNote }`): sửa tên / SĐT khách của đơn đang mở, mọi người ở quán |

`shopId` trong đường dẫn chỉ chọn quán trong cửa hàng của phiên (`require_shop`); `tenant_id` chỉ từ JWT.

## 4. Giao diện
| Màn | Việc | Nội dung |
|---|---|---|
| Quán / chi nhánh, Thực đơn › Danh mục | T1 | Trường cấu hình quán (Q30), trạm, mốc đổi ngày; chọn trạm cho danh mục |
| **Bán hàng** `/dashboard/pos` | T5 | Sơ đồ bàn (trống / có khách) + tab Mang đi / Giao hàng; màn đơn: lưới món theo danh mục, dialog chọn size / tuỳ chọn / số lượng / ghi chú, danh sách món với trạng thái, gửi bếp, huỷ, giảm giá, chuyển bàn, huỷ đơn. Chạy tốt trên điện thoại |
| **Bếp / Bar** `/dashboard/kitchen` | T4 | Chọn trạm, món chờ theo đơn / bàn, đổi màu > 10 phút, bấm xong, hoàn tác 30 phút |
| Thanh toán, **Ca thu ngân** `/dashboard/shift`, **Hoá đơn** `/dashboard/orders`, in | T6 | Dialog thanh toán nhiều khoản, tiền thối, VietQR; mở / chốt ca; lịch sử hoá đơn, huỷ hoá đơn; mẫu in 58 / 80 mm (tạm tính, hoá đơn, "IN LẠI") |

Chi tiết T5 đã làm (`sections/pos/`, chỉ frontend), các điểm giao diện tự chốt:
- Bấm bàn trống / "Đơn … mới" chỉ mở **bản nháp**; đơn tạo trên server khi gọi món đầu tiên (`createOrder` kèm `lines`),
  để không có đơn rỗng chiếm bàn. Bàn vừa có đơn ở máy khác (409) → báo, quay về sơ đồ bàn.
- Tab: **Tại bàn** (ẩn khi `serviceMode = counter`), **Tại quầy** (đơn `dine_in` không bàn; ẩn khi `table`, trừ khi còn
  đơn loại này mở), **Mang đi**, **Giao hàng**. Thẻ bàn / đơn hiện `#số`, số món chưa huỷ, tổng, số món chưa gửi.
- Món một size, không có nhóm tuỳ chọn: bấm là thêm luôn (số lượng 1); sửa số lượng / ghi chú bằng cách bấm dòng món.
  Món khác mở dialog. Nhóm chọn tối đa 1 chọn kiểu radio (bấm lại để bỏ nếu nhóm không bắt buộc); nhóm nhiều: không
  cho chọn quá `maxSelect`. Sửa dòng chỉ gửi `variantId` / `optionIds` khi có đổi (tránh tính lại giá ngoài ý muốn).
- Thực đơn quán tự tải lại mỗi 30 giây (có ETag); đơn mở / đơn đang xem 4 giây (hook T2).
- Lỗi 409 → snackbar thông điệp server + tải lại đơn; lỗi mạng (không có phản hồi, 502–504) → snackbar, dialog giữ
  nguyên lựa chọn. Mọi dialog chỉ đóng khi thao tác thành công.
- Điện thoại (< `md`): hai tab Thực đơn / Đơn; màn rộng: hai cột. Đơn đang mở giữ trong state (không đổi URL).
- Nhân viên: nút Giảm giá, Huỷ món đã gửi, Huỷ đơn đã có món gửi bị khoá (Q8, Q25), có gợi ý "Cần Quản lý".
- Tên / SĐT khách chỉ nhập được **lúc tạo đơn** (API T2 chưa có đường sửa `customerNote`); sau đó chỉ hiển thị.
  → T6 thêm `POST /api/orders/{id}/customer`: đơn đang mở sửa được ô khách.

Chi tiết T6 đã làm (`sections/checkout/`, `sections/shift/`, `sections/invoice/`; backend chỉ thêm API sửa khách, không
migration), các điểm tự chốt:
- API sửa khách: `customerNote` ≤ 100 ký tự, rỗng / `null` là xoá; `version` +1; đơn đã đóng / version lệch → 409.
  **Không ghi nhật ký** (giống lúc tạo đơn; tránh lưu SĐT khách vào `audit_log`). Màn đơn: ô khách sửa tại chỗ, bấm ✓
  hoặc Enter để lưu.
- Thư viện QR: `qrcode-generator` 2.0.4 (MIT, không phụ thuộc gói nào, có sẵn kiểu TS); vẽ SVG ngay trên máy, mức sửa lỗi
  M, viền trắng 4 ô. Chuỗi VietQR dựng bằng hàm thuần `sections/checkout/vietqr.ts` (EMVCo: `00` `01` `38` (GUID NAPAS
  `A000000727`, BIN + số tài khoản, dịch vụ `QRIBFTTA`) `53=704` `54` `58=VN` `62-08` nội dung, `63` CRC-16/CCITT-FALSE).
  Có số tiền → QR động `010212`. Nội dung = mã đơn, bỏ dấu, chỉ giữ `A-Z a-z 0-9 - khoảng trắng`, ≤ 25 ký tự. Không có
  trường `59` (tên chủ tài khoản hiện bằng chữ cạnh QR).
- Dialog Thanh toán: mặc định một khoản tiền mặt = số còn phải trả. "Thêm khoản" điền sẵn số còn thiếu, phương thức chuyển
  khoản (nếu đã có khoản chuyển khoản thì tiền mặt). Tổng các khoản phải bằng đúng số phải trả; tiền khách đưa dư nhập ở ô
  "Khách đưa" của khoản tiền mặt (không nhập thừa vào số tiền khoản). Gợi ý tiền khách đưa: vừa đủ + làm tròn lên theo
  10k / 20k / 50k / 100k / 200k / 500k (tối đa 5 nút). Thiếu ca khi có khoản tiền mặt → cảnh báo + nút "Mở ca" (mở ca ngay
  trong dialog). Lỗi khác hiện trong dialog đúng thông điệp server (ví dụ còn món chưa gửi ở đơn tại bàn); 409 → đóng
  dialog, snackbar, tải lại đơn. Trả xong: hiện số tiền thối lớn, chọn khổ giấy, "In hoá đơn"; "Xong" về sơ đồ bàn.
  Điện thoại: dialog toàn màn hình.
- Chuyển khoản: QR theo số tiền **của khoản đó** (trả trộn thì QR phần chuyển khoản). Quán chưa khai tài khoản → báo,
  ẩn QR, vẫn cho xác nhận (thu ngân tự kiểm tiền về, Q6).
- In (Q29): khung in gắn cuối `<body>` (`.qlbh-print-root`), lúc in ẩn mọi thứ khác, `@page { size: 58|80mm auto }`,
  gọi `window.print()`; không cần trang / route riêng. Khổ giấy lưu `localStorage` `qlbh.receiptWidth` (mặc định 80),
  chọn ở màn Ca thu ngân, dialog trả xong và chi tiết hoá đơn. Phiếu: tên quán, địa chỉ, SĐT; tiêu đề "PHIẾU TẠM TÍNH" /
  "HOÁ ĐƠN" / "HOÁ ĐƠN ĐÃ HUỶ"; "*** IN LẠI ***" khi server trả `reprint`; số `#n` cỡ lớn cho **đơn không có bàn** (quầy,
  mang đi, giao hàng); mã đơn, bàn / loại, giờ (múi giờ cửa hàng), kênh, khách, thu ngân (người ghi khoản đầu); món (size,
  tuỳ chọn, ghi chú, giảm dòng); tạm tính, giảm đơn, tổng; các khoản, khách đưa, tiền thối; khoản hoàn + lý do huỷ;
  QR khi còn phải trả > 0 (tức phiếu tạm tính); lời chào cuối.
- "In tạm tính" ở màn đơn (đơn đang mở, không gọi API ghi in). "In hoá đơn" sau khi trả / "In lại" ở màn Hoá đơn gọi
  `POST …/prints` trước rồi mới in.
- Màn **Ca thu ngân**: mở ca, ca đang mở (Quản lý+ thấy tiền hệ thống tính và tổng theo phương thức), chốt ca (đếm được +
  ghi chú, không hiện số hệ thống). Quản lý+: bảng ca theo khoảng ngày làm việc (mặc định hôm nay), chênh lệch tô màu
  (âm đỏ, dương vàng, 0 xanh). Nhân viên chốt xong chỉ thấy số mình đếm.
- Màn **Hoá đơn**: Quản lý+ chọn khoảng ngày làm việc (mặc định hôm nay theo múi giờ + mốc đổi ngày); Nhân viên thấy đơn
  đóng trong ca đang mở. Lọc nhanh: tất cả / đã thanh toán / đã huỷ hoá đơn / đơn huỷ; dòng tổng: số hoá đơn đã trả + doanh
  thu (chỉ đơn `paid`). Bấm hoá đơn → xem mẫu phiếu, In / In lại, Huỷ hoá đơn (Quản lý+, lý do bắt buộc, nhắc cách hoàn).
- Menu "Bán hàng" thêm **Ca thu ngân** `/dashboard/shift`, **Hoá đơn** `/dashboard/orders` (mọi vai trò).

**In im lặng (không hiện hộp thoại in) ở máy quầy** — Chrome / Edge trên Windows:
1. Đặt máy in hoá đơn (58 / 80 mm) làm **máy in mặc định** của Windows, khổ giấy đúng loại cuộn.
2. Tạo lối tắt chạy trình duyệt với cờ `--kiosk-printing`, ví dụ
   `"C:\Program Files\Google\Chrome\Application\chrome.exe" --kiosk-printing --app=https://<địa chỉ app>/dashboard/pos/`
   (đóng hết cửa sổ Chrome cũ trước khi mở bằng lối tắt; cờ chỉ có tác dụng khi Chrome khởi động bằng nó).
3. Mở bằng lối tắt, in thử một phiếu tạm tính; chọn khổ giấy ở màn Ca thu ngân cho khớp máy in.
4. Lần đầu nên tắt "Headers and footers" và đặt lề "None" trong hộp thoại in thường (Chrome nhớ cho các lần in im lặng).

## 5. Kiểm (mỗi việc)
- Test tích hợp với `TEST_DATABASE_URL` thật (DB `qlbh_test` trên `172.16.66.98:5433`, chuỗi kết nối ở `backend/.env.local`,
  không commit): cách ly cửa hàng cho mọi bảng mới; quyền Nhân viên / Quản lý / quán không được gán; `version` cũ → 409.
- Unit test hàm tính tiền, cấp số, ngày làm việc; frontend `lint`, `tsc`, `vitest`, `build`; mở màn ở 1280 và 390 px.

## 6. Việc con
Mỗi việc một phiên, nhánh riêng tách từ nhánh của việc đứng trước. Hợp nhất các nhánh chỉ khi chủ dự án đồng ý.

| Việc | Nội dung | Phụ thuộc | Nhánh gốc |
|---|---|---|---|
| **T1** Nền | Migration mục 2.1, `business_date`, cấu hình quán / trạm / mốc đổi ngày (API + giao diện), sửa "hết hôm nay" theo ngày làm việc | — | `feat/orders` |
| **T2** Đơn hàng (backend) | Migration `order_counters`, `orders`, `order_lines`; hàm tính tiền; API đơn T2; lớp API frontend (kiểu, `endpoints`, hook) cho đơn | T1 | nhánh T1 |
| **T3** Thanh toán + ca (backend) | Migration `cash_shifts`, `payments`; API T3; lớp API frontend cho thanh toán / ca / lịch sử | T2 | nhánh T2 |
| **T5** Màn Bán hàng (frontend) | Màn `/dashboard/pos` dùng API của T2 | T2 | nhánh T2 (chạy song song T3) |
| **T4** Bếp / Bar | API T4 + màn `/dashboard/kitchen` | T3 | nhánh T3 |
| **T6** Thanh toán + ca + in (frontend) | Các màn mục 4 phần T6 | T3, T5 | cần gộp nhánh T3 / T4 và T5 trước |

**Thêm thư viện** (T6, cần chủ dự án đồng ý khi tới lượt): tạo ảnh QR ngay trên máy (ví dụ gói `qrcode`) thay vì gọi
dịch vụ ngoài, để không gửi số tài khoản / số tiền ra ngoài.
