// ----------------------------------------------------------------------
// Hàm thuần của thanh toán / ca / in (có test). Số tiền thật do server kiểm lại (T3).
// ----------------------------------------------------------------------

import type { Order, OrderType, PaymentInput, PaymentMethod } from 'src/types/api';

/** Tối đa 10 khoản mỗi lần trả, mỗi khoản 1 đ – 1.000 tỷ đ (backend T3). */
export const MAX_PAYMENTS = 10;
export const MAX_PAYMENT_AMOUNT = 1_000_000_000_000;
/** Tiền đầu ca / đếm được: 0 – 1.000 tỷ đ; ghi chú chốt ca ≤ 200 ký tự. */
export const MAX_CASH = 1_000_000_000_000;
export const SHIFT_NOTE_MAX = 200;
export const REASON_MAX = 200;

/** "50.000", "50000 đ" → 50000. Rỗng / không phải số / vượt `max` → null. */
export function parseMoney(text: string, max = MAX_CASH): number | null {
  const digits = text.replace(/[\s.,đ₫]/gi, '');
  if (!/^\d+$/.test(digits)) return null;
  const value = Number(digits);
  return value <= max ? value : null;
}

/** Một khoản đang nhập ở dialog. `received`: tiền khách đưa (chỉ tiền mặt; `null` = đưa vừa đủ). */
export type PaymentDraft = {
  key: number;
  method: PaymentMethod;
  amount: number | null;
  received: number | null;
};

/** Phương thức dùng được cho loại đơn: `delivery_app` chỉ đơn giao hàng (Q33). */
export function methodsFor(type: OrderType): PaymentMethod[] {
  return type === 'delivery' ? ['cash', 'transfer', 'delivery_app'] : ['cash', 'transfer'];
}

/** Tổng các khoản đã nhập (khoản chưa hợp lệ tính 0). */
export function paidSum(drafts: PaymentDraft[]): number {
  return drafts.reduce((sum, d) => sum + (d.amount ?? 0), 0);
}

/** Còn thiếu (> 0) hoặc thừa (< 0) so với số phải trả. */
export function remaining(due: number, drafts: PaymentDraft[]): number {
  return due - paidSum(drafts);
}

/** Tiền thối của khoản tiền mặt: khách đưa − số tiền; chưa nhập / đưa thiếu → 0. */
export function changeFor(amount: number | null, received: number | null): number {
  if (amount === null || received === null) return 0;
  return Math.max(0, received - amount);
}

/** Tổng tiền thối của mọi khoản tiền mặt. */
export function totalChange(drafts: PaymentDraft[]): number {
  return drafts
    .filter((d) => d.method === 'cash')
    .reduce((sum, d) => sum + changeFor(d.amount, d.received), 0);
}

/** Chia đều cho 2–10 người (Q8), không quá số khoản mỗi lần trả. */
export const MIN_SHARES = 2;
export const MAX_SHARES = 10;

/**
 * Chia đều `total` cho `people` người: tổng luôn đúng bằng `total`, tiền lẻ dồn vào khoản đầu
 * (100.000 / 3 → 33.334, 33.333, 33.333). Không chia được (mỗi người chưa đủ 1 đ, số người ngoài 2–10) → `null`.
 */
export function splitEvenly(total: number, people: number): number[] | null {
  if (!Number.isInteger(total) || !Number.isInteger(people)) return null;
  if (people < MIN_SHARES || people > MAX_SHARES || total < people) return null;
  const share = Math.floor(total / people);
  return [total - share * (people - 1), ...Array<number>(people - 1).fill(share)];
}

const NOTES = [10_000, 20_000, 50_000, 100_000, 200_000, 500_000];

/**
 * Số tiền khách hay đưa cho khoản tiền mặt `amount`: đúng số tiền, rồi làm tròn lên theo các mệnh giá 10k–500k,
 * và các tờ 100k / 200k / 500k đủ trả. Tăng dần, không trùng, tối đa `limit` số.
 */
