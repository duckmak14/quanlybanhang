import useSWR, { mutate as globalMutate } from 'swr';

import axios, { fetcher, endpoints } from 'src/utils/axios';

import type {
  Area,
  Menu,
  Page,
  Shop,
  Order,
  Tenant,
  Gender,
  Payroll,
  Payslip,
  PayKind,
  PayRate,
  Recipes,
  Station,
  Employee,
  BaseUnit,
  Supplier,
  StockMin,
  UserRole,
  ShopItem,
  ShopMenu,
  MenuItem,
  StockRow,
  StockDoc,
  WorkShift,
  OrderType,
  UserAdmin,
  CashShift,
  LeaveKind,
  LeaveHalf,
  Ingredient,
  AuditEntry,
  ShopTables,
  Attendance,
  ReportRows,
  PaidMethod,
  OptionGroup,
  DiningTable,
  ServiceMode,
  WasteReason,
  LeaveStatus,
  MyTimesheet,
  StockReport,
  RefundInput,
  ReportItems,
  RecipeTarget,
  DiscountKind,
  MenuCategory,
  PaymentInput,
  ReceiptPrint,
  KitchenBoard,
  StockDocKind,
  LeaveRequest,
  MyAttendance,
  ReportFilter,
  ReportLosses,
  PayMonthList,
  PayrollIssue,
  OrderLinePick,
  ShiftTemplate,
  StockMovement,
  ShopTimesheet,
  ReportSummary,
  ReportGroupBy,
  AllowanceType,
  PayAdjustment,
  SalaryAdvance,
  EmployeeDetail,
  LeaveAllowance,
  CopyWeekResult,
  PayslipSummary,
  StockDocDetail,
  StockDocStatus,
  FoodCostReport,
  ReportTimeline,
  AllowanceBasis,
  MySalaryAdvance,
  EmployeePayRate,
  DeliveryChannel,
  ReportChannelRow,
  ReportPaymentRow,
  OrderSplitPreview,
  ReportGranularity,
  EmployeeAllowance,
  WithTemporaryPassword,
} from 'src/types/api';

// ----------------------------------------------------------------------
// API của người dùng cửa hàng. Component gọi qua các hook / hàm ở đây, không gọi axios thẳng.
// ----------------------------------------------------------------------

export function withQuery(url: string, params: Record<string, string | number | undefined | null>) {
  const query = new URLSearchParams();
  Object.entries(params).forEach(([key, value]) => {
    if (value !== undefined && value !== null && value !== '') query.set(key, String(value));
  });
  const qs = query.toString();
  return qs ? `${url}?${qs}` : url;
}

export function errorMessage(error: unknown) {
  if (typeof error === 'string') return error;
  if (error && typeof error === 'object' && 'message' in error)
    return String((error as { message: unknown }).message);
  return 'Có lỗi xảy ra.';
}

// ----------------------------------------------------------------------
// Tài khoản (Chủ quán).

/** `enabled = false` (không phải Chủ quán): không gọi API, tránh 403. */
export function useUsers(enabled: boolean) {
  const { data, isLoading, mutate } = useSWR<UserAdmin[]>(
    enabled ? endpoints.users.list : null,
    fetcher
  );
  return { users: data ?? [], isLoading, mutate };
}

export type UserInput = {
  username: string;
  displayName: string;
  email: string;
  phone: string;
  role: UserRole;
  shopIds: string[];
  disabled: boolean;
};

/** Tạo tài khoản: trả mật khẩu tạm (một lần). */
export async function createUser(input: Omit<UserInput, 'disabled'>) {
  const res = await axios.post<WithTemporaryPassword>(endpoints.users.list, input);
  return res.data;
}

/** Chuỗi rỗng ở `email` / `phone`: xoá. */
export async function updateUser(id: string, input: Partial<Omit<UserInput, 'username'>>) {
  const res = await axios.patch<UserAdmin>(endpoints.users.details(id), input);
  return res.data;
}

/** Đặt lại mật khẩu: trả mật khẩu tạm mới (một lần). */
export async function resetUserPassword(id: string) {
  const res = await axios.post<WithTemporaryPassword>(endpoints.users.resetPassword(id));
  return res.data;
}

// ----------------------------------------------------------------------
// Quán.

export function useShops() {
  const { data, isLoading, mutate } = useSWR<Shop[]>(endpoints.shops.list, fetcher);
  return { shops: data ?? [], isLoading, mutate };
}

export type ShopInput = {
  name: string;
  /** Tạo quán: chuỗi rỗng → server tự cấp mã kế tiếp (Q1, Q2…). */
  code: string;
  address: string;
  phone: string;
  receiptFooter: string;
  bankBin: string;
  bankAccountNo: string;
  bankAccountName: string;
  serviceMode: ServiceMode;
  /** Thay cả danh sách (tối đa 5); `[]` xoá. */
  allowedIps?: string[];
};

/** Trường thiếu / chuỗi rỗng không gửi lên. */
export async function createShop(input: Partial<ShopInput>) {
  const body = Object.fromEntries(Object.entries(input).filter(([, v]) => v !== ''));
  const res = await axios.post<Shop>(endpoints.shops.list, body);
  return res.data;
}

/** Trường thiếu: giữ nguyên; chuỗi rỗng ở trường tuỳ chọn: xoá. */
export async function updateShop(id: string, input: Partial<ShopInput>) {
  const res = await axios.patch<Shop>(endpoints.shops.details(id), input);
  return res.data;
}

// ----------------------------------------------------------------------
// Cài đặt cửa hàng, trạm (sửa: Chủ quán; trạm: mọi người xem).

export type TenantSettingsInput = {
  dayStartHour: number;
  lateGraceMinutes: number;
  earlyCheckinMinutes: number;
  defaultLeaveDays: number;
  standardWorkdays: number;
  overtimeMultiplier: number;
  latePenaltyAmount: number;
  absencePenaltyAmount: number;
};

/** Đổi cài đặt cửa hàng (trường thiếu: giữ nguyên); trả cửa hàng sau khi sửa. */
export async function updateTenantSettings(input: Partial<TenantSettingsInput>) {
  const res = await axios.patch<Tenant>(endpoints.tenant, input);
  return res.data;
}

export function useStations() {
  const { data, isLoading, mutate } = useSWR<Station[]>(endpoints.stations.list, fetcher);
  return { stations: data ?? [], isLoading, mutate };
}

export async function saveStation(id: string | null, input: { name: string; active?: boolean }) {
  const res = id
    ? await axios.put<Station>(endpoints.stations.details(id), input)
    : await axios.post<Station>(endpoints.stations.list, input);
  return res.data;
}

// ----------------------------------------------------------------------
// Nhật ký (Chủ quán).

export type AuditFilters = {
  actorId?: string;
  targetType?: string;
  targetId?: string;
  action?: string;
  from?: string;
  to?: string;
  page?: number;
  pageSize?: number;
};

