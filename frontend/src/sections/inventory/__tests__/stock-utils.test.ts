import { it, expect, describe } from 'vitest';

import type { StockRow, Ingredient, StockDocLine } from 'src/types/api';

import {
  emptyLine,
  unitPrice,
  formatCost,
  parseMoney,
  toDocInput,
  formatDelta,
  filterStock,
  totalAmount,
  toLineInput,
  draftFromLine,
  creatableKinds,
  docPermissions,
  type LineDraft,
  countDifference,
  docIdFromSearch,
  totalStockValue,
  validateDocLines,
  type HeaderDraft,
  validateDocHeader,
} from '../stock-utils';

const ing = (id: string, name: string, extra: Partial<Ingredient> = {}): Ingredient => ({
  id,
  name,
  baseUnit: 'g',
  sortOrder: 0,
  active: true,
  units: [],
  ...extra,
});

const row = (name: string, extra: Partial<StockRow> = {}): StockRow => ({
  ingredientId: name,
  name,
  baseUnit: 'g',
  active: true,
  quantity: 100,
  minQuantity: null,
  belowMin: false,
  value: 1000,
  avgCostPerK: 10000,
  ...extra,
});

const line = (extra: Partial<LineDraft>): LineDraft => ({
  ...emptyLine('receipt'),
  ingredientId: 'a',
  ...extra,
});

const header: HeaderDraft = {
  toShopId: null,
  supplierId: null,
  supplierInvoiceNo: '',
  supplierInvoiceDate: '',
  note: '',
};

describe('Định dạng tiền / giá vốn', () => {
  it('giá vốn theo kg / l / cái', () => {
    expect(formatCost(120000, 'g')).toBe('120.000 đ/kg');
    expect(formatCost(30000, 'ml')).toBe('30.000 đ/l');
    expect(formatCost(2500500, 'pcs')).toBe('2.501 đ/cái');
  });
  it('đọc tiền người gõ', () => {
    expect(parseMoney('450.000 đ')).toBe(450000);
    expect(parseMoney('0')).toBe(0);
    expect(parseMoney('-5')).toBeNull();
    expect(parseMoney('')).toBeNull();
    expect(parseMoney('2000', 1000)).toBeNull();
  });
  it('biến động có dấu', () => {
    expect(formatDelta(1500, 'g')).toBe('+1,5 kg');
    expect(formatDelta(-200, 'ml')).toBe('−200 ml');
    expect(formatDelta(0, 'pcs')).toBe('0 cái');
  });
  it('đơn giá tự tính', () => {
    expect(unitPrice(900000, 2)).toBe(450000);
    expect(unitPrice(1000, 3)).toBe(333);
    expect(unitPrice(null, 2)).toBeNull();
    expect(unitPrice(1000, null)).toBeNull();
    expect(totalAmount([{ amount: 100 }, { amount: null }, { amount: 50 }])).toBe(150);
  });
});

describe('Lọc tồn', () => {
  const rows = [
    row('Cà phê'),
    row('Sữa', { belowMin: true, minQuantity: 500 }),
    row('Đường', { quantity: -20 }),
    row('Trà cũ', { active: false, quantity: 0 }),
    row('Bột cũ', { active: false, quantity: 5 }),
  ];
  it('dòng cảnh báo lên đầu, ẩn ngừng dùng hết tồn', () => {
    expect(
      filterStock(rows, { query: '', belowMinOnly: false, showInactive: false }).map((r) => r.name)
    ).toEqual(['Sữa', 'Đường', 'Cà phê', 'Bột cũ']);
  });
  it('chỉ dưới mức / âm, tìm không dấu, hiện ngừng', () => {
    expect(
      filterStock(rows, { query: '', belowMinOnly: true, showInactive: false }).map((r) => r.name)
    ).toEqual(['Sữa', 'Đường']);
    expect(
      filterStock(rows, { query: 'duong', belowMinOnly: false, showInactive: false }).map(
        (r) => r.name
      )
    ).toEqual(['Đường']);
    expect(filterStock(rows, { query: '', belowMinOnly: false, showInactive: true })).toHaveLength(
      5
    );
  });
  it('tổng giá trị bỏ null', () => {
    expect(totalStockValue([row('a'), row('b', { value: null }), row('c', { value: -200 })])).toBe(
      800
    );
  });
});

