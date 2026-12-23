// ----------------------------------------------------------------------
// Kiểu DTO, khớp JSON backend (camelCase). Đổi API → sửa cùng lúc với backend.
// ----------------------------------------------------------------------

export type Page<T> = { items: T[]; total: number };

/**
 * `code` trong JSON lỗi của backend (`{ status, message, code? }`); giao diện luôn hiện `message`.
 * `too_many_attempts`: sai mật khẩu quá nhiều lần (HTTP 429, header `Retry-After` tính bằng giây).
 * `payroll_locked` (409): dữ liệu thuộc tháng đã chốt lương. `reason_required` (400): thiếu lý do.
 * `month_not_ended`, `payroll_not_locked`, `already_paid` (409): chốt / mở lại / đánh dấu đã trả sai trạng thái.
 */
export type ApiErrorCode =
  | 'must_change_password'
  | 'tenant_inactive'
  | 'too_many_attempts'
  | 'payroll_locked'
  | 'month_not_ended'
  | 'payroll_not_locked'
  | 'already_paid'
  | 'reason_required';

export type ApiError = { status: number; message: string; code?: ApiErrorCode };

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
  /** Du di muộn / về sớm (phút). */
  lateGraceMinutes: number;
  /** Được chấm vào sớm tối đa trước giờ ca (phút). */
  earlyCheckinMinutes: number;
  /** Phép năm mặc định (ngày, bước 0,5). */
  defaultLeaveDays: number;
  /** Cài đặt lương: `null` khi người xem không phải Chủ quán. Công chuẩn / tháng (1–31). */
  standardWorkdays: number | null;
  /** Hệ số làm thêm (1–5, tối đa 2 chữ số thập phân). */
  overtimeMultiplier: number | null;
  /** Phạt mỗi lần muộn / về sớm (đồng); 0 = tắt. */
  latePenaltyAmount: number | null;
  /** Phạt mỗi ca vắng không phép (đồng); 0 = tắt. */
  absencePenaltyAmount: number | null;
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
  /** IP công cộng của quán (tối đa 5) để đánh dấu chấm công "ngoài quán"; rỗng = không kiểm. */
  allowedIps: string[];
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

// ----------------------------------------------------------------------
// Đơn hàng (docs/plans/orders.md, T2). Tiền: số nguyên đồng; server tự tính, mọi giá client gửi bị bỏ qua.

export type OrderType = 'dine_in' | 'takeaway' | 'delivery';

export const ORDER_TYPE_LABELS: Record<OrderType, string> = {
  dine_in: 'Tại chỗ',
  takeaway: 'Mang đi',
  delivery: 'Giao hàng',
};

/** `paid` / `voided`: đã thanh toán / huỷ hoá đơn. `merged`: đã gộp vào `mergedInto`, 0 đ, không phải đơn huỷ. */
export type OrderStatus = 'open' | 'paid' | 'cancelled' | 'voided' | 'merged';

export const ORDER_STATUS_LABELS: Record<OrderStatus, string> = {
  open: 'Đang mở',
  paid: 'Đã thanh toán',
  cancelled: 'Đã huỷ',
  voided: 'Đã huỷ hoá đơn',
  merged: 'Đã gộp',
};

export type DeliveryChannel = 'grab' | 'shopeefood' | 'be' | 'other';

export const DELIVERY_CHANNEL_LABELS: Record<DeliveryChannel, string> = {
  grab: 'GrabFood',
  shopeefood: 'ShopeeFood',
  be: 'beFood',
  other: 'Khác',
};

/** `new` chưa gửi → `sent` đã gửi bếp → `done` xong; `void` đã huỷ. */
export type OrderLineStatus = 'new' | 'sent' | 'done' | 'void';

export const ORDER_LINE_STATUS_LABELS: Record<OrderLineStatus, string> = {
  new: 'Chưa gửi',
  sent: 'Đã gửi',
  done: 'Xong',
  void: 'Đã huỷ',
};

export type DiscountKind = 'percent' | 'amount';

/** Tuỳ chọn đã chọn, chụp lúc gọi món. */
export type OrderLineOption = {
  groupId: string;
  groupName: string;
  optionId: string;
  optionName: string;
  priceDelta: number;
};

export type OrderLine = {
  id: string;
  orderId: string;
  itemId: string;
  variantId: string;
  stationId: string;
  itemName: string;
  variantName: string;
  options: OrderLineOption[];
  unitPrice: number;
  quantity: number;
  note: string | null;
  discountKind: DiscountKind | null;
  discountValue: number | null;
  discountAmount: number;
  discountReason: string | null;
  lineTotal: number;
  status: OrderLineStatus;
  sentAt: string | null;
  doneAt: string | null;
  voidReason: string | null;
  voidedBy: string | null;
  voidedAt: string | null;
  /** Dòng `void` do khách trả lại sau khi đã thanh toán. */
  returned: boolean;
  createdBy: string;
  createdAt: string;
};

