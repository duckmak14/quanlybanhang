import { it, expect, describe } from 'vitest';

import type { Employee, WorkShift } from 'src/types/api';

import {
  addDays,
  todayIn,
  mondayOf,
  weekDays,
  isValidIp,
  weekLabel,
  parseIpList,
  isOvernight,
  shiftMinutes,
  weekdayShort,
  buildWeekGrid,
  changedFields,
  parseLeaveDays,
  validateProfile,
  formatShiftTime,
  validateTemplate,
  validateShiftTime,
  rowPlannedMinutes,
  assignableEmployees,
} from '../utils';

const shift = (id: string, userId: string, workDate: string, startTime = '08:00', endTime = '16:00', extra: Partial<WorkShift> = {}): WorkShift => ({
  id,
  shopId: 's1',
  userId,
  userName: `Tên ${userId}`,
  workDate,
  startsAt: `${workDate}T${startTime}:00Z`,
  endsAt: `${workDate}T${endTime}:00Z`,
  startTime,
  endTime,
  breakMinutes: 0,
  templateId: null,
  name: null,
  leaveRequestId: null,
  hasAttendance: false,
  ...extra,
});

const emp = (userId: string, extra: Partial<Employee> = {}): Employee => ({
  userId,
  username: userId,
  displayName: userId,
  email: null,
  phone: null,
  role: 'Staff',
  disabledAt: null,
  shopIds: ['s1'],
  birthDate: null,
  gender: null,
  address: null,
  hiredOn: null,
  leftOn: null,
  jobTitle: null,
  emergencyName: null,
  emergencyPhone: null,
  note: null,
  sensitive: null,
  ...extra,
});

describe('Ngày / tuần', () => {
  it('thứ Hai của tuần, kể cả CN và qua năm', () => {
    expect(mondayOf('2026-12-22')).toBe('2026-12-21');
    expect(mondayOf('2026-12-27')).toBe('2026-12-21'); // CN
    expect(mondayOf('2026-12-21')).toBe('2026-12-21');
    expect(mondayOf('2027-01-01')).toBe('2026-12-28');
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
    expect(addDays('2026-03-01', -1)).toBe('2026-02-28');
  });

  it('7 ngày, nhãn thứ, nhãn tuần', () => {
    const days = weekDays('2026-12-21');
    expect(days).toHaveLength(7);
    expect(days[6]).toBe('2026-12-27');
    expect(weekdayShort(days[0])).toBe('T2');
    expect(weekdayShort(days[6])).toBe('CN');
    expect(weekLabel('2026-12-28')).toBe('28/12 – 03/01/2027');
  });

  it('hôm nay theo múi giờ cửa hàng', () => {
    const now = new Date('2026-12-22T18:30:00Z'); // 01:30 ngày 23 ở VN
    expect(todayIn('Asia/Ho_Chi_Minh', now)).toBe('2026-12-23');
    expect(todayIn('UTC', now)).toBe('2026-12-22');
  });
});

describe('Giờ ca', () => {
  it('qua nửa đêm và độ dài', () => {
    expect(isOvernight('22:00', '06:00')).toBe(true);
    expect(isOvernight('07:00', '15:00')).toBe(false);
    expect(shiftMinutes('22:00', '06:00')).toBe(480);
    expect(shiftMinutes('07:00', '15:30')).toBe(510);
    expect(shiftMinutes('07:00', '07:00')).toBeNull();
    expect(formatShiftTime('22:00', '06:00')).toBe('22:00–06:00 (+1)');
    expect(formatShiftTime('07:00', '15:00')).toBe('07:00–15:00');
  });

  it('kiểm giờ / nghỉ / tên ca mẫu', () => {
    const ok = { startTime: '07:00', endTime: '15:00', breakMinutes: '30' };
    expect(validateShiftTime(ok)).toBeNull();
    expect(validateShiftTime({ ...ok, startTime: '7:00' })).toMatch(/HH:MM/);
    expect(validateShiftTime({ ...ok, endTime: '07:00' })).toMatch(/bằng nhau/);
    expect(validateShiftTime({ ...ok, breakMinutes: '241' })).toMatch(/240/);
    expect(validateShiftTime({ startTime: '07:00', endTime: '08:00', breakMinutes: '60' })).toMatch(
      /ngắn hơn/
    );
    expect(validateShiftTime({ ...ok, breakMinutes: '' })).toBeNull();
    expect(validateShiftTime({ ...ok, breakMinutes: '1.5' })).toMatch(/số nguyên/);
    expect(validateTemplate({ ...ok, name: '  ' })).toMatch(/tên/);
    expect(validateTemplate({ ...ok, name: 'x'.repeat(51) })).toMatch(/50/);
    expect(validateTemplate({ ...ok, name: 'Sáng' })).toBeNull();
  });
});