export function cashSuggestions(amount: number, limit = 5): number[] {
  if (!Number.isInteger(amount) || amount <= 0) return [];
  const values = new Set<number>([amount]);
  NOTES.forEach((note) => values.add(Math.ceil(amount / note) * note));
  return [...values].sort((a, b) => a - b).slice(0, limit);
}

/** Lỗi của từng khoản (theo `key`) và lỗi chung; rỗng cả hai → gửi được. */
export function paymentErrors(
  due: number,
  drafts: PaymentDraft[],
  type: OrderType
): { lines: Record<number, string>; total: string | null } {
  const allowed = methodsFor(type);
  const lines: Record<number, string> = {};
  drafts.forEach((d) => {
    if (!allowed.includes(d.method)) lines[d.key] = 'Phương thức này chỉ dùng cho đơn giao hàng.';
    else if (d.amount === null || !Number.isInteger(d.amount) || d.amount < 1)
      lines[d.key] = 'Nhập số tiền.';
    else if (d.amount > MAX_PAYMENT_AMOUNT) lines[d.key] = 'Số tiền quá lớn.';
    else if (d.method === 'cash' && d.received !== null && d.received < d.amount)
      lines[d.key] = 'Khách đưa ít hơn số tiền của khoản này.';
  });
  let total: string | null = null;
  if (drafts.length > MAX_PAYMENTS) total = `Tối đa ${MAX_PAYMENTS} khoản.`;
  else if (due > 0 && !drafts.length) total = 'Thêm ít nhất một khoản.';
  else {
    const diff = remaining(due, drafts);
    if (diff > 0) total = `Còn thiếu ${diff.toLocaleString('vi-VN')} đ.`;
    else if (diff < 0)
      total = `Thừa ${(-diff).toLocaleString('vi-VN')} đ: tổng các khoản phải bằng số phải trả (tiền thối nhập ở "Khách đưa").`;
  }
  return { lines, total };
}

/** Dữ liệu gửi `POST /pay`. Tiền mặt chỉ gửi `received` khi khách đưa nhiều hơn. */
export function toPaymentInputs(drafts: PaymentDraft[]): PaymentInput[] {
  return drafts.map((d) => {
    const amount = d.amount ?? 0;
    return d.method === 'cash' && d.received !== null && d.received > amount
      ? { method: d.method, amount, received: d.received }
      : { method: d.method, amount };
  });
}

// ----------------------------------------------------------------------
// In.

export type PaperWidth = 58 | 80;
export const PAPER_WIDTH_KEY = 'qlbh.receiptWidth';

/** Khổ giấy lưu theo máy (localStorage); giá trị lạ → 80 mm. */
export function parsePaperWidth(value: string | null): PaperWidth {
  return value === '58' ? 58 : 80;
}

/** Đơn in theo số `#n` (gọi ở quầy, mang đi, giao hàng): không có bàn. */
export function showsNumber(order: Pick<Order, 'tableId'>): boolean {
  return !order.tableId;
}

/** Tổng hợp khoản đã trả / đã hoàn theo phương thức, cho dòng tổng của lịch sử hoá đơn. */
export function revenueOf(orders: Order[]): { count: number; total: number } {
  const paid = orders.filter((o) => o.status === 'paid');
  return { count: paid.length, total: paid.reduce((sum, o) => sum + o.total, 0) };
}

/** `yyyy-mm-dd` của ngày làm việc hiện tại theo múi giờ và mốc đổi ngày của cửa hàng (Q23). */
export function businessToday(
  now: Date,
  timezone: string | undefined,
  dayStartHour: number
): string {
  const shifted = new Date(now.getTime() - dayStartHour * 3_600_000);
  // en-CA cho dạng yyyy-mm-dd.
  return shifted.toLocaleDateString('en-CA', { timeZone: timezone });
}
