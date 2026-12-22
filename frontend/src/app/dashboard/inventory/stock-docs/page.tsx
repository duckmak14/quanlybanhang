import { Suspense } from 'react';

import { StockDocListView } from 'src/sections/inventory/view';

// ----------------------------------------------------------------------

export const metadata = { title: 'Phiếu kho' };

// Màn đọc `?doc=` (useSearchParams): bản xuất tĩnh cần Suspense bao quanh.
export default function Page() {
  return (
    <Suspense fallback={null}>
      <StockDocListView />
    </Suspense>
  );
}