/** `enabled = false`: không gọi API. */
export function useAuditLog(filters: AuditFilters, enabled: boolean) {
  const { data, isLoading } = useSWR<Page<AuditEntry>>(
    enabled ? withQuery(endpoints.auditLog, filters) : null,
    fetcher,
    { keepPreviousData: true }
  );
  return { entries: data?.items ?? [], total: data?.total ?? 0, isLoading };
}

// ----------------------------------------------------------------------
// Thực đơn (sửa: Chủ quán).

/** `enabled = false` (không phải Chủ quán): không gọi API. */
export function useMenu(enabled: boolean) {
  const { data, isLoading, mutate } = useSWR<Menu>(enabled ? endpoints.menu.root : null, fetcher);
  return { menu: data, isLoading, mutate };
}

/** `stationId` thiếu: tạo → trạm đang dùng đứng đầu; sửa → giữ nguyên. */
export type CategoryInput = { name: string; active?: boolean; stationId?: string };

export async function saveCategory(id: string | null, input: CategoryInput) {
  const res = id
    ? await axios.put<MenuCategory>(endpoints.menu.category(id), input)
    : await axios.post<MenuCategory>(endpoints.menu.categories, input);
  return res.data;
}

/** Thay toàn bộ món. Size không có `id`: thêm mới; size cũ không gửi lên: bị ngừng. */
export type ItemInput = {
  categoryId: string;
  name: string;
  description: string;
  active: boolean;
  variants: { id?: string; name: string; price: number; active: boolean }[];
  optionGroupIds: string[];
};

export async function saveItem(id: string | null, input: ItemInput) {
  const res = id
    ? await axios.put<MenuItem>(endpoints.menu.item(id), input)
    : await axios.post<MenuItem>(endpoints.menu.items, input);
  return res.data;
}

/** Thay toàn bộ nhóm tuỳ chọn. Tuỳ chọn cũ không gửi lên: bị ngừng. */
export type OptionGroupInput = {
  name: string;
  minSelect: number;
  maxSelect: number;
  active: boolean;
  options: { id?: string; name: string; priceDelta: number; isDefault: boolean; active: boolean }[];
};

export async function saveOptionGroup(id: string | null, input: OptionGroupInput) {
  const res = id
    ? await axios.put<OptionGroup>(endpoints.menu.optionGroup(id), input)
    : await axios.post<OptionGroup>(endpoints.menu.optionGroups, input);
  return res.data;
}

export type MenuReorderKind = 'category' | 'item' | 'optionGroup';

export async function reorderMenu(kind: MenuReorderKind, ids: string[]) {
  await axios.post(endpoints.menu.reorder, { kind, ids });
}

// ----------------------------------------------------------------------
// Món theo quán, bàn.

export function useShopItems(shopId: string | null) {
  const { data, isLoading, mutate } = useSWR<ShopItem[]>(
    shopId ? endpoints.menu.shopItems(shopId) : null,
    fetcher
  );
  return { items: data ?? [], isLoading, mutate };
}

/** `disabled`: Quản lý trở lên; `soldOut`: mọi người ở quán. */
export async function updateShopItem(
  shopId: string,
  itemId: string,
  input: { disabled?: boolean; soldOut?: boolean }
) {
  const res = await axios.patch<ShopItem>(endpoints.menu.shopItem(shopId, itemId), input);
  return res.data;
}

export function useShopTables(shopId: string | null) {
  const { data, isLoading, mutate } = useSWR<ShopTables>(
    shopId ? endpoints.tables.list(shopId) : null,
    fetcher
  );
  return { areas: data?.areas ?? [], tables: data?.tables ?? [], isLoading, mutate };
}

export async function saveArea(
  shopId: string,
  id: string | null,
  input: { name: string; active?: boolean }
) {
  const res = id
    ? await axios.put<Area>(endpoints.tables.area(shopId, id), input)
    : await axios.post<Area>(endpoints.tables.areas(shopId), input);
  return res.data;
}

export type TableInput = {
  name: string;
  areaId: string | null;
  seats: number | null;
  active: boolean;
};

export async function saveTable(shopId: string, id: string | null, input: TableInput) {
  const res = id
    ? await axios.put<DiningTable>(endpoints.tables.table(shopId, id), input)
    : await axios.post<DiningTable>(endpoints.tables.list(shopId), input);
  return res.data;
}

export async function reorderTables(shopId: string, kind: 'area' | 'table', ids: string[]) {
  await axios.post(endpoints.tables.reorder(shopId), { kind, ids });
}

/** Thực đơn đang bán của quán cho màn gọi món (kể cả món hết hôm nay, `soldOut`), tự tải lại mỗi 30 giây. */
export function useShopMenu(shopId: string | null) {
  const { data, isLoading, mutate } = useSWR<ShopMenu>(
    shopId ? endpoints.menu.shopMenu(shopId) : null,
    fetcher,
    { refreshInterval: 30_000 }
  );
  return { categories: data?.categories ?? [], isLoading, mutate };
}

// ----------------------------------------------------------------------
// Đơn hàng (gọi món). Server tự tính giá; mọi thao tác sửa gửi `version` của đơn, lệch → 409 (tải lại đơn).

/** Đơn đang mở của quán (mọi người ở quán), tự tải lại mỗi `refreshMs` (Q4: 3–5 giây). */
export function useOpenOrders(shopId: string | null, refreshMs = 4000) {
  const { data, error, isLoading, mutate } = useSWR<Order[]>(
    shopId ? endpoints.orders.open(shopId) : null,
    fetcher,
    { refreshInterval: refreshMs }
  );
  return { orders: data ?? [], error, isLoading, mutate };
}

/** Một đơn. Đơn đã đóng: Quản lý trở lên. */
export function useOrder(id: string | null, refreshMs = 4000) {
  const { data, error, isLoading, mutate } = useSWR<Order>(
    id ? endpoints.orders.details(id) : null,
    fetcher,
    { refreshInterval: refreshMs }
  );
  return { order: data, error, isLoading, mutate };
}

/** Món gọi: size + tuỳ chọn của món; giá do server tính. */
export type OrderLineInput = {
  itemId: string;
  variantId: string;
  optionIds: string[];
  /** 1–99, mặc định 1. */
  quantity?: number;
  /** ≤ 100 ký tự. */
  note?: string;
};

export type CreateOrderInput = {
  type: OrderType;
  /** Chỉ đơn tại chỗ; bàn phải trống. */
  tableId?: string | null;
  /** Bắt buộc với đơn giao hàng. */
  channel?: DeliveryChannel | null;
  channelRef?: string;
  /** Tên / SĐT khách, ≤ 100 ký tự. */
  customerNote?: string;
  lines?: OrderLineInput[];
};

export async function createOrder(shopId: string, input: CreateOrderInput) {
  const res = await axios.post<Order>(endpoints.orders.create(shopId), input);
  return res.data;
}