export type Order = {
  id: string;
  shopId: string;
  /** Ngày làm việc `yyyy-mm-dd`. */
  businessDate: string;
  number: number;
  /** `Q1-20261218-0042`. */
  code: string;
  type: OrderType;
  tableId: string | null;
  tableName: string | null;
  channel: DeliveryChannel | null;
  channelRef: string | null;
  customerNote: string | null;
  status: OrderStatus;
  /** Gửi kèm mọi thao tác sửa; lệch → 409, tải lại đơn. */
  version: number;
  subtotal: number;
  discountKind: DiscountKind | null;
  discountValue: number | null;
  discountAmount: number;
  discountReason: string | null;
  total: number;
  cancelReason: string | null;
  openedBy: string;
  openedByName: string;
  closedBy: string | null;
  createdAt: string;
  updatedAt: string;
  closedAt: string | null;
  paidAt: string | null;
  lines: OrderLine[];
  /** Số lần đã in hoá đơn (T3); lần thứ hai trở đi in kèm "IN LẠI". */
  receiptPrints: number;
  /** Đơn đã nhận món khi đơn này bị gộp (`merged`). */
  mergedInto: string | null;
  mergedIntoCode: string | null;
  /** Đơn gốc khi đơn này được tách ra (tách bàn, trả riêng). */
  splitFrom: string | null;
  splitFromCode: string | null;
  /** Tên bàn của các đơn đã gộp vào đơn này ("Gộp từ Bàn 5"). */
  mergedTables: string[];
  /** Khoản thanh toán / hoàn tiền (T3), theo thứ tự ghi. */
  payments: Payment[];
  /** Còn phải trả: đơn mở = tổng − đã trả + đã hoàn; đơn đã đóng = 0. */
  amountDue: number;
};

/** Món được chọn để tách / trả riêng và số lượng (1 … số lượng của dòng). */
export type OrderLinePick = {
  lineId: string;
  quantity: number;
};

export type OrderAmounts = {
  subtotal: number;
  discountAmount: number;
  total: number;
};

/** Tiền hai phần nếu tách các món đã chọn; `taken.total` là `expectedTotal` khi trả riêng. */
export type OrderSplitPreview = {
  taken: OrderAmounts;
  remaining: OrderAmounts;
};

// ----------------------------------------------------------------------
// Thanh toán + ca thu ngân (docs/plans/orders.md, T3).

export type PaymentMethod = 'cash' | 'transfer' | 'delivery_app';

export const PAYMENT_METHOD_LABELS: Record<PaymentMethod, string> = {
  cash: 'Tiền mặt',
  transfer: 'Chuyển khoản',
  delivery_app: 'App giao hàng',
};

/** `refund`: sinh khi huỷ hoá đơn hoặc trả lại món, cùng phương thức với khoản đã trả (`refundOf`). */
export type PaymentKind = 'payment' | 'refund';

export type Payment = {
  id: string;
  orderId: string;
  /** Ca đang mở lúc ghi; bắt buộc với tiền mặt. */
  shiftId: string | null;
  kind: PaymentKind;
  method: PaymentMethod;
  amount: number;
  /** Tiền mặt: tiền khách đưa và tiền thối (server tính). */
  received: number | null;
  change: number | null;
  refundOf: string | null;
  createdBy: string;
  createdByName: string;
  createdAt: string;
};

/** Một khoản khi thanh toán. `received` chỉ cho tiền mặt (mặc định = `amount`); `delivery_app` chỉ đơn giao hàng. */
export type PaymentInput = {
  method: PaymentMethod;
  amount: number;
  received?: number;
};

/** Một khoản hoàn khi trả lại món: trỏ khoản đã trả của đơn, hoàn cùng phương thức, không quá phần chưa hoàn. */
export type RefundInput = {
  paymentId: string;
  amount: number;
};

/** Kết quả ghi một lần in hoá đơn. */
export type ReceiptPrint = {
  receiptPrints: number;
  reprint: boolean;
};

/** Ca thu ngân. Các trường tiền hệ thống tính / tổng thu / chênh lệch: `null` với Nhân viên. */
export type CashShift = {
  id: string;
  shopId: string;
  openedBy: string;
  openedByName: string;
  openedAt: string;
  openingCash: number;
  closedBy: string | null;
  closedByName: string | null;
  closedAt: string | null;
  countedCash: number | null;
  note: string | null;
  /** Ca đã chốt: số ghi lúc chốt; ca đang mở: tính tới hiện tại. */
  expectedCash: number | null;
  /** Đếm được − hệ thống tính (âm: thiếu). */
  difference: number | null;
  cashIn: number | null;
  cashRefund: number | null;
  transferIn: number | null;
  transferRefund: number | null;
  deliveryAppIn: number | null;
  deliveryAppRefund: number | null;
};

// ----------------------------------------------------------------------
// Màn Bếp / Bar (docs/plans/orders.md, T4).

/** Món ở màn bếp (bản chụp lúc gọi). */
export type KitchenLine = {
  id: string;
  orderId: string;
  itemName: string;
  variantName: string;
  options: OrderLineOption[];
  quantity: number;
  note: string | null;
  sentAt: string | null;
  doneAt: string | null;
};

/** Đơn ở màn bếp, chỉ kèm món của trạm đang xem. */
export type KitchenOrder = {
  id: string;
  code: string;
  number: number;
  type: OrderType;
  tableName: string | null;
  areaName: string | null;
  channel: DeliveryChannel | null;
  channelRef: string | null;
  customerNote: string | null;
  lines: KitchenLine[];
};

export type KitchenBoard = {
  /** Giờ server lúc trả, để tính thời gian chờ không lệch theo đồng hồ của máy. */
  now: string;
  /** Món chờ (`sent`) theo đơn; đơn chờ lâu nhất trước. */
  pending: KitchenOrder[];
  /** Món xong trong 30 phút gần nhất (hoàn tác được); đơn xong gần nhất trước. */
  done: KitchenOrder[];
};

// ----------------------------------------------------------------------
// Kho (Giai đoạn 3a): nguyên liệu, nhà cung cấp, công thức, mức tồn tối thiểu.

/** Đơn vị gốc cố định (số lượng lưu số nguyên theo đơn vị này); hiển thị tự đổi kg / l. */
export type BaseUnit = 'g' | 'ml' | 'pcs';

export const BASE_UNIT_LABELS: Record<BaseUnit, string> = { g: 'g', ml: 'ml', pcs: 'cái' };

