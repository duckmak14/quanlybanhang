import { it, expect, describe } from 'vitest';

import type { MyShift, Attendance, LeaveRequest, TimesheetRow } from 'src/types/api';

import {
  timeIn,
  dateIn,
  formatHM,
  addMonths,
  leaveDays,
  matchShift,
  shiftState,
  monthLabel,
  reasonError,
  splitAnnual,
  timeWithDay,
  leaveActions,
  toLocalInput,
  formatDayCell,
  needsApproval,
  formatLateness,
  minutesBetween,
  fromLocalInput,
  timesheetTotals,
  attendanceFlags,
  leaveSplitLabel,
  leaveRangeLabel,
  suggestedOvertime,
  validateLeaveForm,
  leaveOnBehalfPeople,
  canManageAttendance,
  attendanceTimesError,
} from '../work-utils';

const TZ = 'Asia/Ho_Chi_Minh';

const base: Attendance = {
  id: 'a1',
  shopId: 's1',
  shopName: 'Quán A',
  userId: 'u1',
  userName: 'An',
  shiftId: 'sh1',
  shiftName: 'Sáng',
  shiftStartsAt: '2026-12-22T01:00:00Z',
  shiftEndsAt: '2026-12-22T09:00:00Z',
  workDate: '2026-12-22',
  checkInAt: '2026-12-22T01:07:00Z',
  checkOutAt: null,
  checkInIp: null,
  checkOutIp: null,
  offSite: false,
  unscheduled: false,
  approvedBy: null,
  approvedByName: null,
  approvedAt: null,
  overtimeMinutes: 0,
  lateMinutes: 0,
  earlyMinutes: 0,
  workedMinutes: 0,
  voidedBy: null,
  voidedAt: null,
  voidReason: null,
  edited: false,
  createdBy: 'u1',
  missingCheckOut: false,
  checkOutLocked: false,
};

describe('Giờ theo múi giờ cửa hàng', () => {
  it('hiện giờ / ngày địa phương', () => {
    expect(timeIn('2026-12-22T01:07:00Z', TZ)).toBe('08:07');
    expect(timeIn(null, TZ)).toBe('—');
    expect(dateIn('2026-12-22T18:30:00Z', TZ)).toBe('2026-12-23');
    expect(timeWithDay('2026-12-22T18:30:00Z', TZ, '2026-12-22')).toBe('23/12 01:30');
    expect(timeWithDay('2026-12-22T10:30:00Z', TZ, '2026-12-22')).toBe('17:30');
  });

  it('datetime-local ↔ ISO (UTC+7, và múi giờ có đổi mùa)', () => {
    expect(toLocalInput('2026-12-22T01:07:00Z', TZ)).toBe('2026-12-22T08:07');
    expect(fromLocalInput('2026-12-22T08:07', TZ)).toBe('2026-12-22T01:07:00.000Z');
    expect(fromLocalInput('2026-12-23T00:30', TZ)).toBe('2026-12-22T17:30:00.000Z');
    expect(fromLocalInput('2026-07-01T12:00', 'Europe/Berlin')).toBe('2026-07-01T10:00:00.000Z');
    expect(fromLocalInput('2026-01-01T12:00', 'Europe/Berlin')).toBe('2026-01-01T11:00:00.000Z');
    expect(fromLocalInput('22/12/2026 08:00', TZ)).toBeNull();
    expect(fromLocalInput('', TZ)).toBeNull();
  });

  it('phút giữa hai thời điểm và định dạng giờ:phút', () => {
    expect(minutesBetween('2026-12-22T01:00:00Z', '2026-12-22T02:05:59Z')).toBe(65);
    expect(minutesBetween('2026-12-22T02:00:00Z', '2026-12-22T01:00:00Z')).toBe(0);
    expect(formatHM(0)).toBe('0:00');
    expect(formatHM(425)).toBe('7:05');
    expect(formatHM(6000)).toBe('100:00');
  });
});

