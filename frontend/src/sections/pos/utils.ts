// ----------------------------------------------------------------------
// Hàm thuần của màn Bán hàng (có test). Giá tính ở đây chỉ để hiển thị tạm; giá thật do server tính (Q18).
// ----------------------------------------------------------------------

import { normalizeSearch } from 'src/sections/menu/utils';

import type { Area, Order, ShopMenu, OrderLine, DiningTable, DiscountKind } from 'src/types/api';

export type MenuCategoryView = ShopMenu['categories'][number];
export type MenuItemView = MenuCategoryView['items'][number];
export type OptionGroupView = MenuItemView['optionGroups'][number];

/** Ghi chú mỗi món (Q19). */
export const NOTE_MAX = 100;
/** Lý do huỷ / giảm giá (backend). */
export const REASON_MAX = 200;
export const QUANTITY_MAX = 99;
export const CUSTOMER_NOTE_MAX = 100;
export const CHANNEL_REF_MAX = 50;
export const DISCOUNT_AMOUNT_MAX = 1_000_000_000;

/** 35000 → "35.000 đ". */
export function formatMoney(value: number): string {
  return `${value.toLocaleString('vi-VN')} đ`;
}

// ----------------------------------------------------------------------
// Chọn tuỳ chọn.

/** Số tuỳ chọn tối thiểu thật sự phải chọn: nhóm không còn tuỳ chọn thì không bắt buộc (giống backend). */
function effectiveMin(group: OptionGroupView) {
  return Math.min(group.minSelect, group.options.length);
}

/** Tuỳ chọn mặc định của món, không vượt `maxSelect` mỗi nhóm. */
export function defaultOptionIds(groups: OptionGroupView[]): string[] {
  return groups.flatMap((g) =>
    g.options
      .filter((o) => o.isDefault)
      .slice(0, g.maxSelect)
      .map((o) => o.id)
  );
}

/**
 * Bấm một tuỳ chọn. Nhóm chọn tối đa 1: thay lựa chọn cũ (bấm lại để bỏ nếu nhóm không bắt buộc).
 * Nhóm chọn nhiều: bật / tắt; đã đủ tối đa thì không thêm được.
 */
export function toggleOption(group: OptionGroupView, selected: string[], optionId: string): string[] {
  const inGroup = new Set(group.options.map((o) => o.id));
  const others = selected.filter((id) => !inGroup.has(id));
  const current = selected.filter((id) => inGroup.has(id));

  if (current.includes(optionId)) {
    if (group.maxSelect === 1 && effectiveMin(group) >= 1) return selected;
    return [...others, ...current.filter((id) => id !== optionId)];
  }
  if (group.maxSelect === 1) return [...others, optionId];
  if (current.length >= group.maxSelect) return selected;
  return [...others, ...current, optionId];
}

/** Lỗi chọn tuỳ chọn theo min / max của từng nhóm (rỗng: hợp lệ). */
export function optionErrors(groups: OptionGroupView[], selected: string[]): string[] {
  const chosen = new Set(selected);
  return groups.flatMap((g) => {
    const count = g.options.filter((o) => chosen.has(o.id)).length;
    const min = effectiveMin(g);
    if (count >= min && count <= g.maxSelect) return [];
    const rule = min === g.maxSelect ? `đúng ${min}` : `từ ${min} đến ${g.maxSelect}`;
    return [`Nhóm "${g.name}" cần chọn ${rule} tuỳ chọn.`];
  });
}

/** Mô tả quy tắc chọn của nhóm, hiện dưới tên nhóm. */
export function groupRule(group: OptionGroupView): string {
  const min = effectiveMin(group);
  if (min === 0) return group.maxSelect === 1 ? 'Không bắt buộc' : `Tối đa ${group.maxSelect}`;
  if (min === group.maxSelect) return `Chọn ${min}`;
  return `Chọn ${min}–${group.maxSelect}`;
}

/** Giá tạm của một món: (size + Σ tuỳ chọn) × số lượng. */
export function estimateLine(
  item: MenuItemView,
  variantId: string | null,
  optionIds: string[],
  quantity: number
): number {
  const variant = item.variants.find((v) => v.id === variantId);
  if (!variant) return 0;
  const chosen = new Set(optionIds);
  const extras = item.optionGroups
    .flatMap((g) => g.options)
    .filter((o) => chosen.has(o.id))
    .reduce((sum, o) => sum + o.priceDelta, 0);
  return (variant.price + extras) * quantity;
}

/** Giá thấp nhất của món (size rẻ nhất), hiện trên thẻ món. */
export function minPrice(item: MenuItemView): number | null {
  return item.variants.length ? Math.min(...item.variants.map((v) => v.price)) : null;
}

