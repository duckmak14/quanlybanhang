import axios, { AxiosInstance, AxiosRequestConfig } from 'axios';

import { HOST_API } from 'src/config-global';

// ----------------------------------------------------------------------
// Hai phiên tách biệt, mỗi phiên một axios instance và một khoá sessionStorage:
// - người dùng cửa hàng (`axiosInstance`, mặc định),
// - trang quản trị nền tảng (`platformAxios`).
// ----------------------------------------------------------------------

export const TENANT_TOKEN_KEY = 'accessToken';
export const PLATFORM_TOKEN_KEY = 'platformToken';
/** Lý do bị đẩy về trang đăng nhập (hiện trên form). */
export const LOGOUT_REASON_KEY = 'logoutReason';

function withLogoutOnAuthError(instance: AxiosInstance, tokenKey: string, loginPath: string) {
  instance.interceptors.response.use(
    (res) => res,
    (error) => {
      const status = error?.response?.status;
      const code = error?.response?.data?.code;
      // Token hết hạn / bị thu hồi, hoặc cửa hàng bị khoá giữa phiên → về trang đăng nhập.
      if (
        typeof window !== 'undefined' &&
        (status === 401 || code === 'tenant_inactive') &&
        sessionStorage.getItem(tokenKey) &&
        !window.location.pathname.startsWith(loginPath)
      ) {
        sessionStorage.removeItem(tokenKey);
        delete instance.defaults.headers.common.Authorization;
        sessionStorage.setItem(LOGOUT_REASON_KEY, error?.response?.data?.message ?? '');
        window.location.href = loginPath;
      }
      return Promise.reject(error?.response?.data ?? error?.message ?? 'Có lỗi xảy ra.');
    }
  );
  return instance;
}

const axiosInstance = withLogoutOnAuthError(
  axios.create({ baseURL: HOST_API }),
  TENANT_TOKEN_KEY,
  '/auth/'
);

export const platformAxios = withLogoutOnAuthError(
  axios.create({ baseURL: HOST_API }),
  PLATFORM_TOKEN_KEY,
  '/platform/login'
);

export default axiosInstance;

// ----------------------------------------------------------------------

export const fetcher = async (args: string | [string, AxiosRequestConfig]) => {
  const [url, config] = Array.isArray(args) ? args : [args];
  const res = await axiosInstance.get(url, { ...config });
  return res.data;
};

export const platformFetcher = async (url: string) => {
  const res = await platformAxios.get(url);
  return res.data;
};

// ----------------------------------------------------------------------

