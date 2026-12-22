import type { Employee, WorkShift } from 'src/types/api';

// ----------------------------------------------------------------------
// Hàm thuần cho màn Nhân sự: ngày / tuần (chuỗi `yyyy-mm-dd`, không phụ thuộc múi giờ máy), lưới lịch tuần,
// giờ ca qua đêm, kiểm form hồ sơ / ca / IP. Kiểm ở đây chỉ để báo sớm; backend vẫn kiểm lại.

const DAY_MS = 86_400_000;

const toUtc = (date: string) => {
  const [y, m, d] = date.split('-').map(Number);
  return Date.UTC(y, m - 1, d);
};

const fromUtc = (ms: number) => new Date(ms).toISOString().slice(0, 10);

/** Ngày hôm nay theo múi giờ của cửa hàng (`yyyy-mm-dd`). */
export function todayIn(timezone: string | undefined, now = new Date()) {
  return now.toLocaleDateString('en-CA', { timeZone: timezone });
}

export function addDays(date: string, days: number) {
  return fromUtc(toUtc(date) + days * DAY_MS);
}

/** Thứ Hai của tuần chứa `date` (tuần bắt đầu thứ Hai). */
export function mondayOf(date: string) {
  const weekday = new Date(toUtc(date)).getUTCDay(); // 0 = CN
  return addDays(date, -((weekday + 6) % 7));
}

/** 7 ngày từ thứ Hai. */
export function weekDays(monday: string) {
  return Array.from({ length: 7 }, (_, i) => addDays(monday, i));
}

const WEEKDAY_SHORT = ['CN', 'T2', 'T3', 'T4', 'T5', 'T6', 'T7'];

/** "T2", "CN"… */
export function weekdayShort(date: string) {
  return WEEKDAY_SHORT[new Date(toUtc(date)).getUTCDay()];
}

/** "22/12" */
export function dayMonth(date: string) {
  return `${date.slice(8, 10)}/${date.slice(5, 7)}`;
}

/** "22/12/2026" */
export function fullDate(date: string | null | undefined) {
  if (!date) return '—';
  return `${date.slice(8, 10)}/${date.slice(5, 7)}/${date.slice(0, 4)}`;
}

/** "22/12 – 28/12/2026" */
export function weekLabel(monday: string) {
  const sunday = addDays(monday, 6);
  return `${dayMonth(monday)} – ${fullDate(sunday)}`;
}

// ----------------------------------------------------------------------
// Giờ ca `HH:MM` (giờ địa phương).

const HHMM = /^([01]\d|2[0-3]):[0-5]\d$/;

/** Phút từ 0:00, `null` khi sai dạng `HH:MM`. */
export function parseHHMM(value: string): number | null {
  if (!HHMM.test(value)) return null;
  const [h, m] = value.split(':').map(Number);
  return h * 60 + m;
}

/** Giờ ra ≤ giờ vào: ca qua nửa đêm (tính vào ngày bắt đầu). */
export function isOvernight(startTime: string, endTime: string) {
  const s = parseHHMM(startTime);
  const e = parseHHMM(endTime);
  return s !== null && e !== null && e <= s;
}

/** Độ dài ca (phút), kể cả qua đêm; `null` khi giờ sai hoặc bằng nhau. */
export function shiftMinutes(startTime: string, endTime: string): number | null {
  const s = parseHHMM(startTime);
  const e = parseHHMM(endTime);
  if (s === null || e === null || s === e) return null;
  return e > s ? e - s : e + 1440 - s;
}

/** "22:00–06:00 (+1)" */
export function formatShiftTime(startTime: string, endTime: string) {
  return `${startTime}–${endTime}${isOvernight(startTime, endTime) ? ' (+1)' : ''}`;
}

/** "7 giờ 30 phút" */
export function formatDuration(minutes: number) {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (!h) return `${m} phút`;
  return m ? `${h} giờ ${m} phút` : `${h} giờ`;
}

export type ShiftTimeForm = { startTime: string; endTime: string; breakMinutes: string };

/** Lỗi đầu tiên của giờ ca / phút nghỉ (khớp backend: không ca 24 giờ, nghỉ 0–240 và ngắn hơn ca). */
export function validateShiftTime(form: ShiftTimeForm): string | null {
  if (parseHHMM(form.startTime) === null || parseHHMM(form.endTime) === null)
    return 'Giờ dạng HH:MM, ví dụ 07:30.';
  const total = shiftMinutes(form.startTime, form.endTime);
  if (total === null) return 'Giờ vào và giờ ra không được bằng nhau.';
  const breakText = form.breakMinutes.trim();
  if (breakText && !/^\d+$/.test(breakText)) return 'Phút nghỉ là số nguyên.';
  const brk = breakText ? Number(breakText) : 0;
  if (brk > 240) return 'Nghỉ giữa ca tối đa 240 phút.';
  if (brk >= total) return 'Phút nghỉ phải ngắn hơn ca.';
  return null;
}

