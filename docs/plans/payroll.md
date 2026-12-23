# Plan: Giai đoạn 5a — Lương (mức lương, phụ cấp, ứng, bảng lương tháng)

Trạng thái: **đã duyệt 23/12/2026** (Q1–Q31 theo mặc định). Nhánh `feat/payroll` (đã gộp `main` @ `0bfbcbc`).
Thuộc lộ trình [`fnb.md`](fnb.md). Mức **Lớn**: migration mới, quyền, dữ liệu tiền nhạy cảm.
Lương **đọc** số liệu Giai đoạn 4a (`timesheet.rs`, bảng công tháng, đơn nghỉ) — không đổi cách tính công.

## 1. Quyết định
| # | Quyết định |
|---|---|
| Q1 | **5a**: mức lương, phụ cấp, thưởng / phạt tay, ứng lương, bảng lương tháng, chốt, đã trả, phiếu lương, CSV. **5b**: BHXH, thuế TNCN, hệ số ngày lễ, hoa hồng / KPI, trả hàng loạt qua ngân hàng, Quản lý đề xuất thưởng / phạt |
| Q2 | Mỗi người một kiểu: **theo giờ** (đơn giá giờ × giờ công) hoặc **cố định tháng** (lương tháng, trừ ngày theo `lương tháng ÷ công chuẩn`); công chuẩn theo cửa hàng, mặc định 26 |
| Q3 | Mức lương có lịch sử, `effective_from`; đổi giữa tháng → tính theo từng đoạn |
| Q4 | Một mức / người cho mọi quán; phiếu lương vẫn tách chi phí theo quán (theo giờ công từng quán) |
| Q5 | Làm thêm = phút làm thêm đã duyệt × đơn giá phút × hệ số (cửa hàng, mặc định 1,0); lương tháng: đơn giá giờ = lương tháng ÷ (công chuẩn × 8) |
| Q6 | Phạt tiền tuỳ chọn theo cửa hàng: X đ / lần muộn hoặc sớm vượt du di, Y đ / ca vắng không phép (mặc định 0 = tắt); mỗi khoản là một dòng phiếu |
| Q7 | Phép năm **có lương** (giờ của ca đã xếp bị đánh dấu nghỉ; không có ca: 8 giờ / ngày, nửa ngày 4 giờ). Ốm **không lương** (BHXH, để 5b). Không lương: không trả |
| Q8 | Danh mục phụ cấp do Chủ quán đặt; cách tính `monthly` (cố định tháng) hoặc `per_workday` (đ × ngày đi làm); gán theo người, có `effective_from` |
| Q9 | Thưởng / phạt / khấu trừ tay: chỉ Chủ quán; số tiền có dấu, lý do bắt buộc, có nhật ký |
| Q10 | Ứng lương: Chủ quán ghi (ngày, số tiền, ghi chú); trừ vào tháng ứng; vượt lương dự tính → cảnh báo, không chặn; thiếu → "ứng còn nợ" sang tháng sau |
| Q11 | Kỳ = tháng dương lịch theo **ngày kinh doanh**. Nháp (tính lại mỗi lần mở) → **Chốt** (lưu ảnh chụp từng người, từng dòng) → **Đã trả** (từng người: ngày, tiền mặt / chuyển khoản). Mở lại: Chủ quán, bắt buộc lý do, không được khi đã có người "đã trả" |
| Q12 | Sửa chấm công / đơn nghỉ tháng đã chốt: được, có cảnh báo "tháng đã chốt lương"; chênh lệch không tự vào lương (mở lại hoặc điều chỉnh tháng sau) |
| Q13 | Chủ quán: duy nhất xem / sửa mức lương, bảng lương, ứng. Quản lý: không thấy tiền của ai. Nhân viên / Quản lý: phiếu lương của mình **sau khi chốt** + khoản ứng của mình |
| Q14 | Mỗi dòng tính đến đồng, **làm tròn xuống**; không làm tròn nghìn |
| Q15 | Một phiếu / người / tháng cho cả cửa hàng, có chi tiết giờ công theo quán |
| Q16 | Xuất CSV UTF-8 BOM (như báo cáo, không thêm thư viện): bảng lương tháng + bảng công tháng |
| Q17 | VietQR từng người (STK trong hồ sơ, số tiền = thực lĩnh, nội dung "Luong MM/YYYY …"); Chủ quán tự bấm "Đã trả" |
| Q18 | Người nghỉ việc / bị khoá giữa tháng vẫn có phiếu tháng có công; không công, không ứng, không điều chỉnh → không có phiếu |
| Q19 | Dữ liệu ở mục 2; bảng lương **nháp tính khi đọc, không lưu**; chỉ lúc chốt mới lưu `payslips` |
| Q20 | Giờ công = đúng `worked` của bảng công (một nguồn số liệu); muộn trong du di vẫn mất phút công thực |
| Q21 | Hệ số làm thêm chỉ áp cho `overtime_minutes` (làm thêm sau ca đã duyệt); lượt ngoài lịch đã duyệt = giờ thường; hai dòng riêng trên phiếu |
| Q22 | Lương tháng: ngày trừ = ngày không lương + ngày ốm (theo đơn, bước 0,5) + số **ngày** có ≥ 1 ca vắng không phép. Không trừ muộn / sớm (chỉ phạt nếu bật) và phép năm. Làm quá công chuẩn không cộng (chỉ làm thêm đã duyệt) |
| Q23 | Vào / nghỉ giữa tháng: lương tháng và phụ cấp `monthly` chia theo ngày lịch trong `[hired_on, left_on]` ÷ số ngày của tháng |
| Q24 | "Ngày đi làm" = ngày kinh doanh có ≥ 1 lượt chấm `worked > 0`; ngày phép năm không tính |
| Q25 | Thực lĩnh ≥ 0; phần ứng chưa trừ hết → khi chốt sinh dòng "ứng còn nợ" trừ ở tháng sau; nháp chỉ cảnh báo |
| Q26 | Chốt không chặn; trước khi chốt liệt kê vấn đề (lượt mở, ngoài lịch chưa duyệt, đơn chờ duyệt, người chưa có mức lương) để Chủ quán xác nhận. Người chưa có mức lương: phiếu chỉ có phụ cấp / điều chỉnh, cờ `noRate` |
| Q27 | Mọi thay đổi ghi `audit_log`; hành động `pay_rate.*`, `allowance*.*`, `pay_adjustment.*`, `advance.*`, `payroll.*` **ẩn với Quản lý** trên màn Nhật ký (lọc ở backend) |
| Q28 | Menu "Lương" (chỉ Chủ quán): Mức lương & phụ cấp, Ứng lương, Bảng lương tháng. "Phiếu lương của tôi" cho mọi vai trò. Thẻ "Lương" trong Cài đặt cửa hàng |
| Q29 | Không có mã phiếu; phiếu = (tháng, người). Nội dung VietQR: `Luong MM/YYYY <tên không dấu>`, cắt theo giới hạn VietQR |
| Q30 | Việc con: T1 → (T2 ∥ T3) → T4 (mục 7); xong thì viết tài liệu DB + chức năng lên Drive |
| Q31 | Test dùng DB riêng `qlbh_test_payroll` (migration Lương không làm lệch `qlbh_test` của phiên khác) |

