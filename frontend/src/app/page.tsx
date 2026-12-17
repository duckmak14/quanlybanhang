'use client';

import { useEffect } from 'react';

import { paths } from 'src/routes/paths';
import { useRouter } from 'src/routes/hooks';

import { SplashScreen } from 'src/components/loading-screen';

// ----------------------------------------------------------------------
// Bản build là trang tĩnh (không có server): chuyển hướng phía trình duyệt.

export default function HomePage() {
  const router = useRouter();

  useEffect(() => {
    router.replace(paths.dashboard.root);
  }, [router]);

  return <SplashScreen />;
}