/** Đơn vị nhập: `factor` đơn vị gốc trong một đơn vị ("bao" = 25.000 g). */
export type IngredientUnit = { id: string; name: string; factor: number };

export type Ingredient = {
  id: string;
  name: string;
  /** Không đổi được khi nguyên liệu đã có trong phiếu kho / biến động kho. */
  baseUnit: BaseUnit;
  sortOrder: number;
  /** Ngừng dùng: ẩn khỏi phiếu mới; không ngừng được khi còn trong công thức. */
  active: boolean;
  units: IngredientUnit[];
};

export type Supplier = {
  id: string;
  name: string;
  phone: string | null;
  note: string | null;
  active: boolean;
};

export type RecipeLine = {
  ingredientId: string;
  ingredientName: string;
  baseUnit: BaseUnit;
  /** Theo đơn vị gốc của nguyên liệu. */
  quantity: number;
};

/** Một size của món hoặc một tuỳ chọn, cùng công thức. */
export type RecipeTarget = {
  id: string;
  name: string;
  active: boolean;
  /** Chưa có công thức: vẫn bán, chỉ không trừ kho. */
  hasRecipe: boolean;
  lines: RecipeLine[];
};

export type RecipeItem = {
  id: string;
  categoryId: string;
  name: string;
  active: boolean;
  variants: RecipeTarget[];
};

export type RecipeOptionGroup = {
  id: string;
  name: string;
  active: boolean;
  options: RecipeTarget[];
};

/** GET /api/recipes (Quản lý trở lên): mọi món / nhóm tuỳ chọn, kể cả đã ngừng. */
export type Recipes = {
  items: RecipeItem[];
  optionGroups: RecipeOptionGroup[];
};

/** PATCH /api/shops/{id}/stock/{ingredientId}. */
export type StockMin = { shopId: string; ingredientId: string; minQuantity: number | null };

// ----------------------------------------------------------------------
// Kho (Giai đoạn 3a, T2): tồn theo quán, thẻ kho, phiếu kho.

/** GET /api/shops/{id}/stock: một dòng mỗi nguyên liệu (kể cả đã ngừng, xem `active`). */
export type StockRow = {
  ingredientId: string;
  name: string;
  baseUnit: BaseUnit;
  active: boolean;
  /** Đơn vị gốc; âm được (bán khi hết hàng). */
  quantity: number;
  minQuantity: number | null;
  /** Có mức tối thiểu và tồn dưới mức: tô đỏ. */
  belowMin: boolean;
  /** Giá trị tồn (đồng): `null` với Nhân viên. */
  value: number | null;
  /** Giá vốn, đồng / 1.000 đơn vị gốc (kg, l, 1.000 cái): `null` với Nhân viên. */
  avgCostPerK: number | null;
};

export type StockMovementKind =
  | 'receipt'
  | 'sale'
  | 'sale_reversal'
  | 'waste'
  | 'count'
  | 'transfer_out'
  | 'transfer_in'
  | 'doc_reversal';

export const STOCK_MOVEMENT_LABELS: Record<StockMovementKind, string> = {
  receipt: 'Nhập kho',
  sale: 'Bán',
  sale_reversal: 'Huỷ hoá đơn',
  waste: 'Huỷ / hao hụt',
  count: 'Kiểm kho',
  transfer_out: 'Chuyển đi',
  transfer_in: 'Chuyển đến',
  doc_reversal: 'Huỷ phiếu',
};

/** Một dòng thẻ kho (GET /api/shops/{id}/stock/{ingredientId}/movements, mới nhất trước). */
export type StockMovement = {
  id: string;
  kind: StockMovementKind;
  quantityDelta: number;
  /** Tồn sau biến động này. */
  balance: number;
  /** `null` với Nhân viên. */
  valueDelta: number | null;
  valueBalance: number | null;
  docId: string | null;
  docCode: string | null;
  docKind: StockDocKind | null;
  orderId: string | null;
  orderCode: string | null;
  createdBy: string;
  createdByName: string;
  createdAt: string;
};

export type StockDocKind = 'receipt' | 'waste' | 'count' | 'transfer';

export const STOCK_DOC_KIND_LABELS: Record<StockDocKind, string> = {
  receipt: 'Nhập kho',
  waste: 'Huỷ / hao hụt',
  count: 'Kiểm kho',
  transfer: 'Chuyển quán',
};

export type StockDocStatus = 'draft' | 'done' | 'cancelled';

export const STOCK_DOC_STATUS_LABELS: Record<StockDocStatus, string> = {
  draft: 'Nháp',
  done: 'Đã hoàn tất',
  cancelled: 'Đã huỷ',
};

export type WasteReason = 'spoiled' | 'expired' | 'spilled' | 'remade' | 'other';

export const WASTE_REASON_LABELS: Record<WasteReason, string> = {
  spoiled: 'Hỏng',
  expired: 'Hết hạn',
  spilled: 'Đổ / vỡ',
  remade: 'Làm lại',
  other: 'Khác',
};

export type StockDocLine = {
  id: string;
  ingredientId: string;
  ingredientName: string;
  baseUnit: BaseUnit;
  /** Đơn vị nhập chụp lúc ghi (`null`: đơn vị gốc). */
  unitName: string | null;
  unitFactor: number;
  inputQuantity: number | null;
  /** Đơn vị gốc (`inputQuantity × unitFactor`); phiếu kiểm: `null`. */
  quantity: number | null;
  /** Thành tiền (phiếu nhập); `null` với Nhân viên. */
  amount: number | null;
  /** Phiếu kiểm: đếm được / số máy lúc hoàn tất. */
  counted: number | null;
  expected: number | null;
  reason: WasteReason | null;
  note: string | null;
  /** Giá trị đã ghi vào kho quán phiếu lúc hoàn tất (âm = xuất); `null` với Nhân viên hoặc chưa hoàn tất. */
  value: number | null;
};

