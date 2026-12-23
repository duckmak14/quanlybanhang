import type {
  BaseUnit,
  StockFlow,
  FoodCostItem,
  StockReportRow,
  FoodCostSummary,
} from 'src/types/api';

import { formatMoney } from './utils';
import { normalizeSearch } from '../menu/utils';
import { formatQuantity } from '../inventory/utils';

// ----------------------------------------------------------------------
// Hàm thuần của tab Food cost + Kho (docs/plans/reports.md, T4). Số từ backend là **tổng có dấu**: xuất kho âm,
// nhập dương; `closing = opening + Σ cột` (mục 9 của plan).

/** Tỷ lệ backend trả (0,1131) → "11,31 %"; `null` (chưa có doanh thu có giá vốn) → "—". */
export function formatRatio(ratio: number | null | undefined): string {
  if (ratio === null || ratio === undefined || !Number.isFinite(ratio)) return '—';
  return `${(ratio * 100).toLocaleString('vi-VN', { maximumFractionDigits: 2 })} %`;
}

/** Tỷ lệ cho CSV: phần trăm số (11.31) để Excel tính tiếp; `null` → ô trống. */
export function csvRatio(ratio: number | null | undefined): number | null {
  if (ratio === null || ratio === undefined || !Number.isFinite(ratio)) return null;
  return Math.round(ratio * 10_000) / 100;
}

/** Dấu trừ dài (−) dễ đọc hơn gạch nối; dương có `+`; 0 không dấu. */
function withSign(value: number, text: string): string {
  if (value > 0) return `+${text}`;
  if (value < 0) return `−${text}`;
  return text;
}

/** Tiền có dấu: "+60.000 đ", "−6.000 đ", "0 đ". */
export function formatSignedMoney(value: number): string {
  return withSign(value, formatMoney(Math.abs(value)));
}

/** Số lượng có dấu theo đơn vị gốc (đổi kg / l như màn Kho): "+2 l", "−200 ml". */
export function formatSignedQuantity(quantity: number, unit: BaseUnit): string {
  return withSign(quantity, formatQuantity(Math.abs(quantity), unit));
}

/** Màu theo dấu: dương xanh, âm đỏ, 0 xám (dùng cho ô biến động; tồn đầu / cuối không tô). */
export function signTone(value: number): 'success.main' | 'error.main' | 'text.disabled' {
  if (value > 0) return 'success.main';
  if (value < 0) return 'error.main';
  return 'text.disabled';
}

// ----------------------------------------------------------------------
// Food cost

export type CostStatus = 'ok' | 'partial' | 'missing';

type CostFlags = Pick<FoodCostItem, 'quantity' | 'missingCostQuantity'> &
  Partial<Pick<FoodCostItem, 'partialCostQuantity'>>;

/**
 * Món có giá vốn đủ / một phần / không có. Phần chưa có giá vốn (chưa có công thức lúc bán, nguyên liệu chưa có
 * giá, hoặc thiếu giá một số nguyên liệu) không vào mẫu số tỷ lệ (Q7). "missing" chỉ khi mọi phần đều không có giá
 * vốn nào; có phần thiếu giá nguyên liệu (đã có giá vốn một phần) thì là "partial".
 */
export function costStatus(item: CostFlags): CostStatus {
  if (item.missingCostQuantity <= 0) return 'ok';
  const partial = item.partialCostQuantity ?? 0;
  return item.missingCostQuantity >= item.quantity && partial <= 0 ? 'missing' : 'partial';
}

export const COST_STATUS_LABELS: Record<CostStatus, string> = {
  ok: '',
  partial: 'Thiếu giá vốn một phần',
  missing: 'Chưa có giá vốn',
};

/**
 * Ghi chú của món (bảng + CSV): "Chưa có giá vốn" / "Chưa có giá vốn 2/5 phần" / "Thiếu giá nguyên liệu 1/5 phần" /
 * cả hai nối bằng " · " / "".
 */
export function costNote(item: CostFlags): string {
  const status = costStatus(item);
  if (status !== 'partial') return COST_STATUS_LABELS[status];
  const total = item.quantity.toLocaleString('vi-VN');
  const partial = item.partialCostQuantity ?? 0;
  const none = item.missingCostQuantity - partial;
  const notes: string[] = [];
  if (none > 0) notes.push(`Chưa có giá vốn ${none.toLocaleString('vi-VN')}/${total} phần`);
  if (partial > 0) notes.push(`Thiếu giá nguyên liệu ${partial.toLocaleString('vi-VN')}/${total} phần`);
  return notes.join(' · ');
}

