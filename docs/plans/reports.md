# Plan: Giai đoạn 6a — Báo cáo bán hàng + kho

Trạng thái: **đã duyệt** (mặc định Q1–Q16). Nhánh `feat/reports` (tách từ `main` @ `33ca05f`). Thuộc lộ trình [`fnb.md`](fnb.md).
Mức **Vừa → coi như Lớn** vì thêm dependency và đọc dữ liệu tiền / giá vốn nhiều quán. **Không migration**, nên chạy
song song được với Giai đoạn 4 (nhân sự). 6b (báo cáo nhân sự, lương) làm sau Giai đoạn 4–5.

## 1. Quyết định (Q1–Q12 đã chốt theo mặc định)
| # | Quyết định |
|---|---|
| Q1 | 6a: bán hàng + kho từ dữ liệu sẵn có, không bảng mới, không migration. 6b sau Giai đoạn 4–5 |
| Q2 | Doanh thu = Σ `orders.total` của đơn `paid`, theo **ngày kinh doanh của `paid_at`**; kèm `subtotal`, giảm giá; huỷ hiện riêng; đơn app giao hàng theo giá bán (không trừ hoa hồng) |
| Q3 | Nút nhanh: Hôm nay, Hôm qua, 7 ngày, Tháng này, Tháng trước, tự chọn (≤ 366 ngày); so với kỳ liền trước cùng độ dài |
| Q4 | Chủ quán: từng quán hoặc gộp mọi quán; Quản lý: quán được gán; Nhân viên: không xem |
| Q5 | 8 báo cáo: Tổng quan · Theo thời gian (ngày, giờ) · Loại đơn + kênh · Phương thức thanh toán · Món bán chạy · Chống thất thoát · Food cost · Kho |
| Q6 | Giảm giá cả đơn chia cho dòng theo tỷ lệ `line_total`, phần lẻ dồn vào dòng lớn nhất → Σ món = doanh thu |
| Q7 | Food cost theo công thức (Σ giá vốn `sale` − `sale_reversal`) và thực tế (+ huỷ / hao hụt + kiểm thiếu − kiểm thừa); món chưa có công thức gắn cờ, không tính tỷ lệ |
| Q8 | Tính trực tiếp bằng SQL mỗi lần xem; chỉ mục thêm sau (migration riêng, sau khi nhân sự gộp) nếu chậm |
| Q9 | Xuất CSV (UTF-8 BOM) mỗi báo cáo, tạo ở frontend từ JSON; `.xlsx` ở Giai đoạn 5 |
| Q10 | Thêm dependency **`@mui/x-charts`** (đã duyệt) |
| Q11 | Giá vốn, lãi gộp, giá trị kho: Chủ quán + Quản lý (= mọi người xem được báo cáo) |
| Q12 | Chỉ tính đơn `paid`; đơn huỷ (cùng ngày) vào báo cáo thất thoát kèm người huỷ, lý do |

## 2. Công thức (`backend/src/reports.rs`, hàm thuần, unit test)
- Ngày kinh doanh: dùng `business_date(ts)` có sẵn (múi giờ tenant, mốc `day_start_hour`). Khoảng `[from, to]` là ngày
  kinh doanh, cả hai đầu tính.
- **Tổng quan**: doanh thu `R = Σ total`; số đơn `N`; trung bình `R / N` (làm tròn đồng); giảm giá = Σ giảm dòng + Σ giảm
  đơn; so sánh `% = (R − R_trước) / R_trước` (kỳ trước rỗng → không hiện %).
- **Chia giảm giá đơn** (Q6): dòng `i` nhận `floor(D × lᵢ / Σl)`; phần dư `D − Σ` cộng vào dòng có `lᵢ` lớn nhất (bằng
  nhau → dòng tạo trước). Doanh thu dòng = `lᵢ − phần chia`.
- **Theo giờ**: giờ địa phương của `paid_at` (0–23), cộng dồn trong kỳ.
- **Phương thức**: Σ `payment` − Σ `refund` theo `method`, của các đơn trong kỳ.
- **Food cost** (Q7): `công thức = −Σ value_delta (sale + sale_reversal)`; `thực tế = công thức − Σ value_delta (waste,
  count)` (count thừa làm giảm); tỷ lệ = giá vốn / doanh thu của món **có** công thức; lãi gộp = doanh thu − giá vốn.
