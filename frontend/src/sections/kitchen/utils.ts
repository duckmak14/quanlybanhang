// ----------------------------------------------------------------------
// Hàm thuần của màn Bếp / Bar (có test).
// ----------------------------------------------------------------------

import { DELIVERY_CHANNEL_LABELS } from 'src/types/api';
import type { Station, KitchenLine, KitchenOrder } from 'src/types/api';

/** Chờ quá số phút này thì đổi màu (Q28). */
export const LATE_MINUTES = 10;

const MINUTE = 60_000;

/** Số phút trọn từ `since` tới `now` (ms; dùng giờ server của lần tải gần nhất, không lệch theo máy), không âm. */
export function minutesSince(since: string | null, now: number): number {
  if (!since) return 0;
  const at = Date.parse(since);
  if (Number.isNaN(at)) return 0;
  return Math.max(0, Math.floor((now - at) / MINUTE));
}

/** 0 → "< 1 phút", 5 → "5 phút", 65 → "1 giờ 5 phút". */
export function formatMinutes(minutes: number): string {
  if (minutes < 1) return '< 1 phút';
  if (minutes < 60) return `${minutes} phút`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest ? `${hours} giờ ${rest} phút` : `${hours} giờ`;
}

/** Món gửi sớm nhất của đơn (chuỗi ISO), hoặc null. */
export function oldestSentAt(order: KitchenOrder): string | null {
  return order.lines.reduce<string | null>((oldest, line) => {
    if (!line.sentAt) return oldest;
    if (!oldest || Date.parse(line.sentAt) < Date.parse(oldest)) return line.sentAt;
    return oldest;
  }, null);
}

/** Chờ quá `LATE_MINUTES` phút. */
export function isLate(sentAt: string | null, now: number): boolean {
  return minutesSince(sentAt, now) >= LATE_MINUTES;
}

/** Nơi giao món: "Bàn 3 · Tầng 1", "Tại quầy", "Mang đi", "GrabFood · ABC123". */
export function orderPlace(order: KitchenOrder): string {
  if (order.type === 'delivery') {
    const channel = order.channel ? DELIVERY_CHANNEL_LABELS[order.channel] : 'Giao hàng';
    return [channel, order.channelRef].filter(Boolean).join(' · ');
  }
  if (order.type === 'takeaway') return 'Mang đi';
  if (!order.tableName) return 'Tại quầy';
  return [order.tableName, order.areaName].filter(Boolean).join(' · ');
}

/** Size + tuỳ chọn của món: "L, 50%, Trân châu". */
export function lineDetail(line: Pick<KitchenLine, 'variantName' | 'options'>): string {
  return [line.variantName, ...line.options.map((o) => o.optionName)].filter(Boolean).join(', ');
}

/** Tổng số lượng món của các đơn (đếm trên tab). */
export function countItems(orders: KitchenOrder[]): number {
  return orders.reduce((sum, o) => sum + o.lines.reduce((s, l) => s + l.quantity, 0), 0);
}

/** Trạm đang dùng được chọn: trạm đã lưu nếu còn dùng, ngược lại trạm đầu tiên; không có trạm → null. */
export function pickStation(stations: Station[], saved: string | null): string | null {
  const active = stations.filter((s) => s.active);
  return active.find((s) => s.id === saved)?.id ?? active[0]?.id ?? null;
}

/** Món xong cách đây `minutes` phút: "Vừa xong", "Xong 5 phút trước". */
export function doneAgo(minutes: number): string {
  return minutes < 1 ? 'Vừa xong' : `Xong ${formatMinutes(minutes)} trước`;
}
