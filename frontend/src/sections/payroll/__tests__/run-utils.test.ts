import { it, expect, describe } from 'vitest';

import type { Payslip, PayslipLine, PayrollIssue, TimesheetRow } from 'src/types/api';

import { buildCsv } from '../../reports/utils';
import { parseTlv, buildVietQr } from '../../checkout/vietqr';
import {
  netNote,
  qrBlock,
  issueHref,
  issueText,
  lockBlock,
  dateTimeIn,
  groupLines,
  ISSUE_INFO,
  parseMonth,
  groupIssues,
  isHoursOnly,
  lineFormula,
  paidAtError,
  reopenBlock,
  signedAmount,
  lockedMonthOf,
  payrollTotals,
  salaryPurpose,
  payrollCsvColumns,
  TIMESHEET_CSV_COLUMNS,
} from '../run-utils';

const TZ = 'Asia/Ho_Chi_Minh';

const line = (over: Partial<PayslipLine>): PayslipLine => ({
  kind: 'regular',
  label: 'Giờ công',
  shopId: null,
  shopName: null,
  quantity: null,
  unit: null,
  rate: null,
  amount: 0,
  ...over,
});

/** An trong ví dụ 1 của plan mục 3. */
const an: Payslip = {
  month: '2026-11',
  userId: 'an',
  userName: 'An',
  role: 'Staff',
  payKind: 'hourly',
  noRate: false,
  workedMinutes: 9600,
  overtimeMinutes: 120,
  gross: 4_825_000,
  deductions: 60_000,
  advances: 1_000_000,
  carriedDebt: 0,
  net: 3_765_000,
  paidAt: null,
  paidMethod: null,
  paidByName: null,
  lines: [
    line({ quantity: 9480, unit: 'minute', rate: 25_000, amount: 3_950_000 }),
    line({ kind: 'overtime', quantity: 120, unit: 'minute', rate: 37_500, amount: 75_000 }),
    line({ kind: 'paid_leave', quantity: 480, unit: 'minute', rate: 25_000, amount: 200_000 }),
    line({ kind: 'allowance', quantity: 20, unit: 'day', rate: 30_000, amount: 600_000 }),
    line({ kind: 'late_penalty', quantity: 3, unit: 'time', rate: 20_000, amount: -60_000 }),
    line({ kind: 'advance', label: 'Ứng lương ngày 10/11/2026', amount: -1_000_000 }),
  ],
};

const issue = (over: Partial<PayrollIssue>): PayrollIssue => ({
  kind: 'no_rate',
  userId: null,
  userName: null,
  shopId: null,
  shopName: null,
  date: null,
  amount: null,
  ...over,
});

describe('tháng trên URL và trong lỗi', () => {
  it('chỉ nhận tháng đúng dạng, không sau tháng hiện tại', () => {
    expect(parseMonth('2026-11', '2026-12')).toBe('2026-11');
    expect(parseMonth('2027-01', '2026-12')).toBe('2026-12');
    expect(parseMonth('2026-13', '2026-12')).toBe('2026-12');
    expect(parseMonth(null, '2026-12')).toBe('2026-12');
  });

  it('đọc tháng đã chốt từ thông báo của backend', () => {
    expect(lockedMonthOf({ message: 'Tháng 11/2026 đã chốt lương. Mở lại…' })).toBe('2026-11');
    expect(lockedMonthOf({ message: 'Lỗi khác' })).toBeNull();
    expect(lockedMonthOf(null)).toBeNull();
  });

  it('giờ hiện theo múi giờ cửa hàng', () => {
    expect(dateTimeIn('2027-01-03T18:30:00Z', TZ)).toBe('04/01/2027 01:30');
  });
});

describe('khoá nút chốt / mở lại', () => {
  const run = { month: '2026-12', monthEnded: true, nextMonthLocked: false };

  it('tháng chưa kết thúc: nêu ngày chốt được, kể cả sang năm', () => {
    expect(lockBlock({ ...run, monthEnded: false })).toContain('01/01/2027');
  });

  it('tháng sau đang chốt: nêu đúng tháng cần mở', () => {
    expect(lockBlock({ ...run, nextMonthLocked: true })).toContain('Tháng 1/2027 đang chốt');
    expect(reopenBlock({ ...run, nextMonthLocked: true, payslips: [] })).toContain('Tháng 1/2027');
  });

  it('có người đã trả thì không mở lại', () => {
    const paid = { paidAt: '2027-01-02T00:00:00Z' };
    expect(reopenBlock({ ...run, payslips: [paid, { paidAt: null }] })).toContain('1 người');
    expect(reopenBlock({ ...run, payslips: [{ paidAt: null }] })).toBeNull();
    expect(lockBlock(run)).toBeNull();
  });
});

