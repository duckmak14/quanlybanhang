import { Suspense } from 'react';

import { AttendanceView } from 'src/sections/hr/view';

// ----------------------------------------------------------------------

export const metadata = { title: 'Chấm công' };

// Màn đọc tham số từ URL (useSearchParams): bản xuất tĩnh cần Suspense bao quanh.
export default function Page() {
  return (
    <Suspense fallback={null}>
      <AttendanceView />
    </Suspense>
  );
}
