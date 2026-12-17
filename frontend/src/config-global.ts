import { paths } from 'src/routes/paths';

import packageJson from '../package.json';

// ----------------------------------------------------------------------

export const CONFIG = {
  appName: 'Quản lý bán hàng',
  appVersion: packageJson.version,
  /** Gốc API backend. Để trống = gọi đường dẫn tương đối /api (cùng tên miền với trang). */
  serverUrl: process.env.NEXT_PUBLIC_HOST_API ?? '',
  auth: {
    /** NEXT_PUBLIC_AUTH_SKIP=true: bỏ qua đăng nhập (dựng giao diện khi chưa có backend). */
    skip: process.env.NEXT_PUBLIC_AUTH_SKIP === 'true',
    redirectPath: paths.dashboard.root,
  },
};

export const HOST_API = CONFIG.serverUrl;

export const PATH_AFTER_LOGIN = CONFIG.auth.redirectPath;
