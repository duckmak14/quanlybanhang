import { paths } from 'src/routes/paths';

import { ROLE_LABELS, PAID_METHOD_LABELS } from 'src/types/api';
import type {
  Payroll,
  Payslip,
  ApiError,
  PayslipLine,
  PayrollIssue,
  TimesheetRow,
  PayslipSummary,
  PayslipLineKind,
  PayrollIssueKind,
} from 'src/types/api';

import { sanitizePurpose, isValidBankAccount } from '../checkout/vietqr';
import { formatDay, formatMoney, csvDateTime, type CsvColumn } from '../reports/utils';
import { dateIn, timeIn, formatHM, addMonths, monthLabel, formatDayCount } from '../hr/work-utils';

// ----------------------------------------------------------------------
// Hàm thuần cho Bảng lương tháng và Phiếu lương của tôi (docs/plans/payroll.md mục 9.4, có test).

const MONTH_RE = /^\d{4}-(0[1-9]|1[0-2])$/;

/** Tháng `yyyy-mm` trên URL; thiếu, sai dạng hoặc sau `max` → `max`. */
export function parseMonth(value: string | null, max: string): string {
  return value && MONTH_RE.test(value) && value <= max ? value : max;
}

/** Tháng nêu trong lỗi 409 `payroll_locked` ("Tháng 11/2026 đã chốt…"), để mở đúng kỳ cần mở lại. */
export function lockedMonthOf(error: unknown): string | null {
  const m = /(\d{2})\/(\d{4})/.exec((error as Partial<ApiError> | null)?.message ?? '');
  return m ? `${m[2]}-${m[1]}` : null;
}

export const monthlyPayrollHref = (month?: string | null) =>
  month ? `${paths.dashboard.payroll.monthly}?month=${month}` : paths.dashboard.payroll.monthly;

/** "04/01/2027 08:30" theo múi giờ cửa hàng. */
export const dateTimeIn = (iso: string, timezone: string | undefined) =>
  `${formatDay(dateIn(iso, timezone), true)} ${timeIn(iso, timezone)}`;

// ----------------------------------------------------------------------
// Tổng tháng, điều kiện khoá nút.

export function payrollTotals(payslips: PayslipSummary[]) {
  const sum = (f: (p: PayslipSummary) => number) => payslips.reduce((s, p) => s + f(p), 0);
  const paid = payslips.filter((p) => p.paidAt);
  return {
    count: payslips.length,
    workedMinutes: sum((p) => p.workedMinutes),
    gross: sum((p) => p.gross),
    deductions: sum((p) => p.deductions),
    advances: sum((p) => p.advances),
    carriedDebt: sum((p) => p.carriedDebt),
    net: sum((p) => p.net),
    paidCount: paid.length,
    paidNet: paid.reduce((s, p) => s + p.net, 0),
  };
}

type RunState = Pick<Payroll, 'month' | 'monthEnded' | 'nextMonthLocked'>;

const nextLockedText = (month: string, verb: string) => {
  const next = monthLabel(addMonths(month, 1));
  return `${next} đang chốt lương. Mở lại ${next.toLowerCase()} trước rồi mới ${verb} được tháng này.`;
};

/** Lý do chưa chốt được; `null` = chốt được. */
export function lockBlock(run: RunState): string | null {
  if (!run.monthEnded)
    return `${monthLabel(run.month)} chưa kết thúc: chốt được từ ngày ${formatDay(`${addMonths(run.month, 1)}-01`, true)}.`;
  if (run.nextMonthLocked) return nextLockedText(run.month, 'chốt');
  return null;
}

/** Lý do chưa mở lại được; `null` = mở lại được. */
export function reopenBlock(
  run: RunState & { payslips: Pick<PayslipSummary, 'paidAt'>[] }
): string | null {
  if (run.nextMonthLocked) return nextLockedText(run.month, 'mở lại');
  const paid = run.payslips.filter((p) => p.paidAt).length;
  if (paid) return `Đã trả lương cho ${paid} người. Bỏ đánh dấu đã trả trước khi mở lại.`;
  return null;
}

// ----------------------------------------------------------------------
// Vấn đề trước khi chốt.

