'use client';

import { PlatformAuthProvider } from 'src/auth/context/platform';

// ----------------------------------------------------------------------

export default function Layout({ children }: { children: React.ReactNode }) {
  return <PlatformAuthProvider>{children}</PlatformAuthProvider>;
}