describe('Lượt chấm công', () => {
  it('cờ muộn / sớm / ngoài lịch / ngoài quán / thiếu giờ ra / làm thêm / sửa / huỷ', () => {
    expect(attendanceFlags(base)).toEqual([]);
    const labels = (a: Attendance) => attendanceFlags(a).map((f) => f.label);
    expect(
      labels({
        ...base,
        lateMinutes: 7,
        earlyMinutes: 10,
        offSite: true,
        overtimeMinutes: 30,
        edited: true,
      })
    ).toEqual(['Muộn 7 phút', 'Về sớm 10 phút', 'Ngoài quán', 'Làm thêm 30 phút', 'Đã sửa']);
    expect(labels({ ...base, shiftId: null, unscheduled: true })).toEqual([
      'Ngoài lịch · chờ duyệt',
    ]);
    expect(labels({ ...base, shiftId: null, unscheduled: true, approvedAt: 'x' })).toEqual([
      'Ngoài lịch · đã duyệt',
    ]);
    expect(labels({ ...base, missingCheckOut: true })).toEqual(['Thiếu giờ ra']);
    // Đã huỷ thì không còn báo thiếu giờ ra.
    expect(labels({ ...base, missingCheckOut: true, voidedAt: 'x' })).toEqual(['Đã huỷ']);
  });

  it('chờ duyệt = ngoài lịch, chưa duyệt, chưa huỷ', () => {
    expect(needsApproval({ ...base, unscheduled: true })).toBe(true);
    expect(needsApproval({ ...base, unscheduled: true, approvedAt: 'x' })).toBe(false);
    expect(needsApproval({ ...base, unscheduled: true, voidedAt: 'x' })).toBe(false);
    expect(needsApproval(base)).toBe(false);
  });

  it('Q12: Quản lý không thao tác công của mình, Chủ quán thì được; Nhân viên không; lượt huỷ khoá', () => {
    expect(canManageAttendance(base, { id: 'm1', role: 'Manager' })).toBe(true);
    expect(canManageAttendance(base, { id: 'u1', role: 'Manager' })).toBe(false);
    expect(canManageAttendance(base, { id: 'u1', role: 'Owner' })).toBe(true);
    expect(canManageAttendance(base, { id: 'x', role: 'Staff' })).toBe(false);
    expect(canManageAttendance({ ...base, voidedAt: 'x' }, { id: 'o', role: 'Owner' })).toBe(false);
  });

  it('gợi ý phút làm thêm = ra sau cuối ca', () => {
    expect(suggestedOvertime(base)).toBe(0);
    expect(suggestedOvertime({ ...base, checkOutAt: '2026-12-22T09:45:00Z' })).toBe(45);
    expect(suggestedOvertime({ ...base, checkOutAt: '2026-12-22T08:45:00Z' })).toBe(0);
    expect(suggestedOvertime({ ...base, shiftEndsAt: null, checkOutAt: 'x' })).toBe(0);
  });

  it('kiểm lý do và giờ như backend', () => {
    expect(reasonError('  ')).toBe('Nhập lý do.');
    expect(reasonError('a'.repeat(201))).toBe('Lý do tối đa 200 ký tự.');
    expect(reasonError('quên chấm')).toBeNull();
    const now = new Date('2026-12-22T10:00:00Z');
    expect(attendanceTimesError(null, null, now)).toBe('Nhập giờ vào.');
    expect(attendanceTimesError('2026-12-22T11:00:00Z', null, now)).toBe(
      'Giờ vào không được ở tương lai.'
    );
    expect(attendanceTimesError('2026-12-22T01:00:00Z', '2026-12-22T01:00:00Z', now)).toBe(
      'Giờ ra phải sau giờ vào.'
    );
    expect(attendanceTimesError('2026-12-20T01:00:00Z', '2026-12-21T02:00:00Z', now)).toBe(
      'Một lượt tối đa 24 giờ.'
    );
    expect(attendanceTimesError('2026-12-22T01:00:00Z', '2026-12-22T09:00:00Z', now)).toBeNull();
    expect(attendanceTimesError('2026-12-22T01:00:00Z', null, now)).toBeNull();
  });
});

