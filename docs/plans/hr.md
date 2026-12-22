# Plan: Giai đoạn 4a — Nhân sự (hồ sơ, lịch làm, chấm công, nghỉ)

Trạng thái: **đã duyệt** (mặc định Q1–Q33). Nhánh `feat/hr` (tách từ `main` @ `33ca05f`). Thuộc lộ trình [`fnb.md`](fnb.md).
Mức **Lớn**: migration mới, quyền, dữ liệu cá nhân nhạy cảm. Tiền (Giai đoạn 5) không làm ở đây: Giai đoạn 4 chỉ
**ghi nhận** công, muộn / sớm, vắng, nghỉ.

## 1. Quyết định (Q1–Q29 đã chốt theo mặc định)
| # | Quyết định |
|---|---|
| Q1 | 4a: hồ sơ, ca mẫu + xếp lịch, chấm công, đơn nghỉ. 4b: tự đăng ký / đổi / nhường ca, máy chấm công chung ở quầy (PIN), xin sửa công, thông báo |
| Q2 | Mỗi nhân viên là một tài khoản `users`; hồ sơ nhân sự bảng riêng 1–1. Nghỉ việc → khoá tài khoản, giữ hồ sơ |
| Q3 | Hồ sơ: ngày sinh, giới tính, địa chỉ, ngày vào / nghỉ việc, chức danh tự đặt, số CCCD, ngân hàng + STK + tên TK, liên hệ khẩn cấp, ghi chú. Không lưu ảnh CCCD |
| Q4 | CCCD, tài khoản ngân hàng: chỉ Chủ quán xem / sửa. Quản lý xem phần còn lại (nhân viên quán mình). Nhân viên xem hồ sơ mình, tự sửa SĐT, địa chỉ, liên hệ khẩn cấp |
| Q5 | Ca mẫu theo quán (giờ địa phương), được qua nửa đêm, tính vào ngày bắt đầu |
| Q6 | Quản lý xếp lịch tuần (ngày × ca × người), chép tuần trước, nhiều ca / ngày không chồng giờ, sửa giờ riêng một lần |
| Q7 | 4a chấm bằng điện thoại cá nhân đã đăng nhập |
| Q8 | So IP công cộng của quán; khác IP → **không chặn**, đánh dấu "ngoài quán". Không GPS |
| Q9 | Giờ vào khớp ca đã xếp gần nhất, sớm tối đa 60 phút; không khớp → "ngoài lịch", Quản lý duyệt mới tính |
| Q10 | Du di mặc định 5 phút; lưu phút muộn / sớm từng ca; phạt tiền ở Giai đoạn 5 |
| Q11 | Không tự đóng ca; lượt mở sang ngày sau có cờ "thiếu giờ ra", Quản lý sửa tay |
| Q12 | Quản lý+ thêm / sửa / huỷ lượt chấm, bắt buộc lý do, `audit_log` cũ → mới; không tự sửa công của mình (Chủ quán sửa) |
| Q13 | Đơn nghỉ: `annual` (phép năm), `unpaid`, `sick`; cả ngày / nửa ngày; phép năm mặc định 12, theo năm dương lịch, không cộng dồn; vượt phép → phần vượt thành không lương. Quản lý duyệt Nhân viên, Chủ quán duyệt Quản lý |
| Q14 | Đơn duyệt → ca trong khoảng nghỉ đánh dấu "nghỉ có đơn" (không xoá) |
| Q15 | Nhân viên xem lịch cả quán mình; chỉ xem công của mình |
| Q16 | Ai có tài khoản cũng có hồ sơ (kể cả Chủ quán, Quản lý); chỉ xếp ca ở quán được gán (Chủ quán: mọi quán) |
| Q17 | Làm nhiều quán: không chồng giờ kể cả khác quán |
| Q18 | Một cặp vào / ra mỗi ca; ca mẫu có số phút nghỉ giữa ca |
| Q19 | Công = từ max(giờ vào, đầu ca) đến min(giờ ra, cuối ca) − phút nghỉ; đến sớm không cộng |
| Q20 | Làm thêm sau ca chỉ tính khi Quản lý duyệt (chọn số phút) |
| Q21 | Ngoài lịch: Quản lý duyệt (được sửa giờ khi duyệt), công = giờ vào → giờ ra |
| Q22 | "Vắng" = ca đã kết thúc, không có lượt chấm, không có đơn nghỉ duyệt — tính khi đọc, không lưu |
| Q23 | Không vào khi đang có lượt mở; lượt mở > 16 giờ khoá nút ra (sửa tay); giờ lấy từ server |
| Q24 | Nửa ngày: sáng (ca bắt đầu < 12:00) / chiều (≥ 12:00), trừ 0,5 ngày |
| Q25 | Không chia phép theo tỷ lệ; Chủ quán sửa số phép từng người |
| Q26 | Nghỉ ốm không trừ phép năm; có lương hay không quyết ở Giai đoạn 5 |
| Q27 | Rút đơn khi chờ duyệt; huỷ đơn đã duyệt: người duyệt / Chủ quán, có lý do, ca trở lại. Không xin nghỉ ngày đã qua (trừ Quản lý tạo hộ) |
| Q28 | Cài đặt cửa hàng: du di (5), chấm sớm tối đa (60), phép mặc định (12). IP theo quán |
| Q29 | Menu "Nhân sự": Nhân viên, Lịch làm, Chấm công, Đơn nghỉ, Bảng công tháng. Xuất Excel ở Giai đoạn 5 |

