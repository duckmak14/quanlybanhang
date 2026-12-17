import { useMemo } from 'react';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';

import Iconify from 'src/components/iconify';

// ----------------------------------------------------------------------

const icon = (name: string) => <Iconify icon={name} width={24} />;

export function useNavData() {
  const { user } = useAuthContext();
  const isOwner = user?.role === 'Owner';

  return useMemo(
    () => [
      {
        subheader: 'Chung',
        items: [
          {
            title: 'Tổng quan',
            path: paths.dashboard.root,
            icon: icon('solar:chart-square-bold-duotone'),
          },
        ],
      },
      // Chỉ Chủ quán quản lý tài khoản, quán, nhật ký (backend cũng chặn API).
      ...(isOwner
        ? [
            {
              subheader: 'Quản lý',
              items: [
                {
                  title: 'Người dùng',
                  path: paths.dashboard.users,
                  icon: icon('solar:users-group-rounded-bold-duotone'),
                },
                {
                  title: 'Quán / chi nhánh',
                  path: paths.dashboard.shops,
                  icon: icon('solar:shop-2-bold-duotone'),
                },
                {
                  title: 'Nhật ký',
                  path: paths.dashboard.audit,
                  icon: icon('solar:history-bold-duotone'),
                },
              ],
            },
          ]
        : []),
    ],
    [isOwner]
  );
}