describe('Lưới tuần', () => {
  const days = weekDays('2026-12-21');

  it('hàng cho mọi người, thêm người chỉ có ca, bỏ ca ngoài tuần, sắp theo giờ', () => {
    const rows = buildWeekGrid(
      [
        shift('a2', 'u1', '2026-12-21', '17:00', '22:00'),
        shift('a1', 'u1', '2026-12-21', '07:00', '11:00'),
        shift('b', 'u9', '2026-12-23'),
        shift('c', 'u1', '2026-12-28'),
      ],
      [
        { userId: 'u2', displayName: 'Bình' },
        { userId: 'u1', displayName: 'An' },
      ],
      days
    );
    // An, Bình, Tên u9.
    expect(rows.map((r) => r.userId)).toEqual(['u1', 'u2', 'u9']);
    const an = rows.find((r) => r.userId === 'u1')!;
    expect(an.cells[0].map((s) => s.id)).toEqual(['a1', 'a2']);
    expect(an.cells.flat()).toHaveLength(2);
    expect(an.assignable).toBe(true);
    const other = rows.find((r) => r.userId === 'u9')!;
    expect(other.assignable).toBe(false);
    expect(other.cells[2]).toHaveLength(1);
    expect(rows.find((r) => r.userId === 'u2')!.cells.flat()).toHaveLength(0);
  });

  it('tổng giờ bỏ ca nghỉ có đơn, trừ phút nghỉ, ca qua đêm', () => {
    const [row] = buildWeekGrid(
      [
        shift('x', 'u1', '2026-12-21', '22:00', '06:00', { breakMinutes: 30 }),
        shift('y', 'u1', '2026-12-22', '08:00', '12:00', { leaveRequestId: 'l1' }),
      ],
      [],
      days
    );
    expect(rowPlannedMinutes(row)).toBe(450);
  });

  it('người xếp được: chưa khoá, gán quán hoặc Chủ quán', () => {
    const list = assignableEmployees(
      [
        emp('a'),
        emp('b', { shopIds: ['s2'] }),
        emp('c', { disabledAt: '2026-01-01T00:00:00Z' }),
        emp('d', { role: 'Owner', shopIds: [] }),
      ],
      's1'
    );
    expect(list.map((e) => e.userId)).toEqual(['a', 'd']);
  });
});

describe('Hồ sơ', () => {
  it('kiểm CCCD, ngân hàng, ngày, SĐT', () => {
    expect(validateProfile({ idNumber: '0012 3456 7890' })).toEqual({});
    expect(validateProfile({ idNumber: '12345' }).idNumber).toBeTruthy();
    expect(validateProfile({ idNumber: '123456789' })).toEqual({});
    expect(validateProfile({ bankBin: '97043', bankAccountNo: '123456' }).bankBin).toBeTruthy();
    expect(validateProfile({ bankBin: '970436', bankAccountNo: '' }).bankAccountNo).toMatch(/cả/);
    expect(validateProfile({ bankBin: '', bankAccountNo: '123456' }).bankBin).toMatch(/cả/);
    expect(validateProfile({ bankBin: '970436', bankAccountNo: 'ab12 34' })).toEqual({});
    expect(validateProfile({ hiredOn: '2026-05-01', leftOn: '2026-04-30' }).leftOn).toBeTruthy();
    expect(validateProfile({ hiredOn: '2026-05-01', leftOn: '2026-05-01' })).toEqual({});
    expect(validateProfile({ emergencyPhone: '0901 234 567' })).toEqual({});
    expect(validateProfile({ phone: 'abc' }).phone).toBeTruthy();
    expect(validateProfile({ note: 'x'.repeat(501) }).note).toBeTruthy();
  });

  it('chỉ gửi trường đã đổi, rỗng = xoá', () => {
    expect(
      changedFields(
        { address: ' Hà Nội ', idNumber: '001234567890', note: '' },
        { address: 'Hà Nội', idNumber: '001234567890', note: 'cũ' }
      )
    ).toEqual({ note: '' });
  });

  it('số ngày phép bước 0,5', () => {
    expect(parseLeaveDays('12')).toBe(12);
    expect(parseLeaveDays('12,5')).toBe(12.5);
    expect(parseLeaveDays('12.3')).toBeNull();
    expect(parseLeaveDays('-1')).toBeNull();
    expect(parseLeaveDays('367')).toBeNull();
    expect(parseLeaveDays('61', 60)).toBeNull();
  });
});

describe('IP quán', () => {
  it('IPv4 / IPv6', () => {
    expect(isValidIp('1.2.3.4')).toBe(true);
    expect(isValidIp('1.2.3')).toBe(false);
    expect(isValidIp('256.1.1.1')).toBe(false);
    expect(isValidIp('2001:db8::1')).toBe(true);
    expect(isValidIp('::1')).toBe(true);
    expect(isValidIp('::ffff:1.2.3.4')).toBe(true);
    expect(isValidIp('2001:db8::1::2')).toBe(false);
    expect(isValidIp('abc')).toBe(false);
  });

  it('tách, bỏ trùng, tối đa 5', () => {
    expect(parseIpList(' 1.2.3.4, 1.2.3.4\n2001:DB8::1 ')).toEqual({
      ips: ['1.2.3.4', '2001:db8::1'],
      error: null,
    });
    expect(parseIpList('').ips).toEqual([]);
    expect(parseIpList('1.2.3').error).toMatch(/1\.2\.3/);
    const six = Array.from({ length: 6 }, (_, i) => `10.0.0.${i + 1}`).join(',');
    expect(parseIpList(six).error).toMatch(/5/);
  });
});