## 2. Dữ liệu (migration `20261223000000_hr.sql`, chỉ T1 tạo)
Mọi bảng mới: `tenant_id NOT NULL`, `ENABLE` + `FORCE ROW LEVEL SECURITY`, policy `tenant_isolation`, `UNIQUE (tenant_id, id)`,
khoá ngoại theo cặp `(tenant_id, …)`, `created_at` / `updated_at`. Giờ lưu `TIMESTAMPTZ` (UTC); giờ ca mẫu là `TIME` địa phương.

| Bảng / cột | Nội dung chính | Ràng buộc |
|---|---|---|
| `tenants` + cột | `late_grace_minutes` (5), `early_checkin_minutes` (60), `default_leave_days` NUMERIC(4,1) (12) | CHECK khoảng hợp lệ |
| `shops` + cột | `allowed_ips` TEXT[] (IP công cộng của quán, tối đa 5) | rỗng = không kiểm |
| `employee_profiles` | `user_id`, `birth_date`, `gender`, `address`, `hired_on`, `left_on`, `job_title`, `id_number`, `bank_bin`, `bank_account_no`, `bank_account_name`, `emergency_name`, `emergency_phone`, `note` | khoá chính `(tenant_id, user_id)` |
| `leave_allowances` | `user_id`, `year`, `days` NUMERIC(4,1) | khoá chính `(tenant_id, user_id, year)`; chưa có dòng = `default_leave_days` |
| `shift_templates` | `shop_id`, `name`, `start_time`, `end_time` (TIME; end ≤ start = qua đêm), `break_minutes`, `sort_order`, `active` | tên duy nhất trong quán |
| `shifts` | `shop_id`, `user_id`, `work_date`, `starts_at`, `ends_at`, `break_minutes`, `template_id` NULL, `name` (bản chụp), `leave_request_id` NULL (Q14), `created_by` | `ends_at > starts_at`, ≤ 24 giờ; chồng giờ cùng người kiểm ở app (khoá dòng `users` khi ghi) |
| `attendances` | `shop_id`, `user_id`, `shift_id` NULL, `check_in_at`, `check_out_at`, `check_in_ip`, `check_out_ip`, `off_site` (Q8), `unscheduled` (Q9), `approved_by/at` (ngoài lịch), `overtime_minutes` (Q20), `late_minutes`, `early_minutes`, `worked_minutes` (Q19, tính lại mỗi lần sửa), `voided_by/at`, `void_reason`, `edited` | một lượt mở / người (chỉ mục duy nhất một phần `WHERE check_out_at IS NULL AND voided_at IS NULL`); một lượt hợp lệ / ca |
| `leave_requests` | `user_id`, `kind` (`annual`/`unpaid`/`sick`), `start_date`, `end_date`, `half` (`am`/`pm`/NULL), `days`, `annual_days`, `unpaid_days` (Q13 tách phần vượt), `reason`, `status` (`pending`/`approved`/`rejected`/`withdrawn`/`cancelled`), `decided_by/at`, `decision_note`, `created_by` | `half` chỉ khi một ngày |

