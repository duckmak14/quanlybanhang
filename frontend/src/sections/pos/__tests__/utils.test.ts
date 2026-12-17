import { it, expect, describe } from 'vitest';

import type { Area, Order, OrderLine, DiningTable } from 'src/types/api';

import type { MenuItemView, OptionGroupView, MenuCategoryView } from '../utils';
import {
  filterMenu,
  isQuickAdd,
  isConflict,
  groupTables,
  formatMoney,
  hasSentLines,
  estimateLine,
  optionErrors,
  toggleOption,
  discountError,
  ordersByTable,
  isNetworkError,
  activeQuantity,
  estimateDiscount,
  defaultOptionIds,
} from '../utils';

// ----------------------------------------------------------------------

const sugar: OptionGroupView = {
  id: 'g-sugar',
  name: 'Đường',
  minSelect: 1,
  maxSelect: 1,
  options: [
    { id: 's-100', name: '100%', priceDelta: 0, isDefault: true },
    { id: 's-50', name: '50%', priceDelta: 0, isDefault: false },
  ],
};

const topping: OptionGroupView = {
  id: 'g-top',
  name: 'Topping',
  minSelect: 0,
  maxSelect: 2,
  options: [
    { id: 't-pearl', name: 'Trân châu', priceDelta: 5000, isDefault: false },
    { id: 't-jelly', name: 'Thạch', priceDelta: 7000, isDefault: false },
    { id: 't-cream', name: 'Kem', priceDelta: 10000, isDefault: false },
  ],
};

const milkTea: MenuItemView = {
  id: 'i-tea',
  name: 'Trà sữa',
  description: null,
  soldOut: false,
  variants: [
    { id: 'v-m', name: 'M', price: 30000 },
    { id: 'v-l', name: 'L', price: 35000 },
  ],
  optionGroups: [sugar, topping],
};

describe('Tuỳ chọn món', () => {
  it('lấy tuỳ chọn mặc định', () => {
    expect(defaultOptionIds(milkTea.optionGroups)).toEqual(['s-100']);
  });

  it('nhóm chọn một: thay lựa chọn, nhóm bắt buộc không bỏ được', () => {
    expect(toggleOption(sugar, ['s-100', 't-pearl'], 's-50')).toEqual(['t-pearl', 's-50']);
    expect(toggleOption(sugar, ['s-100'], 's-100')).toEqual(['s-100']);
    const optional = { ...sugar, minSelect: 0 };
    expect(toggleOption(optional, ['s-100'], 's-100')).toEqual([]);
  });

  it('nhóm chọn nhiều: không vượt tối đa', () => {
    let selected = toggleOption(topping, [], 't-pearl');
    selected = toggleOption(topping, selected, 't-jelly');
    expect(selected).toEqual(['t-pearl', 't-jelly']);
    expect(toggleOption(topping, selected, 't-cream')).toBe(selected);
    expect(toggleOption(topping, selected, 't-pearl')).toEqual(['t-jelly']);
  });

  it('kiểm min / max', () => {
    expect(optionErrors(milkTea.optionGroups, ['s-100'])).toEqual([]);
    expect(optionErrors(milkTea.optionGroups, [])).toEqual(['Nhóm "Đường" cần chọn đúng 1 tuỳ chọn.']);
    expect(optionErrors([topping], ['t-pearl', 't-jelly', 't-cream'])).toEqual([
      'Nhóm "Topping" cần chọn từ 0 đến 2 tuỳ chọn.',
    ]);
    // Nhóm không còn tuỳ chọn: không bắt buộc.
    expect(optionErrors([{ ...sugar, options: [] }], [])).toEqual([]);
  });

  it('tính tạm giá', () => {
    expect(estimateLine(milkTea, 'v-l', ['s-100', 't-pearl', 't-jelly'], 2)).toBe(94000);
    expect(estimateLine(milkTea, null, [], 1)).toBe(0);
  });

  it('món thêm nhanh: một size, không tuỳ chọn', () => {
    expect(isQuickAdd(milkTea)).toBe(false);
    expect(isQuickAdd({ ...milkTea, variants: [milkTea.variants[0]], optionGroups: [] })).toBe(true);
  });

  it('hiện tiền', () => {
    expect(formatMoney(35000)).toBe('35.000 đ');
  });
});

