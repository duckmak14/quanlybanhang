import { PHASE_DEVELOPMENT_SERVER } from 'next/constants.js';

// ----------------------------------------------------------------------
// Bản build: xuất tĩnh (`out/`), backend Rust phục vụ cùng cổng với /api → không cần server Node khi chạy thật.
// `next dev`: không xuất tĩnh (export cấm rewrites) và chuyển /api/... sang backend dev.
// ----------------------------------------------------------------------

/** @type {(phase: string) => import('next').NextConfig} */
export default function nextConfig(phase) {
  const base = {
    // Mỗi trang là `<đường dẫn>/index.html`; backend chỉ bỏ dấu `/` cuối cho /api.
    trailingSlash: true,
    images: { unoptimized: true },
    poweredByHeader: false,
    experimental: {
      optimizePackageImports: ['@mui/lab'],
    },
  };

  if (phase === PHASE_DEVELOPMENT_SERVER) {
    const backendUrl = process.env.BACKEND_URL || 'http://localhost:5000';
    return {
      ...base,
      async rewrites() {
        return [{ source: '/api/:path*', destination: `${backendUrl}/api/:path*` }];
      },
    };
  }

  return { ...base, output: 'export' };
}