- **Kho nhập – xuất – tồn** theo (quán, nguyên liệu): đầu kỳ = Σ delta trước `from`; nhập = receipt + transfer_in;
  xuất bán = sale + sale_reversal; huỷ = waste; kiểm = count; chuyển đi = transfer_out; huỷ phiếu = doc_reversal;
  cuối kỳ = đầu kỳ + Σ tất cả = khớp `shop_stock` khi `to` là hôm nay (test kiểm). Áp cho cả số lượng và giá trị.
- **Chênh lệch ca**: `counted_cash − expected_cash` của ca đóng trong kỳ (công thức sẵn có ở `payments.rs`).

## 3. API (mọi route `GET`, `require_shop(Work)` + chặn Nhân viên; `shopId` bỏ trống = mọi quán người đó xem được)
`/api/reports/{summary|timeline|channels|payments|items|losses|food-cost|stock}?from=yyyy-mm-dd&to=yyyy-mm-dd&shopId=`
(`timeline` thêm `granularity=day|hour`; `items` thêm `groupBy=item|variant|category`). Shape JSON chi tiết do T1 / T2
ghi vào cuối plan; T3 / T4 dùng đúng shape đó. Mọi truy vấn trong `db::tenant_tx` (RLS); giới hạn 366 ngày → 400.

## 4. Màn hình
Mục menu **"Báo cáo"** (ẩn với Nhân viên), một trang `/dashboard/reports` có thanh lọc chung (kỳ, quán) và tab cho 8 báo
cáo; mỗi tab: thẻ số tổng + biểu đồ (`@mui/x-charts`) + bảng chi tiết + nút xuất CSV. Dùng được trên máy tính bảng.

## 5. Kiểm
- Unit test `reports.rs`: chia giảm giá (lẻ, bằng nhau, một dòng), so sánh kỳ, nhập – xuất – tồn.
- Test tích hợp với dữ liệu dựng sẵn (đơn nhiều quán, giảm giá dòng + đơn, huỷ, hoàn tiền, ca, phiếu kho): số liệu
  đúng từng đồng; Σ món = doanh thu; tồn cuối kỳ khớp `shop_stock`; cách ly tenant; Quản lý không xem quán không được
  gán; Nhân viên bị chặn; đơn sát mốc 4:00 rơi đúng ngày.
- **DB test riêng** `qlbh_test_reports` (DB `qlbh_test` đang có migration nhân sự của nhánh khác → `VersionMissing`).
- Đủ bộ kiểm CLAUDE.md mục 6. Tài liệu chức năng (CLAUDE.md mục 8) cho từng báo cáo khi xong.

## 6. Việc con (mỗi việc một phiên, worktree riêng)
| # | Việc | Phụ thuộc |
|---|---|---|
| T1 | Backend báo cáo bán hàng: `reports.rs` + `summary`, `timeline`, `channels`, `payments`, `items`, `losses` | — |
| T2 | Backend báo cáo kho: `food-cost`, `stock` | — (file route riêng) |
| T3 | Frontend: khung trang Báo cáo, lọc, 6 tab bán hàng, CSV, thêm `@mui/x-charts` | T1 |
| T4 | Frontend: tab Food cost + Kho | T2, T3 |

(T1 ∥ T2) → T3 → T4. T1 tạo `reports.rs` phần chung (kỳ, quyền, ngày kinh doanh); T2 viết route ở file riêng
`routes/reports_stock.rs` và chỉ thêm hàm công thức kho vào `reports.rs` ở cuối file.

## 7. Câu hỏi còn lại (mặc định ở ➡️)
13. **Một trang nhiều tab** (mục 4) thay vì 8 mục menu? ➡️ **Đồng ý**.
14. **Báo cáo theo giờ** dùng giờ **thanh toán** (không phải giờ tạo đơn)? ➡️ **Đồng ý** (khớp doanh thu).
15. **Gộp mọi quán**: có thêm bảng tách theo từng quán ở Tổng quan? ➡️ **Có**.
16. **Chia việc** (T1 ∥ T2) → T3 → T4 như mục 6? ➡️ **Đồng ý**.

