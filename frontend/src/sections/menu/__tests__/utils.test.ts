import { it, expect, describe } from 'vitest';

import { swapIds, neighbor, parsePrice, normalizeSearch, formatPriceInput } from '../utils';

describe('Tiện ích thực đơn', () => {
  it('đọc giá người dùng gõ', () => {
    expect(parsePrice('35.000')).toBe(35000);
    expect(parsePrice(' 35,000 đ ')).toBe(35000);
    expect(parsePrice('0')).toBe(0);
    expect(parsePrice('')).toBeNull();
    expect(parsePrice('abc')).toBeNull();
    expect(parsePrice('-5')).toBeNull();
    expect(parsePrice('100000001')).toBeNull();
  });

  it('hiện giá trong ô nhập', () => {
    expect(formatPriceInput(35000)).toBe('35.000');
  });

  it('tìm không dấu', () => {
    expect(normalizeSearch(' Trà ĐÀO ')).toBe('tra dao');
    expect(normalizeSearch('Cà phê sữa đá')).toContain('ca phe sua da');
  });

  it('đổi chỗ khi danh sách đang lọc', () => {
    // Đang lọc chỉ hiện a, c: đưa c lên thì c đổi chỗ với a, b giữ nguyên.
    const visible = ['a', 'c'];
    const prev = neighbor(visible, 'c', -1);
    expect(prev).toBe('a');
    expect(swapIds(['a', 'b', 'c'], 'c', prev!)).toEqual(['c', 'b', 'a']);
    expect(neighbor(visible, 'a', -1)).toBeNull();
    expect(neighbor(visible, 'c', 1)).toBeNull();
    expect(swapIds(['a'], 'a', 'x')).toEqual(['a']);
  });
});
