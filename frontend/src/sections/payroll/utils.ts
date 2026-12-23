import {
  type PayKind,
  type ApiError,
  type SalaryAdvance,
  type AllowanceBasis,
  type EmployeePayRate,
  type EmployeeAllowance,
} from 'src/types/api';

import { formatMoney } from '../reports/utils';
import { normalizeSearch } from '../menu/utils';

// ----------------------------------------------------------------------
// Hàm thuần cho các màn Lương (có test). Kiểm ở đây chỉ để báo sớm; backend vẫn kiểm lại.

/** Một khoản tiền lương tối đa (đồng), khớp backend. */
export const MAX_PAY_AMOUNT = 1_000_000_000;
/** Mức phạt tối đa mỗi lần (đồng), khớp backend. */
export const MAX_PENALTY = 100_000_000;
/** Ghi chú, lý do huỷ. */
export const PAY_TEXT_MAX = 200;

const PAY_UNITS: Record<PayKind, string> = { hourly: 'giờ', monthly: 'tháng' };
const BASIS_UNITS: Record<AllowanceBasis, string> = {
  monthly: 'tháng',
  per_workday: 'ngày đi làm',
};

/** "25.000 đ / giờ" */
export function formatPayRate(rate: { kind: PayKind; amount: number }) {
  return `${formatMoney(rate.amount)} / ${PAY_UNITS[rate.kind]}`;
}

/** "30.000 đ / ngày đi làm"; 0 = đã dừng. */
export function formatAllowance(row: { basis: AllowanceBasis; amount: number }) {
  return row.amount ? `${formatMoney(row.amount)} / ${BASIS_UNITS[row.basis]}` : 'Dừng (0 đ)';
}

// ----------------------------------------------------------------------
// Dữ liệu có ngày hiệu lực: dòng của một ngày = dòng có `effectiveFrom` lớn nhất không quá ngày đó.

type Dated = { id: string; effectiveFrom: string };

export type EffectiveState = 'current' | 'next' | 'past';

/** Dòng đang áp dụng ngày `today`, dòng sắp áp dụng gần nhất; không cần danh sách đã sắp sẵn. */
export function effectiveRows<T extends Dated>(rows: T[], today: string) {
  let current: T | null = null;
  let next: T | null = null;
  rows.forEach((r) => {
    if (r.effectiveFrom <= today) {
      if (!current || r.effectiveFrom > current.effectiveFrom) current = r;
    } else if (!next || r.effectiveFrom < next.effectiveFrom) next = r;
  });
  return { current: current as T | null, next: next as T | null };
}

export function effectiveState(row: Dated, currentId: string | null, today: string) {
  if (row.id === currentId) return 'current';
  return row.effectiveFrom > today ? 'next' : 'past';
}

/** Dòng áp dụng thay cho `row` nếu xoá `row`: dòng liền trước; `null` = không còn gì. */
export function rowBefore<T extends Dated>(rows: T[], row: Dated): T | null {
  return rows
    .filter((r) => r.effectiveFrom < row.effectiveFrom)
    .reduce<T | null>(
      (best, r) => (!best || r.effectiveFrom > best.effectiveFrom ? r : best),
      null
    );
}

export type AllowanceGroup = {
  typeId: string;
  typeName: string;
  basis: AllowanceBasis;
  typeActive: boolean;
  current: EmployeeAllowance | null;
  next: EmployeeAllowance | null;
  /** Mới nhất trước. */
  history: EmployeeAllowance[];
};

/** Gom lịch sử phụ cấp của một người theo loại, giữ thứ tự loại backend trả về. */
export function groupAllowances(rows: EmployeeAllowance[], today: string): AllowanceGroup[] {
  const byType = new Map<string, EmployeeAllowance[]>();
  rows.forEach((r) => {
    byType.set(r.allowanceTypeId, [...(byType.get(r.allowanceTypeId) ?? []), r]);
  });
  return [...byType.values()].map((list) => ({
    typeId: list[0].allowanceTypeId,
    typeName: list[0].typeName,
    basis: list[0].basis,
    typeActive: list[0].typeActive,
    ...effectiveRows(list, today),
    history: [...list].sort((a, b) => b.effectiveFrom.localeCompare(a.effectiveFrom)),
  }));
}

/** Còn gì để dừng: đang hưởng, hoặc sắp hưởng. */
export const canStopAllowance = (g: AllowanceGroup) => !!g.current?.amount || !!g.next?.amount;

/** Mức có tiền bắt đầu sau ngày dừng `from`: người này sẽ hưởng lại từ ngày đó. */
export function resumesAfter(g: AllowanceGroup, from: string): EmployeeAllowance | null {
  return effectiveRows(
    g.history.filter((r) => r.amount > 0),
    from
  ).next;
}

// ----------------------------------------------------------------------
// Danh sách người.

export type PeopleFilter = { query: string; missingOnly: boolean; showDisabled: boolean };

export function filterPeople(people: EmployeePayRate[], filter: PeopleFilter) {
  const q = normalizeSearch(filter.query);
  return people.filter(
    (p) =>
      (filter.showDisabled || !p.disabledAt) &&
      (!filter.missingOnly || !p.current) &&
      (!q || normalizeSearch(p.userName).includes(q))
  );
}

/** Người cần nhắc nhập mức: chưa có mức đang áp dụng, còn làm. Chủ quán thường không tự trả lương nên không nhắc. */
export function missingRates(people: EmployeePayRate[]) {
  return people.filter((p) => !p.current && !p.disabledAt && p.role !== 'Owner');
}

// ----------------------------------------------------------------------
// Ứng lương.

/** Tổng và số khoản chưa huỷ. */
export function advanceTotals(advances: Pick<SalaryAdvance, 'amount' | 'voidedAt'>[]) {
  const active = advances.filter((a) => !a.voidedAt);
  return { count: active.length, total: active.reduce((sum, a) => sum + a.amount, 0) };
}

/** Ngày ứng gợi ý cho tháng đang xem: tháng hiện tại → hôm nay, tháng khác → để trống cho người dùng chọn. */
export function defaultAdvanceDate(month: string, today: string) {
  return today.startsWith(month) ? today : '';
}

export type AdvanceForm = {
  userId: string;
  advancedOn: string;
  amount: number | null;
  note: string;
};

/** Điều kiện còn thiếu / sai đầu tiên, `null` khi gửi được. */
export function advanceError(form: AdvanceForm, today: string): string | null {
  if (!form.userId) return 'Chọn nhân viên.';
  if (!form.advancedOn) return 'Chọn ngày ứng.';
  if (form.advancedOn > today) return 'Ngày ứng không được ở tương lai.';
  if (!form.amount) return 'Nhập số tiền.';
  return null;
}

// ----------------------------------------------------------------------
// Cài đặt lương.

/** Hệ số làm thêm: 1–5, tối đa 2 chữ số thập phân, nhận cả dấu phẩy. `null` khi sai. */
export function parseMultiplier(text: string): number | null {
  const t = text.trim().replace(',', '.');
  if (!/^\d(\.\d{1,2})?$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= 5 ? n : null;
}

/** 1.5 → "1,5" */
export const formatMultiplier = (value: number) => String(value).replace('.', ',');

// ----------------------------------------------------------------------

/** Lỗi 409 `payroll_locked`: thông báo của backend đã nêu tháng nào đã chốt và cần mở lại kỳ. */
export function isPayrollLocked(error: unknown) {
  return (error as Partial<ApiError> | null)?.code === 'payroll_locked';
}