Quy ước suy ra (không cần hỏi lại): mức lương, phụ cấp, điều chỉnh, khoản ứng **thuộc tháng đã chốt thì không sửa / thêm /
huỷ được** (409 `payroll_locked`) — phải mở lại kỳ trước. Đơn nghỉ năm bị tách (phép + không lương): **các ngày đầu của đơn**
là phép năm, phần sau là không lương (theo thứ tự ngày).

## 2. Dữ liệu (migration `20261224000000_payroll.sql`)
Mọi bảng mới: `tenant_id`, `ENABLE` + `FORCE ROW LEVEL SECURITY`, policy `tenant_isolation`, khoá duy nhất kèm `tenant_id`,
khoá ngoại tới bảng tenant khác bằng cặp `(tenant_id, id)`. Tiền là `BIGINT` đồng, giờ `TIMESTAMPTZ` UTC.

- `tenants` thêm: `standard_workdays SMALLINT DEFAULT 26 (1..31)`, `overtime_multiplier NUMERIC(3,2) DEFAULT 1.00 (1..5)`,
  `late_penalty_amount BIGINT DEFAULT 0 (≥ 0)`, `absence_penalty_amount BIGINT DEFAULT 0 (≥ 0)`.
- `pay_rates`: `user_id`, `kind` (`hourly` | `monthly`), `amount BIGINT > 0` (đ / giờ hoặc đ / tháng), `effective_from DATE`,
  `note`, `created_by`, `created_at`. Duy nhất `(tenant_id, user_id, effective_from)`.
- `allowance_types`: `name` (duy nhất theo tenant, không phân biệt hoa thường), `basis` (`monthly` | `per_workday`), `active`,
  `sort_order`.
- `employee_allowances`: `user_id`, `allowance_type_id`, `amount BIGINT ≥ 0` (0 = dừng), `effective_from DATE`, `created_by`.
  Duy nhất `(tenant_id, user_id, allowance_type_id, effective_from)`.
- `pay_adjustments`: `user_id`, `month DATE` (ngày 1), `amount BIGINT ≠ 0` (dương = thưởng, âm = phạt / khấu trừ), `reason`
  (bắt buộc), `created_by`, `voided_at`, `voided_by`, `void_reason`.
- `salary_advances`: `user_id`, `advanced_on DATE` (ngày kinh doanh), `amount BIGINT > 0`, `note`, `created_by`,
  `voided_at`, `voided_by`, `void_reason`.
- `payroll_runs`: `month DATE` (duy nhất theo tenant), `status` (`locked` | `reopened`), `locked_at`, `locked_by`,
  `reopened_at`, `reopened_by`, `reopen_reason`. Không có dòng = tháng đang nháp.
- `payslips`: `run_id`, `user_id` (duy nhất theo run), `pay_kind`, `worked_minutes`, `overtime_minutes`, `gross`,
  `deductions`, `advances`, `carried_debt` (ứng còn nợ sang tháng sau), `net`, `no_rate`, `paid_at`, `paid_method`
  (`cash` | `transfer`), `paid_by`. Mở lại kỳ: xoá payslips của run (chưa ai "đã trả" — Q11) rồi chốt lại thì tạo mới.
- `payslip_lines`: `payslip_id`, `sort_order`, `kind` (mục 3), `label`, `shop_id` (NULL được), `quantity NUMERIC(12,2)`,
  `unit` (`minute` | `day` | `time` | `month`), `rate BIGINT`, `amount BIGINT` (có dấu).

## 3. Tính lương (`src/payroll.rs`, hàm thuần, unit test; ký hiệu: ⌊ ⌋ = làm tròn xuống, mọi phép nhân trước chia, `i128`)
Đầu vào mỗi người: các đoạn mức lương phủ tháng, phút công từng lượt (theo ngày kinh doanh, quán, `overtime_minutes`),
ca vắng, ngày nghỉ theo loại, phụ cấp, điều chỉnh, ứng, nợ ứng tháng trước, `hired_on` / `left_on`.
`D` = số ngày của tháng; `Dₑ` = số ngày trong tháng thuộc `[hired_on, left_on]` (thiếu `hired_on` = đầu tháng, thiếu
`left_on` = cuối tháng). Mỗi ngày dùng mức lương của đoạn chứa ngày đó.

**Theo giờ** (đơn giá `r` đ/giờ):
- `regular` (dòng `regular`) = ⌊ Σ(worked − overtime) × r ÷ 60 ⌋ theo từng đoạn, tách dòng theo quán.
- `overtime` (dòng `overtime`) = ⌊ Σ overtime × r × k ÷ 60 ⌋ (`k` = `overtime_multiplier`).
- `paid_leave` (dòng `paid_leave`) = ⌊ phút phép × r ÷ 60 ⌋; phút phép = Σ phút ca (`ends − starts − break`) của ca bị đánh
  dấu bởi phần phép năm; ngày phép không có ca: 480 (nửa ngày 240).