describe('Quyền giao diện', () => {
  const doc = { shopId: 's1', status: 'draft' as const, createdBy: 'u-staff' };
  it('loại phiếu được tạo', () => {
    expect(creatableKinds('Staff')).toEqual(['count', 'waste']);
    expect(creatableKinds('Manager')).toHaveLength(4);
  });
  it('nhân viên sửa nháp của mình, không hoàn tất / huỷ', () => {
    expect(docPermissions(doc, { id: 'u-staff', role: 'Staff' }, ['s1'])).toEqual({
      canEdit: true,
      canComplete: false,
      canCancel: false,
    });
    expect(docPermissions(doc, { id: 'other', role: 'Staff' }, ['s1']).canEdit).toBe(false);
  });
  it('quản lý chỉ ở quán phiếu', () => {
    expect(docPermissions(doc, { id: 'm', role: 'Manager' }, ['s1'])).toEqual({
      canEdit: true,
      canComplete: true,
      canCancel: false,
    });
    expect(docPermissions(doc, { id: 'm', role: 'Manager' }, ['s2'])).toEqual({
      canEdit: false,
      canComplete: false,
      canCancel: false,
    });
    expect(
      docPermissions({ ...doc, status: 'done' }, { id: 'm', role: 'Owner' }, ['s1']).canCancel
    ).toBe(true);
    expect(
      docPermissions({ ...doc, status: 'cancelled' }, { id: 'm', role: 'Owner' }, ['s1'])
    ).toEqual({ canEdit: false, canComplete: false, canCancel: false });
  });
});

describe('Dòng phiếu', () => {
  const saved: StockDocLine = {
    id: 'l1',
    ingredientId: 'a',
    ingredientName: 'Cà phê',
    baseUnit: 'g',
    unitName: 'bao',
    unitFactor: 25000,
    inputQuantity: 2,
    quantity: 50000,
    amount: 900000,
    counted: null,
    expected: null,
    reason: null,
    note: null,
    value: null,
  };
  const ings = [ing('a', 'Cà phê', { units: [{ id: 'u1', name: 'bao', factor: 25000 }] })];

  it('tìm lại đơn vị theo tên + hệ số', () => {
    const d = draftFromLine(saved, ings);
    expect(d).toMatchObject({ unitId: 'u1', inputQuantity: 2, amount: 900000, missingUnit: false });
  });
  it('đơn vị đã đổi → chọn lại', () => {
    const d = draftFromLine({ ...saved, unitFactor: 20000 }, ings);
    expect(d).toMatchObject({ unitId: null, inputQuantity: null, missingUnit: true });
    expect(draftFromLine({ ...saved, unitName: null, unitFactor: 1 }, ings).unitId).toBeNull();
  });
  it('chỉ gửi trường thuộc loại phiếu', () => {
    const d = line({ unitId: 'u1', inputQuantity: 2, amount: 5, counted: 9, note: ' x ' });
    expect(toLineInput('receipt', d)).toEqual({
      ingredientId: 'a',
      unitId: 'u1',
      inputQuantity: 2,
      amount: 5,
    });
    expect(toLineInput('transfer', d)).toEqual({
      ingredientId: 'a',
      unitId: 'u1',
      inputQuantity: 2,
    });
    expect(toLineInput('count', d)).toEqual({ ingredientId: 'a', counted: 9, note: 'x' });
    expect(toLineInput('waste', { ...d, reason: 'other' })).toEqual({
      ingredientId: 'a',
      unitId: 'u1',
      inputQuantity: 2,
      reason: 'other',
      note: 'x',
    });
  });
  it('đầu phiếu theo loại', () => {
    const h = { ...header, toShopId: 's2', supplierId: 'n', supplierInvoiceNo: ' HD1 ' };
    expect(toDocInput('receipt', h, [])).toMatchObject({
      toShopId: null,
      supplierId: 'n',
      supplierInvoiceNo: 'HD1',
      supplierInvoiceDate: null,
    });
    expect(toDocInput('transfer', h, [])).toMatchObject({
      toShopId: 's2',
      supplierId: null,
      supplierInvoiceNo: null,
    });
  });
});

