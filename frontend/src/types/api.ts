// ----------------------------------------------------------------------
// Kiểu DTO, khớp JSON backend (camelCase). Đổi API → sửa cùng lúc với backend.
// ----------------------------------------------------------------------

export type Page<T> = { items: T[]; total: number };

export type UserRole = 'Owner' | 'Manager' | 'Staff';

export const ROLE_LABELS: Record<UserRole, string> = {
  Owner: 'Chủ quán',
  Manager: 'Quản lý',
  Staff: 'Nhân viên',
};

export type TenantStatus = 'trial' | 'active' | 'suspended';

export const TENANT_STATUS_LABELS: Record<TenantStatus, string> = {
  trial: 'Dùng thử',
  active: 'Đang dùng',
  suspended: 'Tạm khoá',
};

/** Cửa hàng (khách thuê) của người đang đăng nhập. */
export type Tenant = {
  id: string;
  code: string;
  name: string;
  status: TenantStatus;
  expiresAt: string | null;
  timezone: string;
};

export type ShopRef = { id: string; name: string };

export type Shop = ShopRef & { address: string | null; createdAt: string };

/** GET /api/auth/me. */
export type Me = {
  id: string;
  username: string;
  displayName: string;
  email: string | null;
  phone: string | null;
  role: UserRole;
  /** Đang dùng mật khẩu tạm: phải đổi trước khi dùng tiếp. */
  mustChangePassword: boolean;
  tenant: Tenant;
  /** Quán được làm việc (Chủ quán: mọi quán). */
  shops: ShopRef[];
};

/** Tài khoản trong màn quản lý (Chủ quán). */
export type UserAdmin = {
  id: string;
  username: string;
  displayName: string;
  email: string | null;
  phone: string | null;
  role: UserRole;
  /** Khác null: tài khoản đã bị khoá. */
  disabledAt: string | null;
  mustChangePassword: boolean;
  lastLoginAt: string | null;
  createdAt: string;
  shopIds: string[];
};

/** Mật khẩu tạm chỉ trả đúng một lần (tạo tài khoản / đặt lại mật khẩu). */
export type WithTemporaryPassword = {
  user: UserAdmin;
  temporaryPassword: string;
};

export type AuditChange = { from?: unknown; to?: unknown };

export type AuditEntry = {
  id: number;
  at: string;
  actorId: string | null;
  /** Tên đăng nhập người làm, chép lúc ghi. */
  actorLabel: string;
  /** `platform`: nhà cung cấp phần mềm thao tác hộ (hỗ trợ). */
  source: 'web' | 'platform';
  action: string;
  targetType: string;
  targetId: string | null;
  /** Tên đối tượng, chép lúc ghi. */
  targetLabel: string | null;
  changes: Record<string, AuditChange>;
};

// ----------------------------------------------------------------------
// Trang quản trị nền tảng.

export type PlatformMe = {
  id: string;
  username: string;
  displayName: string;
  mustChangePassword: boolean;
};

export type TenantAdmin = {
  id: string;
  code: string;
  name: string;
  status: TenantStatus;
  plan: string;
  expiresAt: string | null;
  timezone: string;
  /** Đang dùng được (không bị khoá, chưa hết hạn). */
  active: boolean;
  createdAt: string;
};

export type CreatedTenant = {
  tenant: TenantAdmin;
  ownerUsername: string;
  temporaryPassword: string;
};

export type TenantUser = {
  id: string;
  username: string;
  displayName: string;
  role: UserRole;
  disabledAt: string | null;
  lastLoginAt: string | null;
};
