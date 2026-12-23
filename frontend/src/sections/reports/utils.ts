import type { ReportFilter, ReportLossByUser } from 'src/types/api';

// ----------------------------------------------------------------------
// Hàm thuần của trang Báo cáo (docs/plans/reports.md, T3): kỳ nhanh, kiểm kỳ, lọc trên URL, CSV, định dạng.
// Ngày luôn là chuỗi `yyyy-mm-dd` của **ngày kinh doanh** (múi giờ + mốc đổi ngày của cửa hàng, xem `businessToday`).

/** Kỳ tối đa, khớp `MAX_RANGE_DAYS` của backend. */
export const MAX_RANGE_DAYS = 366;

export type DateRange = { from: string; to: string };

export type QuickRange = 'today' | 'yesterday' | 'last7' | 'thisMonth' | 'lastMonth';

export const QUICK_RANGES: { value: QuickRange; label: string }[] = [
  { value: 'today', label: 'Hôm nay' },
  { value: 'yesterday', label: 'Hôm qua' },
  { value: 'last7', label: '7 ngày' },
  { value: 'thisMonth', label: 'Tháng này' },
  { value: 'lastMonth', label: 'Tháng trước' },
];

const DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

/** Ngày `yyyy-mm-dd` hợp lệ (kể cả 29/2 năm nhuận). */
export function isValidDate(value: string): boolean {
  const m = DATE_RE.exec(value);
  if (!m) return false;
  const d = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3]));
  return d.getUTCFullYear() === +m[1] && d.getUTCMonth() === +m[2] - 1 && d.getUTCDate() === +m[3];
}

function toUtc(date: string): Date {
  const [y, m, d] = date.split('-').map(Number);
  return new Date(Date.UTC(y, m - 1, d));
}

function fromUtc(date: Date): string {
  return date.toISOString().slice(0, 10);
}

/** Cộng `days` ngày lịch (âm: lùi). */
export function addDays(date: string, days: number): string {
  const d = toUtc(date);
  d.setUTCDate(d.getUTCDate() + days);
  return fromUtc(d);
}

/** Số ngày của kỳ, tính cả hai đầu (`from = to` → 1). */
export function rangeDays({ from, to }: DateRange): number {
  return Math.round((toUtc(to).getTime() - toUtc(from).getTime()) / 86_400_000) + 1;
}

/** Kỳ của nút nhanh, tính từ ngày kinh doanh hiện tại `today`. */
export function quickRange(kind: QuickRange, today: string): DateRange {
  switch (kind) {
    case 'today':
      return { from: today, to: today };
    case 'yesterday': {
      const y = addDays(today, -1);
      return { from: y, to: y };
    }
    case 'last7':
      return { from: addDays(today, -6), to: today };
    case 'thisMonth':
      return { from: `${today.slice(0, 8)}01`, to: today };
    case 'lastMonth': {
      const lastDay = addDays(`${today.slice(0, 8)}01`, -1);
      return { from: `${lastDay.slice(0, 8)}01`, to: lastDay };
    }
    default:
      return { from: today, to: today };
  }
}

/** Nút nhanh khớp kỳ đang chọn (để tô sáng); không khớp → `null` (tự chọn). */
export function matchQuickRange(range: DateRange, today: string): QuickRange | null {
  const hit = QUICK_RANGES.find((q) => {
    const r = quickRange(q.value, today);
    return r.from === range.from && r.to === range.to;
  });
  return hit?.value ?? null;
}

/** Kiểm kỳ giống backend; hợp lệ → `null`, sai → thông điệp. */
export function rangeError(range: DateRange): string | null {
  if (!isValidDate(range.from) || !isValidDate(range.to)) return 'Ngày không hợp lệ.';
  if (range.from > range.to) return 'Ngày bắt đầu phải trước ngày kết thúc.';
  if (rangeDays(range) > MAX_RANGE_DAYS) return `Kỳ báo cáo tối đa ${MAX_RANGE_DAYS} ngày.`;
  return null;
}

// ----------------------------------------------------------------------
// Lọc trên URL: `?tab=&from=&to=&shop=` (`shop=all` = mọi quán). Bỏ trống / sai → mặc định.

export type ReportTab =
  | 'summary'
  | 'timeline'
  | 'channels'
  | 'payments'
  | 'items'
  | 'losses'
  | 'food-cost'
  | 'stock';

