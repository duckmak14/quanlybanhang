// ----------------------------------------------------------------------
// Hàm thuần của gộp bàn, tách / chuyển món, trả riêng (docs/plans/orders-2b.md, có test). Tiền thật do server tính.
// ----------------------------------------------------------------------

import { ORDER_TYPE_LABELS } from 'src/types/api';
import type { Order, OrderLine, OrderLinePick, OrderSplitPreview } from 'src/types/api';

import { activeQuantity, estimateDiscount } from './utils';

/** Số lượng đã chọn theo id dòng món (0 / thiếu: không chọn). */
export type LinePicks = Record<string, number>;

/** Lý do khoá từng thao tác; `null`: dùng được. */
export type SplitLocks = {
  merge: string | null;
  /** Tách / chuyển món (ít nhất sang bàn trống). */
  split: string | null;
  /** Chuyển món sang đơn đang mở. */
  transfer: string | null;
  splitPay: string | null;
};

export const DISCOUNT_LOCK =
  'Đơn đang giảm giá cả đơn: bỏ giảm giá trước khi gộp hoặc chuyển món sang đơn khác.';
export const SINGLE_LOCK = 'Đơn chỉ còn một suất: không tách hay trả riêng được.';
export const DINE_IN_LOCK = 'Chỉ dùng cho đơn tại chỗ.';

export function hasOrderDiscount(order: Pick<Order, 'discountKind'>): boolean {
  return order.discountKind !== null;
}

/** Điều kiện của từng thao tác trên đơn đang mở (Q4, Q5; đơn gốc phải còn ít nhất một suất). */
export function splitLocks(order: Order): SplitLocks {
  const single = activeQuantity(order) < 2 ? SINGLE_LOCK : null;
  const dineIn = order.type === 'dine_in' ? null : DINE_IN_LOCK;
  const discount = hasOrderDiscount(order) ? DISCOUNT_LOCK : null;
  return {
    merge: dineIn ?? discount,
    split: dineIn ?? single,
    transfer: dineIn ?? discount ?? single,
    splitPay: single,
  };
}

/** "Bàn 5" hoặc "Tại quầy #12". */
export function orderPlaceName(order: Pick<Order, 'tableName' | 'number' | 'type'>): string {
  if (order.tableName) return `Bàn ${order.tableName}`;
  return `${order.type === 'dine_in' ? 'Tại quầy' : ORDER_TYPE_LABELS[order.type]} #${order.number}`;
}

/** "Gộp từ Bàn 5, Bàn 7"; chưa gộp → null. */
export function mergedLabel(order: Pick<Order, 'mergedTables'>): string | null {
  if (!order.mergedTables.length) return null;
  return `Gộp từ ${order.mergedTables.map((t) => `Bàn ${t}`).join(', ')}`;
}

/** Đơn tại chỗ đang mở khác cùng quán: gộp vào đơn này hoặc nhận món chuyển sang. Theo tên bàn, đơn tại quầy ở cuối. */
export function otherDineInOrders(orders: Order[], current: Pick<Order, 'id' | 'shopId'>): Order[] {
  return orders
    .filter(
      (o) =>
        o.id !== current.id &&
        o.shopId === current.shopId &&
        o.type === 'dine_in' &&
        o.status === 'open'
    )
    .sort((a, b) => {
      if (!a.tableName !== !b.tableName) return a.tableName ? -1 : 1;
      return (
        (a.tableName ?? '').localeCompare(b.tableName ?? '', 'vi', { numeric: true }) ||
        a.number - b.number
      );
    });
}

// ----------------------------------------------------------------------
// Chọn món + số lượng.

/** Trả riêng ở đơn tại bàn: món phải đã gửi bếp (Q27); nơi khác trả xong server tự gửi. */
export function splitPayLineLock(order: Pick<Order, 'tableId'>, line: OrderLine): string | null {
  return order.tableId && line.status === 'new' ? 'Chưa gửi bếp: gửi trước khi thu tiền' : null;
}

/**
 * Lựa chọn còn hợp lệ với đơn hiện tại (đơn có thể vừa đổi ở máy khác): bỏ món đã huỷ / rời đơn / bị khoá, giảm số lượng
 * vượt quá. Trả theo thứ tự món trong đơn, đúng dạng gửi API.
 */
export function validPicks(
  lines: OrderLine[],
  picks: LinePicks,
  lineLock: (line: OrderLine) => string | null = () => null
): OrderLinePick[] {
  return lines
    .filter((l) => l.status !== 'void' && !lineLock(l))
    .map((l) => ({ lineId: l.id, quantity: Math.min(picks[l.id] ?? 0, l.quantity) }))
    .filter((p) => p.quantity > 0);
}

export function pickedQuantity(picks: OrderLinePick[]): number {
  return picks.reduce((sum, p) => sum + p.quantity, 0);
}

/** Lỗi của lựa chọn: chưa chọn món nào, hoặc chọn hết đơn. */
export function pickError(order: Pick<Order, 'lines'>, picks: OrderLinePick[]): string | null {
  const count = pickedQuantity(picks);
  if (!count) return 'Chọn ít nhất một món.';
  const total = order.lines
    .filter((l) => l.status !== 'void')
    .reduce((sum, l) => sum + l.quantity, 0);
  return count >= total ? 'Đơn gốc phải còn lại ít nhất một suất.' : null;
}

// ----------------------------------------------------------------------
// Phiếu tạm tính của phần trả riêng.

/** Phần `quantity` suất của một dòng, chia giảm giá như backend (plan mục 3). */
function partOfLine(line: OrderLine, quantity: number): OrderLine {
  if (quantity === line.quantity) return line;
  const base = line.unitPrice * quantity;
  const discountAmount =
    line.discountKind === 'percent'
      ? estimateDiscount('percent', line.discountValue ?? 0, base)
      : Math.floor((line.discountAmount * quantity) / line.quantity);
  return { ...line, quantity, discountAmount, lineTotal: base - discountAmount };
}

/** Đơn chỉ gồm phần đã chọn, để in phiếu tạm tính bằng mẫu có sẵn. Tổng tiền lấy từ server (`split-preview`). */
export function partialOrder(
  order: Order,
  picks: OrderLinePick[],
  taken: OrderSplitPreview['taken']
): Order {
  const quantities = new Map(picks.map((p) => [p.lineId, p.quantity]));
  return {
    ...order,
    lines: order.lines.flatMap((l) => {
      const quantity = quantities.get(l.id);
      return quantity ? [partOfLine(l, quantity)] : [];
    }),
    ...taken,
    amountDue: taken.total,
    payments: [],
  };
}