export async function addOrderLines(id: string, version: number, lines: OrderLineInput[]) {
  const res = await axios.post<Order>(endpoints.orders.lines(id), { version, lines });
  return res.data;
}

/** Chỉ món chưa gửi. Trường thiếu giữ nguyên; `note: ''` là xoá; đổi size / tuỳ chọn thì tính lại giá. */
export async function updateOrderLine(
  id: string,
  lineId: string,
  input: {
    version: number;
    quantity?: number;
    note?: string;
    variantId?: string;
    optionIds?: string[];
  }
) {
  const res = await axios.patch<Order>(endpoints.orders.line(id, lineId), input);
  return res.data;
}

/** Xoá món chưa gửi (ai cũng được). */
export async function deleteOrderLine(id: string, lineId: string, version: number) {
  const res = await axios.delete<Order>(withQuery(endpoints.orders.line(id, lineId), { version }));
  return res.data;
}

/** Gửi mọi món chưa gửi tới trạm của món. */
export async function sendOrder(id: string, version: number) {
  const res = await axios.post<Order>(endpoints.orders.send(id), { version });
  return res.data;
}

/** Huỷ món đã gửi / xong (Quản lý trở lên, bắt buộc lý do). `quantity` < số lượng: huỷ một phần. */
export async function voidOrderLine(
  id: string,
  lineId: string,
  input: { version: number; reason: string; quantity?: number }
) {
  const res = await axios.post<Order>(endpoints.orders.voidLine(id, lineId), input);
  return res.data;
}

/**
 * Giảm giá (Quản lý trở lên): có `lineId` là giảm dòng, không có là giảm cả đơn. `kind: null` bỏ giảm;
 * đặt giảm bắt buộc `reason`. `percent`: 1–100.
 */
export async function setOrderDiscount(
  id: string,
  input: {
    version: number;
    lineId?: string;
    kind: DiscountKind | null;
    value?: number;
    reason?: string;
  }
) {
  const res = await axios.post<Order>(endpoints.orders.discount(id), input);
  return res.data;
}

/** Chuyển đơn tại chỗ sang bàn trống cùng quán. */
export async function moveOrder(id: string, version: number, tableId: string) {
  const res = await axios.post<Order>(endpoints.orders.move(id), { version, tableId });
  return res.data;
}

/** Huỷ đơn chưa trả. Có món đã gửi: Quản lý trở lên, bắt buộc lý do. */
export async function cancelOrder(id: string, version: number, reason?: string) {
  const res = await axios.post<Order>(endpoints.orders.cancel(id), { version, reason });
  return res.data;
}

// ----------------------------------------------------------------------
// Gộp bàn, tách / chuyển món, trả riêng (docs/plans/orders-2b.md, T1). `version` lệch ở bất kỳ đơn nào → 409.

/**
 * Gộp đơn `from` vào đơn `id`; trả đơn đích. Cả hai phải là đơn tại chỗ đang mở, cùng quán, không giảm giá cả đơn.
 * Đơn `from` thành `merged`, bàn của nó trống.
 */
export async function mergeOrder(
  id: string,
  version: number,
  from: { fromOrderId: string; fromVersion: number }
) {
  const res = await axios.post<Order>(endpoints.orders.merge(id), { version, ...from });
  return res.data;
}

/** Nơi nhận món: bàn trống (tạo đơn mới) hoặc đơn đang mở (cả hai đơn không được giảm giá cả đơn). */
export type SplitTarget = { tableId: string } | { toOrderId: string; toVersion: number };

/** Tách / chuyển món; trả đơn gốc sau khi tách. Đơn gốc phải còn ít nhất một món. */
export async function splitOrder(
  id: string,
  version: number,
  lines: OrderLinePick[],
  target: SplitTarget
) {
  const res = await axios.post<Order>(endpoints.orders.split(id), { version, lines, ...target });
  return res.data;
}

/** Tính trước tiền phần tách và phần còn lại, không ghi gì. Đơn đang mở hoặc đã thanh toán. */
export async function previewSplitOrder(id: string, version: number, lines: OrderLinePick[]) {
  const res = await axios.post<OrderSplitPreview>(endpoints.orders.splitPreview(id), {
    version,
    lines,
  });
  return res.data;
}

/**
 * Trả riêng: tách món đã chọn và thu tiền luôn; trả đơn **mới** đã thanh toán (để in), đơn gốc vẫn mở — cần tải lại.
 * `expectedTotal` = `taken.total` của `previewSplitOrder`; khác số server tính → 409.
 */
export async function splitPayOrder(
  id: string,
  input: {
    version: number;
    lines: OrderLinePick[];
    expectedTotal: number;
    payments: PaymentInput[];
  }
) {
  const res = await axios.post<Order>(endpoints.orders.splitPay(id), input);
  return res.data;
}

// ----------------------------------------------------------------------
// Thanh toán + ca thu ngân (T3).

/** Thanh toán đơn đang mở: tổng các khoản phải bằng đúng `amountDue`. Tiền mặt cần ca đang mở. */
export async function payOrder(id: string, version: number, payments: PaymentInput[]) {
  const res = await axios.post<Order>(endpoints.orders.pay(id), { version, payments });
  return res.data;
}

/**
 * Trả lại món của hoá đơn đã trả trong ngày làm việc: Quản lý trở lên, bắt buộc lý do; hoá đơn vẫn `paid`.
 * Tiền hoàn = `order.total − remaining.total` của `previewSplitOrder`; Σ `refunds` phải đúng bằng số đó (0 đ: rỗng).
 * `restock: false` (món đã làm): không cộng lại kho. Trả hết mọi món → 400, dùng `voidPaidOrder`.
 */
export async function returnOrderItems(
  id: string,
  input: {
    version: number;
    lines: OrderLinePick[];
    reason: string;
    restock: boolean;
    refunds: RefundInput[];
  }
) {
  const res = await axios.post<Order>(endpoints.orders.returnItems(id), input);
  return res.data;
}

/**
 * Huỷ hoá đơn đã trả trong ngày làm việc: Quản lý trở lên, bắt buộc lý do; hoàn theo đúng phương thức phần chưa hoàn.
 */
export async function voidPaidOrder(id: string, version: number, reason: string) {
  const res = await axios.post<Order>(endpoints.orders.void(id), { version, reason });
  return res.data;
}

/** Ghi một lần in hoá đơn; `reprint` → in kèm "IN LẠI". */
export async function recordReceiptPrint(id: string) {
  const res = await axios.post<ReceiptPrint>(endpoints.orders.prints(id), {});
  return res.data;
}

/**
 * Lịch sử hoá đơn của quán (đơn đã đóng). Quản lý trở lên: theo khoảng ngày làm việc `yyyy-mm-dd` (mặc định hôm nay,
 * tối đa 31 ngày). Nhân viên: đơn đóng trong ca đang mở (bỏ qua khoảng ngày).
 */