**Cố định tháng** (`M` đ/tháng, công chuẩn `S`):
- `base` = Σ theo đoạn ⌊ M × ngày của đoạn trong `Dₑ` ÷ D ⌋.
- `day_deduction` (dòng âm) = ⌊ M × ngày trừ ÷ S ⌋ (ngày trừ theo Q22, bước 0,5 → tính bằng nửa ngày: ⌊ M × nửa_ngày ÷ (2S) ⌋),
  không vượt `base`.
- `overtime` = ⌊ Σ overtime × M × k ÷ (S × 8 × 60) ⌋.

**Chung:**
- Phụ cấp `monthly`: ⌊ A × Dₑ ÷ D ⌋; `per_workday`: A × số ngày đi làm (Q24).
- Phạt: `late_penalty` = X × (số lần muộn + số lần sớm); `absence_penalty` = Y × số ca vắng không phép.
- Điều chỉnh tay: mỗi khoản một dòng `adjustment`.
- `gross` = Σ dòng dương; `deductions` = Σ |dòng âm| (khấu trừ ngày, phạt, điều chỉnh âm).
- `before_advance` = max(0, gross − deductions); `advances` = Σ ứng trong tháng + nợ ứng tháng trước.
- `net` = max(0, before_advance − advances); `carried_debt` = max(0, advances − before_advance).

**Ví dụ (dùng làm unit test):**
1. An, theo giờ 25.000 đ/giờ, k = 1,5; worked 9.600 phút trong đó làm thêm 120; 1 ngày phép có ca 8 giờ (480 phút);
   phụ cấp ăn trưa 30.000 đ × 20 ngày; 3 lần muộn, X = 20.000; ứng 1.000.000.
   regular = ⌊9.480 × 25.000 ÷ 60⌋ = 3.950.000; overtime = ⌊120 × 25.000 × 1,5 ÷ 60⌋ = 75.000;
   paid_leave = 200.000; phụ cấp 600.000 → gross 4.825.000; phạt 60.000 → before_advance 4.765.000; **net 3.765.000**.
2. Bình, cố định 7.800.000, S = 26, k = 1,0; không lương 1,5 ngày + 1 ngày có ca vắng → trừ 2,5 ngày
   = ⌊7.800.000 × 5 ÷ 52⌋ = 750.000; làm thêm 60 phút = ⌊60 × 7.800.000 ÷ (26 × 8 × 60)⌋ = 37.500
   → **net 7.087.500**.
3. Chi, cố định 7.800.000, vào làm 16/12 (Dₑ = 16, D = 31): base = ⌊7.800.000 × 16 ÷ 31⌋ = **4.025.806**.
4. Dũng, theo giờ 20.000 → 25.000 từ 16/12: phút công trước 16/12 nhân 20.000, từ 16/12 nhân 25.000 (hai dòng).
5. Ứng vượt: before_advance 2.000.000, ứng 2.500.000 → net 0, carried_debt 500.000 (tháng sau có dòng "ứng còn nợ").

## 4. API (Chủ quán, trừ khi ghi khác; mọi truy vấn trong `db::tenant_tx`)
| Phương thức | Đường dẫn | Ghi chú |
|---|---|---|
| PATCH | `/api/tenant` | thêm 4 trường cài đặt lương (Chủ quán) |
| GET / POST | `/api/employees/{id}/pay-rates` | lịch sử mức lương; thêm mức (`kind`, `amount`, `effectiveFrom`, `note`) |
| GET | `/api/pay-rates` | mỗi nhân viên một dòng: mức đang áp dụng + mức sắp tới (mục 8.5) |
| DELETE | `/api/pay-rates/{id}` | chỉ khi `effectiveFrom` thuộc tháng chưa chốt |
| GET / POST | `/api/allowance-types`; PATCH `/api/allowance-types/{id}` | danh mục phụ cấp |
| GET / POST | `/api/employees/{id}/allowances` | phụ cấp của người (`allowanceTypeId`, `amount`, `effectiveFrom`) |
| DELETE | `/api/employee-allowances/{id}` | xoá dòng gán nhầm, cùng luật khoá như mức lương |
| GET / POST | `/api/pay-adjustments?month=` ; POST `/api/pay-adjustments/{id}/void` | thưởng / phạt tay, huỷ có lý do |
| GET / POST | `/api/salary-advances?month=&userId=` ; POST `/api/salary-advances/{id}/void` | ứng lương |
| GET | `/api/payroll/{yyyy-mm}` | nháp (tính ngay) hoặc ảnh chụp đã chốt; `status`, danh sách phiếu + dòng |
| GET | `/api/payroll/{yyyy-mm}/issues` | vấn đề trước khi chốt (Q26) |
| POST | `/api/payroll/{yyyy-mm}/lock` | `{ confirm: true }`; tháng chưa kết thúc theo ngày kinh doanh, hoặc tháng sau đang chốt → 409 (mục 8.4) |
| POST | `/api/payroll/{yyyy-mm}/reopen` | `{ reason }`; có người đã trả, hoặc tháng sau đang chốt → 409 (mục 8.4) |
| POST / DELETE | `/api/payroll/{yyyy-mm}/payslips/{userId}/paid` | đánh dấu / bỏ đánh dấu đã trả (`method`, `paidAt`; bỏ: `reason`) |
| GET | `/api/me/payslips` ; `/api/me/payslips/{yyyy-mm}` ; `/api/me/salary-advances` | mọi vai trò; phiếu chỉ của tháng đang chốt, khoản ứng thì mọi tháng (Q13) |

Lỗi: `payroll_locked` (409), `month_not_ended` (409), `already_paid` (409), `payroll_not_locked` (409), `reason_required` (400), không phải Chủ quán
(403). Bảng công / chấm công / đơn nghỉ của tháng đã chốt trả thêm `payrollLocked: true` để màn hình cảnh báo (Q12).
Nhật ký: `GET /api/audit-log` lọc các hành động lương khi người xem không phải Chủ quán (Q27).