IP người gọi dùng lại cách lấy IP của `throttle` (`ConnectInfo` / `TrustForwardedFor`).

## 3. Tính công (`src/timesheet.rs`, hàm thuần, unit test)
- Khớp ca khi vào: ca của người đó có `starts_at − early_checkin_minutes ≤ bây giờ < ends_at`, chưa có lượt hợp lệ, gần nhất.
- `late = max(0, vào − đầu ca − du di)`, `early = max(0, cuối ca − ra − du di)` (tính 0 nếu trong du di, đúng số phút nếu vượt).
- `worked = max(0, min(ra, cuối ca) − max(vào, đầu ca) − break) + overtime_minutes đã duyệt`; ngoài lịch đã duyệt:
  `ra − vào`. Chưa duyệt ngoài lịch: 0.
- Bảng công tháng: Σ worked, Σ late / early, số ca vắng (Q22), ngày phép đã dùng / còn lại theo năm, ngày không lương, ốm.

## 4. API (tóm tắt — T1 / T2 chi tiết hoá, ghi vào cuối plan)
| Nhóm | Đường dẫn | Quyền |
|---|---|---|
| Hồ sơ | `GET /api/employees`, `GET/PATCH /api/employees/{userId}`, `PATCH /api/me/profile` | Q4 (lọc trường nhạy cảm ở server) |
| Phép năm | `PUT /api/employees/{userId}/leave-allowance/{year}` | Owner |
| Cài đặt | `PATCH /api/tenant` (thêm 3 trường), `PATCH /api/shops/{id}` (`allowedIps`) | Owner / Manage |
| Ca mẫu | `GET/POST /api/shops/{id}/shift-templates`, `PATCH /api/shift-templates/{id}` | xem: Work; sửa: Manage |
| Lịch | `GET /api/shops/{id}/shifts?from&to`, `POST /api/shops/{id}/shifts`, `PATCH/DELETE /api/shifts/{id}`, `POST /api/shops/{id}/shifts/copy-week` | xem: Work; sửa: Manage |
| Chấm công | `GET /api/attendance/me` (trạng thái + ca sắp tới), `POST /api/attendance/check-in` `{shopId}`, `POST /api/attendance/check-out` | chính mình |
| Quản lý công | `GET /api/shops/{id}/attendances?from&to`, `POST` (thêm tay), `PATCH /api/attendances/{id}` (sửa / duyệt ngoài lịch / làm thêm), `POST /api/attendances/{id}/void` | Manage, Q12 |
| Đơn nghỉ | `GET/POST /api/leave-requests`, `POST /api/leave-requests/{id}/{approve,reject,withdraw,cancel}` | Q13, Q27 |
| Bảng công | `GET /api/shops/{id}/timesheet?month=yyyy-mm`, `GET /api/me/timesheet?month=` | Manage / chính mình |

Nhật ký: `employee.update` (không ghi giá trị CCCD / STK, chỉ ghi "đã đổi"), `shift.*`, `attendance.edit|void|approve`,
`leave.approve|reject|cancel`, `leave_allowance.update`.

## 5. Màn hình (menu "Nhân sự", dùng được trên điện thoại)
Nhân viên (danh sách + hồ sơ, ẩn trường theo Q4) · Lịch làm (lưới tuần theo quán, ca mẫu, chép tuần, ô nghỉ tô màu) ·
Chấm công (nhân viên: nút lớn Vào / Ra + ca hôm nay; Quản lý: bảng lượt chấm, cờ muộn / ngoài quán / ngoài lịch /
thiếu giờ ra, sửa / duyệt) · Đơn nghỉ (của tôi + cần duyệt) · Bảng công tháng. Cài đặt: thêm vào màn cài đặt cửa hàng / quán.