export function useOrderHistory(shopId: string | null, range: { from?: string; to?: string } = {}) {
  const { data, error, isLoading, mutate } = useSWR<Order[]>(
    shopId ? withQuery(endpoints.orders.history(shopId), range) : null,
    fetcher
  );
  return { orders: data ?? [], error, isLoading, mutate };
}

/** Ca đang mở của quán (`null` nếu chưa mở). */
export function useCurrentShift(shopId: string | null) {
  const { data, error, isLoading, mutate } = useSWR<CashShift | null>(
    shopId ? endpoints.shifts.current(shopId) : null,
    fetcher
  );
  return { shift: data ?? null, error, isLoading, mutate };
}

/** Danh sách ca theo ngày làm việc lúc mở (Quản lý trở lên). */
export function useShifts(shopId: string | null, range: { from?: string; to?: string } = {}) {
  const { data, error, isLoading, mutate } = useSWR<CashShift[]>(
    shopId ? withQuery(endpoints.shifts.list(shopId), range) : null,
    fetcher
  );
  return { shifts: data ?? [], error, isLoading, mutate };
}

/** Mở ca (một ca mở mỗi quán; đang có ca → 409). */
export async function openShift(shopId: string, openingCash: number) {
  const res = await axios.post<CashShift>(endpoints.shifts.open(shopId), { openingCash });
  return res.data;
}

/** Chốt ca: nhập tiền đếm được; hệ thống ghi chênh lệch, không chặn. */
export async function closeShift(shopId: string, countedCash: number, note?: string) {
  const res = await axios.post<CashShift>(endpoints.shifts.close(shopId), { countedCash, note });
  return res.data;
}

// ----------------------------------------------------------------------
// Màn Bếp / Bar (T4). Đánh dấu xong không cần / không đổi `version` của đơn (bếp không tranh với thu ngân).

/** Món chờ + vừa xong của trạm ở quán, tự tải lại mỗi `refreshMs`. */
export function useKitchen(shopId: string | null, stationId: string | null, refreshMs = 4000) {
  const { data, error, isLoading, mutate } = useSWR<KitchenBoard>(
    shopId && stationId ? endpoints.kitchen.board(shopId, stationId) : null,
    fetcher,
    { refreshInterval: refreshMs }
  );
  return { board: data ?? null, error, isLoading, mutate };
}

/** `done: true`: món đã gửi → xong. `false`: hoàn tác (chỉ trong 30 phút sau khi xong). */
export async function setKitchenLineDone(orderId: string, lineId: string, done: boolean) {
  await axios.post(endpoints.kitchen.lineDone(orderId, lineId), { done });
}

/** Xong mọi món chờ của đơn ở trạm; trả số món vừa xong. */
export async function setKitchenOrderDone(orderId: string, stationId: string) {
  const res = await axios.post<{ done: number }>(endpoints.kitchen.orderDone(orderId), { stationId });
  return res.data.done;
}

/** Sửa tên / SĐT khách của đơn đang mở (mọi người ở quán); `''` là xoá. */
export async function updateOrderCustomer(id: string, version: number, customerNote: string) {
  const res = await axios.post<Order>(endpoints.orders.customer(id), { version, customerNote });
  return res.data;
}

// ----------------------------------------------------------------------
// Kho: nguyên liệu (xem: mọi người; sửa: Chủ quán), nhà cung cấp (xem: Quản lý trở lên; sửa: Chủ quán),
// công thức (xem: Quản lý trở lên; sửa: Chủ quán), mức tồn tối thiểu (Quản lý được gán quán / Chủ quán).

export function useIngredients() {
  const { data, isLoading, mutate } = useSWR<Ingredient[]>(endpoints.ingredients.list, fetcher);
  return { ingredients: data ?? [], isLoading, mutate };
}

/** Tạo: `name`, `baseUnit` bắt buộc. Sửa: trường thiếu giữ nguyên; `units` có thì thay cả danh sách. */
export type IngredientInput = {
  name: string;
  baseUnit: BaseUnit;
  active: boolean;
  units: { name: string; factor: number }[];
};

export async function createIngredient(
  input: Omit<IngredientInput, 'active'> & { active?: boolean }
) {
  const res = await axios.post<Ingredient>(endpoints.ingredients.list, input);
  return res.data;
}

export async function updateIngredient(id: string, input: Partial<IngredientInput>) {
  const res = await axios.patch<Ingredient>(endpoints.ingredients.details(id), input);
  return res.data;
}

/** `enabled = false` (Nhân viên): không gọi API, tránh 403. */
export function useSuppliers(enabled: boolean) {
  const { data, isLoading, mutate } = useSWR<Supplier[]>(
    enabled ? endpoints.suppliers.list : null,
    fetcher
  );
  return { suppliers: data ?? [], isLoading, mutate };
}

/** Sửa: trường thiếu giữ nguyên; `phone` / `note` gửi chuỗi rỗng là xoá. */
export type SupplierInput = { name: string; phone: string; note: string; active: boolean };

export async function createSupplier(input: Partial<SupplierInput> & { name: string }) {
  const res = await axios.post<Supplier>(endpoints.suppliers.list, input);
  return res.data;
}

export async function updateSupplier(id: string, input: Partial<SupplierInput>) {
  const res = await axios.patch<Supplier>(endpoints.suppliers.details(id), input);
  return res.data;
}

/** `enabled = false` (Nhân viên): không gọi API. */
export function useRecipes(enabled: boolean) {
  const { data, isLoading, mutate } = useSWR<Recipes>(
    enabled ? endpoints.recipes.list : null,
    fetcher
  );
  return { recipes: data, isLoading, mutate };
}

/** Thay cả công thức của một size (`variant`) hoặc một tuỳ chọn (`option`); danh sách rỗng = bỏ công thức. */
export async function saveRecipe(
  target: 'variant' | 'option',
  id: string,
  lines: { ingredientId: string; quantity: number }[]
) {
  const url = target === 'variant' ? endpoints.recipes.variant(id) : endpoints.recipes.option(id);
  const res = await axios.put<RecipeTarget>(url, { lines });
  return res.data;
}

/** `minQuantity = null`: bỏ mức tối thiểu. */
export async function setStockMin(
  shopId: string,
  ingredientId: string,
  minQuantity: number | null
) {
  const res = await axios.patch<StockMin>(endpoints.stock.min(shopId, ingredientId), {
    minQuantity,
  });
  return res.data;
}

// ----------------------------------------------------------------------
// Kho (T2): tồn theo quán, thẻ kho, phiếu kho. Giá trị / thành tiền là `null` với Nhân viên.

export function useShopStock(shopId: string | null) {
  const { data, isLoading, mutate } = useSWR<StockRow[]>(
    shopId ? endpoints.stock.list(shopId) : null,
    fetcher
  );
  return { stock: data ?? [], isLoading, mutate };
}

