import { it, expect, describe } from 'vitest';

import type { QtyValue, StockReportRow } from 'src/types/api';

import { parseReportSearch } from '../utils';
import {
  csvRatio,
  costNote,
  signTone,
  costStatus,
  stockShops,
  formatRatio,
  costBreakdown,
  sumStockValues,
  filterStockRows,
  countMissingCost,
  formatSignedMoney,
  unbalancedStockRows,
  formatSignedQuantity,
} from '../cost-utils';

const qv = (quantity: number, value: number): QtyValue => ({ quantity, value });
const zero = qv(0, 0);

function row(patch: Partial<StockReportRow>): StockReportRow {
  return {
    shopId: 's1',
    shopName: 'Quán 1',
    ingredientId: 'i1',
    ingredientName: 'Sữa tươi',
    baseUnit: 'ml',
    opening: zero,
    receipt: zero,
    transferIn: zero,
    sale: zero,
    waste: zero,
    count: zero,
    transferOut: zero,
    docReversal: zero,
    closing: zero,
    ...patch,
  };
}

describe('định dạng tỷ lệ, số có dấu', () => {
  it('tỷ lệ 4 chữ số của backend → %', () => {
    expect(formatRatio(0.1131)).toBe('11,31 %');
    expect(formatRatio(0.275)).toBe('27,5 %');
    expect(formatRatio(0)).toBe('0 %');
    expect(formatRatio(null)).toBe('—');
    expect(csvRatio(0.1131)).toBe(11.31);
    expect(csvRatio(null)).toBeNull();
  });

  it('tiền / số lượng có dấu dùng dấu trừ dài, đổi kg / l', () => {
    expect(formatSignedMoney(60000)).toBe('+60.000 đ');
    expect(formatSignedMoney(-6000)).toBe('−6.000 đ');
    expect(formatSignedMoney(0)).toBe('0 đ');
    expect(formatSignedQuantity(2000, 'ml')).toBe('+2 l');
    expect(formatSignedQuantity(-200, 'ml')).toBe('−200 ml');
    expect(formatSignedQuantity(-1500, 'g')).toBe('−1,5 kg');
    expect(formatSignedQuantity(3, 'pcs')).toBe('+3 cái');
  });

  it('màu theo dấu', () => {
    expect(signTone(1)).toBe('success.main');
    expect(signTone(-1)).toBe('error.main');
    expect(signTone(0)).toBe('text.disabled');
  });
});

describe('cờ chưa có giá vốn', () => {
  it('đủ / một phần / không có', () => {
    expect(costStatus({ quantity: 3, missingCostQuantity: 0 })).toBe('ok');
    expect(costStatus({ quantity: 3, missingCostQuantity: 1 })).toBe('partial');
    expect(costStatus({ quantity: 3, missingCostQuantity: 3 })).toBe('missing');
    expect(costNote({ quantity: 5, missingCostQuantity: 2 })).toBe('Chưa có giá vốn 2/5 phần');
    expect(costNote({ quantity: 2, missingCostQuantity: 2 })).toBe('Chưa có giá vốn');
    expect(costNote({ quantity: 2, missingCostQuantity: 0 })).toBe('');
    expect(
      countMissingCost([{ missingCostQuantity: 0 }, { missingCostQuantity: 1 }, { missingCostQuantity: 4 }])
    ).toBe(2);
  });

  it('thiếu giá một số nguyên liệu', () => {
    // Mọi phần đều thiếu giá nguyên liệu (đã có giá vốn một phần) → vẫn là "một phần", không phải "chưa có".
    expect(costStatus({ quantity: 2, missingCostQuantity: 2, partialCostQuantity: 2 })).toBe('partial');
    expect(costNote({ quantity: 2, missingCostQuantity: 2, partialCostQuantity: 2 })).toBe(
      'Thiếu giá nguyên liệu 2/2 phần'
    );
    expect(costNote({ quantity: 5, missingCostQuantity: 3, partialCostQuantity: 1 })).toBe(
      'Chưa có giá vốn 2/5 phần · Thiếu giá nguyên liệu 1/5 phần'
    );
    expect(costStatus({ quantity: 3, missingCostQuantity: 0, partialCostQuantity: 0 })).toBe('ok');
  });
});