export const endpoints = {
  auth: {
    me: '/api/auth/me',
    password: '/api/me/password',
    login: '/api/auth/login',
  },
  auditLog: '/api/audit-log',
  users: {
    list: '/api/users',
    details: (id: string) => `/api/users/${id}`,
    resetPassword: (id: string) => `/api/users/${id}/reset-password`,
  },
  shops: {
    list: '/api/shops',
    details: (id: string) => `/api/shops/${id}`,
  },
  /** Cài đặt của cửa hàng đang đăng nhập (Chủ quán). */
  tenant: '/api/tenant',
  stations: {
    list: '/api/stations',
    details: (id: string) => `/api/stations/${id}`,
  },
  menu: {
    root: '/api/menu',
    categories: '/api/menu/categories',
    category: (id: string) => `/api/menu/categories/${id}`,
    items: '/api/menu/items',
    item: (id: string) => `/api/menu/items/${id}`,
    optionGroups: '/api/menu/option-groups',
    optionGroup: (id: string) => `/api/menu/option-groups/${id}`,
    reorder: '/api/menu/reorder',
    shopMenu: (shopId: string) => `/api/shops/${shopId}/menu`,
    shopItems: (shopId: string) => `/api/shops/${shopId}/items`,
    shopItem: (shopId: string, itemId: string) => `/api/shops/${shopId}/items/${itemId}`,
  },
  tables: {
    list: (shopId: string) => `/api/shops/${shopId}/tables`,
    table: (shopId: string, id: string) => `/api/shops/${shopId}/tables/${id}`,
    reorder: (shopId: string) => `/api/shops/${shopId}/tables/reorder`,
    areas: (shopId: string) => `/api/shops/${shopId}/areas`,
    area: (shopId: string, id: string) => `/api/shops/${shopId}/areas/${id}`,
  },
  orders: {
    /** Đơn đang mở của quán (`?status=open`), kèm món. */
    open: (shopId: string) => `/api/shops/${shopId}/orders?status=open`,
    create: (shopId: string) => `/api/shops/${shopId}/orders`,
    details: (id: string) => `/api/orders/${id}`,
    lines: (id: string) => `/api/orders/${id}/lines`,
    line: (id: string, lineId: string) => `/api/orders/${id}/lines/${lineId}`,
    voidLine: (id: string, lineId: string) => `/api/orders/${id}/lines/${lineId}/void`,
    send: (id: string) => `/api/orders/${id}/send`,
    discount: (id: string) => `/api/orders/${id}/discount`,
    move: (id: string) => `/api/orders/${id}/move`,
    cancel: (id: string) => `/api/orders/${id}/cancel`,
    /** Gộp đơn khác vào đơn này; tách / chuyển món; trả riêng một phần. */
    merge: (id: string) => `/api/orders/${id}/merge`,
    split: (id: string) => `/api/orders/${id}/split`,
    splitPreview: (id: string) => `/api/orders/${id}/split-preview`,
    splitPay: (id: string) => `/api/orders/${id}/split-pay`,
    pay: (id: string) => `/api/orders/${id}/pay`,
    /** Trả lại món sau khi thanh toán (hoàn tiền một phần). */
    returnItems: (id: string) => `/api/orders/${id}/return`,
    /** Huỷ hoá đơn đã trả (hoàn tiền). */
    void: (id: string) => `/api/orders/${id}/void`,
    prints: (id: string) => `/api/orders/${id}/prints`,
    /** Lịch sử hoá đơn (`?from=&to=` ngày làm việc, Quản lý trở lên). */
    history: (shopId: string) => `/api/shops/${shopId}/orders/history`,
    /** Sửa tên / SĐT khách của đơn đang mở. */
    customer: (id: string) => `/api/orders/${id}/customer`,
  },
  ingredients: {
    list: '/api/ingredients',
    details: (id: string) => `/api/ingredients/${id}`,
  },
  suppliers: {
    list: '/api/suppliers',
    details: (id: string) => `/api/suppliers/${id}`,
  },
  recipes: {
    list: '/api/recipes',
    variant: (variantId: string) => `/api/variants/${variantId}/recipe`,
    option: (optionId: string) => `/api/options/${optionId}/recipe`,
  },
  stock: {
    /** Mức tồn tối thiểu của nguyên liệu ở quán (Quản lý được gán quán / Chủ quán). */
    min: (shopId: string, ingredientId: string) => `/api/shops/${shopId}/stock/${ingredientId}`,
    /** Tồn của mọi nguyên liệu ở quán. */
    list: (shopId: string) => `/api/shops/${shopId}/stock`,
    /** Thẻ kho (`?page=&pageSize=`). */
    movements: (shopId: string, ingredientId: string) =>
      `/api/shops/${shopId}/stock/${ingredientId}/movements`,
  },
  stockDocs: {
    /** Danh sách (`?kind=&status=&page=&pageSize=`) / tạo nháp. */
    list: (shopId: string) => `/api/shops/${shopId}/stock-docs`,
    details: (id: string) => `/api/stock-docs/${id}`,
    complete: (id: string) => `/api/stock-docs/${id}/complete`,
    cancel: (id: string) => `/api/stock-docs/${id}/cancel`,
  },
  shifts: {
    /** Ca đang mở của quán (`null` nếu chưa mở). */
    current: (shopId: string) => `/api/shops/${shopId}/shift`,
    open: (shopId: string) => `/api/shops/${shopId}/shift/open`,
    close: (shopId: string) => `/api/shops/${shopId}/shift/close`,
    /** Danh sách ca (`?from=&to=`), Quản lý trở lên. */
    list: (shopId: string) => `/api/shops/${shopId}/shifts`,
  },
  /** Hồ sơ nhân sự (server lọc trường nhạy cảm theo vai trò); phép năm (Chủ quán). */
  employees: {
    list: '/api/employees',
    details: (userId: string) => `/api/employees/${userId}`,
    leaveAllowance: (userId: string, year: number) =>
      `/api/employees/${userId}/leave-allowance/${year}`,
  },
  me: {
    /** Tự sửa SĐT, địa chỉ, liên hệ khẩn cấp. */
    profile: '/api/me/profile',
  },
  shiftTemplates: {
    list: (shopId: string) => `/api/shops/${shopId}/shift-templates`,
    details: (id: string) => `/api/shift-templates/${id}`,
  },
  /** Lịch làm (khác `shifts` — ca thu ngân). */
  workShifts: {
    /** Lịch (`?from=&to=` ngày bắt đầu ca) / xếp ca. */
    list: (shopId: string) => `/api/shops/${shopId}/work-shifts`,
    details: (id: string) => `/api/work-shifts/${id}`,
    copyWeek: (shopId: string) => `/api/shops/${shopId}/work-shifts/copy-week`,
  },
  kitchen: {
    /** Món chờ + vừa xong của trạm ở quán. */
    board: (shopId: string, stationId: string) =>
      `/api/shops/${shopId}/kitchen?stationId=${encodeURIComponent(stationId)}`,
    /** `{ done: bool }`: đánh dấu xong / hoàn tác (30 phút); không cần `version`. */
    lineDone: (id: string, lineId: string) => `/api/orders/${id}/lines/${lineId}/done`,
    /** `{ stationId }`: xong mọi món chờ của đơn ở trạm. */
    orderDone: (id: string) => `/api/orders/${id}/done`,
  },
  platform: {
    login: '/api/platform/auth/login',
    me: '/api/platform/auth/me',
    password: '/api/platform/me/password',
    tenants: '/api/platform/tenants',
    tenant: (id: string) => `/api/platform/tenants/${id}`,
    tenantUsers: (id: string) => `/api/platform/tenants/${id}/users`,
    resetUserPassword: (tenantId: string, userId: string) =>
      `/api/platform/tenants/${tenantId}/users/${userId}/reset-password`,
  },
  /** Chấm công của tôi (giờ lấy từ server). */
  attendance: {
    me: '/api/attendance/me',
    checkIn: '/api/attendance/check-in',
    checkOut: '/api/attendance/check-out',
  },
  /** Quản lý công (Quản lý quán / Chủ quán). */
  attendances: {
    /** Lượt chấm của quán (`?from=&to=&userId=`) / thêm tay. */
    list: (shopId: string) => `/api/shops/${shopId}/attendances`,
    details: (id: string) => `/api/attendances/${id}`,
    void: (id: string) => `/api/attendances/${id}/void`,
  },
  leaveRequests: {
    /** Đơn của tôi + đơn tôi duyệt được (`?status=&userId=&from=&to=`) / tạo đơn. */
    list: '/api/leave-requests',
    action: (id: string, action: 'approve' | 'reject' | 'withdraw' | 'cancel') =>
      `/api/leave-requests/${id}/${action}`,
  },
  timesheets: {
    /** `?month=yyyy-mm`. */
    shop: (shopId: string) => `/api/shops/${shopId}/timesheet`,
    me: '/api/me/timesheet',
  },
  /** Báo cáo bán hàng + kho (Quản lý trở lên): `?from=&to=` ngày kinh doanh (≤ 366 ngày), `shopId` bỏ trống = mọi quán. */
  reports: {
    summary: '/api/reports/summary',
    /** Thêm `granularity=day|hour`. */
    timeline: '/api/reports/timeline',
    channels: '/api/reports/channels',
    payments: '/api/reports/payments',
    /** Thêm `groupBy=item|variant|category`. */
    items: '/api/reports/items',
    losses: '/api/reports/losses',
    /** Food cost. */
    foodCost: '/api/reports/food-cost',
    /** Kho nhập – xuất – tồn. */
    stock: '/api/reports/stock',
  },
  /** Lương: dữ liệu đầu vào (chỉ Chủ quán). Dữ liệu thuộc tháng đã chốt → 409 `payroll_locked`. */
  pay: {
    /** Mỗi nhân viên một dòng: mức đang áp dụng + mức sắp tới. */
    currentRates: '/api/pay-rates',
    /** Lịch sử mức lương / thêm mức. */
    rates: (userId: string) => `/api/employees/${userId}/pay-rates`,
    rate: (id: string) => `/api/pay-rates/${id}`,
    allowanceTypes: '/api/allowance-types',
    allowanceType: (id: string) => `/api/allowance-types/${id}`,
    /** Phụ cấp của người (cả lịch sử) / gán, đổi, dừng. */
    allowances: (userId: string) => `/api/employees/${userId}/allowances`,
    allowance: (id: string) => `/api/employee-allowances/${id}`,
    /** Thưởng / phạt tay (`?month=yyyy-mm&userId=`). */
    adjustments: '/api/pay-adjustments',
    voidAdjustment: (id: string) => `/api/pay-adjustments/${id}/void`,
    /** Ứng lương (`?month=yyyy-mm&userId=`). */
    advances: '/api/salary-advances',
    voidAdvance: (id: string) => `/api/salary-advances/${id}/void`,
  },
  /** Bảng lương tháng (`yyyy-mm`, chỉ Chủ quán). */
  payroll: {
    details: (month: string) => `/api/payroll/${month}`,
    issues: (month: string) => `/api/payroll/${month}/issues`,
    lock: (month: string) => `/api/payroll/${month}/lock`,
    reopen: (month: string) => `/api/payroll/${month}/reopen`,
    /** POST: đã trả; DELETE: bỏ đánh dấu. */
    paid: (month: string, userId: string) => `/api/payroll/${month}/payslips/${userId}/paid`,
  },
  /** Phiếu lương của tôi (mọi vai trò; phiếu chỉ của tháng đang chốt). */
  myPay: {
    payslips: '/api/me/payslips',
    payslip: (month: string) => `/api/me/payslips/${month}`,
    advances: '/api/me/salary-advances',
  },
};