## 8. Chi tiết T1 đã làm (`src/reports.rs`, `routes/reports.rs`, không migration)
**Hàm chung cho T2** (`crate::reports`, đều `pub`): `ReportQuery` (`from`, `to`, `shopId`, `granularity`, `groupBy` —
một struct cho mọi route để tránh `serde(flatten)` với query), `Period` (`parse`, `days`, `previous`),
`MAX_RANGE_DAYS = 366`, `Scope { period, previous, shop_ids }` + `scope(tx, current, query)` (chặn Nhân viên 403, kiểm
kỳ 400, `shopId` có → `require_shop(Manage)`; trống → Chủ quán mọi quán / Quản lý quán được gán, sắp theo tên),
`change_percent`, `average`, `allocate_discount`. Route dùng `scope.shop_ids` với `shop_id = ANY($1)`, kỳ với
`business_date(...) BETWEEN $2 AND $3`. `routes::shops` đổi thành `pub(crate)` để `reports.rs` gọi `require_shop`.

Điểm tự chốt:
- Kỳ thiếu `from` / `to`, `from > to`, > 366 ngày, `granularity` / `groupBy` sai → 400 (thông điệp tiếng Việt).
- Huỷ đơn chưa trả tính theo ngày kinh doanh của `closed_at`; huỷ hoá đơn theo ngày của `paid_at` (huỷ chỉ được trong
  ngày đó). Người huỷ hoá đơn lấy từ nhật ký `order.void`; người giảm giá từ `order.discount` gần nhất của dòng / đơn.
- Món: tên theo thực đơn **hiện tại** (đổi tên không tách dòng). Món huỷ: theo ngày của `voided_at`, mọi trạng thái đơn.
- Danh sách chống thất thoát trả đủ, chưa phân trang (Q8: tính mỗi lần xem).

**Shape JSON** (tiền: số nguyên đồng; ngày `yyyy-mm-dd`; giờ ISO UTC; kiểu TS ở `frontend/src/types/api.ts` mục "Báo cáo"):
```
GET /api/reports/summary  → ReportSummary
{ from, to, revenue, orders, averageOrder, grossSales, lineDiscount, orderDiscount, discount,
  cancelledOrders, cancelledAmount, voidedOrders, voidedAmount,
  previous: { from, to, revenue, orders, averageOrder },
  revenueChange, ordersChange, averageOrderChange,          // % 1 chữ số, kỳ trước 0 → null
  byShop: [{ shopId, shopCode, shopName, revenue, orders, averageOrder, grossSales, lineDiscount, orderDiscount,
             cancelledOrders, cancelledAmount, voidedOrders, voidedAmount }] }   // mọi quán trong phạm vi
GET /api/reports/timeline?granularity=day|hour (mặc định day) → { granularity, points: [{ date, hour, revenue, orders }] }
    // day: đủ mọi ngày của kỳ, hour = null; hour: đủ 0–23 (giờ địa phương lúc trả, cộng dồn), date = null
GET /api/reports/channels → { rows: [{ type, channel, orders, revenue, discount }] }   // type rồi kênh; chỉ nhóm có đơn
GET /api/reports/payments → { rows: [{ method, payments, paid, refunded, net }] }      // luôn cash, transfer, delivery_app
GET /api/reports/items?groupBy=item|variant|category (mặc định item) → { groupBy, rows: [{ key, itemId, itemName,
    variantId, variantName, categoryId, categoryName, quantity, grossSales, lineDiscount, orderDiscount, revenue }] }
    // category: itemId / itemName null; chỉ variant có variantId / variantName; xếp doanh thu giảm dần
GET /api/reports/losses → { voidedLines, cancelledOrders, discounts, reprints, shifts, byUser }
    voidedLines:     [{ orderId, orderCode, shopId, shopName, itemName, variantName, quantity, amount, reason, userId, userName, at }]
    cancelledOrders: [{ orderId, orderCode, shopId, shopName, status: cancelled|voided, total, reason, userId, userName, at }]
    discounts:       [{ orderId, orderCode, shopId, shopName, target: line|order, itemName, kind, value, amount, reason,
                        userId, userName, at /* lúc trả */ }]
    reprints:        [{ orderId, orderCode, shopId, shopName, userId, userName, at }]
    shifts:          [{ shiftId, shopId, shopName, openedByName, openedAt, userId, userName /* người chốt */, closedAt,
                        expectedCash, countedCash, difference, note }]
    byUser:          [{ userId, userName, voidedLines, voidedLinesAmount, cancelledOrders, cancelledAmount, discounts,
                        discountAmount, reprints, shifts, shiftDifference }]   // userId null (không rõ) xếp cuối
```
Bất biến kiểm trong test: `grossSales − discount = revenue`; Σ `payments.net` = Σ `items.revenue` = `revenue`.
Frontend: `endpoints.reports.*`, hook `useReportSummary / Timeline / Channels / Payments / Items / Losses(filter, …)`
(`filter = null` thì không gọi — dùng cho Nhân viên).