/** Thứ tự hiện: ảnh hưởng số tiền nhiều nhất trước. */
export const ISSUE_INFO: Record<PayrollIssueKind, { title: string; hint: string; link: string }> = {
  previous_month_open: {
    title: 'Tháng trước chưa chốt lương',
    hint: 'Nợ ứng của tháng trước (nếu có) chưa trừ vào tháng này. Nên chốt tháng trước trước: đã chốt tháng này thì phải mở lại mới chốt được tháng trước.',
    link: 'Mở tháng trước',
  },
  no_rate: {
    title: 'Chưa có mức lương',
    hint: 'Ngày chưa có mức lương thì giờ công không ra tiền; phụ cấp, thưởng / phạt vẫn tính.',
    link: 'Nhập mức lương',
  },
  open_attendance: {
    title: 'Chưa chấm ra',
    hint: 'Lượt chưa có giờ ra đang tính 0 giờ công.',
    link: 'Sửa giờ ra',
  },
  unapproved_attendance: {
    title: 'Làm ngoài lịch chưa duyệt',
    hint: 'Lượt ngoài lịch chưa duyệt không tính công.',
    link: 'Xem lượt chấm',
  },
  pending_leave: {
    title: 'Đơn nghỉ đang chờ duyệt',
    hint: 'Đơn chưa duyệt chưa được tính là nghỉ phép hay nghỉ không lương.',
    link: 'Duyệt đơn',
  },
  missing_left_on: {
    title: 'Tài khoản đã khoá, hồ sơ chưa có ngày nghỉ việc',
    hint: 'Lương tháng và phụ cấp tháng đang tính tới hết tháng.',
    link: 'Nhập ngày nghỉ việc',
  },
  payslip_skipped: {
    title: 'Nghỉ việc trong tháng, không có phiếu lương',
    hint: 'Người này không có công trong tháng nên không có phiếu; số tiền bên cạnh sẽ không được trả. Kiểm lại chấm công và ngày nghỉ việc.',
    link: 'Xem hồ sơ',
  },
  carried_debt: {
    title: 'Ứng nhiều hơn lương',
    hint: 'Phần ứng chưa trừ hết sẽ chuyển thành nợ, trừ vào lương tháng sau.',
    link: 'Xem khoản ứng',
  },
};

/** Phần riêng của từng dòng: ai, ngày nào, quán nào, bao nhiêu. Rỗng với vấn đề của cả cửa hàng. */
export function issueText(issue: PayrollIssue): string {
  const date = issue.date ? formatDay(issue.date, true) : null;
  return [
    issue.userName,
    date && (issue.kind === 'pending_leave' ? `nghỉ từ ${date}` : `ngày ${date}`),
    issue.shopName,
    issue.amount !== null && formatMoney(issue.amount),
  ]
    .filter(Boolean)
    .join(' · ');
}

/** Màn để xử lý vấn đề, mở sẵn đúng tháng / ngày / quán. */
export function issueHref(issue: PayrollIssue, month: string): string {
  switch (issue.kind) {
    case 'previous_month_open':
      return monthlyPayrollHref(addMonths(month, -1));
    case 'open_attendance':
    case 'unapproved_attendance': {
      const params = new URLSearchParams({ tab: 'manage' });
      if (issue.date) {
        params.set('from', issue.date);
        params.set('to', issue.date);
      }
      if (issue.shopId) params.set('shop', issue.shopId);
      return `${paths.dashboard.hr.attendance}?${params}`;
    }
    case 'pending_leave':
      return `${paths.dashboard.hr.leave}?tab=decide`;
    case 'no_rate':
      return paths.dashboard.payroll.rates;
    case 'carried_debt':
      return `${paths.dashboard.payroll.advances}?month=${month}`;
    default:
      return paths.dashboard.hr.employees;
  }
}

/** Gom theo loại, giữ thứ tự của `ISSUE_INFO`; bỏ loại không có. */
export function groupIssues(issues: PayrollIssue[]) {
  return (Object.keys(ISSUE_INFO) as PayrollIssueKind[])
    .map((kind) => ({ kind, items: issues.filter((i) => i.kind === kind) }))
    .filter((g) => g.items.length);
}

// ----------------------------------------------------------------------
// Dòng phiếu.

/** Dòng giờ công chỉ để xem (đã gồm trong lương tháng, hoặc chưa có mức): không hiện tiền. */
export const isHoursOnly = (line: PayslipLine) => line.kind === 'regular' && line.rate === null;