## 6. Kiểm
- Unit test `timesheet.rs`: khớp ca, muộn / sớm với du di, qua đêm, làm thêm, ngoài lịch, nửa ngày, vượt phép.
- Test tích hợp: cách ly tenant từng bảng mới; Q4 (Quản lý không thấy CCCD / STK, Nhân viên không đọc hồ sơ người
  khác); chồng giờ kể cả khác quán; một lượt mở / người (kể cả hai request song song); Quản lý không sửa công của mình;
  duyệt nghỉ đánh dấu ca, huỷ trả lại; phép vượt tách không lương; bảng công đúng.
- Migration trên DB trống **và** DB có dữ liệu Giai đoạn 3a. Đủ bộ kiểm CLAUDE.md mục 6.

## 7. Việc con (mỗi việc một phiên, worktree riêng)
| # | Việc | Phụ thuộc |
|---|---|---|
| T1 | Backend nền: migration (toàn bộ mục 2), hồ sơ + phép năm, cài đặt, ca mẫu, xếp lịch | — |
| T2 | Backend công + nghỉ: `timesheet.rs`, chấm công, quản lý công, đơn nghỉ, bảng công | T1 |
| T3 | Frontend: Nhân viên, Lịch làm, cài đặt | T1 |
| T4 | Frontend: Chấm công, Đơn nghỉ, Bảng công tháng | T2 |

T1 → (T2 ∥ T3) → T4. Chỉ T1 tạo migration.

## 8. Câu hỏi còn lại (mặc định ở ➡️)
30. **Chồng giờ** kiểm ở app (khoá dòng `users` khi ghi ca), không dùng ràng buộc `EXCLUDE` (cần extension `btree_gist`,
    role app không tạo được)? ➡️ **Đồng ý**.
31. **Ca đã có lượt chấm** thì không xoá, chỉ sửa giờ (công tính lại)? ➡️ **Đồng ý**.
32. **Nhiều IP mỗi quán** (tối đa 5, cho quán có 2 đường mạng)? ➡️ **Đồng ý**.
33. **Chia việc** T1 → (T2 ∥ T3) → T4 như mục 7? ➡️ **Đồng ý**.

## 9. Chi tiết T1 đã làm (quyết định tự đưa ra, cho T2 / T3 dựa vào)
- **Migration** `20261223000000_hr.sql`: đủ mục 2 (3 cột `tenants`, `shops.allowed_ips`, 6 bảng), RLS ENABLE + FORCE +
  `tenant_isolation`, khoá duy nhất / khoá ngoại kèm `tenant_id`. Không bổ sung dữ liệu cũ: chưa có dòng hồ sơ = mọi
  trường trống (app upsert). Đã chạy trên `qlbh_test` (có dữ liệu Giai đoạn 3a) và trên schema trống tạm (chạy đủ 7
  migration từ đầu trong transaction rồi rollback — role `qlbh` không có CREATEDB).
- **Đường dẫn lịch làm đổi so với mục 4**: `GET /api/shops/{id}/shifts` **đã là** danh sách ca thu ngân, nên lịch làm
  dùng `/api/shops/{id}/work-shifts` (`GET ?from&to`, `POST`), `/api/shops/{id}/work-shifts/copy-week`,
  `PATCH/DELETE /api/work-shifts/{id}`. Bảng vẫn tên `shifts`.