## 9. Chi tiết T2 đã làm (backend kho + food cost, cho T4 dựa vào)
- **Không migration, không dependency.** Route ở `backend/src/routes/reports_stock.rs`; công thức thuần ở cuối
  `backend/src/reports.rs` (mục "Kho + food cost (T2)"): `stock_flows`, `stock_flow_values`, `food_cost_items`,
  `food_cost_summary`, `cost_ratio` (unit test `reports::stock_tests`).
- **Phần chung**: đã gộp với T1 — kỳ, quyền, phạm vi quán dùng `reports::scope` (kỳ bắt buộc `from` + `to`;
  `shopId` rỗng / sai → 400 nên frontend bỏ tham số khi chọn "mọi quán"), chia giảm giá đơn dùng
  `reports::allocate_discount`. Bản tạm của T2 (`report_scope`, `split_order_discount`) đã xoá.
- **Food cost** — quyết định tự đưa ra:
  - Giá vốn công thức **gán theo đơn**: `−Σ value_delta (sale + sale_reversal)` của dòng món thuộc đơn `paid` có
    ngày kinh doanh `paid_at` trong kỳ (không theo thời điểm biến động) → khớp đúng doanh thu. Đơn `voided` không tính
    (bán + đảo triệt tiêu).
  - Dòng **"đã có giá vốn"** = giá vốn ≠ 0 (có công thức lúc bán và nguyên liệu có giá). Dòng không có: cộng
    `missingCostQuantity` của món, doanh thu vào `missingCostRevenue`, không vào mẫu số tỷ lệ.
  - Tỷ lệ = giá vốn / `costedRevenue`, làm tròn 4 chữ số (`0.1131` = 11,31 %), `null` khi mẫu số ≤ 0. `actualRatio`
    cũng chia cho `costedRevenue`.
  - Thực tế = công thức + `wasteCost` + `countCost`; hai số này lấy **mọi** biến động của phiếu `waste` / `count` có
    ngày kinh doanh `created_at` trong kỳ, kể cả dòng `doc_reversal` khi huỷ chính phiếu đó (huỷ phiếu trong kỳ thì trừ lại).
  - Món gom theo `item_id`, tên lấy tên hiện tại trong `menu_items`; xếp doanh thu giảm dần.
- **Kho**: nhập – xuất – tồn theo (quán, nguyên liệu) đúng mục 2; mọi cột là **tổng có dấu** (xuất âm), cột `sale` gồm
  `sale_reversal`, `docReversal` = huỷ phiếu mọi loại; `closing = opening + Σ cột` (test kiểm khớp `shop_stock` khi `to`
  là hôm nay). Bỏ dòng mọi cột = 0 (bán rồi huỷ trong kỳ, không tồn đầu). `totalValue` chỉ cộng giá trị. Hao hụt theo lý
  do (`wasteByReason`) và chênh lệch kiểm (`countVariances`) tính ròng, kể cả dòng đảo khi huỷ phiếu trong kỳ; bỏ
  mục bằng 0. Xếp theo tên quán, tên nguyên liệu.
