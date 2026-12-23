import type { AuditChange } from 'src/types/api';

// ----------------------------------------------------------------------
// Nhãn tiếng Việt cho Nhật ký. Hành động lạ (thêm sau này) hiện nguyên mã.

export const AUDIT_ACTIONS: Record<string, string> = {
  'user.create': 'Tạo tài khoản',
  'user.update': 'Sửa tài khoản',
  'user.reset_password': 'Đặt lại mật khẩu',
  'shop.create': 'Tạo quán',
  'shop.update': 'Sửa quán',
  'auth.login': 'Đăng nhập',
  'auth.login_failed': 'Đăng nhập thất bại',
  'login.throttled': 'Tạm chặn đăng nhập (sai quá nhiều lần)',
  'auth.change_password': 'Đổi mật khẩu',
  'tenant.create': 'Tạo cửa hàng',
  'tenant.update': 'Sửa cửa hàng',
  'tenant.update_settings': 'Sửa cài đặt cửa hàng',
  'station.create': 'Tạo trạm',
  'station.update': 'Sửa trạm',
  'platform.view_users': 'Hỗ trợ: xem danh sách tài khoản',
  'menu_category.create': 'Tạo danh mục',
  'menu_category.update': 'Sửa danh mục',
  'menu_item.create': 'Tạo món',
  'menu_item.update': 'Sửa món',
  'option_group.create': 'Tạo nhóm tuỳ chọn',
  'option_group.update': 'Sửa nhóm tuỳ chọn',
  'menu.reorder': 'Sắp xếp thực đơn',
  'shop_item.update': 'Bật / tắt / hết món ở quán',
  'area.create': 'Tạo khu vực',
  'area.update': 'Sửa khu vực',
  'table.create': 'Tạo bàn',
  'table.update': 'Sửa bàn',
  'table.reorder': 'Sắp xếp bàn',
  'order.merge': 'Gộp bàn',
  'order.split': 'Tách / chuyển món',
  'order.split_pay': 'Trả riêng một phần',
  'order.return': 'Trả lại món',
  'employee.update': 'Sửa hồ sơ nhân viên',
  'leave_allowance.update': 'Sửa phép năm',
  'shift_template.create': 'Tạo ca mẫu',
  'shift_template.update': 'Sửa ca mẫu',
  'shift.create': 'Xếp ca',
  'shift.update': 'Sửa ca làm',
  'shift.delete': 'Xoá ca làm',
  'shift.copy_week': 'Chép lịch tuần',
  'attendance.create': 'Thêm tay lượt chấm công',
  'attendance.edit': 'Sửa lượt chấm công',
  'attendance.approve': 'Duyệt lượt ngoài lịch',
  'attendance.void': 'Huỷ lượt chấm công',
  'leave.approve': 'Duyệt đơn nghỉ',
  'leave.reject': 'Từ chối đơn nghỉ',
  'leave.cancel': 'Huỷ đơn nghỉ đã duyệt',
  'pay_rate.create': 'Thêm mức lương',
  'pay_rate.delete': 'Xoá mức lương',
  'allowance_type.create': 'Tạo loại phụ cấp',
  'allowance_type.update': 'Sửa loại phụ cấp',
  'allowance.create': 'Gán / đổi / dừng phụ cấp',
  'allowance.delete': 'Xoá dòng phụ cấp',
  'pay_adjustment.create': 'Thêm thưởng / phạt',
  'pay_adjustment.void': 'Huỷ thưởng / phạt',
  'advance.create': 'Ghi ứng lương',
  'advance.void': 'Huỷ khoản ứng lương',
  'payroll.lock': 'Chốt lương tháng',
  'payroll.reopen': 'Mở lại kỳ lương',
  'payroll.pay': 'Đánh dấu đã trả lương',
  'payroll.unpay': 'Bỏ đánh dấu đã trả lương',
};

/** Nguồn khác `web`: ghi chú dưới tên người làm. */
export const AUDIT_SOURCES: Record<string, string> = {
  platform: 'nhà cung cấp phần mềm',
};