describe('Thực đơn và bàn', () => {
  const categories: MenuCategoryView[] = [
    { id: 'c1', name: 'Trà', items: [milkTea, { ...milkTea, id: 'i-peach', name: 'Trà đào' }] },
    { id: 'c2', name: 'Bánh', items: [{ ...milkTea, id: 'i-cake', name: 'Bánh flan' }] },
  ];

  it('lọc không dấu, bỏ danh mục rỗng', () => {
    expect(filterMenu(categories, null, 'tra dao').map((c) => c.items.map((i) => i.id))).toEqual([
      ['i-peach'],
    ]);
    expect(filterMenu(categories, 'c2', '').map((c) => c.id)).toEqual(['c2']);
    expect(filterMenu(categories, null, '').length).toBe(2);
  });

  it('gom bàn theo khu vực', () => {
    const areas: Area[] = [
      { id: 'a2', name: 'Lầu 1', sortOrder: 2, active: true },
      { id: 'a1', name: 'Tầng trệt', sortOrder: 1, active: true },
      { id: 'a3', name: 'Sân', sortOrder: 3, active: false },
    ];
    const table = (id: string, areaId: string | null, active = true, sortOrder = 0): DiningTable => ({
      id,
      areaId,
      name: id,
      seats: null,
      sortOrder,
      active,
    });
    const groups = groupTables(areas, [
      table('t2', 'a1', true, 2),
      table('t1', 'a1', true, 1),
      table('t3', 'a3'),
      table('t4', null),
      table('t5', 'a2', false),
    ]);
    expect(groups.map((g) => [g.name, g.tables.map((t) => t.id)])).toEqual([
      ['Tầng trệt', ['t1', 't2']],
      ['Khác', ['t3', 't4']],
    ]);
  });
});

describe('Đơn', () => {
  const line = (status: OrderLine['status'], quantity = 1): OrderLine =>
    ({ id: status, status, quantity }) as OrderLine;
  const order = (lines: OrderLine[], tableId: string | null = null) =>
    ({ id: 'o1', tableId, lines }) as Order;

  it('món đã gửi, số món', () => {
    expect(hasSentLines(order([line('new')]))).toBe(false);
    expect(hasSentLines(order([line('new'), line('done')]))).toBe(true);
    expect(activeQuantity(order([line('new', 2), line('void', 3), line('sent')]))).toBe(3);
  });

  it('đơn theo bàn', () => {
    const map = ordersByTable([order([], 't1'), { ...order([]), id: 'o2' }]);
    expect(map.get('t1')?.id).toBe('o1');
    expect(map.size).toBe(1);
  });

  it('kiểm và tính tạm giảm giá', () => {
    expect(discountError('percent', 0)).not.toBeNull();
    expect(discountError('percent', 101)).not.toBeNull();
    expect(discountError('percent', 10.5)).not.toBeNull();
    expect(discountError('percent', 10)).toBeNull();
    expect(discountError('amount', null)).not.toBeNull();
    expect(discountError('amount', 5000)).toBeNull();
    expect(estimateDiscount('percent', 15, 33333)).toBe(5000); // 4999,95 → 5000
    expect(estimateDiscount('amount', 50000, 30000)).toBe(30000);
  });

  it('phân loại lỗi API', () => {
    expect(isConflict({ status: 409, message: 'Đơn đã thay đổi' })).toBe(true);
    expect(isConflict({ status: 400, message: 'x' })).toBe(false);
    expect(isNetworkError('Network Error')).toBe(true);
    expect(isNetworkError({ status: 504, message: '' })).toBe(true);
    expect(isNetworkError({ status: 403, message: '' })).toBe(false);
  });
});