- **Shape JSON** (camelCase, tiền đồng, số lượng đơn vị gốc; kiểu TS `FoodCostReport`, `StockReport` trong
  `frontend/src/types/api.ts`, hook `useFoodCostReport(filter)`, `useStockReport(filter)`, `endpoints.reports`):
```jsonc
// GET /api/reports/food-cost?from=2026-12-01&to=2026-12-22&shopId=
{ "from": "2026-12-01", "to": "2026-12-22", "shopIds": ["…"],
  "summary": { "revenue": 100000, "costedRevenue": 63636, "missingCostRevenue": 36364, "theoreticalCost": 7200,
               "wasteCost": 9000, "countCost": 1300, "actualCost": 17500, "theoreticalRatio": 0.1131,
               "actualRatio": 0.275, "grossProfit": 92800, "actualGrossProfit": 82500 },
  "items": [{ "itemId": "…", "itemName": "Trà sữa", "quantity": 3, "revenue": 100000, "costedRevenue": 63636,
              "cost": 7200, "missingCostQuantity": 1, "costRatio": 0.1131, "grossProfit": 92800 }] }
// GET /api/reports/stock?from=…&to=…&shopId=
{ "from": "…", "to": "…", "shopIds": ["…"],
  "rows": [{ "shopId": "…", "shopName": "…", "ingredientId": "…", "ingredientName": "Sữa", "baseUnit": "ml",
             "opening": { "quantity": 0, "value": 0 }, "receipt": { "quantity": 2000, "value": 60000 },
             "transferIn": {…}, "sale": { "quantity": -200, "value": -6000 }, "waste": {…}, "count": {…},
             "transferOut": {…}, "docReversal": {…}, "closing": { "quantity": 1000, "value": 30000 } }],
  "totalValue": { "opening": 0, "receipt": 80000, "transferIn": 0, "sale": -7200, "waste": -9800, "count": -1300,
                  "transferOut": -13500, "docReversal": 800, "closing": 49000 },
  "wasteByReason": [{ "reason": "spilled", "value": 9000 }],
  "countVariances": [{ "shopId": "…", "shopName": "…", "ingredientId": "…", "ingredientName": "Sữa",
                       "baseUnit": "ml", "quantity": -50, "value": -1500 }] }
```
- **Test tích hợp** (`backend/tests/api.rs`, cuối file): `food_cost_and_stock_reports` (nhập, bán có / không công
  thức + giảm giá đơn, huỷ hoá đơn, phiếu huỷ + huỷ phiếu, kiểm thừa / thiếu, chuyển quán; số đúng từng đồng; tồn cuối
  khớp `shop_stock`; kỳ sau thành tồn đầu; quyền; kỳ sai / quá 366 ngày → 400) và `stock_reports_are_isolated`.
- Truy vấn dùng `business_date(created_at)` / `business_date(paid_at)` trên từng dòng (chưa có chỉ mục, Q8).

## 10. Chi tiết T3 đã làm (frontend 6 tab bán hàng, không đổi backend)
- **Dependency**: `@mui/x-charts` `^9.19.0` (lockfile ra 9.20.0, cùng dòng 9.x với `x-data-grid` / `x-date-pickers`, peer
  MUI 9 + React 19). Lockfile viết bằng `corepack pnpm@10.34.10 install --lockfile-only` → chỉ **thêm** 253 dòng
  (pnpm 12.29 mặc định tính lại khoá peer của cả cây, đổi ~630 dòng không liên quan); `pnpm install --frozen-lockfile`
  bằng pnpm 12 vẫn qua.
- **Route** `/dashboard/reports` (`app/dashboard/reports/page.tsx`, bọc `Suspense` vì đọc `useSearchParams`); menu nhóm
  "Báo cáo" chỉ hiện với Chủ quán + Quản lý (`config-navigation.tsx`), `paths.dashboard.reports`.
- **Mã** `sections/reports/`: `utils.ts` (hàm thuần, test `__tests__/utils.test.ts`), `components.tsx` (thẻ số, bảng,
  nút CSV, khung), `view/reports-view.tsx` (thanh lọc + tab), `view/sales-tabs.tsx` (5 tab), `view/losses-tab.tsx`.