export const AUDIT_TARGET_TYPES: Record<string, string> = {
  user: 'Tài khoản',
  shop: 'Quán',
  tenant: 'Cửa hàng',
  menu_category: 'Danh mục',
  menu_item: 'Món',
  option_group: 'Nhóm tuỳ chọn',
  menu: 'Thực đơn',
  shop_item: 'Món ở quán',
  area: 'Khu vực',
  table: 'Bàn',
  station: 'Trạm',
  order: 'Đơn hàng',
  employee: 'Nhân viên',
  shift_template: 'Ca mẫu',
  shift: 'Ca làm',
  attendance: 'Lượt chấm công',
  leave_request: 'Đơn nghỉ',
  pay_rate: 'Mức lương',
  allowance_type: 'Loại phụ cấp',
  employee_allowance: 'Phụ cấp nhân viên',
  pay_adjustment: 'Thưởng / phạt',
  salary_advance: 'Ứng lương',
  payroll_run: 'Kỳ lương',
  payslip: 'Phiếu lương',
};

const LOGIN_FAILED_REASONS: Record<string, string> = {
  unknown_user: 'tên đăng nhập không tồn tại',
  wrong_password: 'sai mật khẩu',
  disabled: 'tài khoản bị khoá',
  tenant_inactive: 'cửa hàng tạm khoá / hết hạn',
};

/** Phạm vi bị chặn của `login.throttled` (xem backend `throttle.rs`), chặn 15 phút. */
const THROTTLE_SCOPES: Record<string, string> = {
  acct_ip: 'tài khoản này từ một máy',
  ip: 'mọi đăng nhập từ một máy',
  acct: 'tài khoản này từ mọi máy',
};

/** Tên trường trong `changes` (camelCase từ API) → tiếng Việt. */
const FIELD_LABELS: Record<string, string> = {
  displayName: 'Họ tên',
  username: 'Tên đăng nhập',
  email: 'Email',
  phone: 'Điện thoại',
  role: 'Vai trò',
  shopIds: 'Quán',
  disabledAt: 'Khoá lúc',
  mustChangePassword: 'Chờ đổi mật khẩu',
  name: 'Tên',
  address: 'Địa chỉ',
  status: 'Trạng thái',
  expiresAt: 'Hạn dùng',
  plan: 'Gói',
  reason: 'Lý do',
  active: 'Đang dùng',
  categoryId: 'Danh mục',
  description: 'Mô tả',
  variants: 'Size · giá',
  optionGroupIds: 'Nhóm tuỳ chọn',
  options: 'Tuỳ chọn',
  minSelect: 'Chọn tối thiểu',
  maxSelect: 'Chọn tối đa',
  disabled: 'Tắt ở quán',
  soldOut: 'Hết hôm nay',
  areaId: 'Khu vực',
  seats: 'Số ghế',
  code: 'Mã',
  receiptFooter: 'Lời chào cuối hoá đơn',
  bankBin: 'Mã ngân hàng (BIN)',
  bankAccountNo: 'Số tài khoản',
  bankAccountName: 'Chủ tài khoản',
  serviceMode: 'Chế độ phục vụ',
  stationId: 'Trạm',
  dayStartHour: 'Mốc đổi ngày (giờ)',
  lateGraceMinutes: 'Du di muộn / sớm (phút)',
  earlyCheckinMinutes: 'Chấm vào sớm tối đa (phút)',
  defaultLeaveDays: 'Phép năm mặc định (ngày)',
  allowedIps: 'IP của quán',
  birthDate: 'Ngày sinh',
  gender: 'Giới tính',
  hiredOn: 'Ngày vào làm',
  leftOn: 'Ngày nghỉ việc',
  jobTitle: 'Chức danh',
  idNumber: 'Số CCCD',
  emergencyName: 'Người liên hệ khẩn cấp',
  emergencyPhone: 'SĐT khẩn cấp',
  note: 'Ghi chú',
  year: 'Năm',
  days: 'Số ngày',
  custom: 'Số riêng',
  startTime: 'Giờ vào',
  endTime: 'Giờ ra',
  breakMinutes: 'Nghỉ giữa ca (phút)',
  sortOrder: 'Thứ tự',
  userId: 'Nhân viên',
  userName: 'Tên nhân viên',
  workDate: 'Ngày làm',
  templateId: 'Ca mẫu',
  leaveRequestId: 'Đơn nghỉ',
  fromWeek: 'Từ tuần',
  toWeek: 'Sang tuần',
  created: 'Số ca đã chép',
  skipped: 'Số ca bỏ qua',
  shiftId: 'Ca',
  checkInAt: 'Giờ vào',
  checkOutAt: 'Giờ ra',
  checkInIp: 'IP lúc vào',
  checkOutIp: 'IP lúc ra',
  offSite: 'Ngoài quán',
  unscheduled: 'Ngoài lịch',
  approvedBy: 'Người duyệt',
  approvedAt: 'Duyệt lúc',
  overtimeMinutes: 'Làm thêm (phút)',
  lateMinutes: 'Muộn (phút)',
  earlyMinutes: 'Về sớm (phút)',
  workedMinutes: 'Công (phút)',
  voidedBy: 'Người huỷ',
  voidedAt: 'Huỷ lúc',
  voidReason: 'Lý do huỷ',
  edited: 'Đã sửa tay',
  createdBy: 'Người tạo',
  createdAt: 'Tạo lúc',
  kind: 'Loại nghỉ',
  startDate: 'Từ ngày',
  endDate: 'Đến ngày',
  half: 'Buổi',
  annualDays: 'Ngày phép năm',
  unpaidDays: 'Ngày không lương',
  decidedBy: 'Người quyết định',
  decisionNote: 'Ghi chú duyệt / huỷ',
  markedShifts: 'Số ca đánh dấu nghỉ',
  freedShifts: 'Số ca trả lại',
  standardWorkdays: 'Công chuẩn (ngày / tháng)',
  overtimeMultiplier: 'Hệ số làm thêm',
  latePenaltyAmount: 'Phạt muộn / sớm (đ / lần)',
  absencePenaltyAmount: 'Phạt vắng (đ / ca)',
  amount: 'Số tiền (đ)',
  effectiveFrom: 'Áp dụng từ',
  basis: 'Cách tính',
  typeName: 'Phụ cấp',
  month: 'Tháng',
  advancedOn: 'Ngày ứng',
  payslipCount: 'Số phiếu',
  gross: 'Tổng thu nhập (đ)',
  deductions: 'Khấu trừ (đ)',
  advances: 'Ứng (đ)',
  carriedDebt: 'Ứng còn nợ (đ)',
  net: 'Thực lĩnh (đ)',
  paidAt: 'Trả lúc',
  paidMethod: 'Cách trả',
  fromCode: 'Từ đơn',
  toCode: 'Sang đơn',
  fromTable: 'Từ bàn',
  toTable: 'Sang bàn',
  items: 'Món',
  total: 'Tổng đơn (đ)',
  restock: 'Cộng lại kho',
  refunds: 'Khoản hoàn',
  lineRefunds: 'Tiền hoàn từng món',
};