export type StockDoc = {
  id: string;
  shopId: string;
  shopName: string;
  kind: StockDocKind;
  /** `NK|HH|KK|CK-<mã quán>-yyyymmdd-001`. */
  code: string;
  businessDate: string;
  status: StockDocStatus;
  toShopId: string | null;
  toShopName: string | null;
  supplierId: string | null;
  supplierName: string | null;
  supplierInvoiceNo: string | null;
  supplierInvoiceDate: string | null;
  note: string | null;
  createdBy: string;
  createdByName: string;
  createdAt: string;
  updatedAt: string;
  completedBy: string | null;
  completedByName: string | null;
  completedAt: string | null;
  cancelledBy: string | null;
  cancelledByName: string | null;
  cancelledAt: string | null;
  cancelReason: string | null;
  lineCount: number;
  /** `null` với Nhân viên. */
  totalAmount: number | null;
  totalValue: number | null;
};

/** Một phiếu (GET / POST / PATCH /api/stock-docs/...): kèm dòng. */
export type StockDocDetail = StockDoc & { lines: StockDocLine[] };

// ----------------------------------------------------------------------
// Nhân sự 4a (docs/plans/hr.md): hồ sơ, phép năm, ca mẫu, lịch làm.

export type Gender = 'male' | 'female' | 'other';

export const GENDER_LABELS: Record<Gender, string> = {
  male: 'Nam',
  female: 'Nữ',
  other: 'Khác',
};

/** CCCD + tài khoản ngân hàng: chỉ Chủ quán nhận được (server lọc). */
export type EmployeeSensitive = {
  idNumber: string | null;
  bankBin: string | null;
  bankAccountNo: string | null;
  bankAccountName: string | null;
};

/**
 * Hồ sơ nhân viên (GET /api/employees). Chủ quán: mọi người; Quản lý: chính mình + người cùng quán; Nhân viên: chính
 * mình. Ngày dạng `yyyy-mm-dd`.
 */
export type Employee = {
  userId: string;
  username: string;
  displayName: string;
  email: string | null;
  phone: string | null;
  role: UserRole;
  disabledAt: string | null;
  /** Quán được gán (Chủ quán: rỗng, làm mọi quán). */
  shopIds: string[];
  birthDate: string | null;
  gender: Gender | null;
  address: string | null;
  hiredOn: string | null;
  leftOn: string | null;
  jobTitle: string | null;
  emergencyName: string | null;
  emergencyPhone: string | null;
  note: string | null;
  /** `null` khi người xem không phải Chủ quán. */
  sensitive: EmployeeSensitive | null;
};

/** Phép năm của một người trong một năm; `custom = false`: đang theo phép mặc định của cửa hàng. */
export type LeaveAllowance = {
  userId: string;
  year: number;
  /** Bước 0,5. */
  days: number;
  custom: boolean;
};

/** GET / PATCH /api/employees/{userId}, PATCH /api/me/profile: kèm phép năm của năm hiện tại. */
export type EmployeeDetail = Employee & { leaveAllowance: LeaveAllowance };

/** Ca mẫu của quán; giờ `HH:MM` địa phương, `endTime <= startTime` = qua nửa đêm. */
export type ShiftTemplate = {
  id: string;
  shopId: string;
  name: string;
  startTime: string;
  endTime: string;
  breakMinutes: number;
  sortOrder: number;
  active: boolean;
};

/** Một ca trong lịch làm (khác `CashShift` — ca thu ngân). */
export type WorkShift = {
  id: string;
  shopId: string;
  userId: string;
  userName: string;
  /** Ngày bắt đầu ca (`yyyy-mm-dd`, giờ địa phương); ca qua đêm tính vào ngày này. */
  workDate: string;
  startsAt: string;
  endsAt: string;
  /** `HH:MM` giờ địa phương. */
  startTime: string;
  endTime: string;
  breakMinutes: number;
  templateId: string | null;
  name: string | null;
  /** Ca nằm trong đơn nghỉ đã duyệt ("nghỉ có đơn"). */
  leaveRequestId: string | null;
  /** Đã có lượt chấm công: không xoá, không đổi người / ngày, chỉ sửa giờ. */
  hasAttendance: boolean;
};

export type SkippedShift = {
  userId: string;
  userName: string;
  /** Ngày ở tuần đích. */
  workDate: string;
  name: string | null;
  reason: string;
};

/** POST /api/shops/{id}/work-shifts/copy-week. */
export type CopyWeekResult = { created: number; skipped: SkippedShift[] };

// Nhân sự 4a — T2: chấm công, đơn nghỉ, bảng công (docs/plans/hr.md mục 10).

/** Một lượt chấm công. Giờ ISO UTC; `workDate` `yyyy-mm-dd` (ngày bắt đầu ca, hoặc ngày chấm vào nếu ngoài lịch). */
export type Attendance = {
  id: string;
  shopId: string;
  shopName: string;
  userId: string;
  userName: string;
  /** `null` = ngoài lịch. */
  shiftId: string | null;
  shiftName: string | null;
  shiftStartsAt: string | null;
  shiftEndsAt: string | null;
  workDate: string;
  checkInAt: string;
  checkOutAt: string | null;
  checkInIp: string | null;
  checkOutIp: string | null;
  /** IP khác danh sách IP của quán (không chặn, chỉ đánh dấu). */
  offSite: boolean;
  unscheduled: boolean;
  /** Ngoài lịch đã duyệt (mới tính công). */
  approvedBy: string | null;
  approvedByName: string | null;
  approvedAt: string | null;
  overtimeMinutes: number;
  lateMinutes: number;
  earlyMinutes: number;
  workedMinutes: number;
  voidedBy: string | null;
  voidedAt: string | null;
  voidReason: string | null;
  /** Đã sửa / thêm tay. */
  edited: boolean;
  createdBy: string;
  /** Lượt còn mở đã sang ngày sau hoặc quá 16 giờ. */
  missingCheckOut: boolean;
  /** Lượt mở quá 16 giờ: không tự chấm ra được, Quản lý sửa tay. */
  checkOutLocked: boolean;
  /** Thuộc tháng đã chốt lương: sửa vẫn được nhưng phiếu lương không đổi theo. Backend luôn trả. */
  payrollLocked?: boolean;
};