- **Lọc trên URL** `?tab=&from=&to=&shop=` (`shop=all` = mọi quán). Giá trị sai / thiếu → mặc định (hôm nay, Tổng quan,
  Chủ quán "Mọi quán", Quản lý quán đầu được gán); Quản lý gõ `shop=all` hay quán không được gán cũng về quán của mình.
  "Mọi quán" **bỏ hẳn** `shopId` khi gọi API (`toReportFilter`). Kỳ: nút nhanh Hôm nay / Hôm qua / 7 ngày / Tháng này /
  Tháng trước tính từ `businessToday` (múi giờ + `dayStartHour` của cửa hàng); "Tự chọn" giữ bản nháp, chỉ đổi URL khi
  kỳ hợp lệ (`from ≤ to`, ≤ 366 ngày, giống backend) nên không gọi API với kỳ sai.
- **Tab** (mỗi tab: thẻ số + biểu đồ + bảng + "Xuất CSV"):
  - Tổng quan: doanh thu / số đơn / TB đơn kèm % so kỳ trước (null → "Kỳ trước chưa có số liệu"), giảm giá, tiền hàng,
    đơn huỷ, hoá đơn huỷ; "Mọi quán" thêm biểu đồ + bảng theo quán (Q15); bảng kỳ này / kỳ trước.
  - Theo thời gian: ngày / giờ (giờ thanh toán, cộng dồn), biểu đồ cột hoặc đường, đỉnh, TB / ngày (giờ) có đơn.
  - Loại đơn + kênh: thẻ theo loại, biểu đồ tròn theo (loại, kênh), tỷ trọng.
  - Thanh toán: thực thu theo phương thức, hoàn tiền, biểu đồ tròn.
  - Món bán chạy: theo món / size / danh mục, xếp theo doanh thu hoặc số lượng, top 10 cột ngang, bảng đủ + tỷ trọng.
  - Chống thất thoát: thẻ món huỷ / đơn + hoá đơn huỷ / giảm giá / in lại / chênh lệch ca; cột chồng theo người; bảng
    chọn bằng chip (theo người, món huỷ, đơn huỷ, giảm giá, in lại, chênh lệch ca), CSV xuất đúng bảng đang chọn.
- **CSV**: UTF-8 có BOM, dấu phẩy, CRLF; số giữ nguyên đồng (không định dạng) để Excel tính tiếp; ô chữ bắt đầu bằng
  `= + - @` thêm `'` (chặn công thức); giờ theo múi giờ cửa hàng `yyyy-mm-dd HH:mm`. Tên file
  `bao-cao-<báo cáo>_<từ>_<đến>_<quán>.csv` (không dấu; một ngày thì một ngày).
- **Chỗ cho T4**: thêm `'food-cost' | 'stock'` vào `ReportTab` + `REPORT_TABS` (`utils.ts`) và `TAB_VIEWS`
  (`reports-view.tsx`); tab nhận `TabProps` (`filter`, `csv`, `allShops`, `timezone`), dùng lại `StatCard`, `Section`,
  `ReportTable` (cột `value` thô cho CSV + `render`), `CsvButton`, `LoadState`. Hook `useFoodCostReport` /
  `useStockReport` đã có.
- **Chạy thử backend thật**: DB dev `qlbh` không khởi động được (`VersionMissing` 20261223000000 — migration nhân sự của
  nhánh khác) → chạy trên `qlbh_test_reports`, cửa hàng thử **`t3bc1973`** (owner / manager / staff, 2 quán, 10 đơn
  hôm 22/12/2026 đủ loại: giảm giá dòng + đơn, huỷ món, huỷ hoá đơn, huỷ đơn, in lại, Grab / ShopeeFood, ca thiếu
  15.000) và tài khoản nền tảng `t3bc-platform`. Kiểm: Σ thanh toán = Σ món = Σ kênh = Σ theo giờ = doanh thu
  834.200; `shopId=` rỗng → 400; > 366 ngày → 400; Quản lý quán khác → 404; Nhân viên → 403; giao diện 6 tab ở khổ
  máy tính, máy tính bảng (768), điện thoại (375), không lỗi console; CSV có BOM.