export type TemplateForm = ShiftTimeForm & { name: string };

export function validateTemplate(form: TemplateForm): string | null {
  const name = form.name.trim();
  if (!name) return 'Nhập tên ca.';
  if (name.length > 50) return 'Tên ca tối đa 50 ký tự.';
  return validateShiftTime(form);
}

// ----------------------------------------------------------------------
// Lưới lịch tuần: hàng = nhân viên, cột = ngày.

export type WeekRow = {
  userId: string;
  name: string;
  /** Mỗi ngày một danh sách ca, xếp theo giờ bắt đầu. */
  cells: WorkShift[][];
  /** Có trong danh sách được xếp ca (gán quán, chưa khoá); `false`: chỉ hiện vì đã có ca. */
  assignable: boolean;
};

/** Người xếp được vào quán: chưa khoá, Chủ quán (mọi quán) hoặc được gán quán. */
export function assignableEmployees(employees: Employee[], shopId: string) {
  return employees.filter(
    (e) => !e.disabledAt && (e.role === 'Owner' || e.shopIds.includes(shopId))
  );
}

/**
 * Dựng lưới: mọi người trong `people` (kể cả chưa có ca) + người có ca trong tuần mà không nằm trong `people`
 * (Nhân viên chỉ đọc được hồ sơ của mình, hoặc người đã thôi gán quán). Sắp theo tên (tiếng Việt).
 */
export function buildWeekGrid(
  shifts: WorkShift[],
  people: { userId: string; displayName: string }[],
  days: string[]
): WeekRow[] {
  const index = new Map(days.map((d, i) => [d, i]));
  const rows = new Map<string, WeekRow>();
  people.forEach((p) =>
    rows.set(p.userId, {
      userId: p.userId,
      name: p.displayName,
      cells: days.map(() => []),
      assignable: true,
    })
  );
  shifts.forEach((s) => {
    const col = index.get(s.workDate);
    if (col === undefined) return;
    let row = rows.get(s.userId);
    if (!row) {
      row = { userId: s.userId, name: s.userName, cells: days.map(() => []), assignable: false };
      rows.set(s.userId, row);
    }
    row.cells[col].push(s);
  });
  const list = [...rows.values()];
  list.forEach((r) =>
    r.cells.forEach((c) => c.sort((a, b) => a.startsAt.localeCompare(b.startsAt)))
  );
  return list.sort((a, b) => a.name.localeCompare(b.name, 'vi'));
}

/** Tổng giờ làm dự kiến (trừ nghỉ, bỏ ca nghỉ có đơn) của một hàng. */
export function rowPlannedMinutes(row: WeekRow) {
  return row.cells
    .flat()
    .filter((s) => !s.leaveRequestId)
    .reduce((sum, s) => sum + (shiftMinutes(s.startTime, s.endTime) ?? 0) - s.breakMinutes, 0);
}

// ----------------------------------------------------------------------
// Hồ sơ.

export type ProfileForm = {
  birthDate: string;
  gender: string;
  address: string;
  hiredOn: string;
  leftOn: string;
  jobTitle: string;
  idNumber: string;
  bankBin: string;
  bankAccountNo: string;
  bankAccountName: string;
  emergencyName: string;
  emergencyPhone: string;
  note: string;
};

export function profileFormOf(e: Employee): ProfileForm {
  return {
    birthDate: e.birthDate ?? '',
    gender: e.gender ?? '',
    address: e.address ?? '',
    hiredOn: e.hiredOn ?? '',
    leftOn: e.leftOn ?? '',
    jobTitle: e.jobTitle ?? '',
    idNumber: e.sensitive?.idNumber ?? '',
    bankBin: e.sensitive?.bankBin ?? '',
    bankAccountNo: e.sensitive?.bankAccountNo ?? '',
    bankAccountName: e.sensitive?.bankAccountName ?? '',
    emergencyName: e.emergencyName ?? '',
    emergencyPhone: e.emergencyPhone ?? '',
    note: e.note ?? '',
  };
}

const digitsOnly = (v: string) => v.replace(/\s/g, '');

/** Số điện thoại như backend: chữ số, `+ . - ( )` và khoảng trắng; 8–15 chữ số. */
export function isValidPhone(value: string) {
  const v = value.trim();
  if (!/^[\d+ .\-()]+$/.test(v)) return false;
  const n = v.replace(/\D/g, '').length;
  return n >= 8 && n <= 15;
}