export const REPORT_TABS: { value: ReportTab; label: string }[] = [
  { value: 'summary', label: 'Tổng quan' },
  { value: 'timeline', label: 'Theo thời gian' },
  { value: 'channels', label: 'Loại đơn + kênh' },
  { value: 'payments', label: 'Thanh toán' },
  { value: 'items', label: 'Món bán chạy' },
  { value: 'losses', label: 'Chống thất thoát' },
  { value: 'food-cost', label: 'Food cost' },
  { value: 'stock', label: 'Kho' },
];

/** Giá trị `shop` nghĩa là gộp mọi quán (chỉ Chủ quán). */
export const ALL_SHOPS = 'all';

export type ReportState = { tab: ReportTab; range: DateRange; shop: string };

export type ShopScope = {
  /** Quán chọn được (Chủ quán: mọi quán; Quản lý: quán được gán). */
  shops: { id: string }[];
  /** Có lựa chọn "Mọi quán". */
  allowAll: boolean;
  /** URL không có / sai `shop` thì chọn "Mọi quán" (mặc định = `allowAll`); `false` → quán đầu. */
  defaultAll?: boolean;
};

/**
 * Phạm vi quán theo vai trò: Chủ quán chọn từng quán hoặc "Mọi quán" (mặc định); Quản lý có từ 2 quán được gán
 * chọn thêm "Mọi quán của tôi" (bỏ `shopId`, backend gộp quán được gán), mặc định vẫn là quán đầu.
 */
export function reportShopScope<T extends { id: string }>(
  role: string | undefined,
  shops: T[]
): { shops: T[]; allowAll: boolean; defaultAll: boolean; allLabel: string } {
  if (role === 'Owner') return { shops, allowAll: true, defaultAll: true, allLabel: 'Mọi quán' };
  return { shops, allowAll: shops.length >= 2, defaultAll: false, allLabel: 'Mọi quán của tôi' };
}

/** Đọc lọc từ query string; giá trị sai thay bằng mặc định (hôm nay, tab Tổng quan, mọi quán / quán đầu). */
export function parseReportSearch(search: string, today: string, scope: ShopScope): ReportState {
  const params = new URLSearchParams(search);
  const tabParam = params.get('tab');
  const tab = REPORT_TABS.find((t) => t.value === tabParam)?.value ?? 'summary';

  const from = params.get('from') ?? '';
  const to = params.get('to') ?? '';
  const range = rangeError({ from, to }) ? { from: today, to: today } : { from, to };

  const shopParam = params.get('shop');
  const fallback =
    scope.allowAll && (scope.defaultAll ?? true) ? ALL_SHOPS : (scope.shops[0]?.id ?? '');
  const shop =
    (shopParam === ALL_SHOPS && scope.allowAll) || scope.shops.some((s) => s.id === shopParam)
      ? (shopParam as string)
      : fallback;

  return { tab, range, shop };
}

/** Query string (không có `?`) của lọc, thứ tự cố định để URL ổn định. */
export function toReportSearch(state: ReportState): string {
  const params = new URLSearchParams();
  params.set('tab', state.tab);
  params.set('from', state.range.from);
  params.set('to', state.range.to);
  if (state.shop) params.set('shop', state.shop);
  return params.toString();
}

/** Tham số gọi API: "mọi quán" → **bỏ hẳn** `shopId` (backend coi chuỗi rỗng là sai). Chưa có quán → `null`. */
export function toReportFilter(state: Pick<ReportState, 'range' | 'shop'>): ReportFilter | null {
  if (!state.shop || rangeError(state.range)) return null;
  return state.shop === ALL_SHOPS
    ? { from: state.range.from, to: state.range.to }
    : { from: state.range.from, to: state.range.to, shopId: state.shop };
}

// ----------------------------------------------------------------------
// CSV: UTF-8 có BOM (Excel đọc đúng tiếng Việt), dấu phẩy, CRLF. Số giữ nguyên (không định dạng) để tính tiếp.

export type CsvCell = string | number | null | undefined;

export type CsvColumn<T> = { label: string; value: (row: T) => CsvCell };

const BOM = '\uFEFF';