- **Ràng buộc DB T2 phải theo**:
  - `attendances`: `unscheduled = (shift_id IS NULL)` (ngoài lịch ⇔ không gắn ca); `approved_by/at` đi cặp và chỉ khi
    `unscheduled`; `voided_by/at/void_reason` đủ cả ba hoặc không; `check_out_at > check_in_at`; thêm cột
    **`created_by` NOT NULL** (chính người chấm, hoặc Quản lý thêm tay). FK `(tenant_id, shop_id, user_id, shift_id)`
    → `shifts`: lượt chỉ gắn ca **cùng quán, cùng người**, và ca có lượt (kể cả đã huỷ) không xoá / đổi người được.
    Chỉ mục duy nhất một phần: `ux_attendances_open (tenant_id, user_id) WHERE check_out_at IS NULL AND voided_at IS
    NULL` (bắt lỗi trùng → 409), `ux_attendances_shift (tenant_id, shift_id) WHERE shift_id IS NOT NULL AND voided_at IS
    NULL`. `overtime_minutes` 0–1440; `check_in_ip` / `check_out_ip` ≤ 45 ký tự.
  - `leave_requests`: `half` chỉ khi một ngày; `days` > 0, bước 0,5; `annual`: `annual_days + unpaid_days = days`,
    `unpaid`: `unpaid_days = days`, `sick`: cả hai = 0. `decided_by/at` NULL ⇔ `pending` (rút / duyệt / từ chối / huỷ
    đều ghi người + giờ làm gần nhất — người duyệt cũ còn trong nhật ký); `cancelled` bắt buộc `decision_note`.
  - `shifts.leave_request_id`: FK `(tenant_id, user_id, leave_request_id)` → đơn của **chính người đó**. Lịch T1 chặn
    đổi người của ca đang đánh dấu nghỉ. NUMERIC đọc / ghi qua `::float8` (sqlx không bật kiểu decimal).
  - Sửa giờ ca (`PATCH /work-shifts/{id}`) **chưa** tính lại `late/early/worked_minutes` của lượt chấm gắn ca (T1 chưa có
    `timesheet.rs`): T2 cần gọi tính lại trong `work_shifts::update_shift` khi ca `hasAttendance`.
- **Quyền hồ sơ (Q4)**: trường nhạy cảm (`idNumber`, `bankBin`, `bankAccountNo`, `bankAccountName`) gom trong
  `sensitive`, **chỉ Chủ quán** nhận được (kể cả Nhân viên xem hồ sơ chính mình cũng `null` — đọc sát Q4).
  `GET /api/employees`: Chủ quán mọi tài khoản; Quản lý chính mình + người có chung ít nhất một quán được gán (không thấy
  Chủ quán); Nhân viên chỉ mình. Không được xem → 404. `PATCH /api/employees/{id}` chỉ Chủ quán (Quản lý chỉ xem).
  `PATCH /api/me/profile` `{phone, address, emergencyName, emergencyPhone}` (SĐT ghi vào `users.phone`); trường khác
  gửi kèm bị bỏ qua. Quy ước PATCH: thiếu / `null` giữ nguyên, chuỗi rỗng xoá. Kiểm: CCCD 12 số (CMND 9), BIN 6 số,
  STK 4–19, cần cả BIN + STK, ngày nghỉ việc ≥ ngày vào, giới tính `male|female|other`, ghi chú ≤ 500.
- **Phép năm**: `PUT /api/employees/{userId}/leave-allowance/{year}` `{days: number | null}` (0–366, bước 0,5; `null` xoá
  số riêng). Trả `{userId, year, days, custom}`. Chi tiết hồ sơ có `leaveAllowance` của năm hiện tại (múi giờ cửa hàng).
- **Cài đặt**: `PATCH /api/tenant` thêm `lateGraceMinutes` (0–60), `earlyCheckinMinutes` (0–240), `defaultLeaveDays`
  (0–60, bước 0,5), vẫn chỉ Chủ quán; `Tenant` (cả `/auth/me`) có 3 trường này. `PATCH /api/shops/{id}` thêm
  `allowedIps` (thay cả danh sách, ≤ 5, IPv4 / IPv6, chuẩn hoá + bỏ trùng), vẫn **chỉ Chủ quán** như các trường quán khác.
- **Ca mẫu**: `name` ≤ 50 (duy nhất trong quán, không phân biệt hoa thường → 409), `startTime` / `endTime` `HH:MM`,
  **bằng nhau bị chặn** (không có ca 24 giờ), `breakMinutes` 0–240 và ngắn hơn ca. Không xoá, chỉ `active: false`.
