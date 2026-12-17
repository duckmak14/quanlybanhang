import useSWR from 'swr';

import axios, { fetcher, endpoints } from 'src/utils/axios';

import type {
  Page,
  Shop,
  UserRole,
  UserAdmin,
  AuditEntry,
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