/** Một ô CSV: bọc nháy khi có `,` `"` xuống dòng; chữ bắt đầu bằng `= + - @` thêm `'` để Excel không chạy công thức. */
export function csvCell(value: CsvCell): string {
  if (value === null || value === undefined) return '';
  if (typeof value === 'number') return Number.isFinite(value) ? String(value) : '';
  let text = value;
  if (/^[=+\-@\t\r]/.test(text)) text = `'${text}`;
  return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

export function buildCsv<T>(columns: CsvColumn<T>[], rows: T[]): string {
  const lines = [
    columns.map((c) => csvCell(c.label)).join(','),
    ...rows.map((row) => columns.map((c) => csvCell(c.value(row))).join(',')),
  ];
  return `${BOM}${lines.join('\r\n')}\r\n`;
}

/** Bỏ dấu tiếng Việt, chữ thường, nối bằng `-` (tên file). */
export function slugify(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/[đĐ]/g, 'd')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

/** `bao-cao-<báo cáo>_<từ>_<đến>_<quán>.csv`; một ngày → chỉ một ngày. */
export function csvFileName(report: string, range: DateRange, shopLabel: string): string {
  const period = range.from === range.to ? range.from : `${range.from}_${range.to}`;
  const parts = [`bao-cao-${slugify(report)}`, period, slugify(shopLabel) || 'quan'];
  return `${parts.join('_')}.csv`;
}

// ----------------------------------------------------------------------
// Định dạng

/** Tiền đồng kiểu "1.250.000 đ" (giống các màn khác). */
export function formatMoney(value: number): string {
  return `${value.toLocaleString('vi-VN')} đ`;
}

/** % so kỳ trước (backend đã làm tròn 1 chữ số): "+12,5 %", "−3 %"; `null` → `null` (không hiện). */
export function formatChange(value: number | null): string | null {
  if (value === null || value === undefined) return null;
  const abs = Math.abs(value).toLocaleString('vi-VN', { maximumFractionDigits: 1 });
  if (value > 0) return `+${abs} %`;
  if (value < 0) return `−${abs} %`;
  return '0 %';
}

/** Tỷ trọng `part / total` dạng "37,5 %"; tổng 0 → "—". */
export function formatShare(part: number, total: number): string {
  if (!total) return '—';
  return `${((part / total) * 100).toLocaleString('vi-VN', { maximumFractionDigits: 1 })} %`;
}

/** "dd/mm" hoặc "dd/mm/yyyy" của ngày `yyyy-mm-dd` (không đổi múi giờ: đã là ngày kinh doanh). */
export function formatDay(date: string, withYear = false): string {
  const [y, m, d] = date.split('-');
  return withYear ? `${d}/${m}/${y}` : `${d}/${m}`;
}

/** "01/12/2026 – 22/12/2026" hoặc một ngày. */
export function formatRange(range: DateRange): string {
  return range.from === range.to
    ? formatDay(range.from, true)
    : `${formatDay(range.from, true)} – ${formatDay(range.to, true)}`;
}

/** Nhãn giờ "07h". */
export function formatHour(hour: number): string {
  return `${String(hour).padStart(2, '0')}h`;
}

/** Tiền gọn cho trục biểu đồ: "850k", "1,2tr", "3,5tỷ". */
export function formatCompactMoney(value: number): string {
  const abs = Math.abs(value);
  const sign = value < 0 ? '−' : '';
  const fmt = (n: number) => n.toLocaleString('vi-VN', { maximumFractionDigits: 1 });
  if (abs >= 1e9) return `${sign}${fmt(abs / 1e9)}tỷ`;
  if (abs >= 1e6) return `${sign}${fmt(abs / 1e6)}tr`;
  if (abs >= 1e3) return `${sign}${fmt(abs / 1e3)}k`;
  return `${sign}${abs}`;
}

/** Giờ ISO (UTC) hiện theo múi giờ quán: "22/12 10:05". */
export function formatDateTime(iso: string, timezone: string | undefined): string {
  const [date, time] = csvDateTime(iso, timezone).split(' ');
  return `${formatDay(date)} ${time}`;
}

/** Giờ ISO (UTC) cho CSV theo múi giờ quán: "2026-12-22 10:05" (Excel tự nhận ngày giờ). */
export function csvDateTime(iso: string, timezone: string | undefined): string {
  return new Date(iso)
    .toLocaleString('sv-SE', {
      timeZone: timezone,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
      hourCycle: 'h23',
    })
    .slice(0, 16);
}

// ----------------------------------------------------------------------

/** Tiền huỷ + trả lại + giảm giá của một người (biểu đồ Thất thoát). */
export function userLossAmount(
  u: Pick<
    ReportLossByUser,
    'voidedLinesAmount' | 'returnedLinesAmount' | 'cancelledAmount' | 'discountAmount'
  >
): number {
  return u.voidedLinesAmount + u.returnedLinesAmount + u.cancelledAmount + u.discountAmount;
}