describe('Đơn nghỉ', () => {
  it('số ngày: ngày lịch kể cả cuối tuần, nửa ngày 0,5', () => {
    expect(leaveDays('2026-12-24', '2026-12-24', null)).toBe(1);
    expect(leaveDays('2026-12-24', '2026-12-28', null)).toBe(5);
    expect(leaveDays('2026-12-24', '2026-12-24', 'am')).toBe(0.5);
    expect(leaveDays('2026-12-24', '2026-12-25', 'pm')).toBeNull();
    expect(leaveDays('2026-12-25', '2026-12-24', null)).toBeNull();
  });

  it('tách phần vượt phép thành không lương', () => {
    expect(splitAnnual(3, 12)).toEqual({ annualDays: 3, unpaidDays: 0 });
    expect(splitAnnual(3, 1.5)).toEqual({ annualDays: 1.5, unpaidDays: 1.5 });
    expect(splitAnnual(2, 0)).toEqual({ annualDays: 0, unpaidDays: 2 });
    expect(splitAnnual(2, -1)).toEqual({ annualDays: 0, unpaidDays: 2 });
  });

  it('kiểm form: ngày đã qua (trừ tạo hộ), vắt năm, quá 31 ngày', () => {
    const f = { kind: 'annual', startDate: '2026-12-24', endDate: '', half: '', reason: '' };
    expect(validateLeaveForm(f, '2026-12-22', false)).toBeNull();
    expect(validateLeaveForm({ ...f, kind: '' }, '2026-12-22', false)).toBe('Chọn loại nghỉ.');
    expect(validateLeaveForm({ ...f, startDate: '2026-12-20' }, '2026-12-22', false)).toBe(
      'Không xin nghỉ cho ngày đã qua.'
    );
    expect(validateLeaveForm({ ...f, startDate: '2026-12-20' }, '2026-12-22', true)).toBeNull();
    expect(validateLeaveForm({ ...f, endDate: '2027-01-02' }, '2026-12-22', false)).toBe(
      'Đơn không được vắt qua hai năm: tách thành hai đơn.'
    );
    expect(
      validateLeaveForm(
        { ...f, startDate: '2026-01-01', endDate: '2026-02-05' },
        '2025-12-01',
        false
      )
    ).toBe('Một đơn tối đa 31 ngày.');
    expect(validateLeaveForm({ ...f, endDate: '2026-12-23' }, '2026-12-22', false)).toBe(
      'Ngày kết thúc không được trước ngày bắt đầu.'
    );
    // Nửa ngày bỏ qua ngày kết thúc.
    expect(
      validateLeaveForm({ ...f, half: 'am', endDate: '2026-12-30' }, '2026-12-22', false)
    ).toBeNull();
  });

  it('nhãn khoảng ngày và phần tách', () => {
    expect(leaveRangeLabel({ startDate: '2026-12-24', endDate: '2026-12-24', half: null })).toBe(
      '24/12/2026'
    );
    expect(leaveRangeLabel({ startDate: '2026-12-24', endDate: '2026-12-24', half: 'pm' })).toBe(
      '24/12/2026 · buổi chiều'
    );
    expect(leaveRangeLabel({ startDate: '2026-12-24', endDate: '2026-12-26', half: null })).toBe(
      '24/12 – 26/12/2026'
    );
    expect(leaveSplitLabel({ kind: 'annual', days: 3, annualDays: 2, unpaidDays: 1 })).toBe(
      '2 ngày phép + 1 ngày không lương'
    );
    expect(leaveSplitLabel({ kind: 'annual', days: 0.5, annualDays: 0, unpaidDays: 0.5 })).toBe(
      '0,5 ngày không lương (hết phép)'
    );
    expect(leaveSplitLabel({ kind: 'sick', days: 2, annualDays: 0, unpaidDays: 0 })).toBe('2 ngày');
  });
});