describe('vấn đề trước khi chốt', () => {
  it('đủ 8 loại, loại nào cũng có chữ và liên kết', () => {
    const kinds = Object.keys(ISSUE_INFO) as PayrollIssue['kind'][];
    expect(kinds).toHaveLength(8);
    kinds.forEach((kind) => {
      expect(ISSUE_INFO[kind].title).toBeTruthy();
      expect(ISSUE_INFO[kind].hint).toBeTruthy();
      expect(issueHref(issue({ kind }), '2026-11')).toMatch(/^\/dashboard\//);
    });
  });

  it('chữ từng dòng', () => {
    expect(
      issueText(
        issue({ kind: 'open_attendance', userName: 'An', date: '2026-11-05', shopName: 'Quán 1' })
      )
    ).toBe('An · ngày 05/11/2026 · Quán 1');
    expect(issueText(issue({ kind: 'pending_leave', userName: 'An', date: '2026-11-05' }))).toBe(
      'An · nghỉ từ 05/11/2026'
    );
    expect(issueText(issue({ kind: 'carried_debt', userName: 'An', amount: 500_000 }))).toBe(
      'An · 500.000 đ'
    );
    expect(issueText(issue({ kind: 'previous_month_open' }))).toBe('');
  });

  it('liên kết mở đúng tháng, ngày, quán', () => {
    expect(issueHref(issue({ kind: 'previous_month_open' }), '2027-01')).toContain('month=2026-12');
    expect(
      issueHref(
        issue({ kind: 'unapproved_attendance', date: '2026-11-05', shopId: 's1' }),
        '2026-11'
      )
    ).toBe('/dashboard/hr/attendance?tab=manage&from=2026-11-05&to=2026-11-05&shop=s1');
    expect(issueHref(issue({ kind: 'carried_debt' }), '2026-11')).toContain('month=2026-11');
  });

  it('gom theo loại', () => {
    const groups = groupIssues([
      issue({ kind: 'carried_debt' }),
      issue({ kind: 'no_rate' }),
      issue({ kind: 'carried_debt' }),
    ]);
    expect(groups.map((g) => [g.kind, g.items.length])).toEqual([
      ['no_rate', 1],
      ['carried_debt', 2],
    ]);
  });
});

describe('dòng phiếu', () => {
  it('cách tính theo đơn vị', () => {
    expect(an.lines.map(lineFormula)).toEqual([
      '158:00 giờ × 25.000 đ',
      '2:00 giờ × 37.500 đ',
      '8:00 giờ × 25.000 đ',
      '20 ngày × 30.000 đ',
      '3 lần × 20.000 đ',
      null,
    ]);
    expect(
      lineFormula(line({ kind: 'day_deduction', quantity: 2.5, unit: 'day', rate: 300_000 }))
    ).toBe('2,5 ngày × 300.000 đ');
  });

  it('lương / phụ cấp tháng không trọn tháng không hiện như đơn giá ngày', () => {
    expect(
      lineFormula(
        line({ kind: 'base', quantity: 16, unit: 'day', rate: 7_800_000, amount: 4_025_806 })
      )
    ).toBe('16 ngày · mức 7.800.000 đ / tháng');
    expect(
      lineFormula(
        line({ kind: 'allowance', quantity: 16, unit: 'day', rate: 300_000, amount: 154_838 })
      )
    ).toBe('16 ngày · mức 300.000 đ / tháng');
    expect(lineFormula(line({ kind: 'base', quantity: 1, unit: 'month', rate: 7_800_000 }))).toBe(
      'mức 7.800.000 đ / tháng'
    );
  });

  it('dòng giờ công không có đơn giá chỉ hiện giờ', () => {
    const info = line({ quantity: 60, unit: 'minute', rate: null });
    expect(isHoursOnly(info)).toBe(true);
    expect(lineFormula(info)).toBe('1:00 giờ');
    expect(isHoursOnly(an.lines[0])).toBe(false);
  });

  it('mỗi nhóm cộng đúng bằng tổng của phiếu', () => {
    const g = groupLines(an.lines);
    const sum = (lines: PayslipLine[]) => lines.reduce((s, l) => s + l.amount, 0);
    expect(sum(g.earnings)).toBe(an.gross);
    expect(sum(g.deductions)).toBe(-an.deductions);
    expect(sum(g.advances)).toBe(-an.advances);
  });

  it('giải thích khi thực lĩnh khác tổng các dòng', () => {
    expect(netNote(an)).toBeNull();
    expect(netNote({ ...an, net: 0, carriedDebt: 500_000 })).toContain('500.000 đ');
    expect(netNote({ ...an, gross: 100, deductions: 200, net: 0 })).toContain('Khấu trừ nhiều hơn');
  });
});

describe('trả lương', () => {
  it('nội dung chuyển khoản: tháng, tên không dấu, tối đa 25 ký tự', () => {
    expect(salaryPurpose('2026-11', 'Đỗ An')).toBe('Luong 11-2026 Do An');
    // Cắt đúng chỗ khoảng trắng thì không để thừa ở cuối.
    expect(salaryPurpose('2026-11', 'Nguyễn Thị Phương')).toBe('Luong 11-2026 Nguyen Thi');
    expect(salaryPurpose('2026-11', 'x'.repeat(40))).toHaveLength(25);
  });

  it('mã VietQR mang đúng số tiền thực lĩnh và nội dung', () => {
    const purpose = salaryPurpose(an.month, an.userName);
    const fields = new Map(
      parseTlv(
        buildVietQr({ bankBin: '970403', accountNo: '0011012345678', amount: an.net, purpose })
      )
    );
    expect(fields.get('54')).toBe('3765000');
    expect(parseTlv(fields.get('62')!)).toEqual([['08', 'Luong 11-2026 An']]);
  });

  it('không tạo mã khi 0 đ, thiếu hoặc sai tài khoản', () => {
    const ok = { bankBin: '970403', bankAccountNo: '0011012345678', bankAccountName: 'AN' };
    expect(qrBlock(1000, ok)).toBeNull();
    expect(qrBlock(0, ok)).toContain('0 đ');
    expect(qrBlock(1000, null)).toContain('ngân hàng và số tài khoản');
    expect(qrBlock(1000, { ...ok, bankAccountNo: null })).toContain('chưa có số tài khoản');
    expect(qrBlock(1000, { ...ok, bankAccountNo: '12' })).toContain('không hợp lệ');
  });

  it('thời điểm trả', () => {
    const now = new Date('2026-12-23T03:00:00Z');
    expect(paidAtError('2026-12-23T03:00:00Z', '2026-11', now)).toBeNull();
    expect(paidAtError('2026-12-23T03:01:00Z', '2026-11', now)).toContain('tương lai');
    expect(paidAtError('2026-10-31T10:00:00Z', '2026-11', now)).toContain('trước tháng lương');
    expect(paidAtError(null, '2026-11', now)).toBeTruthy();
  });

  it('dấu của thưởng / phạt', () => {
    expect(signedAmount('bonus', 5)).toBe(5);
    expect(signedAmount('penalty', 5)).toBe(-5);
  });

  it('tổng tháng', () => {
    const t = payrollTotals([an, { ...an, userId: 'b', paidAt: '2026-12-01T00:00:00Z' }]);
    expect(t).toMatchObject({ count: 2, net: 7_530_000, paidCount: 1, paidNet: 3_765_000 });
  });
});

describe('CSV', () => {
  const read = (csv: string) => {
    const [head, ...rows] = csv.replace(/^\uFEFF/, '').trimEnd().split('\r\n');
    return rows.map((r) =>
      Object.fromEntries(r.split(',').map((v, i) => [head.split(',')[i], v]))
    );
  };

  it('bảng lương: có BOM, từng cột và tổng khớp phiếu', () => {
    const csv = buildCsv(payrollCsvColumns(TZ), [
      { ...an, paidAt: '2026-12-01T02:00:00Z', paidMethod: 'transfer' },
    ]);
    expect(csv.startsWith('\uFEFF')).toBe(true);
    expect(read(csv)[0]).toMatchObject({
      'Giờ công': '160',
      'Lương giờ công': '3950000',
      'Tổng thu nhập': '4825000',
      'Phạt muộn / sớm': '60000',
      'Tổng khấu trừ': '60000',
      'Ứng trong tháng': '1000000',
      'Thực lĩnh': '3765000',
      'Trả lúc': '2026-12-01 09:00',
      'Cách trả': 'Chuyển khoản',
    });
  });

  it('thưởng và phạt tay ở hai cột riêng', () => {
    const [row] = read(
      buildCsv(payrollCsvColumns(TZ), [
        {
          ...an,
          lines: [
            line({ kind: 'adjustment', amount: 200_000 }),
            line({ kind: 'adjustment', amount: -50_000 }),
          ],
        },
      ])
    );
    expect(row['Thưởng']).toBe('200000');
    expect(row['Phạt / khấu trừ tay']).toBe('50000');
  });

  it('tên bắt đầu bằng ký tự công thức bị vô hiệu', () => {
    expect(buildCsv(payrollCsvColumns(TZ), [{ ...an, userName: '=1+1' }])).toContain(",'=1+1,");
  });

  it('bảng công', () => {
    const row = {
      userName: '@An',
      role: 'Staff',
      workedMinutes: 125,
      leave: { annualDays: 0.5, unpaidDays: 0, sickDays: 1 },
      month: '2026-11',
      shopName: 'Quán 1',
    } as TimesheetRow & { month: string; shopName: string };
    expect(read(buildCsv(TIMESHEET_CSV_COLUMNS, [row]))[0]).toBeDefined();
    const csv = buildCsv(TIMESHEET_CSV_COLUMNS, [row]);
    expect(csv).toContain("2026-11,Quán 1,'@An,Nhân viên,2.08,125");
  });
});
