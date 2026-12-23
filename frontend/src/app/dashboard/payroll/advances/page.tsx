import { Suspense } from 'react';

import { SalaryAdvancesView } from 'src/sections/payroll/view';

// ----------------------------------------------------------------------

export const metadata = { title: 'Ứng lương' };

// Màn đọc tham số từ URL (useSearchParams): bản xuất tĩnh cần Suspense bao quanh.
export default function Page() {
  return (
    <Suspense fallback={null}>
      <SalaryAdvancesView />
    </Suspense>
  );
}