## 5. Màn hình (menu "Lương", chỉ Chủ quán; "Phiếu lương của tôi" cho mọi vai trò)
- **Mức lương & phụ cấp**: danh sách người + mức hiện tại; chọn người → lịch sử mức lương, thêm mức; phụ cấp đang gán, thêm /
  dừng; tab danh mục phụ cấp.
- **Ứng lương**: theo tháng, lọc người; thêm, huỷ có lý do; tháng đã chốt chỉ xem.
- **Bảng lương tháng**: chọn tháng; trạng thái Nháp / Đã chốt; bảng mỗi người một dòng (công, gross, khấu trừ, ứng, thực lĩnh,
  đã trả); mở dòng xem các dòng phiếu; thêm thưởng / phạt tay; "Kiểm trước khi chốt" → danh sách vấn đề → Chốt; Mở lại có lý
  do; VietQR + "Đã trả" từng người; xuất CSV bảng lương và bảng công.
- **Phiếu lương của tôi**: tháng đã chốt, các dòng, khoản ứng; dùng tốt trên điện thoại.
- **Cài đặt cửa hàng**: thẻ "Lương" (công chuẩn, hệ số làm thêm, phạt muộn / sớm, phạt vắng).
- Màn Chấm công / Đơn nghỉ / Bảng công: dải cảnh báo khi `payrollLocked`.

## 6. Kiểm
- Unit test `payroll.rs`: 5 ví dụ mục 3 + biên (đổi mức giữa tháng, vào / nghỉ giữa tháng, nửa ngày, chưa có mức lương,
  hệ số 1,0, thực lĩnh âm, làm tròn).
- Tích hợp: cách ly tenant cho mọi bảng mới; quyền (Quản lý / Nhân viên không đọc được tiền người khác, 403); chốt → sửa
  công không đổi phiếu; mở lại → chốt lại ra số mới; khoá tháng chặn sửa mức / ứng / điều chỉnh (409); nợ ứng sang tháng
  sau; nhật ký lương ẩn với Quản lý.
- Frontend: hàm thuần (định dạng, VietQR nội dung, CSV) có vitest; chạy thử backend thật: tháng có An / Bình như ví dụ,
  chốt, trả, nhân viên xem phiếu.
- DB test: `qlbh_test_payroll`.

## 7. Việc con (mỗi việc một phiên, worktree riêng, tách từ `feat/payroll`)
| Việc | Nội dung | Phụ thuộc |
|---|---|---|
| **T1** | Migration + cài đặt lương + API mức lương, phụ cấp, điều chỉnh, ứng (khoá tháng đã chốt: chuẩn bị hàm kiểm, bảng `payroll_runs`) + test cách ly; kiểu / endpoint / hook frontend | — |
| **T2** | `payroll.rs` (hàm thuần + unit test) + API bảng lương, issues, chốt, mở lại, đã trả, phiếu của tôi; `payrollLocked` cho chấm công / nghỉ / bảng công; lọc nhật ký; kiểu / hook | T1 |
| **T3** | Frontend: Mức lương & phụ cấp, Ứng lương, thẻ cài đặt Lương, nhãn nhật ký | T1 (song song T2) |
| **T4** | Frontend: Bảng lương tháng (chốt, VietQR, đã trả, CSV bảng lương + bảng công), Phiếu lương của tôi, cảnh báo `payrollLocked` | T2, T3 |

Sau T4: gộp `feat/payroll` vào `main` (hỏi trước), rồi viết tài liệu DB (bảng mới + cập nhật `tenants`) và tài liệu chức
năng (mỗi chức năng một tài liệu, có công thức mục 3) lên Drive theo `CLAUDE.md` mục 8.

## 8. Bàn giao T1 (nền dữ liệu + API nhập liệu)
Migration `20261224000000_payroll.sql` (4 cột `tenants` + 8 bảng), `routes/pay_inputs.rs`, `routes/payroll_lock.rs`,
kiểu / endpoint `endpoints.pay` / hook ở frontend. T2 **không cần** thêm migration.

### 8.1 Quyết định khi làm
- **Cài đặt lương** sửa qua `PATCH /api/tenant` (đường dẫn có sẵn; mục 4 đã sửa lại cho đúng): `standardWorkdays`,
  `overtimeMultiplier` (tối đa 2 chữ số thập phân), `latePenaltyAmount`, `absencePenaltyAmount` (0–100 triệu). Thông tin cửa
  hàng nằm trong `POST /api/auth/login`, `GET /api/auth/me`, `POST /api/me/password` của **mọi vai trò**: 4 trường này trả `null`
  khi người xem không phải Chủ quán (`fetch_tenant(.., show_payroll)`).
- **Nhật ký (Q27) không cần lọc**: `GET /api/audit-log` vốn chỉ cho Chủ quán (403 với Quản lý / Nhân viên, có test), nên T2
  bỏ được việc lọc. Nếu sau này mở nhật ký cho Quản lý thì phải lọc `pay_rate.*`, `allowance*.*`, `pay_adjustment.*`,
  `advance.*`, `payroll.*` **và** 4 trường lương trong `tenant.update_settings`.
- Đổi `basis` của loại phụ cấp đã gán cho người → 409 (số tiền đã gán sẽ đổi nghĩa, cả với tháng đã chốt nếu mở lại). Đổi tên /
  ngừng dùng thì được.
- Loại phụ cấp ngừng dùng (`active = false`): không gán mới được; **người đang hưởng vẫn hưởng** tới khi có dòng 0 đ. T2 tính
  theo dòng `employee_allowances`, không xét `active`.
- Ngày ứng không ở tương lai (theo ngày kinh doanh). Mỗi khoản tiền tối đa 1 tỷ đồng. Ngày hiệu lực mức lương / phụ cấp được ở
  tương lai.
- Người đã khoá tài khoản vẫn nhập được (Q18).
- Đổi cài đặt lương không bị chặn bởi tháng đã chốt (phiếu là ảnh chụp); mở lại rồi chốt lại sẽ dùng cài đặt mới.

