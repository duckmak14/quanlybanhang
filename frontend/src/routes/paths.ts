// ----------------------------------------------------------------------

const ROOTS = {
  AUTH: '/auth',
  DASHBOARD: '/dashboard',
  PLATFORM: '/platform',
};

// ----------------------------------------------------------------------

export const paths = {
  page403: '/error/403',
  page404: '/error/404',
  page500: '/error/500',
  // AUTH
  auth: {
    login: `${ROOTS.AUTH}/login`,
  },
  // DASHBOARD (người dùng cửa hàng)
  dashboard: {
    root: ROOTS.DASHBOARD,
    users: `${ROOTS.DASHBOARD}/users`,
    shops: `${ROOTS.DASHBOARD}/shops`,
    audit: `${ROOTS.DASHBOARD}/audit`,
    menu: `${ROOTS.DASHBOARD}/menu`,
    pos: `${ROOTS.DASHBOARD}/pos`,
    shopMenu: `${ROOTS.DASHBOARD}/shop-menu`,
    tables: `${ROOTS.DASHBOARD}/tables`,
    kitchen: `${ROOTS.DASHBOARD}/kitchen`,
    shift: `${ROOTS.DASHBOARD}/shift`,
    orders: `${ROOTS.DASHBOARD}/orders`,
  },
  // Trang quản trị nền tảng
  platform: {
    root: ROOTS.PLATFORM,
    login: `${ROOTS.PLATFORM}/login`,
  },
};
