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
  'auth.change_password': 'Đổi mật khẩu',
  'tenant.create': 'Tạo cửa hàng',
  'tenant.update': 'Sửa cửa hàng',
  'platform.view_users': 'Hỗ trợ: xem danh sách tài khoản',
};

/** Nguồn khác `web`: ghi chú dưới tên người làm. */
export const AUDIT_SOURCES: Record<string, string> = {
  platform: 'nhà cung cấp phần mềm',
};

export const AUDIT_TARGET_TYPES: Record<string, string> = {
  user: 'Tài khoản',
  shop: 'Quán',
  tenant: 'Cửa hàng',
};

const LOGIN_FAILED_REASONS: Record<string, string> = {
  unknown_user: 'tên đăng nhập không tồn tại',
  wrong_password: 'sai mật khẩu',
  disabled: 'tài khoản bị khoá',
  tenant_inactive: 'cửa hàng tạm khoá / hết hạn',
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
};

export const auditActionLabel = (action: string) => AUDIT_ACTIONS[action] ?? action;

export const auditFieldLabel = (key: string) => FIELD_LABELS[key] ?? key;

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
  const keys = Object.keys(changes);
  if (!keys.length) return '';
  return keys
    .map((key) => {
      const c = changes[key];
      const label = auditFieldLabel(key);
      // `reason` (hỗ trợ của nền tảng) là chuỗi trơn, không có from / to.
      if (typeof c !== 'object' || c === null) return `${label}: ${formatAuditValue(c)}`;
      if (!('from' in c)) return `${label}: ${formatAuditValue(c.to)}`;
      if (!('to' in c)) return `${label}: ${formatAuditValue(c.from)}`;
      return `${label}: ${formatAuditValue(c.from)} → ${formatAuditValue(c.to)}`;
    })
    .join('; ');
}