describe('Kiểm form phiếu', () => {
  const ings = [
    ing('a', 'Cà phê', { units: [{ id: 'u1', name: 'bao', factor: 25000 }] }),
    ing('b', 'Trà', { active: false }),
  ];
  it('đầu phiếu', () => {
    expect(validateDocHeader('transfer', header, 's1')).toBe('Chọn quán nhận.');
    expect(validateDocHeader('transfer', { ...header, toShopId: 's1' }, 's1')).toMatch(/khác/);
    expect(validateDocHeader('transfer', { ...header, toShopId: 's2' }, 's1')).toBeNull();
    expect(
      validateDocHeader('receipt', { ...header, supplierInvoiceNo: 'x'.repeat(51) }, 's1')
    ).toMatch(/50/);
  });
  it('nháp rỗng lưu được, hoàn tất thì không', () => {
    expect(validateDocLines('receipt', [], ings)).toBeNull();
    expect(validateDocLines('receipt', [], ings, { forComplete: true })).toMatch(/chưa có dòng/);
  });
  it('nhập kho', () => {
    expect(validateDocLines('receipt', [line({ ingredientId: null })], ings)).toMatch(/Chọn/);
    expect(validateDocLines('receipt', [line({ inputQuantity: 2 })], ings)).toMatch(/thành tiền/);
    expect(validateDocLines('receipt', [line({ inputQuantity: 2, amount: 0 })], ings)).toBeNull();
    expect(
      validateDocLines(
        'receipt',
        [line({ inputQuantity: 2, amount: 1 }), line({ inputQuantity: 1, amount: 1 })],
        ings
      )
    ).toMatch(/lặp/);
    expect(
      validateDocLines(
        'receipt',
        [line({ unitId: 'u1', inputQuantity: 1_000_000_000, amount: 1 })],
        ings
      )
    ).toMatch(/quá lớn/);
    expect(
      validateDocLines('receipt', [line({ ingredientId: 'b', inputQuantity: 1, amount: 1 })], ings)
    ).toMatch(/ngừng/);
  });
  it('huỷ: lý do khác cần ghi chú', () => {
    const w = (extra: Partial<LineDraft>) => ({
      ...emptyLine('waste'),
      ingredientId: 'a',
      inputQuantity: 1,
      ...extra,
    });
    expect(validateDocLines('waste', [w({})], ings)).toBeNull();
    expect(validateDocLines('waste', [w({ reason: 'other' })], ings)).toMatch(/ghi chú/);
    expect(validateDocLines('waste', [w({ reason: 'other', note: 'rơi' })], ings)).toBeNull();
    expect(validateDocLines('waste', [w({ reason: null })], ings)).toMatch(/lý do/);
  });
  it('kiểm: số đếm 0 được, thiếu thì lỗi', () => {
    expect(validateDocLines('count', [line({ counted: 0 })], ings)).toBeNull();
    expect(validateDocLines('count', [line({})], ings)).toMatch(/số đếm/);
  });
});

describe('Khác', () => {
  it('chênh lệch kiểm kho', () => {
    expect(countDifference({ counted: 80, expected: 100 })).toBe(-20);
    expect(countDifference({ counted: 80, expected: null })).toBeNull();
  });
  it('đọc ?doc=', () => {
    const id = '0190a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b';
    expect(docIdFromSearch(`?doc=${id}`)).toBe(id);
    expect(docIdFromSearch('?doc=abc')).toBeNull();
    expect(docIdFromSearch('')).toBeNull();
  });
});