### 8.2 API (chỉ Chủ quán; người / dòng của cửa hàng khác → 404, id sai trong body → 400)
| API | Request | Response |
|---|---|---|
| `GET /api/employees/{id}/pay-rates` | — | `PayRate[]`, mới nhất trước |
| `POST` cùng đường dẫn | `{kind, amount, effectiveFrom, note?}` | `PayRate`; trùng ngày → 409 |
| `DELETE /api/pay-rates/{id}` | — | 204 |
| `GET /api/pay-rates` | — | `EmployeePayRate[]`: `{userId, userName, role, disabledAt, current, next}`; `current` / `next`: `{id, kind, amount, effectiveFrom}` hoặc `null` |
| `GET` / `POST /api/allowance-types`, `PATCH …/{id}` | `{name, basis, active?, sortOrder?}` (PATCH: trường thiếu giữ nguyên) | `AllowanceType`; trùng tên → 409 |
| `GET /api/employees/{id}/allowances` | — | `EmployeeAllowance[]` cả lịch sử |
| `POST` cùng đường dẫn | `{allowanceTypeId, amount, effectiveFrom}` (0 = dừng) | `EmployeeAllowance`; trùng loại + ngày → 409 |
| `DELETE /api/employee-allowances/{id}` | — | 204 |
| `GET /api/pay-adjustments?month=&userId=` | `month` bắt buộc | `{month, locked, items: PayAdjustment[]}`, kể cả khoản đã huỷ |
| `POST /api/pay-adjustments` | `{userId, month, amount, reason}` | `PayAdjustment` |
| `GET /api/salary-advances?month=&userId=` | `month` bắt buộc | `{month, locked, items: SalaryAdvance[]}`, kể cả khoản đã huỷ |
| `POST /api/salary-advances` | `{userId, advancedOn, amount, note?}` | `SalaryAdvance` |
| `POST …/{id}/void` (cả hai) | `{reason}` | dòng sau khi huỷ; đã huỷ → 409 (không có `code`) |

Lỗi có `code`: `payroll_locked` (409, `AppError::PayrollLocked(tháng)`), `reason_required` (400, `AppError::ReasonRequired`) — T2
dùng lại hai biến thể này. `locked` trong danh sách để T3 khoá nút mà không phải chờ API bảng lương của T2.

Nhật ký: `pay_rate.create|delete`, `allowance_type.create|update`, `allowance.create|delete`, `pay_adjustment.create|void`,
`advance.create|void`; `targetType`: `pay_rate`, `allowance_type`, `employee_allowance`, `pay_adjustment`, `salary_advance`.
Nhãn tiếng Việt (`sections/audit/labels.ts`) thuộc T3.

### 8.3 Khoá tháng đã chốt — T2 phải dùng đúng cách này
Hàm chung ở `routes/payroll_lock.rs`:
- `ensure_month_open(tx, date)`: khoản chỉ thuộc một tháng (điều chỉnh, ứng) → 409 khi tháng chứa `date` đã chốt.
- `ensure_open_from(tx, date)`: dữ liệu có hiệu lực từ `date` (mức lương, phụ cấp) → 409 khi tháng chứa `date` **hoặc bất kỳ
  tháng nào sau đó** đã chốt. Cố ý chặn rộng: không xét đã có mức mới hơn che hay chưa.
- `is_month_locked(tx, date)`: chỉ để hiển thị (T2 dùng cho `payrollLocked`), không khoá.

Chống đua: hai hàm `ensure_*` khoá dòng `tenants` của cửa hàng bằng `FOR SHARE` rồi mới đọc `payroll_runs`. Thao tác **chốt / mở
lại** của T2, trong cùng transaction và **trước mọi truy vấn khác**, phải chạy riêng một lệnh:
```sql
SELECT 1 FROM tenants WHERE id = app_tenant_id() FOR NO KEY UPDATE
```
rồi mới đọc dữ liệu tính lương và ghi `payroll_runs` / `payslips`. Khoá này chờ các lượt nhập đang dở, chặn lượt mới tới khi commit
và xếp hàng hai lần chốt song song; đổi cài đặt lương (`UPDATE tenants`) cũng phải chờ. Không dùng `FOR UPDATE`: sẽ chặn cả bán
hàng, chấm công (khoá ngoại tới `tenants`). Test `payroll_input_waits_for_running_lock` kiểm hành vi này. Chấm công / đơn nghỉ không
đi qua khoá (Q12 cho sửa sau chốt), nên T2 đọc mọi số liệu công trong một transaction.

### 8.4 Lưu ý bảng cho T2
- `payroll_runs.status = 'reopened'` cần đủ `reopened_at/by/reason`; chốt lại: `UPDATE` cùng dòng về `locked`, giữ `reopened_*`.
- `payslips`: `pay_kind` NULL chỉ khi `no_rate`; `paid_at/method/by` cùng có hoặc cùng trống. Xoá phiếu tự xoá dòng phiếu.
- `payslip_lines.kind` cho phép: `regular`, `overtime`, `paid_leave`, `base`, `day_deduction`, `allowance`, `late_penalty`,
  `absence_penalty`, `adjustment`, `advance`, `advance_debt` (nợ ứng tháng trước).
- **Đã duyệt, T2 phải làm** (nợ ứng nối tháng): không chốt và không mở lại tháng M khi tháng M+1 đang chốt → 409; muốn sửa thì mở
  lại từ tháng mới nhất. Kiểm sau khi khoá dòng `tenants` (mục 8.3). T1 chỉ khoá theo đúng tháng của khoản ứng nên không tự
  chặn được chuỗi này.

### 8.5 Hai API thêm cho màn hình T3 (đã duyệt, đã làm)
- `GET /api/pay-rates`: mỗi nhân viên một dòng (cả Chủ quán, như danh sách nhân viên), gồm người chưa có mức lương và người đã
  khoá (Q18, xếp cuối). `current`: mức đang áp dụng theo ngày kinh doanh hôm nay; `next`: mức sắp áp dụng gần nhất. Hook
  `useCurrentPayRates`; `createPayRate` / `deletePayRate` tự tải lại danh sách này và lịch sử mức lương đang mở.