describe('Tháng', () => {
  it('cộng tháng qua năm, nhãn', () => {
    expect(addMonths('2026-12', 1)).toBe('2027-01');
    expect(addMonths('2026-01', -1)).toBe('2025-12');
    expect(addMonths('2026-05', 0)).toBe('2026-05');
    expect(monthLabel('2026-03')).toBe('Tháng 3/2026');
  });
});

describe('Khớp ca khi chấm vào', () => {
  const shift = (
    id: string,
    startsAt: string,
    endsAt: string,
    extra: Partial<MyShift> = {}
  ): MyShift => ({
    id,
    shopId: 's1',
    shopName: 'Quán A',
    workDate: startsAt.slice(0, 10),
    startsAt,
    endsAt,
    startTime: '',
    endTime: '',
    breakMinutes: 0,
    name: null,
    leaveRequestId: null,
    attendanceId: null,
    ...extra,
  });
  const morning = shift('m', '2026-12-22T01:00:00Z', '2026-12-22T05:00:00Z');
  const noon = shift('n', '2026-12-22T05:00:00Z', '2026-12-22T09:00:00Z');

  it('sớm tối đa N phút, chọn ca bắt đầu gần nhất, đúng quán', () => {
    expect(matchShift([morning], 's1', new Date('2026-12-22T00:00:00Z'), 60)?.id).toBe('m');
    expect(matchShift([morning], 's1', new Date('2026-12-21T23:59:00Z'), 60)).toBeNull();
    expect(matchShift([morning], 's2', new Date('2026-12-22T01:00:00Z'), 60)).toBeNull();
    expect(matchShift([morning], 's1', new Date('2026-12-22T05:00:00Z'), 60)).toBeNull();
    expect(matchShift([morning, noon], 's1', new Date('2026-12-22T04:30:00Z'), 60)?.id).toBe('n');
  });

  it('bỏ ca nghỉ có đơn và ca đã có lượt', () => {
    const now = new Date('2026-12-22T01:10:00Z');
    expect(matchShift([{ ...morning, leaveRequestId: 'l' }], 's1', now, 60)).toBeNull();
    expect(matchShift([{ ...morning, attendanceId: 'a' }], 's1', now, 60)).toBeNull();
  });

  it('trạng thái ca', () => {
    expect(shiftState(morning, new Date('2026-12-22T00:00:00Z'))).toBe('upcoming');
    expect(shiftState(morning, new Date('2026-12-22T02:00:00Z'))).toBe('now');
    expect(shiftState(morning, new Date('2026-12-22T06:00:00Z'))).toBe('past');
    expect(shiftState({ ...morning, attendanceId: 'a' }, new Date())).toBe('done');
    expect(shiftState({ ...morning, leaveRequestId: 'l' }, new Date())).toBe('leave');
  });
});