export function useStockMovements(
  shopId: string | null,
  ingredientId: string | null,
  page = 1,
  pageSize = 50
) {
  const { data, isLoading, mutate } = useSWR<Page<StockMovement>>(
    shopId && ingredientId
      ? withQuery(endpoints.stock.movements(shopId, ingredientId), { page, pageSize })
      : null,
    fetcher
  );
  return { movements: data?.items ?? [], total: data?.total ?? 0, isLoading, mutate };
}

export type StockDocFilters = {
  kind?: StockDocKind;
  status?: StockDocStatus;
  page?: number;
  pageSize?: number;
};

/** Phiếu của quán, kể cả phiếu chuyển đến đã hoàn tất / huỷ. */
export function useStockDocs(shopId: string | null, filters: StockDocFilters = {}) {
  const { data, isLoading, mutate } = useSWR<Page<StockDoc>>(
    shopId ? withQuery(endpoints.stockDocs.list(shopId), filters) : null,
    fetcher
  );
  return { docs: data?.items ?? [], total: data?.total ?? 0, isLoading, mutate };
}

export function useStockDoc(id: string | null) {
  const { data, isLoading, mutate } = useSWR<StockDocDetail>(
    id ? endpoints.stockDocs.details(id) : null,
    fetcher
  );
  return { doc: data, isLoading, mutate };
}

/**
 * Dòng phiếu theo loại — nhập: `inputQuantity` + `amount` (+ `unitId`); huỷ: `inputQuantity` + `reason` (+ `note`,
 * bắt buộc khi `other`; + `unitId`); chuyển: `inputQuantity` (+ `unitId`); kiểm: `counted` (đơn vị gốc, + `note`).
 */
export type StockDocLineInput = {
  ingredientId: string;
  unitId?: string | null;
  inputQuantity?: number | null;
  amount?: number | null;
  counted?: number | null;
  reason?: WasteReason | null;
  note?: string | null;
};

/** Nội dung phiếu: PATCH thay toàn bộ (trường thiếu = trống). NCC chỉ phiếu nhập; quán nhận chỉ phiếu chuyển. */
export type StockDocInput = {
  toShopId?: string | null;
  supplierId?: string | null;
  supplierInvoiceNo?: string | null;
  supplierInvoiceDate?: string | null;
  note?: string | null;
  lines: StockDocLineInput[];
};

/** Tạo nháp. Nhân viên chỉ tạo được `count` / `waste`. */
export async function createStockDoc(shopId: string, kind: StockDocKind, input: StockDocInput) {
  const res = await axios.post<StockDocDetail>(endpoints.stockDocs.list(shopId), { kind, ...input });
  return res.data;
}

/** Sửa nháp (người tạo hoặc Quản lý). */
export async function updateStockDoc(id: string, input: StockDocInput) {
  const res = await axios.patch<StockDocDetail>(endpoints.stockDocs.details(id), input);
  return res.data;
}

/** Xoá hẳn phiếu nháp (người tạo hoặc Quản lý). */
export async function deleteStockDoc(id: string) {
  await axios.delete(endpoints.stockDocs.details(id));
}

/** Hoàn tất: tính vào kho (Quản lý ở quán phiếu; chuyển: quán gửi). */
export async function completeStockDoc(id: string) {
  const res = await axios.post<StockDocDetail>(endpoints.stockDocs.complete(id), {});
  return res.data;
}

/** Huỷ phiếu đã hoàn tất: đảo ngược đúng số đã ghi; bắt buộc lý do. */
export async function cancelStockDoc(id: string, reason: string) {
  const res = await axios.post<StockDocDetail>(endpoints.stockDocs.cancel(id), { reason });
  return res.data;
}

// ----------------------------------------------------------------------
// Nhân sự 4a: hồ sơ (server lọc trường nhạy cảm theo vai trò), phép năm, ca mẫu, lịch làm.

/** Danh sách hồ sơ người dùng hiện tại được xem. */
export function useEmployees() {
  const { data, error, isLoading, mutate } = useSWR<Employee[]>(endpoints.employees.list, fetcher);
  return { employees: data ?? [], error, isLoading, mutate };
}

export function useEmployee(userId: string | null) {
  const { data, error, isLoading, mutate } = useSWR<EmployeeDetail>(
    userId ? endpoints.employees.details(userId) : null,
    fetcher
  );
  return { employee: data ?? null, error, isLoading, mutate };
}

/** Chủ quán sửa hồ sơ. Trường thiếu: giữ nguyên; chuỗi rỗng: xoá. Ngày `yyyy-mm-dd`. */
export type EmployeeProfileInput = {
  birthDate: string;
  gender: Gender | '';
  address: string;
  hiredOn: string;
  leftOn: string;
  jobTitle: string;
  idNumber: string;
  bankBin: string;
  bankAccountNo: string;
  bankAccountName: string;
  emergencyName: string;
  emergencyPhone: string;
  note: string;
};

export async function updateEmployee(userId: string, input: Partial<EmployeeProfileInput>) {
  const res = await axios.patch<EmployeeDetail>(endpoints.employees.details(userId), input);
  return res.data;
}

/** Tự sửa SĐT, địa chỉ, liên hệ khẩn cấp (mọi vai trò). Trường thiếu: giữ nguyên; chuỗi rỗng: xoá. */
export type MyProfileInput = {
  phone: string;
  address: string;
  emergencyName: string;
  emergencyPhone: string;
};

export async function updateMyProfile(input: Partial<MyProfileInput>) {
  const res = await axios.patch<EmployeeDetail>(endpoints.me.profile, input);
  return res.data;
}

/** Chủ quán đặt phép năm riêng (bước 0,5); `null`: quay về phép mặc định của cửa hàng. */
export async function setLeaveAllowance(userId: string, year: number, days: number | null) {
  const res = await axios.put<LeaveAllowance>(endpoints.employees.leaveAllowance(userId, year), {
    days,
  });
  return res.data;
}

/** Ca mẫu của quán (kể cả đã ngừng, xem `active`). */
export function useShiftTemplates(shopId: string | null) {
  const { data, error, isLoading, mutate } = useSWR<ShiftTemplate[]>(
    shopId ? endpoints.shiftTemplates.list(shopId) : null,
    fetcher
  );
  return { templates: data ?? [], error, isLoading, mutate };
}

export type ShiftTemplateInput = {
  name: string;
  /** `HH:MM`. */
  startTime: string;
  endTime: string;
  breakMinutes: number;
  sortOrder: number;
  active: boolean;
};

export async function createShiftTemplate(
  shopId: string,
  input: Pick<ShiftTemplateInput, 'name' | 'startTime' | 'endTime'> & Partial<ShiftTemplateInput>
) {
  const res = await axios.post<ShiftTemplate>(endpoints.shiftTemplates.list(shopId), input);
  return res.data;
}

/** Không đổi các ca đã xếp (ca chụp lại tên / giờ lúc xếp). */
export async function updateShiftTemplate(id: string, input: Partial<ShiftTemplateInput>) {
  const res = await axios.patch<ShiftTemplate>(endpoints.shiftTemplates.details(id), input);
  return res.data;
}

