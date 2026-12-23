import { it, expect, describe } from 'vitest';

import type { EmployeePayRate, EmployeeAllowance } from 'src/types/api';

import {
  rowBefore,
  filterPeople,
  missingRates,
  resumesAfter,
  advanceError,
  formatPayRate,
  advanceTotals,
  effectiveRows,
  effectiveState,
  formatAllowance,
  groupAllowances,
  isPayrollLocked,
  parseMultiplier,
  canStopAllowance,
  formatMultiplier,
  defaultAdvanceDate,
} from '../utils';

const TODAY = '2026-12-23';

const allowance = (over: Partial<EmployeeAllowance>): EmployeeAllowance => ({
  id: 'a1',
  userId: 'u1',
  allowanceTypeId: 'lunch',
  typeName: 'Ăn trưa',
  basis: 'per_workday',
  typeActive: true,
  amount: 30_000,
  effectiveFrom: '2026-12-01',
  createdBy: 'o',
  createdByName: 'Chủ',
  createdAt: '2026-12-01T00:00:00Z',
  ...over,
});

const person = (over: Partial<EmployeePayRate>): EmployeePayRate => ({
  userId: 'u1',
  userName: 'Trần Thị Đào',
  role: 'Staff',
  disabledAt: null,
  current: null,
  next: null,
  ...over,
});

const RATE = {
  id: 'r',
  kind: 'hourly' as const,
  amount: 25_000,
  effectiveFrom: '2026-12-01',
};

describe('Định dạng', () => {
  it('mức lương và phụ cấp kèm đơn vị', () => {
    expect(formatPayRate({ kind: 'hourly', amount: 25_000 })).toBe('25.000 đ / giờ');
    expect(formatPayRate({ kind: 'monthly', amount: 7_800_000 })).toBe('7.800.000 đ / tháng');
    expect(formatAllowance({ basis: 'per_workday', amount: 30_000 })).toBe(
      '30.000 đ / ngày đi làm'
    );
    expect(formatAllowance({ basis: 'monthly', amount: 0 })).toBe('Dừng (0 đ)');
  });
});

describe('Dòng có ngày hiệu lực', () => {
  const rows = [
    { id: 'far', effectiveFrom: '2027-03-01' },
    { id: 'old', effectiveFrom: '2026-01-01' },
    { id: 'near', effectiveFrom: '2027-01-01' },
    { id: 'now', effectiveFrom: TODAY },
  ];

  it('mức áp dụng ngay từ ngày hiệu lực; sắp tới lấy ngày gần nhất', () => {
    const { current, next } = effectiveRows(rows, TODAY);
    expect(current?.id).toBe('now');
    expect(next?.id).toBe('near');
    expect(effectiveRows(rows, '2025-12-31')).toEqual({ current: null, next: rows[1] });
    expect(effectiveRows([], TODAY)).toEqual({ current: null, next: null });
  });

  it('trạng thái từng dòng', () => {
    expect(rows.map((r) => effectiveState(r, 'now', TODAY))).toEqual([
      'next',
      'past',
      'next',
      'current',
    ]);
  });

  it('xoá một dòng thì dòng liền trước áp dụng', () => {
    expect(rowBefore(rows, rows[0])?.id).toBe('near');
    expect(rowBefore(rows, rows[3])?.id).toBe('old');
    expect(rowBefore(rows, rows[1])).toBeNull();
  });
});

describe('Phụ cấp của người', () => {
  it('gom theo loại, giữ thứ tự, lịch sử mới nhất trước', () => {
    const groups = groupAllowances(
      [
        allowance({ id: 'a1' }),
        allowance({ id: 'a2', effectiveFrom: '2027-01-01', amount: 35_000 }),
        allowance({ id: 'b1', allowanceTypeId: 'phone', typeName: 'Điện thoại', basis: 'monthly' }),
      ],
      TODAY
    );
    expect(groups.map((g) => g.typeName)).toEqual(['Ăn trưa', 'Điện thoại']);
    expect(groups[0].current?.id).toBe('a1');
    expect(groups[0].next?.id).toBe('a2');
    expect(groups[0].history.map((h) => h.id)).toEqual(['a2', 'a1']);
  });

  it('đã dừng thì không dừng nữa; mức sắp tới sau ngày dừng sẽ hưởng lại', () => {
    const [stopped] = groupAllowances(
      [allowance({ id: 'a1' }), allowance({ id: 'a2', effectiveFrom: '2026-12-10', amount: 0 })],
      TODAY
    );
    expect(canStopAllowance(stopped)).toBe(false);

    const [upcoming] = groupAllowances(
      [allowance({ id: 'a1' }), allowance({ id: 'a2', effectiveFrom: '2027-01-01' })],
      TODAY
    );
    expect(canStopAllowance(upcoming)).toBe(true);
    expect(resumesAfter(upcoming, TODAY)?.id).toBe('a2');
    expect(resumesAfter(upcoming, '2027-01-01')).toBeNull();
  });
});

