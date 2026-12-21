import { it, expect, describe } from 'vitest';

import type { Recipes, Supplier, Ingredient } from 'src/types/api';

import {
  unitLabel,
  filterRecipes,
  validateUnits,
  recipeSummary,
  formatQuantity,
  filterSuppliers,
  parseWholeNumber,
  filterIngredients,
  countMissingRecipes,
  validateRecipeLines,
} from '../utils';

const ing = (id: string, name: string, active = true): Ingredient => ({
  id,
  name,
  baseUnit: 'g',
  sortOrder: 0,
  active,
  units: [],
});

describe('Hiển thị số lượng', () => {
  it('đổi kg / l khi lớn', () => {
    expect(formatQuantity(999, 'g')).toBe('999 g');
    expect(formatQuantity(1000, 'g')).toBe('1 kg');
    expect(formatQuantity(1500, 'g')).toBe('1,5 kg');
    expect(formatQuantity(1234567, 'g')).toBe('1.234,567 kg');
    expect(formatQuantity(250, 'ml')).toBe('250 ml');
    expect(formatQuantity(2500, 'ml')).toBe('2,5 l');
    expect(formatQuantity(-1500, 'g')).toBe('-1,5 kg');
  });

  it('cái không đổi', () => {
    expect(formatQuantity(3, 'pcs')).toBe('3 cái');
    expect(formatQuantity(1200, 'pcs')).toBe('1.200 cái');
  });

  it('nhãn đơn vị nhập', () => {
    expect(unitLabel({ name: 'bao', factor: 25000 }, 'g')).toBe('bao = 25 kg');
    expect(unitLabel({ name: 'thùng', factor: 24 }, 'pcs')).toBe('thùng = 24 cái');
  });

  it('tóm tắt công thức', () => {
    expect(
      recipeSummary([
        { ingredientName: 'Cà phê', quantity: 20, baseUnit: 'g' },
        { ingredientName: 'Sữa', quantity: 1500, baseUnit: 'ml' },
      ])
    ).toBe('Cà phê 20 g · Sữa 1,5 l');
    expect(recipeSummary([])).toBe('');
  });
});

describe('Đọc số người gõ', () => {
  it('số nguyên trong khoảng', () => {
    expect(parseWholeNumber(' 1.500 ', 1, 10_000)).toBe(1500);
    expect(parseWholeNumber('1,500', 1, 10_000)).toBe(1500);
    expect(parseWholeNumber('0', 1, 10)).toBeNull();
    expect(parseWholeNumber('0', 0, 10)).toBe(0);
    expect(parseWholeNumber('11', 1, 10)).toBeNull();
    expect(parseWholeNumber('', 0, 10)).toBeNull();
    expect(parseWholeNumber('-3', 0, 10)).toBeNull();
    expect(parseWholeNumber('2a', 0, 10)).toBeNull();
  });
});

describe('Kiểm form', () => {
  it('đơn vị nhập', () => {
    expect(validateUnits([])).toBeNull();
    expect(validateUnits([{ name: 'bao', factor: 25000 }])).toBeNull();
    expect(validateUnits([{ name: ' ', factor: 2 }])).toMatch(/trống/);
    expect(validateUnits([{ name: 'bao', factor: 1 }])).toMatch(/Hệ số/);
    expect(validateUnits([{ name: 'bao', factor: null }])).toMatch(/Hệ số/);
    expect(
      validateUnits([
        { name: 'Bao', factor: 2 },
        { name: 'bao ', factor: 3 },
      ])
    ).toMatch(/trùng/);
    expect(validateUnits([{ name: 'x'.repeat(31), factor: 2 }])).toMatch(/30/);
    expect(
      validateUnits(Array.from({ length: 21 }, (_, i) => ({ name: `u${i}`, factor: 2 })))
    ).toMatch(/20/);
  });

  it('công thức', () => {
    const list = [ing('a', 'Cà phê'), ing('b', 'Đường', false)];
    expect(validateRecipeLines([], list)).toBeNull();
    expect(validateRecipeLines([{ ingredientId: 'a', quantity: 20 }], list)).toBeNull();
    expect(validateRecipeLines([{ ingredientId: null, quantity: 20 }], list)).toMatch(/Chọn/);
    expect(validateRecipeLines([{ ingredientId: 'a', quantity: null }], list)).toMatch(/Lượng/);
    expect(validateRecipeLines([{ ingredientId: 'b', quantity: 5 }], list)).toMatch(/ngừng/);
    expect(
      validateRecipeLines(
        [
          { ingredientId: 'a', quantity: 1 },
          { ingredientId: 'a', quantity: 2 },
        ],
        list
      )
    ).toMatch(/lặp/);
  });
});

