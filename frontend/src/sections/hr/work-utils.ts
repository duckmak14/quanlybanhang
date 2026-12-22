import type {
  MyShift,
  UserRole,
  LeaveHalf,
  Attendance,
  LeaveRequest,
  TimesheetRow,
} from 'src/types/api';

import { addDays } from './utils';

// ----------------------------------------------------------------------
// Hàm thuần cho Chấm công, Đơn nghỉ, Bảng công (T4). Giờ API là ISO UTC; hiển thị / nhập theo múi giờ cửa hàng.

/** Các phần ngày giờ của `date` theo múi giờ `timezone`. */
function partsIn(date: Date, timezone: string | undefined) {
  const parts = new Intl.DateTimeFormat('en-GB', {
    timeZone: timezone,
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
  }).formatToParts(date);
  const get = (type: string) => parts.find((p) => p.type === type)?.value ?? '00';
  return {
    date: `${get('year')}-${get('month')}-${get('day')}`,
    time: `${get('hour')}:${get('minute')}`,
    second: get('second'),
  };
}

/** "08:05" giờ địa phương; `null` → "—". */
export function timeIn(iso: string | null | undefined, timezone: string | undefined) {
  if (!iso) return '—';
  return partsIn(new Date(iso), timezone).time;
}

/** "08:05:09" (đồng hồ giờ server). */
export function clockIn(date: Date, timezone: string | undefined) {
  const p = partsIn(date, timezone);
  return `${p.time}:${p.second}`;
}

/** Ngày địa phương `yyyy-mm-dd`. */
export function dateIn(iso: string, timezone: string | undefined) {
  return partsIn(new Date(iso), timezone).date;
}

/** "08:05" nếu cùng ngày `refDate`, ngược lại "23/12 08:05". */
export function timeWithDay(
  iso: string | null | undefined,
  timezone: string | undefined,
  refDate?: string
) {
  if (!iso) return '—';
  const p = partsIn(new Date(iso), timezone);
  if (refDate && p.date === refDate) return p.time;
  return `${p.date.slice(8, 10)}/${p.date.slice(5, 7)} ${p.time}`;
}

/** Giá trị cho `<input type="datetime-local">` (`yyyy-mm-ddTHH:MM`) theo múi giờ cửa hàng. */
export function toLocalInput(iso: string | null | undefined, timezone: string | undefined) {
  if (!iso) return '';
  const p = partsIn(new Date(iso), timezone);
  return `${p.date}T${p.time}`;
}

const LOCAL_INPUT = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/;

/**
 * `yyyy-mm-ddTHH:MM` giờ cửa hàng → ISO UTC. `null` khi sai dạng. Tính độ lệch múi giờ tại thời điểm đó (hai vòng để
 * đúng cả quanh giờ đổi mùa).
 */
export function fromLocalInput(value: string, timezone: string | undefined): string | null {
  const m = LOCAL_INPUT.exec(value.trim());
  if (!m) return null;
  const [y, mo, d, h, mi] = m.slice(1).map(Number);
  const wall = Date.UTC(y, mo - 1, d, h, mi);
  if (Number.isNaN(wall) || mo < 1 || mo > 12 || d < 1 || d > 31 || h > 23 || mi > 59) return null;
  const offsetAt = (ms: number) => {
    const p = partsIn(new Date(ms), timezone);
    const [py, pm, pd] = p.date.split('-').map(Number);
    const [ph, pmi] = p.time.split(':').map(Number);
    return Date.UTC(py, pm - 1, pd, ph, pmi) - Math.floor(ms / 60_000) * 60_000;
  };
  let ms = wall - offsetAt(wall);
  ms = wall - offsetAt(ms);
  return new Date(ms).toISOString();
}

/** Phút giữa hai thời điểm ISO (làm tròn xuống, không âm). */
export function minutesBetween(fromIso: string, toIso: string | Date) {
  const to = typeof toIso === 'string' ? Date.parse(toIso) : toIso.getTime();
  return Math.max(0, Math.floor((to - Date.parse(fromIso)) / 60_000));
}