/** Ca của tôi quanh hiện tại (GET /api/attendance/me). */
export type MyShift = {
  id: string;
  shopId: string;
  shopName: string;
  workDate: string;
  startsAt: string;
  endsAt: string;
  /** `HH:MM` giờ địa phương. */
  startTime: string;
  endTime: string;
  breakMinutes: number;
  name: string | null;
  leaveRequestId: string | null;
  /** Lượt chấm hợp lệ của ca (nếu có). */
  attendanceId: string | null;
};

export type MyAttendance = {
  /** Giờ server: dùng để hiển thị thay cho giờ máy. */
  serverTime: string;
  open: Attendance | null;
  /** Ca kết thúc trong 12 giờ qua hoặc bắt đầu trong 36 giờ tới. */
  shifts: MyShift[];
};

export type LeaveKind = 'annual' | 'unpaid' | 'sick';
export type LeaveHalf = 'am' | 'pm';
export type LeaveStatus = 'pending' | 'approved' | 'rejected' | 'withdrawn' | 'cancelled';

export const LEAVE_KIND_LABELS: Record<LeaveKind, string> = {
  annual: 'Phép năm',
  unpaid: 'Không lương',
  sick: 'Ốm',
};

export const LEAVE_HALF_LABELS: Record<LeaveHalf, string> = { am: 'Buổi sáng', pm: 'Buổi chiều' };

export const LEAVE_STATUS_LABELS: Record<LeaveStatus, string> = {
  pending: 'Chờ duyệt',
  approved: 'Đã duyệt',
  rejected: 'Từ chối',
  withdrawn: 'Đã rút',
  cancelled: 'Đã huỷ',
};

/** Đơn nghỉ. `annualDays + unpaidDays = days` với phép năm (phần vượt phép thành không lương). */
export type LeaveRequest = {
  id: string;
  userId: string;
  userName: string;
  userRole: UserRole;
  kind: LeaveKind;
  startDate: string;
  endDate: string;
  /** `null` = cả ngày. */
  half: LeaveHalf | null;
  days: number;
  annualDays: number;
  unpaidDays: number;
  reason: string | null;
  status: LeaveStatus;
  decidedBy: string | null;
  decidedByName: string | null;
  decidedAt: string | null;
  decisionNote: string | null;
  createdBy: string;
  createdByName: string;
  createdAt: string;
  /** Người xem duyệt / từ chối được (không xét trạng thái). */
  canDecide: boolean;
  /** Thuộc tháng đã chốt lương: sửa vẫn được nhưng phiếu lương không đổi theo. Backend luôn trả. */
  payrollLocked?: boolean;
};

export type LeaveSummary = {
  year: number;
  /** Phép năm của năm. */
  allowance: number;
  annualUsed: number;
  annualRemaining: number;
  /** Ngày nghỉ đã duyệt rơi vào tháng. */
  annualDays: number;
  unpaidDays: number;
  sickDays: number;
};

/** Một dòng bảng công tháng. */
export type TimesheetRow = {
  userId: string;
  userName: string;
  role: UserRole;
  workedMinutes: number;
  lateMinutes: number;
  lateCount: number;
  earlyMinutes: number;
  earlyCount: number;
  attendanceCount: number;
  /** Lượt ngoài lịch chưa duyệt (chưa tính công). */
  unapprovedCount: number;
  /** Lượt còn mở. */
  openCount: number;
  scheduledShifts: number;
  absentShifts: number;
  leaveShifts: number;
  leave: LeaveSummary;
};

/** GET /api/shops/{id}/timesheet?month=yyyy-mm. Nghỉ tính mọi quán; công / ca chỉ quán này. */
export type ShopTimesheet = {
  shopId: string;
  month: string;
  from: string;
  to: string;
  /** Tháng đã chốt lương: sửa công vẫn được nhưng phiếu lương không đổi theo. */
  payrollLocked: boolean;
  rows: TimesheetRow[];
};

export type AbsentShift = {
  shiftId: string;
  shopId: string;
  shopName: string;
  workDate: string;
  startsAt: string;
  endsAt: string;
  name: string | null;
};

/** GET /api/me/timesheet?month=yyyy-mm (mọi quán). */
export type MyTimesheet = {
  month: string;
  from: string;
  to: string;
  /** Tháng đã chốt lương: sửa công vẫn được nhưng phiếu lương không đổi theo. */
  payrollLocked: boolean;
  row: TimesheetRow;
  /** Kể cả lượt đã huỷ. */
  attendances: Attendance[];
  absentShifts: AbsentShift[];
};

// ----------------------------------------------------------------------
// Báo cáo bán hàng (docs/plans/reports.md, T1). Tiền: đồng; ngày: ngày kinh doanh `yyyy-mm-dd`.

/** Tham số chung: kỳ `[from, to]` (≤ 366 ngày); `shopId` bỏ trống = mọi quán người dùng xem được. */
export type ReportFilter = { from: string; to: string; shopId?: string | null };

