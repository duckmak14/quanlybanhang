import { Suspense } from 'react';

import { ReportsView } from 'src/sections/reports/view';

// ----------------------------------------------------------------------

export const metadata = { title: 'Báo cáo' };

// Màn đọc lọc từ URL (useSearchParams): bản xuất tĩnh cần Suspense bao quanh.
export default function Page() {
  return (
    <Suspense fallback={null}>
      <ReportsView />
    </Suspense>
  );
}