- `DELETE /api/employee-allowances/{id}`: xoá dòng gán nhầm, dòng trước đó cùng loại áp dụng trở lại; cùng luật khoá với xoá mức
  lương. Muốn dừng phụ cấp thì thêm dòng 0 đ, không xoá.

## 9. Bàn giao T2 (tính lương, chốt, phiếu lương)
`src/payroll.rs` (hàm thuần), `routes/payroll.rs`, 3 lỗi mới ở `error.rs`, `payrollLocked` ở chấm công / đơn nghỉ / bảng công, kiểu +
`endpoints.payroll` / `endpoints.myPay` + hook. Không thêm migration. 5 ví dụ mục 3 là unit test, ra đúng số trong plan.

### 9.1 Quyết định khi làm (chỗ plan không nói rõ)
**Ngày và giờ công**
- Ngày công = ngày công của bảng công (ngày bắt đầu ca; lượt ngoài lịch: ngày địa phương lúc vào), để tổng giờ khớp bảng công
  (Q20). "Ngày kinh doanh" chỉ dùng cho: tháng đã kết thúc chưa, ngày ứng, ngày bị khoá tài khoản.
- Lượt chưa chấm ra có `worked` 0: phút làm thêm đã nhập trước cũng tính 0 (làm thêm ≤ `worked`).
- Dòng `overtime` cũng tách theo quán như `regular` (Q4); mỗi dòng làm tròn xuống riêng, lệch tối đa 1 đ mỗi quán.
- Người lương tháng và ngày chưa có mức lương: vẫn có dòng `regular` theo từng quán với `rate = null`, `amount = 0`, chỉ để xem giờ
  và chia chi phí theo quán (Q4, Q15).

**Lương tháng**
- Nhiều mức trong tháng: ngày trừ dùng mức của đoạn chứa ngày đó; tổng trừ không vượt tổng `base` của tháng.
- Một ngày trừ tối đa một ngày: nửa ngày không lương + ca còn lại vắng = 1, không phải 1,5. Nửa ngày phép năm + ca còn lại vắng =
  0,5 (Q22: không trừ phép năm). Phạt vắng vẫn đếm theo **ca**.
- Chỉ xét ngày nghỉ / vắng trong `[hired_on, left_on]`: ca xếp sau ngày nghỉ việc không trừ, không phạt, phép không trả. Giờ công
  thật ngoài khoảng này vẫn trả.
- Nháp của tháng đang chạy tính `base` và phụ cấp tháng cho **cả tháng** (dự tính), giờ công tới hiện tại.

**Phép năm người theo giờ**
- Ca "bị nghỉ" gồm ca đã đánh dấu và ca được đơn phủ nhưng xếp sau khi duyệt (cùng định nghĩa bảng công). Ca vẫn đi làm chỉ
  tính giờ công, không trả thêm phép. Ngày đầu / cuối đơn bị tách chỉ có một nửa là phép: một nửa giờ ca.

**Phụ cấp, người chưa có mức lương**
- Phụ cấp tháng đổi mức giữa tháng: chia theo ngày của từng đoạn như lương tháng; `per_workday` nhân số ngày đi làm của đoạn.
- Chưa có mức lương nào: không phạt (Q26). Có mức từ giữa tháng nhưng có công trước đó: phần trước 0 đ, phiếu vẫn `noRate = true`.
- `payKind` là kiểu ở cuối tháng (hoặc ngày làm cuối).

**Ai có phiếu (Q18)**: có công, có phép năm, có điều chỉnh, ứng hoặc nợ ứng. Người **còn làm** thì chỉ cần có khoản được trả
(lương tháng, phụ cấp tháng) dù không chấm công. Người nghỉ việc / bị khoá tính tới cuối tháng mà không có các mục trên: không có
phiếu; nếu nghỉ / khoá ngay trong tháng thì có cảnh báo `payslip_skipped` kèm số tiền.

**Nợ ứng**: chỉ lấy từ phiếu của tháng liền trước **đang chốt**; tháng trước còn nháp thì nợ = 0 và có cảnh báo
`previous_month_open`. Khấu trừ vượt lương không thành nợ, chỉ phần ứng chưa trừ hết mới thành nợ (đúng công thức mục 3).

### 9.2 API
`{m}` = `yyyy-mm`, sai dạng → 400. Mục đầu chỉ Chủ quán (vai trò khác 403).

| API | Request | Response |
|---|---|---|
| `GET /api/payroll/{m}` | — | `Payroll`: `{month, from, to, status: draft\|locked, lockedAt, lockedByName, reopenedAt, reopenedByName, reopenReason, monthEnded, nextMonthLocked, payslips}` |
| `GET …/issues` | — | `{month, issues: [{kind, userId, userName, shopId, shopName, date, amount}]}`; tháng đã chốt: rỗng |
| `POST …/lock` | `{confirm: true}` | `Payroll` đã chốt; thiếu `confirm` → 400 |
| `POST …/reopen` | `{reason}` | `Payroll` về nháp |
| `POST …/payslips/{userId}/paid` | `{method: cash\|transfer, paidAt?}` (ISO 8601, mặc định bây giờ; không tương lai, không trước tháng lương) | `Payslip` |
| `DELETE` cùng đường dẫn | body `{reason}` | `Payslip` |
| `GET /api/me/payslips` | — | `PayslipSummary[]` (không có `lines`), tháng mới nhất trước |
| `GET /api/me/payslips/{m}` | — | `Payslip`; chưa chốt / không có phiếu → 404 |
| `GET /api/me/salary-advances` | — | `[{id, advancedOn, amount, note, voidedAt, voidReason}]` |

`Payslip` = `{month, userId, userName, role, payKind, noRate, workedMinutes, overtimeMinutes, gross, deductions, advances, carriedDebt,
net, paidAt, paidMethod, paidByName, lines: [{kind, label, shopId, shopName, quantity, unit, rate, amount}]}`.