export type ReportShopSummary = {
  shopId: string;
  shopCode: string;
  shopName: string;
  revenue: number;
  orders: number;
  averageOrder: number;
  grossSales: number;
  lineDiscount: number;
  orderDiscount: number;
  cancelledOrders: number;
  cancelledAmount: number;
  voidedOrders: number;
  voidedAmount: number;
};

export type ReportSummary = {
  from: string;
  to: string;
  /** Σ `total` đơn đã trả (theo ngày kinh doanh lúc trả). */
  revenue: number;
  orders: number;
  averageOrder: number;
  /** Tiền hàng trước giảm giá; `grossSales − discount = revenue`. */
  grossSales: number;
  lineDiscount: number;
  orderDiscount: number;
  discount: number;
  /** Đơn chưa trả bị huỷ (ngày lúc huỷ). */
  cancelledOrders: number;
  cancelledAmount: number;
  /** Hoá đơn đã trả bị huỷ (ngày lúc trả). */
  voidedOrders: number;
  voidedAmount: number;
  previous: { from: string; to: string; revenue: number; orders: number; averageOrder: number };
  /** % so với kỳ trước (1 chữ số thập phân); kỳ trước bằng 0 → `null`. */
  revenueChange: number | null;
  ordersChange: number | null;
  averageOrderChange: number | null;
  /** Từng quán trong phạm vi, kể cả quán không có đơn. */
  byShop: ReportShopSummary[];
};

export type ReportGranularity = 'day' | 'hour';

export type ReportTimelinePoint = {
  /** `day`: ngày kinh doanh; `hour`: `null`. */
  date: string | null;
  /** `hour`: giờ địa phương 0–23 của lúc trả, cộng dồn cả kỳ; `day`: `null`. */
  hour: number | null;
  revenue: number;
  orders: number;
};

export type ReportTimeline = { granularity: ReportGranularity; points: ReportTimelinePoint[] };

export type ReportChannelRow = {
  type: OrderType;
  /** Chỉ đơn giao hàng. */
  channel: DeliveryChannel | null;
  orders: number;
  revenue: number;
  discount: number;
};

export type ReportPaymentRow = {
  method: PaymentMethod;
  payments: number;
  paid: number;
  refunded: number;
  /** `paid − refunded`; Σ = doanh thu. */
  net: number;
};

export type ReportRows<T> = { rows: T[] };

export type ReportGroupBy = 'item' | 'variant' | 'category';

export type ReportItemRow = {
  /** Id của nhóm (món / size / danh mục). */
  key: string;
  itemId: string | null;
  itemName: string | null;
  variantId: string | null;
  variantName: string | null;
  categoryId: string;
  categoryName: string;
  quantity: number;
  grossSales: number;
  lineDiscount: number;
  /** Phần giảm cả đơn chia cho dòng theo tỷ lệ tiền dòng. */
  orderDiscount: number;
  /** Σ mọi nhóm = doanh thu. */
  revenue: number;
};

export type ReportItems = { groupBy: ReportGroupBy; rows: ReportItemRow[] };

type ReportOrderRef = { orderId: string; orderCode: string; shopId: string; shopName: string };
type ReportUserRef = { userId: string | null; userName: string | null; at: string };

export type ReportVoidedLine = ReportOrderRef &
  ReportUserRef & {
    itemName: string;
    variantName: string;
    quantity: number;
    amount: number;
    reason: string | null;
  };

/** Món khách trả lại sau khi thanh toán (không nằm trong `voidedLines`). */
export type ReportReturnedLine = ReportOrderRef &
  ReportUserRef & {
    itemName: string;
    variantName: string;
    quantity: number;
    /** Tiền đã hoàn cho dòng này (đã trừ mọi giảm giá). */
    amount: number;
    /** `true`: món chưa làm, đã cộng lại kho; `false`: món đã làm. */
    restock: boolean;
    reason: string | null;
  };

export type ReportCancelledOrder = ReportOrderRef &
  ReportUserRef & {
    status: 'cancelled' | 'voided';
    total: number;
    reason: string | null;
  };

export type ReportDiscount = ReportOrderRef &
  ReportUserRef & {
    target: 'line' | 'order';
    itemName: string | null;
    kind: 'percent' | 'amount';
    value: number;
    amount: number;
    reason: string | null;
  };

export type ReportReprint = ReportOrderRef & ReportUserRef;

export type ReportShift = {
  shiftId: string;
  shopId: string;
  shopName: string;
  openedByName: string;
  openedAt: string;
  /** Người chốt ca. */
  userId: string | null;
  userName: string | null;
  closedAt: string;
  expectedCash: number;
  countedCash: number;
  /** Âm: thiếu, dương: thừa. */
  difference: number;
  note: string | null;
};

export type ReportLossByUser = {
  userId: string | null;
  userName: string | null;
  voidedLines: number;
  voidedLinesAmount: number;
  returnedLines: number;
  returnedLinesAmount: number;
  cancelledOrders: number;
  cancelledAmount: number;
  discounts: number;
  discountAmount: number;
  reprints: number;
  shifts: number;
  shiftDifference: number;
};

export type ReportLosses = {
  voidedLines: ReportVoidedLine[];
  returnedLines: ReportReturnedLine[];
  cancelledOrders: ReportCancelledOrder[];
  discounts: ReportDiscount[];
  reprints: ReportReprint[];
  shifts: ReportShift[];
  byUser: ReportLossByUser[];
};

// ----------------------------------------------------------------------
// Báo cáo kho + food cost (GET /api/reports/food-cost, /api/reports/stock). Tiền: đồng; số lượng: đơn vị gốc.