describe('Danh sách người', () => {
  const people = [
    person({ userId: 'owner', userName: 'Chủ', role: 'Owner' }),
    person({ userId: 'dao' }),
    person({ userId: 'an', userName: 'An', current: RATE }),
    person({ userId: 'next', userName: 'Bình', next: { ...RATE, effectiveFrom: '2027-01-01' } }),
    person({ userId: 'gone', userName: 'Cũ', disabledAt: '2026-11-01T00:00:00Z' }),
  ];
  const ids = (list: EmployeePayRate[]) => list.map((p) => p.userId);

  it('nhắc người chưa có mức đang áp dụng, bỏ Chủ quán và người đã khoá', () => {
    expect(ids(missingRates(people))).toEqual(['dao', 'next']);
  });

  it('lọc theo tên không dấu, chưa có mức, người đã khoá', () => {
    const base = { query: '', missingOnly: false, showDisabled: false };
    expect(ids(filterPeople(people, base))).toEqual(['owner', 'dao', 'an', 'next']);
    expect(ids(filterPeople(people, { ...base, query: 'dao' }))).toEqual(['dao']);
    expect(ids(filterPeople(people, { ...base, missingOnly: true, showDisabled: true }))).toEqual([
      'owner',
      'dao',
      'next',
      'gone',
    ]);
  });
});

describe('Ứng lương', () => {
  it('tổng không gồm khoản đã huỷ', () => {
    expect(
      advanceTotals([
        { amount: 1_000_000, voidedAt: null },
        { amount: 500_000, voidedAt: '2026-12-20T00:00:00Z' },
        { amount: 200_000, voidedAt: null },
      ])
    ).toEqual({ count: 2, total: 1_200_000 });
    expect(advanceTotals([])).toEqual({ count: 0, total: 0 });
  });

  it('ngày gợi ý và kiểm form', () => {
    expect(defaultAdvanceDate('2026-12', TODAY)).toBe(TODAY);
    expect(defaultAdvanceDate('2026-11', TODAY)).toBe('');
    const ok = { userId: 'u1', advancedOn: TODAY, amount: 1, note: '' };
    expect(advanceError(ok, TODAY)).toBeNull();
    expect(advanceError({ ...ok, userId: '' }, TODAY)).toBe('Chọn nhân viên.');
    expect(advanceError({ ...ok, advancedOn: '' }, TODAY)).toBe('Chọn ngày ứng.');
    expect(advanceError({ ...ok, advancedOn: '2026-12-24' }, TODAY)).toBe(
      'Ngày ứng không được ở tương lai.'
    );
    expect(advanceError({ ...ok, amount: 0 }, TODAY)).toBe('Nhập số tiền.');
    expect(advanceError({ ...ok, amount: null }, TODAY)).toBe('Nhập số tiền.');
  });
});

describe('Cài đặt và lỗi', () => {
  it('hệ số làm thêm 1–5, tối đa 2 chữ số thập phân', () => {
    expect(parseMultiplier('1,5')).toBe(1.5);
    expect(parseMultiplier(' 1.25 ')).toBe(1.25);
    expect(parseMultiplier('5')).toBe(5);
    ['0,9', '5,01', '1,555', '', '1,', 'a', '10'].forEach((t) =>
      expect(parseMultiplier(t)).toBeNull()
    );
    expect(formatMultiplier(1.5)).toBe('1,5');
    expect(formatMultiplier(1)).toBe('1');
  });

  it('nhận ra lỗi tháng đã chốt', () => {
    expect(isPayrollLocked({ status: 409, message: 'x', code: 'payroll_locked' })).toBe(true);
    expect(isPayrollLocked({ status: 409, message: 'x' })).toBe(false);
    expect(isPayrollLocked('lỗi mạng')).toBe(false);
    expect(isPayrollLocked(null)).toBe(false);
  });
});