/** Số món có phần chưa có giá vốn. */
export function countMissingCost(items: Pick<FoodCostItem, 'missingCostQuantity'>[]): number {
  return items.filter((i) => i.missingCostQuantity > 0).length;
}

// ----------------------------------------------------------------------
// Kho nhập – xuất – tồn

export type StockFlowKey = keyof StockFlow;

/** Thứ tự cột như mục 2 của plan; `movement` = cột biến động (tô màu theo dấu). */
export const STOCK_FLOW_COLUMNS: { key: StockFlowKey; label: string; movement: boolean }[] = [
  { key: 'opening', label: 'Tồn đầu', movement: false },
  { key: 'receipt', label: 'Nhập', movement: true },
  { key: 'transferIn', label: 'Chuyển đến', movement: true },
  { key: 'sale', label: 'Xuất bán', movement: true },
  { key: 'waste', label: 'Huỷ', movement: true },
  { key: 'count', label: 'Kiểm kê', movement: true },
  { key: 'transferOut', label: 'Chuyển đi', movement: true },
  { key: 'docReversal', label: 'Huỷ phiếu', movement: true },
  { key: 'closing', label: 'Tồn cuối', movement: false },
];

/** Lọc dòng kho theo tên nguyên liệu (không dấu), quán (`''` = mọi quán) và "chỉ tồn cuối âm". */
export function filterStockRows(
  rows: StockReportRow[],
  { query, shopId, negativeOnly }: { query: string; shopId: string; negativeOnly: boolean }
): StockReportRow[] {
  const q = normalizeSearch(query);
  return rows.filter(
    (r) =>
      (!shopId || r.shopId === shopId) &&
      (!negativeOnly || r.closing.quantity < 0) &&
      (!q || normalizeSearch(r.ingredientName).includes(q))
  );
}

/** Tổng giá trị (đồng) từng cột của các dòng đang hiện. Số lượng khác đơn vị nên không cộng. */
export function sumStockValues(rows: StockReportRow[]): Record<StockFlowKey, number> {
  const total = Object.fromEntries(STOCK_FLOW_COLUMNS.map((c) => [c.key, 0])) as Record<
    StockFlowKey,
    number
  >;
  rows.forEach((r) => {
    STOCK_FLOW_COLUMNS.forEach((c) => {
      total[c.key] += r[c.key].value;
    });
  });
  return total;
}

/** Kiểm `tồn cuối = tồn đầu + Σ biến động` (số lượng + giá trị); trả các dòng lệch (lẽ ra rỗng). */
export function unbalancedStockRows(rows: StockReportRow[]): StockReportRow[] {
  return rows.filter((r) =>
    (['quantity', 'value'] as const).some(
      (f) =>
        STOCK_FLOW_COLUMNS.filter((c) => c.key !== 'closing').reduce((s, c) => s + r[c.key][f], 0) !==
        r.closing[f]
    )
  );
}

/** Quán có trong báo cáo (giữ thứ tự backend: theo tên quán). */
export function stockShops(rows: StockReportRow[]): { id: string; name: string }[] {
  const seen = new Map<string, string>();
  rows.forEach((r) => {
    if (!seen.has(r.shopId)) seen.set(r.shopId, r.shopName);
  });
  return [...seen].map(([id, name]) => ({ id, name }));
}

// ----------------------------------------------------------------------

/** Biểu đồ công thức → thực tế: `Thực tế` = tổng các cột trước nó. */
export function costBreakdown(
  s: Pick<
    FoodCostSummary,
    'theoreticalCost' | 'wasteCost' | 'countCost' | 'returnedCost' | 'actualCost'
  >
): { label: string; value: number }[] {
  return [
    { label: 'Công thức', value: s.theoreticalCost },
    { label: 'Huỷ', value: s.wasteCost },
    { label: 'Kiểm kê', value: s.countCost },
    { label: 'Trả lại', value: s.returnedCost },
    { label: 'Thực tế', value: s.actualCost },
  ];
}