/** "7:05" (giờ:phút) cho bảng công; 0 → "0:00". */
export function formatHM(minutes: number) {
  const m = Math.max(0, Math.round(minutes));
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}`;
}

// ----------------------------------------------------------------------
// Lượt chấm công.

/** Lượt mở quá 16 giờ: không tự chấm ra (Q23). */
export const MAX_OPEN_MINUTES = 16 * 60;

export type FlagColor = 'error' | 'warning' | 'info' | 'success' | 'default';
export type AttendanceFlag = { key: string; label: string; color: FlagColor };

/** Cờ hiển thị của một lượt (thứ tự cố định: huỷ, thiếu giờ ra, muộn, sớm, ngoài lịch, ngoài quán, làm thêm, sửa). */
export function attendanceFlags(a: Attendance): AttendanceFlag[] {
  const flags: AttendanceFlag[] = [];
  if (a.voidedAt) flags.push({ key: 'void', label: 'Đã huỷ', color: 'default' });
  if (!a.voidedAt && a.missingCheckOut)
    flags.push({ key: 'missing', label: 'Thiếu giờ ra', color: 'error' });
  if (a.lateMinutes > 0)
    flags.push({ key: 'late', label: `Muộn ${a.lateMinutes} phút`, color: 'warning' });
  if (a.earlyMinutes > 0)
    flags.push({ key: 'early', label: `Về sớm ${a.earlyMinutes} phút`, color: 'warning' });
  if (a.unscheduled)
    flags.push(
      a.approvedAt
        ? { key: 'unscheduled', label: 'Ngoài lịch · đã duyệt', color: 'success' }
        : { key: 'unscheduled', label: 'Ngoài lịch · chờ duyệt', color: 'error' }
    );
  if (a.offSite) flags.push({ key: 'offsite', label: 'Ngoài quán', color: 'info' });
  if (a.overtimeMinutes > 0)
    flags.push({ key: 'overtime', label: `Làm thêm ${a.overtimeMinutes} phút`, color: 'success' });
  if (a.edited) flags.push({ key: 'edited', label: 'Đã sửa', color: 'default' });
  return flags;
}

/**
 * Ca sẽ khớp khi chấm vào lúc `now` ở quán `shopId` (như backend): không nghỉ có đơn, chưa có lượt,
 * `đầu ca − earlyMinutes ≤ now < cuối ca`, chọn ca bắt đầu gần `now` nhất. `null` = sẽ là ngoài lịch.
 */
export function matchShift(shifts: MyShift[], shopId: string, now: Date, earlyMinutes: number) {
  const t = now.getTime();
  const candidates = shifts.filter(
    (s) =>
      s.shopId === shopId &&
      !s.leaveRequestId &&
      !s.attendanceId &&
      Date.parse(s.startsAt) - earlyMinutes * 60_000 <= t &&
      t < Date.parse(s.endsAt)
  );
  candidates.sort(
    (a, b) => Math.abs(Date.parse(a.startsAt) - t) - Math.abs(Date.parse(b.startsAt) - t)
  );
  return candidates[0] ?? null;
}

export type ShiftState = 'leave' | 'done' | 'now' | 'upcoming' | 'past';

export const SHIFT_STATE_LABELS: Record<ShiftState, string> = {
  leave: 'Nghỉ có đơn',
  done: 'Đã chấm công',
  now: 'Đang diễn ra',
  upcoming: 'Sắp tới',
  past: 'Đã qua, chưa chấm',
};

/** Trạng thái một ca của tôi lúc `now`. */
export function shiftState(s: MyShift, now: Date): ShiftState {
  if (s.leaveRequestId) return 'leave';
  if (s.attendanceId) return 'done';
  const t = now.getTime();
  if (t < Date.parse(s.startsAt)) return 'upcoming';
  return t < Date.parse(s.endsAt) ? 'now' : 'past';
}

/** Ngoài lịch chưa duyệt, chưa huỷ: chưa tính công. */
export function needsApproval(a: Attendance) {
  return a.unscheduled && !a.approvedAt && !a.voidedAt;
}

/**
 * Người đang xem có được sửa / duyệt / huỷ lượt này không (Q12): Quản lý+; Quản lý không động vào công của chính mình
 * (Chủ quán thì được). Lượt đã huỷ không sửa nữa. Backend vẫn chặn lại.
 */
export function canManageAttendance(a: Attendance, viewer: { id: string; role: UserRole }) {
  if (a.voidedAt) return false;
  if (viewer.role === 'Owner') return true;
  return viewer.role === 'Manager' && a.userId !== viewer.id;
}

/** Gợi ý phút làm thêm: số phút ra sau cuối ca (0 khi không có ca / chưa ra / ra trước cuối ca). */
export function suggestedOvertime(a: Attendance) {
  if (!a.shiftEndsAt || !a.checkOutAt) return 0;
  return Math.min(1440, minutesBetween(a.shiftEndsAt, a.checkOutAt));
}

/** Lý do sửa công: bắt buộc, ≤ 200 ký tự (khớp backend). */
export function reasonError(reason: string) {
  const r = reason.trim();
  if (!r) return 'Nhập lý do.';
  if (r.length > 200) return 'Lý do tối đa 200 ký tự.';
  return null;
}

/**
 * Kiểm giờ vào / ra (ISO) như backend: không ở tương lai, ra sau vào, ≤ 24 giờ. Giờ ra được bỏ trống.
 */
export function attendanceTimesError(
  checkInAt: string | null,
  checkOutAt: string | null,
  now: Date
) {
  if (!checkInAt) return 'Nhập giờ vào.';
  const tin = Date.parse(checkInAt);
  if (tin > now.getTime()) return 'Giờ vào không được ở tương lai.';
  if (!checkOutAt) return null;
  const tout = Date.parse(checkOutAt);
  if (tout > now.getTime()) return 'Giờ ra không được ở tương lai.';
  if (tout <= tin) return 'Giờ ra phải sau giờ vào.';
  if (tout - tin > 24 * 3_600_000) return 'Một lượt tối đa 24 giờ.';
  return null;
}

// ----------------------------------------------------------------------
// Đơn nghỉ.

const dayMs = (date: string) => {
  const [y, m, d] = date.split('-').map(Number);
  return Date.UTC(y, m - 1, d);
};

/** Số ngày của đơn: nửa ngày = 0,5; còn lại số ngày lịch kể cả cuối tuần (khớp backend). `null` khi khoảng sai. */
export function leaveDays(startDate: string, endDate: string, half: LeaveHalf | null) {
  if (!startDate || !endDate || endDate < startDate) return null;
  if (half) return startDate === endDate ? 0.5 : null;
  return Math.round((dayMs(endDate) - dayMs(startDate)) / 86_400_000) + 1;
}

/** Tách phép năm / không lương theo số phép còn lại (Q13): phần vượt thành không lương. */
export function splitAnnual(days: number, remaining: number) {
  const annual = Math.max(0, Math.min(days, remaining));
  return { annualDays: annual, unpaidDays: days - annual };
}

export type LeaveForm = {
  kind: string;
  startDate: string;
  endDate: string;
  /** '' = cả ngày. */
  half: string;
  reason: string;
};

/** Lỗi đầu tiên của form đơn nghỉ; `today` = hôm nay theo múi giờ cửa hàng; `onBehalf` = tạo hộ (được ngày đã qua). */
export function validateLeaveForm(
  form: LeaveForm,
  today: string,
  onBehalf: boolean
): string | null {
  if (!['annual', 'unpaid', 'sick'].includes(form.kind)) return 'Chọn loại nghỉ.';
  if (!form.startDate) return 'Chọn ngày bắt đầu.';
  const end = form.half ? form.startDate : form.endDate || form.startDate;
  if (end < form.startDate) return 'Ngày kết thúc không được trước ngày bắt đầu.';
  if (!onBehalf && form.startDate < today) return 'Không xin nghỉ cho ngày đã qua.';
  if (end.slice(0, 4) !== form.startDate.slice(0, 4))
    return 'Đơn không được vắt qua hai năm: tách thành hai đơn.';
  const days = leaveDays(form.startDate, end, form.half ? (form.half as LeaveHalf) : null);
  if (days === null) return 'Khoảng ngày không hợp lệ.';
  if (days > 31) return 'Một đơn tối đa 31 ngày.';
  if (form.reason.trim().length > 500) return 'Lý do tối đa 500 ký tự.';
  return null;
}

/** "23/12/2026", "23/12 – 25/12/2026", "23/12/2026 · buổi sáng". */
export function leaveRangeLabel(r: Pick<LeaveRequest, 'startDate' | 'endDate' | 'half'>) {
  const full = (d: string) => `${d.slice(8, 10)}/${d.slice(5, 7)}/${d.slice(0, 4)}`;
  const short = (d: string) => `${d.slice(8, 10)}/${d.slice(5, 7)}`;
  if (r.startDate === r.endDate) {
    const half = r.half === 'am' ? ' · buổi sáng' : r.half === 'pm' ? ' · buổi chiều' : '';
    return `${full(r.startDate)}${half}`;
  }
  const start =
    r.startDate.slice(0, 4) === r.endDate.slice(0, 4) ? short(r.startDate) : full(r.startDate);
  return `${start} – ${full(r.endDate)}`;
}

/** "1", "0,5", "2,5" ngày. */
export function formatDayCount(days: number) {
  return `${String(days).replace('.', ',')} ngày`;
}

/** Tóm tắt phần tách: "2 ngày phép + 1 ngày không lương". */
export function leaveSplitLabel(
  r: Pick<LeaveRequest, 'kind' | 'days' | 'annualDays' | 'unpaidDays'>
) {
  if (r.kind !== 'annual' || !r.unpaidDays) return formatDayCount(r.days);
  if (!r.annualDays) return `${formatDayCount(r.unpaidDays)} không lương (hết phép)`;
  return `${formatDayCount(r.annualDays)} phép + ${formatDayCount(r.unpaidDays)} không lương`;
}

// ----------------------------------------------------------------------
// Tháng.

/** `yyyy-mm` của ngày `yyyy-mm-dd`. */
export const monthOf = (date: string) => date.slice(0, 7);

export function addMonths(month: string, delta: number) {
  const [y, m] = month.split('-').map(Number);
  const total = y * 12 + (m - 1) + delta;
  return `${Math.floor(total / 12)}-${String((total % 12) + 1).padStart(2, '0')}`;
}

/** "Tháng 12/2026" */
export function monthLabel(month: string) {
  return `Tháng ${Number(month.slice(5, 7))}/${month.slice(0, 4)}`;
}

/** Khoảng ngày tối đa `days` kết thúc ở `to` (mặc định 7 ngày gần nhất). */
export function lastDays(to: string, days = 7) {
  return { from: addDays(to, -(days - 1)), to };
}

export type LeaveAction = 'approve' | 'reject' | 'withdraw' | 'cancel';

/**
 * Thao tác người xem làm được với đơn (Q27): rút khi chờ duyệt (người nghỉ / người tạo hộ); duyệt / từ chối khi chờ
 * duyệt và `canDecide`; huỷ đơn đã duyệt chỉ khi là Chủ quán, hoặc Quản lý đã duyệt chính đơn đó và còn `canDecide`
 * (khớp backend `leave::cancel`).
 */
export function leaveActions(
  r: LeaveRequest,
  viewer: { id: string; role: UserRole }
): LeaveAction[] {
  const viewerId = viewer.id;
  const out: LeaveAction[] = [];
  if (r.status === 'pending') {
    if (r.canDecide) out.push('approve', 'reject');
    if (r.userId === viewerId || r.createdBy === viewerId) out.push('withdraw');
  }
  const isOwner = viewer.role === 'Owner';
  const approvedByViewer = r.decidedBy === viewerId && r.canDecide;
  if (r.status === 'approved' && (isOwner || approvedByViewer)) out.push('cancel');
  return out;
}

/**
 * Người được tạo đơn hộ: Chủ quán — mọi tài khoản chưa khoá; Quản lý — Nhân viên chưa khoá (danh sách server đã lọc
 * người chung quán). Không gồm chính mình (đơn của mình tạo ở "Đơn của tôi").
 */
export function leaveOnBehalfPeople(
  employees: { userId: string; displayName: string; role: UserRole; disabledAt: string | null }[],
  viewer: { id: string; role: UserRole }
) {
  return employees
    .filter(
      (e) =>
        !e.disabledAt &&
        e.userId !== viewer.id &&
        (viewer.role === 'Owner' || (viewer.role === 'Manager' && e.role === 'Staff'))
    )
    .sort((a, b) => a.displayName.localeCompare(b.displayName, 'vi'));
}

// ----------------------------------------------------------------------
// Bảng công.

/** "35 phút · 3 lần"; 0 → "—". */
export function formatLateness(minutes: number, count: number) {
  if (!minutes && !count) return '—';
  return `${minutes} phút · ${count} lần`;
}

/** Số ngày cho ô bảng công: 0 → "—", còn lại "1,5". */
export function formatDayCell(days: number) {
  return days ? String(days).replace('.', ',') : '—';
}

/** Dòng tổng của bảng công quán (cộng công, muộn / sớm, ca, ngày nghỉ trong tháng). */
export function timesheetTotals(rows: TimesheetRow[]) {
  return rows.reduce(
    (t, r) => ({
      workedMinutes: t.workedMinutes + r.workedMinutes,
      lateMinutes: t.lateMinutes + r.lateMinutes,
      lateCount: t.lateCount + r.lateCount,
      earlyMinutes: t.earlyMinutes + r.earlyMinutes,
      earlyCount: t.earlyCount + r.earlyCount,
      scheduledShifts: t.scheduledShifts + r.scheduledShifts,
      absentShifts: t.absentShifts + r.absentShifts,
      leaveShifts: t.leaveShifts + r.leaveShifts,
      annualDays: t.annualDays + r.leave.annualDays,
      unpaidDays: t.unpaidDays + r.leave.unpaidDays,
      sickDays: t.sickDays + r.leave.sickDays,
      unapprovedCount: t.unapprovedCount + r.unapprovedCount,
      openCount: t.openCount + r.openCount,
    }),
    {
      workedMinutes: 0,
      lateMinutes: 0,
      lateCount: 0,
      earlyMinutes: 0,
      earlyCount: 0,
      scheduledShifts: 0,
      absentShifts: 0,
      leaveShifts: 0,
      annualDays: 0,
      unpaidDays: 0,
      sickDays: 0,
      unapprovedCount: 0,
      openCount: 0,
    }
  );
}
