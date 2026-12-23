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
    reports: `${ROOTS.DASHBOARD}/reports`,
    // Kho (Giai đoạn 3a)
    inventory: {
      ingredients: `${ROOTS.DASHBOARD}/inventory/ingredients`,
      recipes: `${ROOTS.DASHBOARD}/inventory/recipes`,
      suppliers: `${ROOTS.DASHBOARD}/inventory/suppliers`,
      stock: `${ROOTS.DASHBOARD}/inventory/stock`,
      stockDocs: `${ROOTS.DASHBOARD}/inventory/stock-docs`,
    },
    // Nhân sự (Giai đoạn 4a)
    hr: {
      employees: `${ROOTS.DASHBOARD}/hr/employees`,
      schedule: `${ROOTS.DASHBOARD}/hr/schedule`,
      attendance: `${ROOTS.DASHBOARD}/hr/attendance`,
      leave: `${ROOTS.DASHBOARD}/hr/leave`,
      timesheet: `${ROOTS.DASHBOARD}/hr/timesheet`,
    },
    // Lương (Giai đoạn 5a)
    myPayslips: `${ROOTS.DASHBOARD}/my-payslips`,
    payroll: {
      monthly: `${ROOTS.DASHBOARD}/payroll/monthly`,
      rates: `${ROOTS.DASHBOARD}/payroll/rates`,
      advances: `${ROOTS.DASHBOARD}/payroll/advances`,
    },
  },
  // Trang quản trị nền tảng
  platform: {
    root: ROOTS.PLATFORM,
    login: `${ROOTS.PLATFORM}/login`,
  },
};