describe('kho nhập – xuất – tồn', () => {
  const milk = row({
    opening: qv(1000, 30000),
    receipt: qv(2000, 60000),
    sale: qv(-200, -6000),
    waste: qv(-300, -9000),
    count: qv(-50, -1500),
    transferOut: qv(-450, -13500),
    closing: qv(2000, 60000),
  });
  const tea = row({
    shopId: 's2',
    shopName: 'Quán 2',
    ingredientId: 'i2',
    ingredientName: 'Đường',
    baseUnit: 'g',
    transferIn: qv(500, 10000),
    sale: qv(-600, -12000),
    closing: qv(-100, -2000),
  });

  it('lọc theo tên không dấu, quán, tồn âm', () => {
    expect(filterStockRows([milk, tea], { query: 'sua', shopId: '', negativeOnly: false })).toEqual([
      milk,
    ]);
    expect(filterStockRows([milk, tea], { query: 'DUONG', shopId: '', negativeOnly: false })).toEqual(
      [tea]
    );
    expect(filterStockRows([milk, tea], { query: '', shopId: 's1', negativeOnly: false })).toEqual([
      milk,
    ]);
    expect(filterStockRows([milk, tea], { query: '', shopId: '', negativeOnly: true })).toEqual([tea]);
    expect(filterStockRows([milk, tea], { query: ' ', shopId: '', negativeOnly: false })).toHaveLength(
      2
    );
  });

  it('cộng giá trị từng cột của dòng đang hiện', () => {
    const total = sumStockValues([milk, tea]);
    expect(total.opening).toBe(30000);
    expect(total.receipt).toBe(60000);
    expect(total.transferIn).toBe(10000);
    expect(total.sale).toBe(-18000);
    expect(total.closing).toBe(58000);
    expect(sumStockValues([])).toEqual({
      opening: 0,
      receipt: 0,
      transferIn: 0,
      sale: 0,
      waste: 0,
      count: 0,
      transferOut: 0,
      docReversal: 0,
      closing: 0,
    });
  });

  it('tồn cuối = tồn đầu + Σ biến động; dòng lệch bị bắt', () => {
    expect(unbalancedStockRows([milk, tea])).toEqual([]);
    const broken = row({ receipt: qv(10, 100), closing: qv(10, 90) });
    expect(unbalancedStockRows([milk, broken])).toEqual([broken]);
  });

  it('danh sách quán giữ thứ tự, không trùng', () => {
    expect(stockShops([milk, tea, row({ ingredientId: 'i3' })])).toEqual([
      { id: 's1', name: 'Quán 1' },
      { id: 's2', name: 'Quán 2' },
    ]);
  });
});

describe('tab Food cost + Kho trên URL', () => {
  it('đọc được tab mới, tab lạ về Tổng quan', () => {
    const scope = { shops: [{ id: 's1' }], allowAll: true };
    expect(parseReportSearch('tab=food-cost', '2026-12-22', scope).tab).toBe('food-cost');
    expect(parseReportSearch('tab=stock', '2026-12-22', scope).tab).toBe('stock');
    expect(parseReportSearch('tab=kho', '2026-12-22', scope).tab).toBe('summary');
  });
});

describe('công thức → thực tế', () => {
  it('có cột trả lại; các cột trước cộng đúng bằng thực tế', () => {
    const bars = costBreakdown({
      theoreticalCost: 100000,
      wasteCost: 20000,
      countCost: -5000,
      returnedCost: 8000,
      actualCost: 123000,
    });
    expect(bars.map((b) => b.label)).toEqual([
      'Công thức',
      'Huỷ',
      'Kiểm kê',
      'Trả lại',
      'Thực tế',
    ]);
    expect(bars.slice(0, -1).reduce((sum, b) => sum + b.value, 0)).toBe(bars[4].value);
  });
});
