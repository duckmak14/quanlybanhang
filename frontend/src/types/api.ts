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
  /** Mốc đổi ngày làm việc (giờ địa phương, 0–12): trước giờ này vẫn tính là ngày hôm trước. */
  dayStartHour: number;
};

export type ShopRef = { id: string; name: string };

/** Chế độ phục vụ của quán. */
export type ServiceMode = 'table' | 'counter' | 'both';

export const SERVICE_MODE_LABELS: Record<ServiceMode, string> = {
  table: 'Tại bàn',
  counter: 'Tại quầy',
  both: 'Tại bàn và tại quầy',
};

export type Shop = ShopRef & {
  /** Mã quán ngắn (1–6 ký tự A-Z0-9), đứng đầu mã đơn. */
  code: string;
  address: string | null;
  phone: string | null;
  /** Lời chào cuối hoá đơn. */
  receiptFooter: string | null;
  /** Tài khoản nhận chuyển khoản (VietQR): mã BIN ngân hàng 6 số, số tài khoản, tên chủ tài khoản. */
  bankBin: string | null;
  bankAccountNo: string | null;
  bankAccountName: string | null;
  serviceMode: ServiceMode;
  createdAt: string;
};

/** Trạm chế biến (Bếp, Bar…): món của danh mục được báo tới trạm của danh mục. */
export type Station = { id: string; name: string; sortOrder: number; active: boolean };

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

// ----------------------------------------------------------------------
// Thực đơn (GET /api/menu, Chủ quán): kể cả mục đã ngừng (`active = false`). Tiền: số nguyên đồng.

export type MenuCategory = {
  id: string;
  name: string;
  /** Trạm nhận món của danh mục. */
  stationId: string;
  sortOrder: number;
  active: boolean;
};

export type MenuVariant = {
  id: string;
  name: string;
  price: number;
  sortOrder: number;
  active: boolean;
};

export type MenuItem = {
  id: string;
  categoryId: string;
  name: string;
  description: string | null;
  sortOrder: number;
  active: boolean;
  variants: MenuVariant[];
  /** Nhóm tuỳ chọn áp cho món, theo thứ tự hiển thị. */
  optionGroupIds: string[];
};

export type MenuOption = {
  id: string;
  name: string;
  priceDelta: number;
  isDefault: boolean;
  sortOrder: number;
  active: boolean;
};

export type OptionGroup = {
  id: string;
  name: string;
  minSelect: number;
  maxSelect: number;
  sortOrder: number;
  active: boolean;
  options: MenuOption[];
};

export type Menu = { categories: MenuCategory[]; items: MenuItem[]; optionGroups: OptionGroup[] };

/** Món ở một quán (GET /api/shops/{id}/items). */
export type ShopItem = {
  id: string;
  name: string;
  categoryId: string;
  categoryName: string;
  /** Quán không bán món này. */
  disabled: boolean;
  /** Hết món hôm nay (tự hết hiệu lực sang ngày mới). */
  soldOut: boolean;
};

/** Thực đơn đang bán của quán (GET /api/shops/{id}/menu), cho màn gọi món. */
export type ShopMenu = {
  shopId: string;
  categories: {
    id: string;
    name: string;
    items: {
      id: string;
      name: string;
      description: string | null;
      soldOut: boolean;
      variants: { id: string; name: string; price: number }[];
      optionGroups: {
        id: string;
        name: string;
        minSelect: number;
        maxSelect: number;
        options: { id: string; name: string; priceDelta: number; isDefault: boolean }[];
      }[];
    }[];
  }[];
};

// ----------------------------------------------------------------------
// Khu vực + bàn của quán (GET /api/shops/{id}/tables).

export type Area = { id: string; name: string; sortOrder: number; active: boolean };

export type DiningTable = {
  id: string;
  areaId: string | null;
  name: string;
  seats: number | null;
  sortOrder: number;
  active: boolean;
};

export type ShopTables = { areas: Area[]; tables: DiningTable[] };