export type FoodCostSummary = {
  /** Doanh thu món sau chia giảm giá đơn (= Σ `total` đơn đã thanh toán). */
  revenue: number;
  /** Doanh thu của các dòng đã có giá vốn (mẫu số của tỷ lệ). */
  costedRevenue: number;
  /**
   * Doanh thu của dòng chưa có giá vốn (chưa có công thức lúc bán / nguyên liệu chưa có giá / thiếu giá một số
   * nguyên liệu).
   */
  missingCostRevenue: number;
  /** Phần của `missingCostRevenue` thuộc dòng có công thức nhưng thiếu giá một số nguyên liệu. */
  partialCostRevenue: number;
  /** Giá vốn đã ghi của các dòng thiếu một phần — không vào giá vốn, tỷ lệ, lãi gộp. */
  partialCost: number;
  /** Giá vốn theo công thức. */
  theoreticalCost: number;
  /** Huỷ hàng trong kỳ (dương = mất), đã trừ phiếu huỷ bị huỷ. */
  wasteCost: number;
  /** Chênh lệch kiểm (dương = thiếu, âm = thừa). */
  countCost: number;
  /** Giá vốn món đã làm bị khách trả lại sau khi thanh toán. */
  returnedCost: number;
  /** `theoreticalCost + wasteCost + countCost + returnedCost`. */
  actualCost: number;
  /** Tỷ lệ (0,1131 = 11,31 %) trên `costedRevenue`; `null` khi chưa có doanh thu có giá vốn. */
  theoreticalRatio: number | null;
  actualRatio: number | null;
  /** Doanh thu − giá vốn công thức. */
  grossProfit: number;
  /** Doanh thu − giá vốn thực tế. */
  actualGrossProfit: number;
};

export type FoodCostItem = {
  itemId: string;
  itemName: string;
  quantity: number;
  revenue: number;
  costedRevenue: number;
  cost: number;
  /** > 0: món có phần bán ra chưa có giá vốn (gắn cờ, không tính vào tỷ lệ), kể cả `partialCostQuantity`. */
  missingCostQuantity: number;
  /** Phần của `missingCostQuantity` có công thức nhưng thiếu giá một số nguyên liệu (giá vốn 0 / chưa có ở quán). */
  partialCostQuantity: number;
  costRatio: number | null;
  /** `revenue − cost`. */
  grossProfit: number;
};

export type FoodCostReport = {
  from: string;
  to: string;
  /** Quán đã tính (theo quyền người xem). */
  shopIds: string[];
  summary: FoodCostSummary;
  /** Xếp doanh thu giảm dần. */
  items: FoodCostItem[];
};

export type QtyValue = { quantity: number; value: number };

/** Mỗi cột là tổng có dấu (xuất là số âm); `closing = opening + Σ các cột`. */
export type StockFlow = {
  opening: QtyValue;
  receipt: QtyValue;
  transferIn: QtyValue;
  /** Bán + huỷ hoá đơn cộng lại. */
  sale: QtyValue;
  waste: QtyValue;
  count: QtyValue;
  transferOut: QtyValue;
  /** Huỷ phiếu đã hoàn tất. */
  docReversal: QtyValue;
  closing: QtyValue;
};

export type StockReportRow = StockFlow & {
  shopId: string;
  shopName: string;
  ingredientId: string;
  ingredientName: string;
  baseUnit: BaseUnit;
};

/** Tổng giá trị (đồng) từng cột của mọi dòng. */
export type StockFlowValues = { [K in keyof StockFlow]: number };

export type StockReport = {
  from: string;
  to: string;
  shopIds: string[];
  /** Theo tên quán rồi tên nguyên liệu; bỏ dòng mọi cột bằng 0. */
  rows: StockReportRow[];
  totalValue: StockFlowValues;
  /** Giá trị huỷ theo lý do (dương = mất), bỏ lý do bằng 0. */
  wasteByReason: { reason: WasteReason; value: number }[];
  /** Chênh lệch kiểm theo (quán, nguyên liệu): dương = thừa, âm = thiếu. */
  countVariances: {
    shopId: string;
    shopName: string;
    ingredientId: string;
    ingredientName: string;
    baseUnit: BaseUnit;
    quantity: number;
    value: number;
  }[];
};

// ----------------------------------------------------------------------
// Lương: dữ liệu đầu vào (chỉ Chủ quán). Ngày `yyyy-mm-dd`, tháng `yyyy-mm`, tiền là đồng.

export type PayKind = 'hourly' | 'monthly';

export const PAY_KIND_LABELS: Record<PayKind, string> = {
  hourly: 'Theo giờ',
  monthly: 'Cố định tháng',
};

/** Một mức trong lịch sử lương; mức của một ngày = dòng có `effectiveFrom` lớn nhất không quá ngày đó. */
export type PayRate = {
  id: string;
  userId: string;
  kind: PayKind;
  /** đ / giờ hoặc đ / tháng. */
  amount: number;
  effectiveFrom: string;
  note: string | null;
  createdBy: string;
  createdByName: string;
  createdAt: string;
};

export type PayRateBrief = Pick<PayRate, 'id' | 'kind' | 'amount' | 'effectiveFrom'>;

/** Mỗi nhân viên một dòng, kể cả người chưa có mức lương và người đã khoá tài khoản. */
export type EmployeePayRate = {
  userId: string;
  userName: string;
  role: UserRole;
  disabledAt: string | null;
  /** Đang áp dụng theo ngày kinh doanh hôm nay; `null`: chưa có. */
  current: PayRateBrief | null;
  /** Mức sắp áp dụng gần nhất. */
  next: PayRateBrief | null;
};

export type AllowanceBasis = 'monthly' | 'per_workday';

export const ALLOWANCE_BASIS_LABELS: Record<AllowanceBasis, string> = {
  monthly: 'Cố định tháng',
  per_workday: 'Theo ngày đi làm',
};