- **Lịch**: xem `ShopAccess::Work` (Nhân viên thấy cả quán, Q15), khoảng ngày bắt buộc, ≤ 62 ngày. Xếp ca:
  `{userId, workDate, templateId?}` lấy giờ / nghỉ / tên ca mẫu (đang dùng, cùng quán), hoặc `startTime` + `endTime`
  (+ `breakMinutes`, `name`). Người không gán quán (Chủ quán: mọi quán) / đã khoá → 400; trùng giờ cùng người mọi quán
  → 409 (khoá dòng `users` trước khi kiểm; có test hai request song song). PATCH đổi được người, ngày, giờ, nghỉ, tên
  (giữ `templateId`); ca có lượt chấm (kể cả đã huỷ) → chỉ giờ (đổi người / ngày 409, xoá 409).
  **Chép tuần** `{fromWeek, toWeek}` (đều là thứ Hai, khác nhau): chép cùng người, cùng giờ địa phương, không chép đánh
  dấu nghỉ; ca không xếp được (trùng giờ, không còn gán quán, đã khoá) bỏ qua, trả `{created, skipped[{userId,
  userName, workDate, name, reason}]}`.
- **Nhật ký**: `employee.update` (`targetType = employee`; trường nhạy cảm chỉ `"đã đổi"`), `leave_allowance.update`
  (`changes.days`/`custom`, nhãn "Tên · năm"), `shift_template.create|update`, `shift.create|update|delete`
  (nhãn "Tên · ngày · ca"), `shift.copy_week` (`targetType = shop`, `fromWeek`, `toWeek`, `created`, `skipped`),
  `tenant.update_settings` / `shop.update` như cũ. Chưa thêm nhãn tiếng Việt ở `sections/audit/labels.ts` (T3).
- **Frontend cho T3** (chưa có màn hình): kiểu `Gender` (+ `GENDER_LABELS`), `Employee`, `EmployeeSensitive`,
  `EmployeeDetail`, `LeaveAllowance`, `ShiftTemplate`, `WorkShift`, `SkippedShift`, `CopyWeekResult`; `Tenant` +3 trường,
  `Shop.allowedIps`. `endpoints.employees.{list, details, leaveAllowance}`, `endpoints.me.profile`,
  `endpoints.shiftTemplates.{list, details}`, `endpoints.workShifts.{list, details, copyWeek}`. Hook / hàm:
  `useEmployees`, `useEmployee(id)`, `updateEmployee`, `updateMyProfile`, `setLeaveAllowance`, `useShiftTemplates(shopId)`,
  `createShiftTemplate`, `updateShiftTemplate`, `useWorkShifts(shopId, {from, to} | null)`, `createWorkShift`,
  `updateWorkShift`, `deleteWorkShift`, `copyWorkWeek`; `updateTenantSettings` nhận `Partial<TenantSettingsInput>`,
  `ShopInput.allowedIps?`.
- Test tích hợp mới: `hr_tables_are_isolated`, `employee_profiles_hide_sensitive_fields`,
  `work_shifts_templates_overlap_and_copy_week`; helper `me_id`, `seed_attendance`, `new_work_shift`.

## 10. Chi tiết T3 đã làm (frontend Nhân viên, Lịch làm, cài đặt)
- **Menu "Nhân sự"** (mọi vai trò): Nhân viên `/dashboard/hr/employees`, Lịch làm `/dashboard/hr/schedule`
  (`paths.dashboard.hr.*`). Chỗ chèn Chấm công / Đơn nghỉ / Bảng công đánh dấu bằng comment trong
  `config-navigation.tsx` — T4 thêm path + mục khi có màn (không để link chết).