/** Lịch làm của quán theo ngày bắt đầu ca `yyyy-mm-dd` trong `[from, to]` (tối đa 62 ngày). */
export function useWorkShifts(shopId: string | null, range: { from: string; to: string } | null) {
  const { data, error, isLoading, mutate } = useSWR<WorkShift[]>(
    shopId && range ? withQuery(endpoints.workShifts.list(shopId), range) : null,
    fetcher
  );
  return { shifts: data ?? [], error, isLoading, mutate };
}

/**
 * Xếp ca: có `templateId` thì lấy giờ / nghỉ / tên của ca mẫu (trường gửi kèm ghi đè); không có thì cần
 * `startTime`, `endTime`. Trùng giờ cùng người (kể cả quán khác) → 409; người không được gán quán → 400.
 */
export type CreateWorkShiftInput = {
  userId: string;
  workDate: string;
  templateId?: string;
  startTime?: string;
  endTime?: string;
  breakMinutes?: number;
  name?: string;
};

export async function createWorkShift(shopId: string, input: CreateWorkShiftInput) {
  const res = await axios.post<WorkShift>(endpoints.workShifts.list(shopId), input);
  return res.data;
}

/** Trường thiếu: giữ nguyên; `name` rỗng: xoá. Ca đã có lượt chấm chỉ sửa được giờ (409). */
export type UpdateWorkShiftInput = Partial<Omit<CreateWorkShiftInput, 'templateId'>>;

export async function updateWorkShift(id: string, input: UpdateWorkShiftInput) {
  const res = await axios.patch<WorkShift>(endpoints.workShifts.details(id), input);
  return res.data;
}

/** Ca đã có lượt chấm công không xoá được (409). */
export async function deleteWorkShift(id: string) {
  await axios.delete(endpoints.workShifts.details(id));
}

/** Chép mọi ca của tuần (thứ Hai `fromWeek`) sang tuần đích (thứ Hai `toWeek`); ca không xếp được trả trong `skipped`. */
export async function copyWorkWeek(shopId: string, fromWeek: string, toWeek: string) {
  const res = await axios.post<CopyWeekResult>(endpoints.workShifts.copyWeek(shopId), {
    fromWeek,
    toWeek,
  });
  return res.data;
}

// Nhân sự 4a — T2: chấm công, quản lý công, đơn nghỉ, bảng công.

/** Trạng thái chấm công của tôi: lượt đang mở, ca quanh hiện tại, giờ server. */
export function useMyAttendance() {
  const { data, error, isLoading, mutate } = useSWR<MyAttendance>(endpoints.attendance.me, fetcher);
  return { attendance: data ?? null, error, isLoading, mutate };
}

/** Chấm vào ở quán: khớp ca gần nhất, không khớp → ngoài lịch. Đang có lượt mở → 409. */
export async function checkIn(shopId: string) {
  const res = await axios.post<Attendance>(endpoints.attendance.checkIn, { shopId });
  return res.data;
}

/** Chấm ra lượt đang mở. Chưa vào / lượt quá 16 giờ → 409. */
export async function checkOut() {
  const res = await axios.post<Attendance>(endpoints.attendance.checkOut, {});
  return res.data;
}

/** Lượt chấm của quán theo ngày công trong `[from, to]` (tối đa 62 ngày), kể cả đã huỷ. */
export function useShopAttendances(
  shopId: string | null,
  range: { from: string; to: string; userId?: string } | null
) {
  const { data, error, isLoading, mutate } = useSWR<Attendance[]>(
    shopId && range ? withQuery(endpoints.attendances.list(shopId), range) : null,
    fetcher
  );
  return { attendances: data ?? [], error, isLoading, mutate };
}

/**
 * Thêm tay một lượt (giờ ISO). Có `shiftId` thì gắn ca; không có là ngoài lịch, được duyệt luôn. `reason` bắt buộc.
 * Quản lý không thêm cho chính mình (403).
 */
export type CreateAttendanceInput = {
  userId: string;
  shiftId?: string;
  checkInAt: string;
  checkOutAt?: string;
  reason: string;
};

export async function createAttendance(shopId: string, input: CreateAttendanceInput) {
  const res = await axios.post<Attendance>(endpoints.attendances.list(shopId), input);
  return res.data;
}

/**
 * Sửa giờ (ISO) / duyệt ngoài lịch (`approved`) / làm thêm đã duyệt (`overtimeMinutes`, lượt có ca). Trường thiếu:
 * giữ nguyên; `reason` bắt buộc. Quản lý không sửa công của chính mình (403).
 */
export type UpdateAttendanceInput = {
  checkInAt?: string;
  checkOutAt?: string;
  approved?: boolean;
  overtimeMinutes?: number;
  reason: string;
};

export async function updateAttendance(id: string, input: UpdateAttendanceInput) {
  const res = await axios.patch<Attendance>(endpoints.attendances.details(id), input);
  return res.data;
}

export async function voidAttendance(id: string, reason: string) {
  const res = await axios.post<Attendance>(endpoints.attendances.void(id), { reason });
  return res.data;
}

/** Đơn của tôi + đơn tôi duyệt được (`canDecide`), mới nhất trước. */
export function useLeaveRequests(
  filter: { status?: LeaveStatus; userId?: string; from?: string; to?: string } = {}
) {
  const { data, error, isLoading, mutate } = useSWR<LeaveRequest[]>(
    withQuery(endpoints.leaveRequests.list, filter),
    fetcher
  );
  return { leaveRequests: data ?? [], error, isLoading, mutate };
}

/**
 * Tạo đơn: `endDate` mặc định = `startDate`; `half` chỉ khi một ngày; `userId` = người duyệt tạo hộ (được ngày đã
 * qua). Trùng đơn chờ / đã duyệt → 409.
 */
export type CreateLeaveInput = {
  userId?: string;
  kind: LeaveKind;
  startDate: string;
  endDate?: string;
  half?: LeaveHalf;
  reason?: string;
};

export async function createLeaveRequest(input: CreateLeaveInput) {
  const res = await axios.post<LeaveRequest>(endpoints.leaveRequests.list, input);
  return res.data;
}

/** Duyệt / từ chối (ghi chú tuỳ chọn), rút (người nghỉ), huỷ đơn đã duyệt (bắt buộc `note`). */
export async function decideLeaveRequest(
  id: string,
  action: 'approve' | 'reject' | 'withdraw' | 'cancel',
  note?: string
) {
  const res = await axios.post<LeaveRequest>(endpoints.leaveRequests.action(id, action), {
    note: note ?? null,
  });
  return res.data;
}

