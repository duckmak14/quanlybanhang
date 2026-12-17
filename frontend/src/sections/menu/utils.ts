// ----------------------------------------------------------------------
// Hàm thuần dùng chung cho các màn thực đơn / bàn (có test).
// ----------------------------------------------------------------------

/** Giá tối đa backend nhận (đồng). */
export const MAX_PRICE = 100_000_000;

/** "35.000", "35000 đ", " 35,000 " → 35000. Rỗng / không phải số / vượt giới hạn → null. */
export function parsePrice(text: string): number | null {
  const digits = text.replace(/[\s.,đ₫]/gi, '');
  if (!/^\d+$/.test(digits)) return null;
  const value = Number(digits);
  return value <= MAX_PRICE ? value : null;
}

/** 35000 → "35.000" để hiện trong ô nhập. */
export function formatPriceInput(value: number): string {
  return value.toLocaleString('vi-VN');
}

/** So khớp tìm kiếm không dấu: "tra dao" khớp "Trà đào". */
export function normalizeSearch(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/đ/g, 'd')
    .replace(/Đ/g, 'D')
    .toLowerCase()
    .trim();
}

/**
 * Đổi chỗ hai id trong thứ tự đầy đủ. Dùng khi danh sách đang lọc (theo danh mục, khu vực):
 * nút lên / xuống đổi chỗ với mục liền kề *đang hiện*, các mục khác giữ nguyên vị trí.
 */
export function swapIds(order: string[], a: string, b: string): string[] {
  const i = order.indexOf(a);
  const j = order.indexOf(b);
  if (i < 0 || j < 0) return order;
  const next = [...order];
  [next[i], next[j]] = [next[j], next[i]];
  return next;
}

/** Mục liền trước (`-1`) / liền sau (`+1`) của `id` trong danh sách đang hiện; không có → null. */
export function neighbor(visible: string[], id: string, step: -1 | 1): string | null {
  const i = visible.indexOf(id);
  const j = i + step;
  return i >= 0 && j >= 0 && j < visible.length ? visible[j] : null;
}