| Lỗi | Khi nào |
|---|---|
| 409 `month_not_ended` | chốt tháng chưa kết thúc theo ngày kinh doanh |
| 409 `payroll_locked` | chốt tháng đã chốt; chốt / mở lại khi tháng sau đang chốt (`message` nêu đúng tháng) |
| 409 `payroll_not_locked` | mở lại / đánh dấu trả khi tháng chưa chốt |
| 409 `already_paid` | trả hai lần; mở lại khi đã có người được trả |
| 409 không `code` | bỏ đánh dấu phiếu chưa trả |
| 400 `reason_required` | thiếu lý do mở lại / bỏ đánh dấu |

`issues.kind`: `previous_month_open`, `open_attendance`, `unapproved_attendance`, `pending_leave` (`date` = ngày bắt đầu đơn), `no_rate`,
`carried_debt` (`amount` = nợ), `missing_left_on` (bị khoá mà hồ sơ chưa có ngày nghỉ việc: lương tháng đang tính tới hết tháng),
`payslip_skipped`. Không loại nào chặn chốt.

Nhật ký: `payroll.lock`, `payroll.reopen` (`targetType: payroll_run`, nhãn `MM/YYYY`); `payroll.pay`, `payroll.unpay` (`payslip`, nhãn
`<tên> · MM/YYYY`). Trường: `payslipCount`, `gross`, `deductions`, `advances`, `carriedDebt`, `net`, `reason`, `paidAt`, `paidMethod`.

### 9.3 Đồng thời
- Chốt / mở lại: `payroll_lock::hold_exclusive` là lệnh đầu tiên. Đọc bảng lương, đánh dấu / bỏ đánh dấu trả: `hold` (`FOR SHARE`),
  nên trả song song với mở lại chỉ một bên thắng (test `payroll_lock_reopen_and_pay_do_not_race`).
- Chấm công, ca, đơn nghỉ đọc bằng **một câu lệnh**: các bảng này sửa được cả khi đang chốt, đọc nhiều lệnh có thể thấy lượt chấm
  và ca ở hai thời điểm khác nhau.
- Cả cửa hàng tính bằng số truy vấn cố định, không theo số người; phiếu và dòng ghi bằng `UNNEST`.

### 9.4 T4 cần biết
- Hook: `usePayroll`, `usePayrollIssues`, `lockPayroll`, `reopenPayroll`, `markPayslipPaid`, `unmarkPayslipPaid`, `useMyPayslips`,
  `useMyPayslip`, `useMySalaryAdvances`. Bốn hàm ghi tự tải lại bảng lương, vấn đề, danh sách thưởng phạt / ứng. Thêm / huỷ thưởng
  phạt (`createPayAdjustment`…) **không** tự tải lại bảng lương: gọi `mutate` của `usePayroll`.
- `label` hiện nguyên văn; tên quán lấy từ `shopName`. Dòng `regular` có `rate = null` là dòng thông tin 0 đ: hiện giờ, đừng hiện "0 đ".
  `rate` chỉ để hiển thị (đ / giờ với `minute`, đã nhân hệ số với làm thêm).
- `net` ≥ 0 nên có thể khác tổng các dòng khi khấu trừ / ứng vượt lương.
- VietQR: STK từ `GET /api/employees` (`sensitive.bank*`, chỉ Chủ quán). CSV bảng công: `GET /api/shops/{id}/timesheet` từng quán.
- `payrollLocked` trên `Attendance` / `LeaveRequest` khai báo tuỳ chọn trong TS (dữ liệu mẫu của test cũ không có); backend luôn trả.
  Bảng công có cờ ở cấp ngoài cùng (`ShopTimesheet`, `MyTimesheet`).

### 9.5 Đã quyết (2026-12-23)
- **Phép năm nửa ngày của người theo giờ khi ca dài cả ngày: giữ theo giờ ca.** Duyệt đơn nửa ngày đánh dấu trọn ca (theo giờ bắt đầu),
  nên ca 08:00–16:00 xin nghỉ sáng được trả đủ 8 giờ phép dù chỉ trừ 0,5 ngày phép. Chấp nhận, đúng Q7; không giới hạn 4 giờ.

## 10. Bàn giao T3 (màn hình nhập liệu)
Chỉ frontend. **Không sửa** `types/api.ts`, `utils/axios.ts`, `api/tenant.ts`, backend.

### 10.1 File chính
- Route `/dashboard/payroll/rates` (Mức lương & phụ cấp), `/dashboard/payroll/advances` (Ứng lương); đường dẫn ở `paths.dashboard.payroll`.
- `sections/payroll/view/pay-rates-view.tsx` (danh sách người), `employee-pay-dialog.tsx` (mức lương + phụ cấp của một người),
  `allowance-types-tab.tsx` (danh mục), `view/salary-advances-view.tsx`.
- Thẻ "Lương" trong `sections/shop/store-settings.tsx` (`PayrollSettingsCard`), ở màn Quán / chi nhánh.
- Nhãn nhật ký `sections/audit/labels.ts`. `kind` của mức lương và đơn nghỉ trùng tên trường nên `auditFieldLabel` nhận thêm
  `action`. Nhãn `payroll.lock|reopen|pay|unpay` và các trường đi kèm đặt theo code T2 lúc **chưa commit**: T4 đối chiếu lại sau khi gộp.

### 10.2 Dùng lại cho T4
- `sections/payroll/components.tsx`: `PayrollOwnerPage` (khung + chặn vai trò, không gọi API khi bị chặn; không dùng cho "Phiếu lương
  của tôi"), `MonthStepper`, `PersonSelect`, `PayActionDialog` (xác nhận / nhập liệu, `withReason` cho mở lại kỳ, huỷ, bỏ đã trả; lỗi giữ
  trong hộp), `PayErrorAlert` (409 `payroll_locked`), `DateField`.