describe('Thao tác đơn nghỉ', () => {
  const req = {
    id: 'l1',
    userId: 'u1',
    userName: 'An',
    userRole: 'Staff',
    kind: 'annual',
    startDate: '2026-12-24',
    endDate: '2026-12-24',
    half: null,
    days: 1,
    annualDays: 1,
    unpaidDays: 0,
    reason: null,
    status: 'pending',
    decidedBy: null,
    decidedByName: null,
    decidedAt: null,
    decisionNote: null,
    createdBy: 'u1',
    createdByName: 'An',
    createdAt: '',
    canDecide: false,
  } as LeaveRequest;

  it('rút / duyệt / từ chối / huỷ theo trạng thái và quyền', () => {
    const staff = { id: 'u1', role: 'Staff' as const };
    const m1 = { id: 'm1', role: 'Manager' as const };
    const owner = { id: 'o1', role: 'Owner' as const };
    expect(leaveActions(req, staff)).toEqual(['withdraw']);
    expect(leaveActions(req, { id: 'x', role: 'Staff' })).toEqual([]);
    expect(leaveActions({ ...req, canDecide: true }, m1)).toEqual(['approve', 'reject']);
    expect(leaveActions({ ...req, canDecide: true, createdBy: 'm1' }, m1)).toEqual([
      'approve',
      'reject',
      'withdraw',
    ]);
    const approved = { ...req, status: 'approved' as const, canDecide: true, decidedBy: 'm1' };
    // Huỷ đơn đã duyệt: Quản lý đã duyệt chính đơn đó, hoặc Chủ quán (kể cả đơn người khác duyệt).
    expect(leaveActions(approved, m1)).toEqual(['cancel']);
    expect(leaveActions(approved, { id: 'm2', role: 'Manager' })).toEqual([]);
    expect(leaveActions({ ...approved, canDecide: false }, m1)).toEqual([]);
    expect(leaveActions(approved, owner)).toEqual(['cancel']);
    expect(leaveActions({ ...req, status: 'approved' }, staff)).toEqual([]);
    expect(leaveActions({ ...req, status: 'rejected', canDecide: true }, m1)).toEqual([]);
  });

  it('người được tạo hộ', () => {
    const emps = [
      { userId: 'o', displayName: 'Chủ', role: 'Owner' as const, disabledAt: null },
      { userId: 'm', displayName: 'Quản', role: 'Manager' as const, disabledAt: null },
      { userId: 's', displayName: 'Bình', role: 'Staff' as const, disabledAt: null },
      { userId: 'k', displayName: 'Khoá', role: 'Staff' as const, disabledAt: 'x' },
    ];
    expect(leaveOnBehalfPeople(emps, { id: 'm', role: 'Manager' }).map((e) => e.userId)).toEqual([
      's',
    ]);
    expect(leaveOnBehalfPeople(emps, { id: 'o', role: 'Owner' }).map((e) => e.userId)).toEqual([
      's',
      'm',
    ]);
    expect(leaveOnBehalfPeople(emps, { id: 's', role: 'Staff' })).toEqual([]);
  });
});

describe('Bảng công', () => {
  const row = (worked: number, late: number, lateCount: number, unpaid = 0) =>
    ({
      userId: 'u',
      userName: 'A',
      role: 'Staff',
      workedMinutes: worked,
      lateMinutes: late,
      lateCount,
      earlyMinutes: 0,
      earlyCount: 0,
      attendanceCount: 1,
      unapprovedCount: 0,
      openCount: 0,
      scheduledShifts: 2,
      absentShifts: 1,
      leaveShifts: 0,
      leave: {
        year: 2026,
        allowance: 12,
        annualUsed: 1,
        annualRemaining: 11,
        annualDays: 0.5,
        unpaidDays: unpaid,
        sickDays: 0,
      },
    }) as TimesheetRow;

  it('định dạng ô', () => {
    expect(formatLateness(0, 0)).toBe('—');
    expect(formatLateness(17, 2)).toBe('17 phút · 2 lần');
    expect(formatDayCell(0)).toBe('—');
    expect(formatDayCell(1.5)).toBe('1,5');
  });

  it('dòng tổng', () => {
    const t = timesheetTotals([row(480, 7, 1), row(425, 10, 2, 1)]);
    expect(formatHM(t.workedMinutes)).toBe('15:05');
    expect(t.lateMinutes).toBe(17);
    expect(t.lateCount).toBe(3);
    expect(t.absentShifts).toBe(2);
    expect(t.annualDays).toBe(1);
    expect(t.unpaidDays).toBe(1);
    expect(timesheetTotals([]).workedMinutes).toBe(0);
  });
});