- **Nhân viên** (`sections/hr/view/employee-list-view.tsx`, `employee-dialog.tsx`): danh sách theo những gì server trả
  (Q4), tìm tên / chức danh / SĐT, ẩn người đã khoá. Hồ sơ: Chủ quán sửa mọi trường kể cả CCCD / ngân hàng, chỉ gửi
  trường đã đổi (không gửi lại CCCD / STK khi không sửa); SĐT của chính Chủ quán sửa qua `PATCH /api/me/profile`, SĐT
  người khác vẫn ở màn Người dùng. Quản lý chỉ xem. Người xem hồ sơ mình (Quản lý / Nhân viên) tự sửa SĐT, địa chỉ,
  liên hệ khẩn cấp. Phép năm (Chủ quán): chọn năm (năm trước / nay / sau), đặt số riêng hoặc "Về mặc định". Hồ sơ chỉ
  trả phép **năm hiện tại** — năm khác chỉ hiện sau khi đặt (backend chưa có API đọc phép năm khác; T4 / Giai đoạn 5
  có thể thêm nếu cần).
- **Lịch làm** (`view/schedule-view.tsx`, `schedule-dialogs.tsx`): lưới tuần (thứ Hai → CN, ngày theo múi giờ cửa
  hàng), hàng = người xếp được vào quán (chưa khoá, gán quán hoặc Chủ quán) + người đã có ca trong tuần; cột hôm nay
  tô nền; tổng giờ dự kiến mỗi người (trừ nghỉ, bỏ ca nghỉ có đơn). Khổ < md: chọn ngày + danh sách theo ngày.
  Ca nghỉ có đơn nền cam, gạch giờ; ca đã chấm công có dấu tích, hộp sửa khoá người / ngày, không có nút xoá.
  Xếp ca từ ca mẫu (chỉ gửi `templateId`) hoặc giờ tự đặt; sửa chỉ gửi trường đổi; xoá bấm hai lần. Lỗi backend
  (trùng giờ kể cả quán khác, ca đã chấm công…) hiện ngay trong hộp. Chép tuần trước → tuần đang xem, hiện bảng ca bỏ
  qua kèm lý do. Ca mẫu: mọi người xem, Quản lý+ thêm / sửa / ngừng. Nhân viên chỉ xem cả lịch quán (Q15); vì
  Nhân viên chỉ đọc được hồ sơ mình, hàng của người khác lấy tên từ ca.
- **Cài đặt**: thẻ "Nhân sự" trong Cài đặt cửa hàng (du di 0–60, chấm sớm 0–240, phép mặc định 0–60 bước 0,5).
  `allowedIps` trong hộp sửa / thêm quán (mỗi dòng một IP, ≤ 5, kiểm IPv4 / IPv6, bỏ trùng). **Không có nút "lấy IP
  hiện tại"**: backend chưa có API trả IP người gọi, và không gọi dịch vụ ngoài — Chủ quán nhập tay. Nếu muốn có nút,
  cần thêm ví dụ `GET /api/me/ip` (dùng lại cách lấy IP của `throttle`).
- **Nhật ký**: nhãn `employee.update`, `leave_allowance.update`, `shift_template.*`, `shift.*` (kể cả `copy_week`),
  loại đối tượng `employee` / `shift_template` / `shift`, tên trường hồ sơ / ca / cài đặt.
- Hàm thuần + test: `sections/hr/utils.ts` (tuần, hôm nay theo múi giờ, giờ qua đêm, lưới tuần, kiểm hồ sơ / ca mẫu /
  IP / số ngày phép, lấy trường đã đổi). Không sửa `types/api.ts`, `utils/axios.ts`, `api/tenant.ts`.
- Đã chạy với backend thật (T1, DB dev, cửa hàng thử `t3ns9820`): hồ sơ + CCCD / STK + phép năm (Chủ quán), tự sửa
  liên hệ (Nhân viên, khổ 390 px), Quản lý không nhận `sensitive`, ca mẫu qua đêm, xếp ca, lỗi trùng giờ hiện trong hộp,
  sửa / xoá ca, chép tuần có ca bỏ qua (trùng giờ ở quán khác), cài đặt nhân sự, IP quán, nhật ký. **Chưa thử với dữ liệu
  thật**: ô "nghỉ có đơn" và ca "đã chấm công" (cần đơn nghỉ / lượt chấm của T2) — T4 kiểm lại khi có API.