- `sections/payroll/utils.ts`: `formatPayRate`, `formatAllowance`, `isPayrollLocked`, `MAX_PAY_AMOUNT`, `missingRates`… Tiền: `formatMoney`
  (`reports/utils`), `MoneyField` (`checkout/components`; chỉ nhận số không âm, form thưởng / phạt cần thêm lựa chọn thưởng hay phạt).
- Menu: thêm "Bảng lương tháng" vào nhóm "Lương" (chỉ Chủ quán) trong `config-navigation.tsx`, có comment chỗ chèn. "Phiếu lương của tôi"
  cho mọi vai trò nên phải nằm ngoài khối `isOwner`.
- Thông báo tháng đã chốt mới chỉ nói "mở lại kỳ lương"; khi có Bảng lương tháng thì gắn liên kết sang đó.

### 10.3 Quyết định khi làm
- Cảnh báo "chưa có mức lương" bỏ qua Chủ quán và người đã khoá; trong bảng thì mọi người chưa có mức vẫn có nhãn.
- Dừng phụ cấp khi đã nhập sẵn mức sau ngày dừng: hộp thoại cảnh báo sẽ hưởng lại từ ngày đó, không tự xoá mức kia.
- API mức lương / phụ cấp không trả `locked`, nên nút thêm / xoá không khoá trước; bấm vào tháng đã chốt thì hiện 409 trong hộp thoại.
- Ghi ứng cho tháng khác tháng đang xem: lưu xong chuyển sang tháng đó.

### 10.4 Đã thử
Backend thật, DB `qlbh_test_payroll`, cửa hàng thử `t3pay8b9d` (owner / manager / nvan / binh / dao). Tháng đã chốt thử bằng một dòng
`payroll_runs` chèn tay (đã xoá), **chưa chạy qua API chốt của T2**: T4 thử lại sau khi gộp.

## 11. Bàn giao T4 (bảng lương, chốt, trả lương, phiếu lương)
Chỉ frontend. **Không sửa** backend, `types/api.ts`, `utils/axios.ts`, nhãn nhật ký (đã đối chiếu với mục 9.2 và xem trên màn Nhật ký: khớp).

### 11.1 File chính
- Route `/dashboard/payroll/monthly` (Bảng lương tháng, tháng nằm trên URL `?month=yyyy-mm`), `/dashboard/my-payslips` (Phiếu lương của tôi).
- `sections/payroll/run-utils.ts`: hàm thuần (khoá nút chốt / mở lại, 8 loại vấn đề và liên kết, gộp dòng phiếu, nội dung chuyển khoản, cột
  CSV), test ở `__tests__/run-utils.test.ts`.
- `view/payroll-month-view.tsx`, `run-dialogs.tsx` (chốt, mở lại, thưởng / phạt, trả lương, bỏ đã trả, xem phiếu), `payslip-detail.tsx`
  (dùng chung cho Chủ quán và nhân viên), `view/my-payslips-view.tsx`.
- `sections/payroll/components.tsx`: `PayrollLockedAlert` (dải cảnh báo ở Chấm công, Đơn nghỉ, Bảng công; không nêu số tiền),
  `MonthlyPayrollLink` (gắn trong lỗi 409 `payroll_locked` và ở Ứng lương).
- Dùng chung: `TransferQr` chuyển từ `payment-dialog.tsx` sang `checkout/components.tsx`; `CsvButton` nhận `label`.
- Mở sẵn bộ lọc từ liên kết: Chấm công `?tab=manage&from=&to=&shop=`, Đơn nghỉ `?tab=decide`, Ứng lương `?month=`.

### 11.2 Quyết định khi làm
- **Nội dung chuyển khoản là `Luong MM-YYYY <tên không dấu>`**, tối đa 25 ký tự: `sanitizePurpose` có sẵn bỏ dấu `/`, nên dùng `-` thay `/` của Q29.
- Mặc định mở tháng hiện tại (số dự tính). "Kiểm trước khi chốt" mở được lúc nào cũng được, chỉ nút Chốt bên trong bị khoá kèm lý do.
  Còn vấn đề thì phải tích "đã xem" mới chốt được.
- `paidAt` chỉ gửi khi người dùng đổi giờ; không đổi thì lấy giờ máy chủ. Thực lĩnh 0 đ hoặc thiếu / sai STK: không có mã QR, nêu lý do.
- Lương tháng / phụ cấp tháng làm không trọn tháng hiện "16 ngày · mức X đ / tháng" vì `rate` là mức của cả tháng, không phải đơn giá ngày.
- Thực lĩnh khác tổng các dòng (khấu trừ / ứng vượt lương) thì phiếu có câu giải thích.
- CSV bảng công: mỗi người một dòng ở mỗi quán; ngày nghỉ là của mọi quán nên lặp lại (ghi trong tên cột). Cột khấu trừ trong CSV là số dương.

### 11.3 Đã thử
Backend thật, DB `qlbh_test_payroll`, cửa hàng thử `t4payb250` (2 quán; owner / manager / nv.an / binh / chi / dung; `em` đã khoá), tháng 11/2026.
- Ví dụ mục 3 qua API: An 3.765.000 đ (k = 1,5), Bình 7.087.500 đ (k = 1,0), khớp plan.
- Trên giao diện: nháp → phạt rồi huỷ → kiểm → chốt → VietQR, đã trả → mở lại bị khoá → bỏ đã trả → mở lại → sửa công và mức lương của Chi → chốt lại
  (tổng thực lĩnh 16.071.250 → 16.335.250 đ). Tháng 10 bị khoá chốt vì tháng 11 đang chốt; tháng đang chạy bị khoá chốt.
- Nhân viên: xem phiếu và khoản ứng của mình, API bảng lương 403. Quản lý: bị chặn ở Bảng lương, thấy cảnh báo không kèm số tiền.
- Ghi ứng và xoá mức lương vào tháng đã chốt: 409, có liên kết sang Bảng lương tháng.
- Vấn đề `unapproved_attendance`, `missing_left_on`, `payslip_skipped` chỉ có unit test, chưa tạo được bằng dữ liệu thật.