/** "158:00 giờ × 25.000 đ", "2,5 ngày × 300.000 đ", "15 ngày · mức 7.800.000 đ / tháng"; `null` khi không có gì. */
export function lineFormula(line: PayslipLine): string | null {
  const { quantity, unit, rate } = line;
  if (quantity === null || !unit) return null;
  const monthly = rate === null ? null : `mức ${formatMoney(rate)} / tháng`;
  if (unit === 'month') return monthly;
  const count =
    unit === 'minute'
      ? `${formatHM(quantity)} giờ`
      : unit === 'day'
        ? formatDayCount(quantity)
        : `${quantity} lần`;
  if (rate === null) return count;
  // Lương / phụ cấp tháng không trọn tháng: `rate` là mức cả tháng, chia theo ngày lịch (Q23), không phải đơn giá ngày.
  const prorated =
    line.kind === 'base' ||
    (line.kind === 'allowance' && unit === 'day' && line.amount !== quantity * rate);
  return prorated ? `${count} · ${monthly}` : `${count} × ${formatMoney(rate)}`;
}

/** Chia dòng thành thu nhập / khấu trừ / ứng; tổng mỗi nhóm = `gross` / `deductions` / `advances` của phiếu. */
export function groupLines(lines: PayslipLine[]) {
  const isAdvance = (l: PayslipLine) => l.kind === 'advance' || l.kind === 'advance_debt';
  return {
    earnings: lines.filter((l) => !isAdvance(l) && l.amount >= 0),
    deductions: lines.filter((l) => !isAdvance(l) && l.amount < 0),
    advances: lines.filter(isAdvance),
  };
}

/** Vì sao thực lĩnh khác "thu nhập − khấu trừ − ứng" (thực lĩnh không âm); `null` khi khớp. */
export function netNote(p: PayslipSummary): string | null {
  const notes = [
    p.deductions > p.gross &&
      'Khấu trừ nhiều hơn thu nhập nên thực lĩnh là 0 đ, phần vượt không chuyển sang tháng sau.',
    p.carriedDebt > 0 &&
      `Ứng chưa trừ hết ${formatMoney(p.carriedDebt)}, trừ tiếp vào lương tháng sau.`,
  ].filter(Boolean);
  return notes.length ? notes.join(' ') : null;
}

// ----------------------------------------------------------------------
// Trả lương, VietQR.

/**
 * Nội dung chuyển khoản (Q29) đúng như trong mã: `Luong MM-YYYY <tên không dấu>`, tối đa 25 ký tự. Dấu `/` không nằm
 * trong bộ ký tự của VietQR (`sanitizePurpose` bỏ) nên dùng `-`.
 */
export function salaryPurpose(month: string, name: string): string {
  return sanitizePurpose(`Luong ${month.slice(5)}-${month.slice(0, 4)} ${name}`).trim();
}

export type BankAccount = {
  bankBin: string | null;
  bankAccountNo: string | null;
  bankAccountName: string | null;
};

/** Vì sao không có mã VietQR; `null` = tạo được mã. */
export function qrBlock(net: number, account: BankAccount | null): string | null {
  if (net <= 0) return 'Thực lĩnh 0 đ nên không có mã chuyển khoản.';
  const missing = [
    !account?.bankBin && 'ngân hàng',
    !account?.bankAccountNo && 'số tài khoản',
  ].filter(Boolean);
  if (missing.length)
    return `Hồ sơ chưa có ${missing.join(' và ')} nên không tạo được mã VietQR. Vẫn trả tiền mặt được.`;
  if (!isValidBankAccount(account!.bankBin, account!.bankAccountNo))
    return 'Ngân hàng hoặc số tài khoản trong hồ sơ không hợp lệ nên không tạo được mã VietQR. Vẫn trả tiền mặt được.';
  return null;
}

/** Kiểm thời điểm trả (ISO) như backend: không ở tương lai, không trước tháng lương (ngày UTC). */
export function paidAtError(iso: string | null, month: string, now: Date): string | null {
  if (!iso) return 'Nhập ngày giờ trả.';
  if (Date.parse(iso) > now.getTime()) return 'Ngày trả không được ở tương lai.';
  if (iso.slice(0, 10) < `${month}-01`) return 'Ngày trả không được trước tháng lương.';
  return null;
}

/** Số tiền có dấu của khoản thưởng / phạt tay. */
export const signedAmount = (kind: 'bonus' | 'penalty', amount: number) =>
  kind === 'bonus' ? amount : -amount;

// ----------------------------------------------------------------------
// CSV: số thô để tính tiếp; các cột khấu trừ là số dương, cộng lại đúng bằng "Tổng khấu trừ" / "Tổng ứng".

