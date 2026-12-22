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
