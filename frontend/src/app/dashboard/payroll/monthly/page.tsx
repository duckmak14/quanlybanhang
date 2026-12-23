import { Suspense } from 'react';

import { PayrollMonthView } from 'src/sections/payroll/view';

// ----------------------------------------------------------------------

export const metadata = { title: 'Bảng lương tháng' };

// Màn đọc tham số từ URL (useSearchParams): bản xuất tĩnh cần Suspense bao quanh.
export default function Page() {
  return (
    <Suspense fallback={null}>
      <PayrollMonthView />
    </Suspense>
  );
}