const kindSum =
  (kind: PayslipLineKind, sign: 1 | -1 = 1) =>
  (p: Payslip) =>
    p.lines.reduce(
      (sum, l) => (l.kind === kind && l.amount * sign > 0 ? sum + l.amount * sign : sum),
      0
    );

const hours = (minutes: number) => Math.round((minutes / 60) * 100) / 100;

export function payrollCsvColumns(timezone: string | undefined): CsvColumn<Payslip>[] {
  return [
    { label: 'Tháng', value: (p) => p.month },
    { label: 'Nhân viên', value: (p) => p.userName },
    { label: 'Vai trò', value: (p) => ROLE_LABELS[p.role] },
    {
      label: 'Cách tính lương',
      value: (p) =>
        p.payKind ? { hourly: 'Theo giờ', monthly: 'Theo tháng' }[p.payKind] : 'Chưa có mức',
    },
    { label: 'Giờ công', value: (p) => hours(p.workedMinutes) },
    { label: 'Trong đó làm thêm (giờ)', value: (p) => hours(p.overtimeMinutes) },
    { label: 'Lương tháng', value: kindSum('base') },
    { label: 'Lương giờ công', value: kindSum('regular') },
    { label: 'Làm thêm', value: kindSum('overtime') },
    { label: 'Phép năm', value: kindSum('paid_leave') },
    { label: 'Phụ cấp', value: kindSum('allowance') },
    { label: 'Thưởng', value: kindSum('adjustment') },
    { label: 'Tổng thu nhập', value: (p) => p.gross },
    { label: 'Trừ ngày nghỉ', value: kindSum('day_deduction', -1) },
    { label: 'Phạt muộn / sớm', value: kindSum('late_penalty', -1) },
    { label: 'Phạt vắng', value: kindSum('absence_penalty', -1) },
    { label: 'Phạt / khấu trừ tay', value: kindSum('adjustment', -1) },
    { label: 'Tổng khấu trừ', value: (p) => p.deductions },
    { label: 'Ứng trong tháng', value: kindSum('advance', -1) },
    { label: 'Ứng còn nợ tháng trước', value: kindSum('advance_debt', -1) },
    { label: 'Tổng ứng', value: (p) => p.advances },
    { label: 'Ứng chuyển tháng sau', value: (p) => p.carriedDebt },
    { label: 'Thực lĩnh', value: (p) => p.net },
    { label: 'Trả lúc', value: (p) => (p.paidAt ? csvDateTime(p.paidAt, timezone) : '') },
    { label: 'Cách trả', value: (p) => (p.paidMethod ? PAID_METHOD_LABELS[p.paidMethod] : '') },
  ];
}

export type TimesheetCsvRow = TimesheetRow & { month: string; shopName: string };

/** Mỗi người một dòng ở mỗi quán. Ngày nghỉ tính mọi quán nên lặp lại ở các dòng cùng người: ghi rõ trong tên cột. */
export const TIMESHEET_CSV_COLUMNS: CsvColumn<TimesheetCsvRow>[] = [
  { label: 'Tháng', value: (r) => r.month },
  { label: 'Quán', value: (r) => r.shopName },
  { label: 'Nhân viên', value: (r) => r.userName },
  { label: 'Vai trò', value: (r) => ROLE_LABELS[r.role] },
  { label: 'Giờ công', value: (r) => hours(r.workedMinutes) },
  { label: 'Phút công', value: (r) => r.workedMinutes },
  { label: 'Lượt chấm', value: (r) => r.attendanceCount },
  { label: 'Muộn (phút)', value: (r) => r.lateMinutes },
  { label: 'Muộn (lần)', value: (r) => r.lateCount },
  { label: 'Về sớm (phút)', value: (r) => r.earlyMinutes },
  { label: 'Về sớm (lần)', value: (r) => r.earlyCount },
  { label: 'Ca xếp', value: (r) => r.scheduledShifts },
  { label: 'Ca vắng', value: (r) => r.absentShifts },
  { label: 'Ca nghỉ có đơn', value: (r) => r.leaveShifts },
  { label: 'Phép năm (ngày, mọi quán)', value: (r) => r.leave.annualDays },
  { label: 'Không lương (ngày, mọi quán)', value: (r) => r.leave.unpaidDays },
  { label: 'Ốm (ngày, mọi quán)', value: (r) => r.leave.sickDays },
  { label: 'Lượt chờ duyệt', value: (r) => r.unapprovedCount },
  { label: 'Lượt chưa chấm ra', value: (r) => r.openCount },
];