/** Lỗi theo trường (rỗng = hợp lệ). Chỉ kiểm trường có trong `form`. */
export function validateProfile(form: Partial<ProfileForm> & { phone?: string }) {
  const errors: Partial<Record<keyof ProfileForm | 'phone', string>> = {};
  const id = digitsOnly(form.idNumber ?? '');
  if (id && !/^(\d{9}|\d{12})$/.test(id))
    errors.idNumber = 'CCCD gồm 12 chữ số (CMND cũ: 9 chữ số).';
  const bin = (form.bankBin ?? '').trim();
  if (bin && !/^\d{6}$/.test(bin)) errors.bankBin = 'Mã ngân hàng gồm đúng 6 chữ số.';
  const acc = digitsOnly(form.bankAccountNo ?? '');
  if (acc && !/^[A-Za-z0-9]{4,19}$/.test(acc))
    errors.bankAccountNo = 'Số tài khoản gồm 4–19 chữ không dấu hoặc số.';
  if (!errors.bankBin && !errors.bankAccountNo && !!bin !== !!acc)
    errors[bin ? 'bankAccountNo' : 'bankBin'] = 'Cần cả mã ngân hàng và số tài khoản.';
  if (form.hiredOn && form.leftOn && form.leftOn < form.hiredOn)
    errors.leftOn = 'Ngày nghỉ việc không được trước ngày vào làm.';
  if ((form.note ?? '').trim().length > 500) errors.note = 'Ghi chú tối đa 500 ký tự.';
  if ((form.address ?? '').trim().length > 300) errors.address = 'Địa chỉ tối đa 300 ký tự.';
  if ((form.jobTitle ?? '').trim().length > 100) errors.jobTitle = 'Chức danh tối đa 100 ký tự.';
  if (form.emergencyPhone?.trim() && !isValidPhone(form.emergencyPhone))
    errors.emergencyPhone = 'Số điện thoại không hợp lệ.';
  if (form.phone?.trim() && !isValidPhone(form.phone)) errors.phone = 'Số điện thoại không hợp lệ.';
  return errors;
}

/**
 * Chỉ trường đã đổi (đã trim) để PATCH: không gửi lại CCCD / STK khi không sửa. Chuỗi rỗng = xoá (quy ước backend).
 */
export function changedFields<T extends Record<string, string>>(form: T, original: T): Partial<T> {
  const out: Partial<T> = {};
  (Object.keys(form) as (keyof T)[]).forEach((k) => {
    const v = form[k].trim();
    if (v !== original[k].trim()) out[k] = v as T[keyof T];
  });
  return out;
}

/** Số ngày phép: 0–366, bước 0,5 (nhận cả dấu phẩy). `null` khi sai. */
export function parseLeaveDays(text: string, max = 366): number | null {
  const t = text.trim().replace(',', '.');
  if (!/^\d+(\.\d+)?$/.test(t)) return null;
  const n = Number(t);
  if (n > max || (n * 2) % 1 !== 0) return null;
  return n;
}

/** "12" / "12,5" */
export function formatDays(days: number) {
  return String(days).replace('.', ',');
}

/** Số phút nguyên trong `[min, max]`, `null` khi sai. */
export function parseMinutes(text: string, min: number, max: number): number | null {
  const t = text.trim();
  if (!/^\d+$/.test(t)) return null;
  const n = Number(t);
  return n >= min && n <= max ? n : null;
}

// ----------------------------------------------------------------------
// IP của quán.

const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;

function isIpv6(value: string) {
  if (!/^[0-9a-fA-F:.]+$/.test(value) || !value.includes(':')) return false;
  const doubles = value.split('::').length - 1;
  if (doubles > 1) return false;
  const parts = value.split(':').filter((p) => p !== '');
  const last = parts[parts.length - 1] ?? '';
  const v4Tail = last.includes('.');
  if (v4Tail && !IPV4.test(last)) return false;
  const groups = parts.length + (v4Tail ? 1 : 0);
  if (parts.some((p, i) => !(v4Tail && i === parts.length - 1) && !/^[0-9a-fA-F]{1,4}$/.test(p)))
    return false;
  return doubles ? groups < 8 : groups === 8;
}

export function isValidIp(value: string) {
  return IPV4.test(value) || isIpv6(value);
}

export const MAX_ALLOWED_IPS = 5;

/** Tách danh sách IP (phẩy, khoảng trắng, xuống dòng), bỏ trùng; lỗi khi sai dạng hoặc quá 5. */
export function parseIpList(text: string): { ips: string[]; error: string | null } {
  const ips = [
    ...new Set(
      text
        .split(/[\s,;]+/)
        .map((s) => s.trim().toLowerCase())
        .filter(Boolean)
    ),
  ];
  const bad = ips.find((ip) => !isValidIp(ip));
  if (bad) return { ips, error: `IP không hợp lệ: ${bad}` };
  if (ips.length > MAX_ALLOWED_IPS) return { ips, error: `Tối đa ${MAX_ALLOWED_IPS} IP mỗi quán.` };
  return { ips, error: null };
}
