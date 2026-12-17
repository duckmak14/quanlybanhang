import useSWR from 'swr';

import { endpoints, platformAxios, platformFetcher } from 'src/utils/axios';

import type {
  TenantUser,
  TenantAdmin,
  TenantStatus,
  CreatedTenant,
  WithTemporaryPassword,
} from 'src/types/api';

// ----------------------------------------------------------------------
// API của trang quản trị nền tảng (token riêng, `platformAxios`).
// ----------------------------------------------------------------------

export function useTenants() {
  const { data, isLoading, mutate } = useSWR<TenantAdmin[]>(
    endpoints.platform.tenants,
    platformFetcher
  );
  return { tenants: data ?? [], isLoading, mutate };
}

export type CreateTenantInput = {
  code: string;
  name: string;
  shopName: string;
  ownerUsername: string;
  ownerDisplayName: string;
  ownerPhone: string;
  status: TenantStatus;
  /** ISO; null: không hết hạn. */
  expiresAt: string | null;
};

export async function createTenant(input: CreateTenantInput) {
  const res = await platformAxios.post<CreatedTenant>(endpoints.platform.tenants, input);
  return res.data;
}

export type UpdateTenantInput = {
  name?: string;
  status?: TenantStatus;
  plan?: string;
  /** null: bỏ hạn dùng. */
  expiresAt?: string | null;
};

export async function updateTenant(id: string, input: UpdateTenantInput) {
  const res = await platformAxios.patch<TenantAdmin>(endpoints.platform.tenant(id), input);
  return res.data;
}

/** `tenantId = null`: không tải. Mỗi lần xem được ghi vào nhật ký của cửa hàng. */
export function useTenantUsers(tenantId: string | null) {
  const { data, isLoading } = useSWR<TenantUser[]>(
    tenantId ? endpoints.platform.tenantUsers(tenantId) : null,
    platformFetcher,
    { revalidateOnFocus: false }
  );
  return { users: data ?? [], isLoading };
}

export async function resetTenantUserPassword(tenantId: string, userId: string, reason: string) {
  const res = await platformAxios.post<WithTemporaryPassword>(
    endpoints.platform.resetUserPassword(tenantId, userId),
    {
      reason,
    }
  );
  return res.data;
}
