import { useMemo } from 'react';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';

import Iconify from 'src/components/iconify';

// ----------------------------------------------------------------------

const icon = (name: string) => <Iconify icon={name} width={24} />;

export function useNavData() {
  const { user } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const isManager = isOwner || user?.role === 'Manager';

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
      {
        subheader: 'Bán hàng',
        items: [
          {
            title: 'Bán hàng',
            path: paths.dashboard.pos,
            icon: icon('solar:cart-large-2-bold-duotone'),
          },
          // Sửa thực đơn: Chủ quán; bật / tắt, báo hết món theo quán: mọi người (quyền chi tiết ở backend).
          ...(isOwner
            ? [
                {
                  title: 'Thực đơn',
                  path: paths.dashboard.menu,
                  icon: icon('solar:document-text-bold-duotone'),
                },
              ]
            : []),
          {
            title: 'Món theo quán',
            path: paths.dashboard.shopMenu,
            icon: icon('solar:cup-hot-bold-duotone'),
          },
          {
            title: 'Bàn',
            path: paths.dashboard.tables,
            icon: icon('solar:widget-bold-duotone'),
          },
          {
            title: 'Bếp / Bar',
            path: paths.dashboard.kitchen,
            icon: icon('solar:chef-hat-bold-duotone'),
          },
          {
            title: 'Ca thu ngân',
            path: paths.dashboard.shift,
            icon: icon('solar:wallet-money-bold-duotone'),
          },
          {
            title: 'Hoá đơn',
            path: paths.dashboard.orders,
            icon: icon('solar:bill-list-bold-duotone'),
          },
        ],
      },
      // Báo cáo: Chủ quán + Quản lý (Nhân viên bị backend chặn 403).
      ...(isManager
        ? [
            {
              subheader: 'Báo cáo',
              items: [
                {
                  title: 'Báo cáo',
                  path: paths.dashboard.reports,
                  icon: icon('solar:chart-2-bold-duotone'),
                },
              ],
            },
          ]
        : []),
      {
        // Nguyên liệu, Tồn kho, Phiếu kho: mọi người (Nhân viên xem tồn, tạo nháp kiểm / huỷ);
        // công thức, nhà cung cấp: Quản lý trở lên (quyền thật ở backend).
        subheader: 'Kho',
        items: [
          {
            title: 'Nguyên liệu',
            path: paths.dashboard.inventory.ingredients,
            icon: icon('solar:box-bold-duotone'),
          },
          ...(isManager
            ? [
                {
                  title: 'Công thức',
                  path: paths.dashboard.inventory.recipes,
                  icon: icon('solar:notebook-bold-duotone'),
                },
              ]
            : []),
          {
            title: 'Tồn kho',
            path: paths.dashboard.inventory.stock,
            icon: icon('solar:box-minimalistic-bold-duotone'),
          },
          {
            title: 'Phiếu kho',
            path: paths.dashboard.inventory.stockDocs,
            icon: icon('solar:clipboard-list-bold-duotone'),
          },
          ...(isManager
            ? [
                {
                  title: 'Nhà cung cấp',
                  path: paths.dashboard.inventory.suppliers,
                  icon: icon('solar:delivery-bold-duotone'),
                },
              ]
            : []),
        ],
      },
      {
        // Mọi vai trò: Nhân viên xem hồ sơ mình + lịch cả quán (Q15); quyền sửa theo vai trò trong màn / backend.
        subheader: 'Nhân sự',
        items: [
          {
            title: 'Nhân viên',
            path: paths.dashboard.hr.employees,
            icon: icon('solar:user-id-bold-duotone'),
          },
          {
            title: 'Lịch làm',
            path: paths.dashboard.hr.schedule,
            icon: icon('solar:calendar-bold-duotone'),
          },
          {
            title: 'Chấm công',
            path: paths.dashboard.hr.attendance,
            icon: icon('solar:clock-circle-bold-duotone'),
          },
          {
            title: 'Đơn nghỉ',
            path: paths.dashboard.hr.leave,
            icon: icon('solar:calendar-mark-bold-duotone'),
          },
          {
            title: 'Bảng công',
            path: paths.dashboard.hr.timesheet,
            icon: icon('solar:document-text-bold-duotone'),
          },
          {
            title: 'Phiếu lương của tôi',
            path: paths.dashboard.myPayslips,
            icon: icon('solar:bill-check-bold-duotone'),
          },
        ],
      },
      // Lương: chỉ Chủ quán (Q13, Q28). "Phiếu lương của tôi" cho mọi vai trò nên ở nhóm Nhân sự.
      ...(isOwner
        ? [
            {
              subheader: 'Lương',
              items: [
                {
                  title: 'Bảng lương tháng',
                  path: paths.dashboard.payroll.monthly,
                  icon: icon('solar:calculator-bold-duotone'),
                },
                {
                  title: 'Mức lương & phụ cấp',
                  path: paths.dashboard.payroll.rates,
                  icon: icon('solar:money-bag-bold-duotone'),
                },
                {
                  title: 'Ứng lương',
                  path: paths.dashboard.payroll.advances,
                  icon: icon('solar:hand-money-bold-duotone'),
                },
              ],
            },
          ]
        : []),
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
    [isOwner, isManager]
  );
}
