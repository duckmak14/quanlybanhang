import { Suspense } from 'react';

import { LeaveView } from 'src/sections/hr/view';

// ----------------------------------------------------------------------

export const metadata = { title: 'Đơn nghỉ' };

// Màn đọc tham số từ URL (useSearchParams): bản xuất tĩnh cần Suspense bao quanh.
export default function Page() {
  return (
    <Suspense fallback={null}>
      <LeaveView />
    </Suspense>
  );
}