/** Bảng công tháng của quán (`month` = `yyyy-mm`), Quản lý quán / Chủ quán. */
export function useShopTimesheet(shopId: string | null, month: string | null) {
  const { data, error, isLoading, mutate } = useSWR<ShopTimesheet>(
    shopId && month ? withQuery(endpoints.timesheets.shop(shopId), { month }) : null,
    fetcher
  );
  return { timesheet: data ?? null, error, isLoading, mutate };
}

/** Bảng công một quán, gọi khi bấm xuất CSV (không giữ trong bộ nhớ đệm). */
export function fetchShopTimesheet(shopId: string, month: string): Promise<ShopTimesheet> {
  return fetcher(withQuery(endpoints.timesheets.shop(shopId), { month }));
}

/** Bảng công tháng của tôi (mọi quán), kèm lượt chấm và ca vắng. */
export function useMyTimesheet(month: string | null) {
  const { data, error, isLoading, mutate } = useSWR<MyTimesheet>(
    month ? withQuery(endpoints.timesheets.me, { month }) : null,
    fetcher
  );
  return { timesheet: data ?? null, error, isLoading, mutate };
}

// ----------------------------------------------------------------------
// Báo cáo bán hàng (Quản lý trở lên; `enabled = false` với Nhân viên để không gọi API, tránh 403).

function reportKey(url: string, filter: ReportFilter | null, extra: Record<string, string> = {}) {
  if (!filter) return null;
  return withQuery(url, { from: filter.from, to: filter.to, shopId: filter.shopId, ...extra });
}

/** Tổng quan + so với kỳ trước + từng quán. */
export function useReportSummary(filter: ReportFilter | null) {
  const { data, error, isLoading } = useSWR<ReportSummary>(
    reportKey(endpoints.reports.summary, filter),
    fetcher
  );
  return { summary: data ?? null, error, isLoading };
}

/** Doanh thu theo ngày (đủ mọi ngày của kỳ) hoặc theo giờ (0–23, cộng dồn). */
export function useReportTimeline(filter: ReportFilter | null, granularity: ReportGranularity) {
  const { data, error, isLoading } = useSWR<ReportTimeline>(
    reportKey(endpoints.reports.timeline, filter, { granularity }),
    fetcher
  );
  return { timeline: data ?? null, error, isLoading };
}

/** Theo loại đơn + kênh giao hàng. */
export function useReportChannels(filter: ReportFilter | null) {
  const { data, error, isLoading } = useSWR<ReportRows<ReportChannelRow>>(
    reportKey(endpoints.reports.channels, filter),
    fetcher
  );
  return { rows: data?.rows ?? [], error, isLoading };
}

/** Theo phương thức thanh toán (luôn đủ 3 dòng). */
export function useReportPayments(filter: ReportFilter | null) {
  const { data, error, isLoading } = useSWR<ReportRows<ReportPaymentRow>>(
    reportKey(endpoints.reports.payments, filter),
    fetcher
  );
  return { rows: data?.rows ?? [], error, isLoading };
}

/** Món bán chạy theo món / size / danh mục. */
export function useReportItems(filter: ReportFilter | null, groupBy: ReportGroupBy) {
  const { data, error, isLoading } = useSWR<ReportItems>(
    reportKey(endpoints.reports.items, filter, { groupBy }),
    fetcher
  );
  return { rows: data?.rows ?? [], error, isLoading };
}

/** Chống thất thoát: huỷ món, huỷ đơn / hoá đơn, giảm giá, in lại, chênh lệch ca, tổng theo người. */
export function useReportLosses(filter: ReportFilter | null) {
  const { data, error, isLoading } = useSWR<ReportLosses>(
    reportKey(endpoints.reports.losses, filter),
    fetcher
  );
  return { losses: data ?? null, error, isLoading };
}

// ----------------------------------------------------------------------
// Báo cáo kho + food cost (Quản lý trở lên; `filter = null` thì không gọi).

export function useFoodCostReport(filter: ReportFilter | null) {
  const { data, isLoading, error, mutate } = useSWR<FoodCostReport>(
    reportKey(endpoints.reports.foodCost, filter),
    fetcher
  );
  return { report: data, isLoading, error, mutate };
}

export function useStockReport(filter: ReportFilter | null) {
  const { data, isLoading, error, mutate } = useSWR<StockReport>(
    reportKey(endpoints.reports.stock, filter),
    fetcher
  );
  return { report: data, isLoading, error, mutate };
}

// ----------------------------------------------------------------------
// Lương: dữ liệu đầu vào (chỉ Chủ quán; tham số `null` thì không gọi, tránh 403). Dữ liệu thuộc tháng đã chốt → 409.

/** Mỗi nhân viên một dòng (cả người chưa có mức, người đã khoá): mức đang áp dụng + mức sắp tới. */
export function useCurrentPayRates(enabled: boolean) {
  const { data, error, isLoading, mutate } = useSWR<EmployeePayRate[]>(
    enabled ? endpoints.pay.currentRates : null,
    fetcher
  );
  return { currentRates: data ?? [], error, isLoading, mutate };
}

/** Tải lại danh sách mức hiện tại và lịch sử của từng người đang mở. */
function refreshPayRates() {
  return globalMutate((key) => typeof key === 'string' && key.endsWith('/pay-rates'));
}

/** Lịch sử mức lương của một người, mới nhất trước. */
export function usePayRates(userId: string | null) {
  const { data, error, isLoading, mutate } = useSWR<PayRate[]>(
    userId ? endpoints.pay.rates(userId) : null,
    fetcher
  );
  return { payRates: data ?? [], error, isLoading, mutate };
}

export type PayRateInput = { kind: PayKind; amount: number; effectiveFrom: string; note?: string };

/** Đã có mức cùng ngày → 409. Tự tải lại các danh sách mức lương. */
export async function createPayRate(userId: string, input: PayRateInput) {
  const res = await axios.post<PayRate>(endpoints.pay.rates(userId), input);
  await refreshPayRates();
  return res.data;
}

export async function deletePayRate(id: string) {
  await axios.delete(endpoints.pay.rate(id));
  await refreshPayRates();
}

/** Danh mục phụ cấp, kể cả loại đã ngừng dùng. */
export function useAllowanceTypes(enabled: boolean) {
  const { data, error, isLoading, mutate } = useSWR<AllowanceType[]>(
    enabled ? endpoints.pay.allowanceTypes : null,
    fetcher
  );
  return { allowanceTypes: data ?? [], error, isLoading, mutate };
}

export type AllowanceTypeInput = {
  name: string;
  basis: AllowanceBasis;
  active?: boolean;
  /** Thiếu khi tạo: xếp cuối. */
  sortOrder?: number;
};

export async function createAllowanceType(input: AllowanceTypeInput) {
  const res = await axios.post<AllowanceType>(endpoints.pay.allowanceTypes, input);
  return res.data;
}

/** Trường thiếu: giữ nguyên. Đổi `basis` khi đã gán cho nhân viên → 409. */
export async function updateAllowanceType(id: string, input: Partial<AllowanceTypeInput>) {
  const res = await axios.patch<AllowanceType>(endpoints.pay.allowanceType(id), input);
  return res.data;
}

