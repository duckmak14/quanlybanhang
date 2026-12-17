import useSWR from 'swr';

import axios, { fetcher, endpoints } from 'src/utils/axios';

import type {
  Area,
  Menu,
  Page,
  Shop,
  UserRole,
  ShopItem,
  MenuItem,
  UserAdmin,
  AuditEntry,
  ShopTables,
  OptionGroup,
  DiningTable,
  MenuCategory,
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

export type ShopInput = { name: string; address: string };

export async function createShop(input: ShopInput) {
  const res = await axios.post<Shop>(endpoints.shops.list, input);
  return res.data;
}

/** Chuỗi rỗng ở `address`: xoá. */
export async function updateShop(id: string, input: Partial<ShopInput>) {
  const res = await axios.patch<Shop>(endpoints.shops.details(id), input);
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

export type CategoryInput = { name: string; active?: boolean };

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