/** Trường trùng tên nhưng khác nghĩa theo hành động: hành động → trường → nhãn. */
const ACTION_FIELD_LABELS: Record<string, Record<string, string>> = {
  'pay_rate.create': { kind: 'Cách tính lương' },
  'pay_rate.delete': { kind: 'Cách tính lương' },
};

export const auditActionLabel = (action: string) => AUDIT_ACTIONS[action] ?? action;

export const auditFieldLabel = (key: string, action = '') =>
  ACTION_FIELD_LABELS[action]?.[key] ?? FIELD_LABELS[key] ?? key;

/** Giá trị gọn trên một dòng: chuỗi giữ nguyên, null là "—", mảng / object dạng JSON, cắt bớt khi dài. */
export function formatAuditValue(value: unknown, max = 60): string {
  if (value === null || value === undefined || value === '') return '—';
  const text = typeof value === 'string' ? value : JSON.stringify(value);
  return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}

/** Tóm tắt `changes` cho một dòng bảng, ví dụ "Họ tên: a → b; Vai trò: Staff → Manager". */
export function summarizeAuditChanges(
  action: string,
  changes: Record<string, AuditChange>
): string {
  if (action === 'auth.login_failed') {
    const reason = String(changes.reason ?? '');
    return LOGIN_FAILED_REASONS[reason] ?? reason;
  }
  if (action === 'login.throttled') {
    const scope = String(changes.scope ?? '');
    const text = THROTTLE_SCOPES[scope] ?? scope;
    return changes.ip ? `${text} (IP ${String(changes.ip)})` : text;
  }
  // `lineRefunds` (id dòng + tiền hoàn) chỉ để báo cáo Thất thoát đọc lại.
  const keys = Object.keys(changes).filter((key) => key !== 'lineRefunds');
  if (!keys.length) return '';
  return keys
    .map((key) => {
      const c = changes[key];
      const label = auditFieldLabel(key, action);
      // `reason` (hỗ trợ của nền tảng) là chuỗi trơn, không có from / to.
      if (typeof c !== 'object' || c === null) return `${label}: ${formatAuditValue(c)}`;
      if (!('from' in c)) return `${label}: ${formatAuditValue(c.to)}`;
      if (!('to' in c)) return `${label}: ${formatAuditValue(c.from)}`;
      return `${label}: ${formatAuditValue(c.from)} → ${formatAuditValue(c.to)}`;
    })
    .join('; ');
}