/** Món bấm vào là thêm luôn (một size, không có nhóm tuỳ chọn nào cần chọn). */
export function isQuickAdd(item: MenuItemView): boolean {
  return item.variants.length === 1 && item.optionGroups.every((g) => g.options.length === 0);
}

// ----------------------------------------------------------------------
// Thực đơn, bàn.

/** Lọc thực đơn theo danh mục (`null`: mọi danh mục) và từ khoá không dấu; bỏ danh mục rỗng. */
export function filterMenu(
  categories: MenuCategoryView[],
  categoryId: string | null,
  query: string
): MenuCategoryView[] {
  const q = normalizeSearch(query);
  return categories
    .filter((c) => !categoryId || c.id === categoryId)
    .map((c) => ({ ...c, items: c.items.filter((i) => !q || normalizeSearch(i.name).includes(q)) }))
    .filter((c) => c.items.length > 0);
}

/** Bàn đang dùng theo khu vực đang dùng (theo thứ tự); bàn không khu vực / khu vực ngừng gom vào "Khác". */
export function groupTables(
  areas: Area[],
  tables: DiningTable[]
): { id: string; name: string; tables: DiningTable[] }[] {
  const active = tables.filter((t) => t.active).sort((a, b) => a.sortOrder - b.sortOrder);
  const shown = areas.filter((a) => a.active).sort((a, b) => a.sortOrder - b.sortOrder);
  const shownIds = new Set(shown.map((a) => a.id));
  const groups = shown.map((a) => ({
    id: a.id,
    name: a.name,
    tables: active.filter((t) => t.areaId === a.id),
  }));
  const rest = active.filter((t) => !t.areaId || !shownIds.has(t.areaId));
  if (rest.length) groups.push({ id: '', name: shown.length ? 'Khác' : 'Bàn', tables: rest });
  return groups.filter((g) => g.tables.length > 0);
}

/** Đơn mở theo bàn. */
export function ordersByTable(orders: Order[]): Map<string, Order> {
  const map = new Map<string, Order>();
  orders.forEach((o) => {
    if (o.tableId) map.set(o.tableId, o);
  });
  return map;
}

// ----------------------------------------------------------------------
// Đơn.

export function countNewLines(order: Order): number {
  return order.lines.filter((l) => l.status === 'new').length;
}

/** Đã có món gửi bếp (huỷ đơn khi đó cần Quản lý + lý do, Q25). */
export function hasSentLines(order: Order): boolean {
  return order.lines.some((l) => l.status === 'sent' || l.status === 'done');
}

/** Món đang tính tiền (không kể món huỷ) — số món hiện ở thẻ bàn / đơn. */
export function activeQuantity(order: Order): number {
  return order.lines.filter((l) => l.status !== 'void').reduce((sum, l) => sum + l.quantity, 0);
}

/** Dòng mô tả size + tuỳ chọn của món trong đơn. */
export function lineDetail(line: OrderLine): string {
  const parts = [line.variantName, ...line.options.map((o) => o.optionName)].filter(Boolean);
  return parts.join(', ');
}

/** Giá trị giảm hợp lệ: `percent` 1–100 (số nguyên), `amount` 1–1.000.000.000 đ. Trả thông báo lỗi hoặc null. */
export function discountError(kind: DiscountKind, value: number | null): string | null {
  if (value === null || !Number.isInteger(value)) return 'Nhập số nguyên.';
  if (kind === 'percent' && (value < 1 || value > 100)) return 'Phần trăm từ 1 đến 100.';
  if (kind === 'amount' && (value < 1 || value > DISCOUNT_AMOUNT_MAX))
    return 'Số tiền từ 1 đến 1.000.000.000 đ.';
  return null;
}

/** Số tiền giảm tạm tính (giống backend: % làm tròn nửa lên, không vượt số tiền được giảm). */
export function estimateDiscount(kind: DiscountKind, value: number, base: number): number {
  const raw = kind === 'percent' ? Math.floor((base * value + 50) / 100) : value;
  return Math.max(0, Math.min(raw, base));
}

// ----------------------------------------------------------------------
// Lỗi API: interceptor trả `{ status, message }` của backend, hoặc chuỗi khi không tới được server.

export function errorStatus(error: unknown): number | null {
  if (error && typeof error === 'object' && 'status' in error) {
    const { status } = error as { status: unknown };
    return typeof status === 'number' ? status : null;
  }
  return null;
}

/** 409: version cũ / đơn đã đóng / bàn đã có đơn → tải lại. */
export function isConflict(error: unknown): boolean {
  return errorStatus(error) === 409;
}

/** Không có phản hồi từ server (mất mạng, server tắt). Lỗi 5xx do proxy dev trả khi backend tắt cũng tính. */
export function isNetworkError(error: unknown): boolean {
  const status = errorStatus(error);
  return status === null || status === 502 || status === 503 || status === 504;
}