- Không phát hiện lỗi API cần sửa.

## 11. Chi tiết T4 đã làm (frontend tab Food cost + Kho, không đổi backend)
- **Mã**: `sections/reports/cost-utils.ts` (hàm thuần, test `__tests__/cost-utils.test.ts`), `view/cost-tabs.tsx`
  (`FoodCostTab`, `StockTab`); thêm `'food-cost' | 'stock'` vào `ReportTab` / `REPORT_TABS` và `TAB_VIEWS`. Không đổi
  route, không dependency. `ReportColumn` thêm `sticky` (cột đầu ghim trái khi bảng cuộn ngang trên máy tính bảng).
- **Food cost**: chú thích công thức ngay đầu tab (theo công thức / thực tế / food cost %); cảnh báo khi có doanh thu
  chưa có giá vốn (số món, số tiền, "không tính vào food cost %"). Thẻ: doanh thu (+ phần có giá vốn), giá vốn công
  thức, giá vốn thực tế (kèm %), food cost % công thức → thực tế, lãi gộp (công thức + thực tế), thực tế − công thức
  (= huỷ + kiểm kê, có dấu). Biểu đồ: top 10 món doanh thu vs giá vốn; cột ngang công thức → huỷ → kiểm kê → thực tế.
  Bảng theo món: nhãn **"Chưa có giá vốn"** (đỏ, `missingCostQuantity ≥ quantity`, giá vốn / % hiện "—") hoặc
  **"Thiếu giá vốn a/b phần"** (vàng); dòng tổng lấy từ `summary`. CSV thêm cột `#`, số lượng chưa có giá vốn, ghi chú;
  tỷ lệ xuất dạng số phần trăm (`11.31`).
- **Kho**: thẻ giá trị tồn đầu, nhập + chuyển đến, xuất bán, huỷ + kiểm kê, chuyển đi + huỷ phiếu, tồn cuối (từ
  `totalValue`); biểu đồ cột giá trị từng cột (vào xanh, ra đỏ, tồn xanh dương). Bảng: mỗi ô hai dòng — số lượng theo
  đơn vị gốc (đổi kg / l như màn Kho) và giá trị đồng; biến động có dấu `+` / `−` và màu, 0 hiện "—"; tồn cuối âm đỏ.
  Lọc: tìm tên không dấu, quán (khi "Mọi quán"), "Chỉ tồn cuối âm"; dòng tổng chỉ cộng **giá trị** của dòng đang hiện
  (số lượng khác đơn vị nên không cộng), ghi "(đang lọc)". CSV xuất đúng dòng đang lọc, mỗi cột tách `(SL)` / `(đ)`.
  Thêm hai bảng nhỏ (có CSV): huỷ theo lý do, chênh lệch kiểm kê. Nếu dòng nào `tồn cuối ≠ tồn đầu + Σ cột` → cảnh báo đỏ.
- **Chạy thử backend thật** (`qlbh_test_reports`, cửa hàng **`t4bc4226`**, owner + manager quán 1, 2 quán): nhập 4
  nguyên liệu; bán trà sữa M + trân châu (có công thức), trà sữa L + bánh flan (chưa công thức), bạc xỉu (công thức
  3 nguyên liệu), một hoá đơn huỷ; phiếu huỷ (đổ, hỏng) + phiếu huỷ bị huỷ; kiểm thiếu / thừa; chuyển sữa sang quán 2;
  quán 2 bán khi chưa có ly → tồn âm. Khớp tay: quán 1 doanh thu 173.000, có giá vốn 121.636, công thức 21.600
  (trà sữa 8.200 = 6.000 + 1.000 + 1.200; bạc xỉu 13.400 = 10.000 + 2.400 + 1.000), huỷ 11.500, kiểm 1.300, thực tế
  34.400, 17,76 % → 28,28 %. Tồn cuối tab Kho = tồn ở màn Kho (`/shops/{id}/stock`) cho cả 6 dòng (kể cả `−1 cái`).
  Quản lý: quán được gán 200, quán khác 404. Giao diện ở 1200, 768, 390 px, không lỗi console; CSV đúng cột / dòng lọc.