export type AllowanceType = {
  id: string;
  name: string;
  basis: AllowanceBasis;
  active: boolean;
  sortOrder: number;
};

export type EmployeeAllowance = {
  id: string;
  userId: string;
  allowanceTypeId: string;
  typeName: string;
  basis: AllowanceBasis;
  /** `false`: loại đã ngừng dùng, chỉ còn cho dừng (0 đ). */
  typeActive: boolean;
  /** 0 = dừng từ `effectiveFrom`. */
  amount: number;
  effectiveFrom: string;
  createdBy: string;
  createdByName: string;
  createdAt: string;
};

/** Danh sách theo tháng; `locked`: tháng đã chốt lương, chỉ xem. */
export type PayMonthList<T> = { month: string; locked: boolean; items: T[] };

/** Khoản đã huỷ vẫn có trong danh sách với `voidedAt` khác `null`. */
type Voidable = {
  createdBy: string;
  createdByName: string;
  createdAt: string;
  voidedBy: string | null;
  voidedByName: string | null;
  voidedAt: string | null;
  voidReason: string | null;
};

export type PayAdjustment = Voidable & {
  id: string;
  userId: string;
  userName: string;
  month: string;
  /** Dương: thưởng; âm: phạt / khấu trừ. */
  amount: number;
  reason: string;
};

export type SalaryAdvance = Voidable & {
  id: string;
  userId: string;
  userName: string;
  /** Ngày kinh doanh. */
  advancedOn: string;
  amount: number;
  note: string | null;
};

// ----------------------------------------------------------------------
// Lương: bảng lương tháng, chốt, đã trả (chỉ Chủ quán) và phiếu lương của tôi (docs/plans/payroll.md mục 9).

export type PayslipLineKind =
  | 'base'
  | 'regular'
  | 'overtime'
  | 'paid_leave'
  | 'allowance'
  | 'day_deduction'
  | 'late_penalty'
  | 'absence_penalty'
  | 'adjustment'
  | 'advance_debt'
  | 'advance';

export type PayslipLine = {
  kind: PayslipLineKind;
  /** Nhãn tiếng Việt, hiện nguyên văn. */
  label: string;
  shopId: string | null;
  shopName: string | null;
  quantity: number | null;
  unit: 'minute' | 'day' | 'time' | 'month' | null;
  /** Đơn giá để hiển thị (đ / giờ, ngày, lần, tháng); tiền đúng là `amount`. `regular` có `rate` null: chỉ ghi giờ công, 0 đ. */
  rate: number | null;
  /** Có dấu: âm là khấu trừ / ứng. */
  amount: number;
};

export type PaidMethod = 'cash' | 'transfer';

export const PAID_METHOD_LABELS: Record<PaidMethod, string> = {
  cash: 'Tiền mặt',
  transfer: 'Chuyển khoản',
};

/** Phiếu không kèm dòng (GET /api/me/payslips). */
export type PayslipSummary = {
  /** `yyyy-mm`. */
  month: string;
  userId: string;
  userName: string;
  role: UserRole;
  /** Kiểu lương cuối tháng; `null`: chưa có mức lương. */
  payKind: PayKind | null;
  /** Chưa có mức lương, hoặc có công rơi vào ngày chưa có mức. */
  noRate: boolean;
  workedMinutes: number;
  overtimeMinutes: number;
  gross: number;
  /** Khấu trừ, không gồm ứng; số dương. */
  deductions: number;
  /** Ứng trong tháng + nợ ứng tháng trước. */
  advances: number;
  /** Ứng chưa trừ hết, chuyển sang tháng sau. */
  carriedDebt: number;
  net: number;
  paidAt: string | null;
  paidMethod: PaidMethod | null;
  paidByName: string | null;
};

export type Payslip = PayslipSummary & { lines: PayslipLine[] };

/** GET /api/payroll/{yyyy-mm}. */
export type Payroll = {
  month: string;
  from: string;
  to: string;
  /** `draft`: tính lại mỗi lần đọc; `locked`: ảnh chụp lúc chốt. */
  status: 'draft' | 'locked';
  lockedAt: string | null;
  lockedByName: string | null;
  /** Lần mở lại gần nhất, giữ nguyên khi chốt lại. */
  reopenedAt: string | null;
  reopenedByName: string | null;
  reopenReason: string | null;
  /** Tháng đã kết thúc theo ngày kinh doanh: mới chốt được. */
  monthEnded: boolean;
  /** Tháng sau đang chốt: không chốt / mở lại được tháng này. */
  nextMonthLocked: boolean;
  payslips: Payslip[];
};

export type PayrollIssueKind =
  | 'previous_month_open'
  | 'open_attendance'
  | 'unapproved_attendance'
  | 'pending_leave'
  | 'no_rate'
  | 'carried_debt'
  | 'missing_left_on'
  | 'payslip_skipped';

/** Vấn đề trước khi chốt: chỉ cảnh báo, không chặn. */
export type PayrollIssue = {
  kind: PayrollIssueKind;
  /** `null` chỉ với `previous_month_open`. */
  userId: string | null;
  userName: string | null;
  shopId: string | null;
  shopName: string | null;
  /** Ngày công / ngày bắt đầu đơn nghỉ. */
  date: string | null;
  /** `carried_debt`: nợ chuyển tháng sau; `payslip_skipped`: số tiền không được trả. */
  amount: number | null;
};

/** Khoản ứng của tôi (GET /api/me/salary-advances), kể cả tháng chưa chốt và khoản đã huỷ. */
export type MySalaryAdvance = Pick<
  SalaryAdvance,
  'id' | 'advancedOn' | 'amount' | 'note' | 'voidedAt' | 'voidReason'
>;