/** Phụ cấp của một người (cả lịch sử): theo loại, trong mỗi loại mới nhất trước. */
export function useEmployeeAllowances(userId: string | null) {
  const { data, error, isLoading, mutate } = useSWR<EmployeeAllowance[]>(
    userId ? endpoints.pay.allowances(userId) : null,
    fetcher
  );
  return { allowances: data ?? [], error, isLoading, mutate };
}

/** Gán / đổi mức / dừng (`amount = 0`) từ `effectiveFrom`; đã có dòng cùng loại cùng ngày → 409. */
export async function createEmployeeAllowance(
  userId: string,
  input: { allowanceTypeId: string; amount: number; effectiveFrom: string }
) {
  const res = await axios.post<EmployeeAllowance>(endpoints.pay.allowances(userId), input);
  return res.data;
}

/** Xoá dòng gán nhầm: mức trước đó cùng loại áp dụng trở lại. Muốn dừng phụ cấp thì thêm dòng `amount = 0`. */
export async function deleteEmployeeAllowance(id: string) {
  await axios.delete(endpoints.pay.allowance(id));
}

/** Thưởng / phạt tay của tháng (`yyyy-mm`), kể cả khoản đã huỷ. */
export function usePayAdjustments(month: string | null, userId?: string) {
  const { data, error, isLoading, mutate } = useSWR<PayMonthList<PayAdjustment>>(
    month ? withQuery(endpoints.pay.adjustments, { month, userId }) : null,
    fetcher
  );
  return { adjustments: data?.items ?? [], locked: data?.locked ?? false, error, isLoading, mutate };
}

/** `amount` dương = thưởng, âm = phạt / khấu trừ. */
export async function createPayAdjustment(input: {
  userId: string;
  month: string;
  amount: number;
  reason: string;
}) {
  const res = await axios.post<PayAdjustment>(endpoints.pay.adjustments, input);
  return res.data;
}

export async function voidPayAdjustment(id: string, reason: string) {
  const res = await axios.post<PayAdjustment>(endpoints.pay.voidAdjustment(id), { reason });
  return res.data;
}

/** Ứng lương của tháng (`yyyy-mm`), kể cả khoản đã huỷ. */
export function useSalaryAdvances(month: string | null, userId?: string) {
  const { data, error, isLoading, mutate } = useSWR<PayMonthList<SalaryAdvance>>(
    month ? withQuery(endpoints.pay.advances, { month, userId }) : null,
    fetcher
  );
  return { advances: data?.items ?? [], locked: data?.locked ?? false, error, isLoading, mutate };
}

/** `advancedOn`: ngày kinh doanh, không ở tương lai. */
export async function createSalaryAdvance(input: {
  userId: string;
  advancedOn: string;
  amount: number;
  note?: string;
}) {
  const res = await axios.post<SalaryAdvance>(endpoints.pay.advances, input);
  return res.data;
}

export async function voidSalaryAdvance(id: string, reason: string) {
  const res = await axios.post<SalaryAdvance>(endpoints.pay.voidAdvance(id), { reason });
  return res.data;
}

// ----------------------------------------------------------------------
// Lương: bảng lương tháng (chỉ Chủ quán; `month` = `yyyy-mm`, `null` thì không gọi, tránh 403).

/** Nháp (tính lại mỗi lần đọc) hoặc ảnh chụp đã chốt. */
export function usePayroll(month: string | null) {
  const { data, error, isLoading, mutate } = useSWR<Payroll>(
    month ? endpoints.payroll.details(month) : null,
    fetcher
  );
  return { payroll: data ?? null, error, isLoading, mutate };
}

/** Vấn đề trước khi chốt; tháng đã chốt thì rỗng. `isValidating`: đang tải lại, danh sách có thể là bản cũ. */
export function usePayrollIssues(month: string | null) {
  const { data, error, isLoading, isValidating, mutate } = useSWR<{ month: string; issues: PayrollIssue[] }>(
    month ? endpoints.payroll.issues(month) : null,
    fetcher
  );
  return { issues: data?.issues ?? [], error, isLoading, isValidating, mutate };
}

/** Tải lại bảng lương / vấn đề và danh sách thưởng phạt, ứng (cờ `locked`) đang mở. */
function refreshPayroll() {
  return globalMutate(
    (key) =>
      typeof key === 'string' &&
      ['/api/payroll/', endpoints.pay.adjustments, endpoints.pay.advances, '/api/me/payslips'].some(
        (prefix) => key.startsWith(prefix)
      )
  );
}

/** Chưa hết tháng → 409 `month_not_ended`; đã chốt / tháng sau đang chốt → 409 `payroll_locked`. */
export async function lockPayroll(month: string) {
  const res = await axios.post<Payroll>(endpoints.payroll.lock(month), { confirm: true });
  await refreshPayroll();
  return res.data;
}

/** Có người đã trả → 409 `already_paid`; tháng sau đang chốt → 409 `payroll_locked`. */
export async function reopenPayroll(month: string, reason: string) {
  const res = await axios.post<Payroll>(endpoints.payroll.reopen(month), { reason });
  await refreshPayroll();
  return res.data;
}

/** `paidAt` (ISO) bỏ trống = bây giờ. Đã đánh dấu rồi → 409 `already_paid`. */
export async function markPayslipPaid(
  month: string,
  userId: string,
  input: { method: PaidMethod; paidAt?: string }
) {
  const res = await axios.post<Payslip>(endpoints.payroll.paid(month, userId), input);
  await refreshPayroll();
  return res.data;
}

export async function unmarkPayslipPaid(month: string, userId: string, reason: string) {
  const res = await axios.delete<Payslip>(endpoints.payroll.paid(month, userId), {
    data: { reason },
  });
  await refreshPayroll();
  return res.data;
}

// Phiếu lương của tôi (mọi vai trò).

/** Các tháng đang chốt, mới nhất trước, không kèm dòng. */
export function useMyPayslips() {
  const { data, error, isLoading, mutate } = useSWR<PayslipSummary[]>(
    endpoints.myPay.payslips,
    fetcher
  );
  return { payslips: data ?? [], error, isLoading, mutate };
}

/** Tháng chưa chốt / không có phiếu → 404. */
export function useMyPayslip(month: string | null) {
  const { data, error, isLoading, mutate } = useSWR<Payslip>(
    month ? endpoints.myPay.payslip(month) : null,
    fetcher
  );
  return { payslip: data ?? null, error, isLoading, mutate };
}

/** Khoản ứng của tôi, kể cả tháng chưa chốt và khoản đã huỷ. */
export function useMySalaryAdvances() {
  const { data, error, isLoading, mutate } = useSWR<MySalaryAdvance[]>(
    endpoints.myPay.advances,
    fetcher
  );
  return { advances: data ?? [], error, isLoading, mutate };
}