- **Ghi nhận (không sửa)**: dòng bán "đã có giá vốn" = giá vốn ≠ 0 (mục 9), nên món có công thức nhưng **một** nguyên
  liệu chưa có giá ở quán đó (ví dụ ly nhựa chưa nhập ở quán 2) vẫn tính là có giá vốn, chỉ thiếu phần nguyên liệu đó
  → food cost % thấp hơn thực. Muốn gắn cờ thì backend cần biết "thiếu giá một phần" — để việc sau nếu cần.

## 12. Sửa sau 4a/6a (nhánh `claude/fix-hr-reports-gaps-697e13`, không migration, không dependency)
- **Food cost thiếu giá một phần** (ghi nhận ở mục 11): dòng bán có nguyên liệu xuất `sale` với `value_delta = 0` (giá vốn
  bình quân 0 / chưa có ở quán lúc bán) là **thiếu giá một phần**, xử lý như dòng "chưa có giá vốn": không vào `cost`,
  `costedRevenue`, tỷ lệ; cộng vào `missingCostQuantity` / `missingCostRevenue`. JSON thêm: món `partialCostQuantity`;
  `summary.partialCostRevenue`, `summary.partialCost` (giá vốn đã ghi của các dòng đó, chỉ để biết, không vào giá vốn /
  lãi gộp). Hệ quả: `theoreticalCost` có thể nhỏ hơn cột xuất bán của báo cáo Kho đúng bằng `partialCost`. Giới hạn: một
  nguyên liệu rất rẻ, định lượng rất nhỏ làm tròn ra 0 đ cũng bị coi là thiếu giá (hiếm). Frontend: nhãn "Thiếu giá
  nguyên liệu a/b phần" (vàng), "Chưa có giá vốn a/b phần"; món mọi phần thiếu giá nguyên liệu là "một phần", không
  phải "chưa có"; cảnh báo nêu số doanh thu thiếu giá nguyên liệu; CSV thêm cột. Test `food_cost_flags_lines_with_
  partial_ingredient_cost`, unit `food_cost_partial_lines_are_missing_and_excluded_from_ratio`.
- **Chú thích lãi gộp**: đầu tab Food cost ghi lãi gộp = doanh thu − giá vốn, phần chưa có giá vốn (kể cả thiếu giá
  một phần) tính giá vốn 0 đ nên lãi gộp cao hơn thực; food cost % chỉ trên phần đủ giá. Thẻ Lãi gộp nhắc lại khi có.
- **Theo giờ — đã chốt hiển thị**: vẫn xếp theo **giờ địa phương** của `paid_at` (0–23, cộng dồn), nhưng thứ tự điểm
  bắt đầu từ mốc `day_start_hour` (mốc 4 → 4…23, 0…3) để đơn sau nửa đêm, trước mốc, nằm **cuối** ngày kinh doanh.
  Backend sắp sẵn (`ORDER BY (h − day_start_hour + 24) % 24`); frontend vẽ đúng thứ tự trả về, tiêu đề ghi "bắt đầu
  04h — đầu ngày kinh doanh".
- **Quản lý xem gộp**: Quản lý có từ 2 quán được gán có thêm "Mọi quán của tôi" (`reportShopScope`), gọi API bỏ
  `shopId` (backend đã gộp quán được gán); mặc định vẫn quán đầu. Một quán: không có lựa chọn gộp.
- Không làm (đã chốt): báo cáo kho thêm dòng nguyên liệu chưa có biến động.
- Chạy thử backend thật (DB dev, cửa hàng `fixhr157`): khoá nhân viên → check-in 401, xếp ca / thêm lượt / đơn hộ 400
  `user_disabled`; trà sữa có công thức sữa + ly, chỉ nhập sữa, bán 2 ly → `partialCostQuantity 2`, `partialCost 6.000`,
  tỷ lệ `null`; theo giờ bắt đầu 4, đơn 16h đúng cột; Quản lý 2 quán bỏ `shopId` → 200. Giao diện tab Food cost / Theo
  giờ ở khổ máy tính và 375 px.