describe('Lọc', () => {
  it('nguyên liệu', () => {
    const list = [ing('a', 'Cà phê hạt'), ing('b', 'Đường', false)];
    expect(filterIngredients(list, { query: '', showInactive: false }).map((i) => i.id)).toEqual([
      'a',
    ]);
    expect(
      filterIngredients(list, { query: 'duong', showInactive: true }).map((i) => i.id)
    ).toEqual(['b']);
    expect(filterIngredients(list, { query: 'ca phe', showInactive: false })).toHaveLength(1);
  });

  it('nhà cung cấp theo tên hoặc SĐT', () => {
    const list: Supplier[] = [
      { id: '1', name: 'Đại lý Sữa', phone: '0901', note: null, active: true },
      { id: '2', name: 'Chợ', phone: null, note: null, active: false },
    ];
    expect(filterSuppliers(list, { query: '0901', showInactive: false })).toHaveLength(1);
    expect(filterSuppliers(list, { query: 'dai ly', showInactive: false })).toHaveLength(1);
    expect(filterSuppliers(list, { query: '', showInactive: false })).toHaveLength(1);
    expect(filterSuppliers(list, { query: '', showInactive: true })).toHaveLength(2);
  });

  const target = (id: string, name: string, hasRecipe: boolean, active = true) => ({
    id,
    name,
    active,
    hasRecipe,
    lines: [],
  });
  const recipes: Recipes = {
    items: [
      {
        id: 'i1',
        categoryId: 'c',
        name: 'Cà phê sữa',
        active: true,
        variants: [
          target('v1', 'S', true),
          target('v2', 'L', false),
          target('v3', 'XL', false, false),
        ],
      },
      {
        id: 'i2',
        categoryId: 'c',
        name: 'Trà đào',
        active: false,
        variants: [target('v4', 'M', false)],
      },
    ],
    optionGroups: [
      { id: 'g1', name: 'Topping', active: true, options: [target('o1', 'Trân châu', false)] },
    ],
  };

  it('công thức: chưa có, đã ngừng, tìm kiếm', () => {
    const base = { query: '', missingOnly: false, showInactive: false };
    let r = filterRecipes(recipes, base);
    expect(r.items.map((i) => i.id)).toEqual(['i1']);
    expect(r.items[0].variants.map((v) => v.id)).toEqual(['v1', 'v2']);

    r = filterRecipes(recipes, { ...base, missingOnly: true });
    expect(r.items[0].variants.map((v) => v.id)).toEqual(['v2']);
    expect(r.optionGroups[0].options.map((o) => o.id)).toEqual(['o1']);

    r = filterRecipes(recipes, { ...base, showInactive: true });
    expect(r.items.map((i) => i.id)).toEqual(['i1', 'i2']);
    expect(r.items[0].variants).toHaveLength(3);

    // Tìm theo tên món giữ mọi size; theo tên tuỳ chọn chỉ giữ tuỳ chọn đó.
    r = filterRecipes(recipes, { ...base, query: 'ca phe' });
    expect(r.items[0].variants).toHaveLength(2);
    expect(r.optionGroups).toHaveLength(0);
    r = filterRecipes(recipes, { ...base, query: 'tran chau' });
    expect(r.items).toHaveLength(0);
    expect(r.optionGroups[0].options).toHaveLength(1);
  });

  it('đếm chưa có công thức (chỉ đang bán)', () => {
    expect(countMissingRecipes(recipes)).toBe(2);
  });
});
