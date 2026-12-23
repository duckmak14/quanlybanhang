'use client';

import { useMemo, useState } from 'react';

import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';

import { useResponsive } from 'src/hooks/use-responsive';

import {
  errorMessage,
  useWorkShifts,
  useMyTimesheet,
  voidAttendance,
  createAttendance,
  updateAttendance,
  type UpdateAttendanceInput,
} from 'src/api/tenant';

import { useSnackbar } from 'src/components/snackbar';

import type { Attendance } from 'src/types/api';

import { fullDate, formatShiftTime } from './utils';
import { PayrollLockedAlert } from '../payroll/components';
import {
  timeIn,
  monthOf,
  timeWithDay,
  reasonError,
  toLocalInput,
  fromLocalInput,
  suggestedOvertime,
  attendanceTimesError,
} from './work-utils';

// ----------------------------------------------------------------------

const DATETIME_INPUT = {
  type: 'datetime-local',
  slotProps: { inputLabel: { shrink: true }, htmlInput: { step: 60 } },
};

export type AttendanceAction = 'edit' | 'approve' | 'overtime' | 'void';

const TITLES: Record<AttendanceAction, string> = {
  edit: 'Sửa giờ chấm công',
  approve: 'Duyệt lượt ngoài lịch',
  overtime: 'Duyệt làm thêm',
  void: 'Huỷ lượt chấm công',
};

/** Tóm tắt lượt ở đầu hộp. */
function AttendanceSummary({ a, timezone }: { a: Attendance; timezone: string }) {
  return (
    <Typography variant="body2" sx={{ color: 'text.secondary' }}>
      <strong>{a.userName}</strong> · {fullDate(a.workDate)} ·{' '}
      {a.shiftId
        ? `${a.shiftName ?? 'Ca tự đặt'} ${timeIn(a.shiftStartsAt, timezone)}–${timeIn(a.shiftEndsAt, timezone)}`
        : 'ngoài lịch'}
      <br />
      Vào {timeWithDay(a.checkInAt, timezone, a.workDate)} · Ra{' '}
      {timeWithDay(a.checkOutAt, timezone, a.workDate)}
    </Typography>
  );
}

/**
 * Sửa giờ / duyệt ngoài lịch (được sửa giờ khi duyệt, Q21) / duyệt làm thêm (chọn phút, Q20) / huỷ lượt. Bắt buộc lý
 * do (Q12). Chỉ gửi trường đổi; lỗi backend hiện trong hộp.
 */
export function AttendanceActionDialog({
  attendance: a,
  action,
  timezone,
  onClose,
  onSaved,
}: {
  attendance: Attendance;
  action: AttendanceAction;
  timezone: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const fullScreen = !useResponsive('up', 'sm');
  const [checkIn, setCheckIn] = useState(toLocalInput(a.checkInAt, timezone));
  const [checkOut, setCheckOut] = useState(toLocalInput(a.checkOutAt, timezone));
  const [overtime, setOvertime] = useState(String(a.overtimeMinutes || suggestedOvertime(a) || ''));
  const [reason, setReason] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const showTimes = action === 'edit' || action === 'approve';
  // Ô chưa đổi giữ nguyên giờ gốc (kể cả giây): không báo lỗi giả, không gửi lại.
  const inChanged = checkIn !== toLocalInput(a.checkInAt, timezone);
  const outChanged = checkOut !== toLocalInput(a.checkOutAt, timezone);
  const inIso = inChanged ? fromLocalInput(checkIn, timezone) : a.checkInAt;
  const outIso = !checkOut ? null : outChanged ? fromLocalInput(checkOut, timezone) : a.checkOutAt;
  const timesError = showTimes
    ? checkOut && !outIso
      ? 'Giờ ra không hợp lệ.'
      : attendanceTimesError(inIso, outIso, new Date())
    : null;
  const overtimeNum = /^\d+$/.test(overtime.trim()) ? Number(overtime) : null;
  const overtimeError =
    action === 'overtime' && (overtimeNum === null || overtimeNum > 1440)
      ? 'Số phút từ 0 đến 1440.'
      : null;
  const removingOut = showTimes && !!a.checkOutAt && !checkOut;
  const formError = removingOut
    ? 'Không xoá được giờ ra.'
    : (timesError ?? overtimeError ?? reasonError(reason));

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const why = reason.trim();
      if (action === 'void') {
        await voidAttendance(a.id, why);
        enqueueSnackbar('Đã huỷ lượt chấm công.');
      } else {
        const input: UpdateAttendanceInput = { reason: why };
        if (showTimes) {
          if (inChanged && inIso) input.checkInAt = inIso;
          if (outChanged && outIso) input.checkOutAt = outIso;
        }
        if (action === 'approve') input.approved = true;
        if (action === 'overtime') input.overtimeMinutes = overtimeNum ?? 0;
        if (Object.keys(input).length === 1) {
          setError('Chưa đổi gì.');
          return;
        }
        await updateAttendance(a.id, input);
        enqueueSnackbar(action === 'approve' ? 'Đã duyệt lượt.' : 'Đã lưu.');
      }
      onSaved();
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen}>
      <DialogTitle>{TITLES[action]}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          <AttendanceSummary a={a} timezone={timezone} />
          {a.payrollLocked && <PayrollLockedAlert months={[monthOf(a.workDate)]} />}
          {action === 'approve' && (
            <Alert severity="info">
              Lượt ngoài lịch chỉ tính công khi được duyệt: công = giờ vào → giờ ra. Có thể sửa giờ
              trước khi duyệt.
            </Alert>
          )}
          {action === 'approve' && !a.checkOutAt && (
            <Alert severity="warning">Lượt chưa có giờ ra: nhập giờ ra để tính công.</Alert>
          )}
          {action === 'void' && (
            <Alert severity="warning">
              Lượt bị huỷ không tính công (vẫn giữ trong lịch sử). Ca có thể được chấm / thêm tay
              lại.
            </Alert>
          )}
          {showTimes && (
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField
                label="Giờ vào"
                value={checkIn}
                onChange={(e) => setCheckIn(e.target.value)}
                {...DATETIME_INPUT}
                sx={{ flex: 1 }}
              />
              <TextField
                label="Giờ ra"
                value={checkOut}
                onChange={(e) => setCheckOut(e.target.value)}
                {...DATETIME_INPUT}
                sx={{ flex: 1 }}
              />
            </Stack>
          )}
          {action === 'overtime' && (
            <TextField
              label="Phút làm thêm được tính"
              value={overtime}
              onChange={(e) => setOvertime(e.target.value)}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
              helperText={`Ra sau cuối ca ${suggestedOvertime(a)} phút. Đặt 0 để bỏ làm thêm.`}
            />
          )}
          <TextField
            label="Lý do (bắt buộc)"
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            multiline
            minRows={2}
            slotProps={{ htmlInput: { maxLength: 200 } }}
            helperText="Ghi vào nhật ký cùng giá trị cũ → mới."
          />
          {(error || (formError && formError !== 'Nhập lý do.')) && (
            <Alert severity="error">{error ?? formError}</Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          color={action === 'void' ? 'error' : 'primary'}
          loading={saving}
          disabled={!!formError}
          onClick={save}
        >
          {action === 'void' ? 'Huỷ lượt' : action === 'approve' ? 'Duyệt' : 'Lưu'}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------

/**
 * Quản lý thêm tay một lượt (Q12): chọn người, ngày, gắn ca của người đó (tuỳ chọn) — không có ca là ngoài lịch,
 * được duyệt luôn. Quản lý không thêm cho chính mình (danh sách đã bỏ, backend vẫn chặn).
 */
export function AddAttendanceDialog({
  shopId,
  people,
  today,
  timezone,
  onClose,
  onSaved,
}: {
  shopId: string;
  people: { userId: string; displayName: string }[];
  today: string;
  timezone: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const fullScreen = !useResponsive('up', 'sm');
  const [userId, setUserId] = useState('');
  const [workDate, setWorkDate] = useState(today);
  const [shiftId, setShiftId] = useState('');
  const [checkIn, setCheckIn] = useState('');
  const [checkOut, setCheckOut] = useState('');
  const [reason, setReason] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const range = useMemo(() => (workDate ? { from: workDate, to: workDate } : null), [workDate]);
  const { shifts } = useWorkShifts(userId ? shopId : null, range);
  // Danh sách lượt có thể trống nên hỏi cờ chốt lương theo tháng của ngày đang chọn.
  const { timesheet } = useMyTimesheet(workDate ? monthOf(workDate) : null);
  const own = shifts.filter((s) => s.userId === userId && !s.hasAttendance);

  const pickShift = (id: string) => {
    setShiftId(id);
    const s = own.find((x) => x.id === id);
    if (s) {
      setCheckIn(toLocalInput(s.startsAt, timezone));
      setCheckOut(toLocalInput(s.endsAt, timezone));
    }
  };

  const inIso = fromLocalInput(checkIn, timezone);
  const outIso = checkOut ? fromLocalInput(checkOut, timezone) : null;
  const formError = !userId
    ? 'Chọn nhân viên.'
    : checkOut && !outIso
      ? 'Giờ ra không hợp lệ.'
      : (attendanceTimesError(inIso, outIso, new Date()) ?? reasonError(reason));

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      await createAttendance(shopId, {
        userId,
        ...(shiftId ? { shiftId } : {}),
        checkInAt: inIso!,
        ...(outIso ? { checkOutAt: outIso } : {}),
        reason: reason.trim(),
      });
      enqueueSnackbar('Đã thêm lượt chấm công.');
      onSaved();
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const quiet = ['Chọn nhân viên.', 'Nhập giờ vào.', 'Nhập lý do.'];

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen}>
      <DialogTitle>Thêm tay lượt chấm công</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
            <TextField
              select
              label="Nhân viên"
              value={userId}
              onChange={(e) => {
                setUserId(e.target.value);
                setShiftId('');
              }}
              sx={{ flex: 1 }}
            >
              {people.map((p) => (
                <MenuItem key={p.userId} value={p.userId}>
                  {p.displayName}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              type="date"
              label="Ngày làm"
              value={workDate}
              onChange={(e) => {
                setWorkDate(e.target.value);
                setShiftId('');
              }}
              slotProps={{ inputLabel: { shrink: true }, htmlInput: { max: today } }}
              sx={{ width: { sm: 190 } }}
            />
          </Stack>
          {timesheet?.payrollLocked && <PayrollLockedAlert months={[timesheet.month]} />}
          <TextField
            select
            label="Ca"
            value={shiftId || 'none'}
            disabled={!userId}
            onChange={(e) => pickShift(e.target.value === 'none' ? '' : e.target.value)}
            helperText={
              userId && !own.length
                ? 'Người này không có ca chưa chấm ở quán ngày này: lượt sẽ là ngoài lịch (được duyệt luôn).'
                : 'Không chọn ca = ngoài lịch, được duyệt luôn.'
            }
          >
            <MenuItem value="none">Ngoài lịch (không gắn ca)</MenuItem>
            {own.map((s) => (
              <MenuItem key={s.id} value={s.id}>
                {s.name ?? 'Ca tự đặt'} · {formatShiftTime(s.startTime, s.endTime)}
                {s.leaveRequestId ? ' · nghỉ có đơn' : ''}
              </MenuItem>
            ))}
          </TextField>
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
            <TextField
              label="Giờ vào"
              value={checkIn}
              onChange={(e) => setCheckIn(e.target.value)}
              {...DATETIME_INPUT}
              sx={{ flex: 1 }}
            />
            <TextField
              label="Giờ ra (tuỳ chọn)"
              value={checkOut}
              onChange={(e) => setCheckOut(e.target.value)}
              {...DATETIME_INPUT}
              sx={{ flex: 1 }}
            />
          </Stack>
          <TextField
            label="Lý do (bắt buộc)"
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            multiline
            minRows={2}
            slotProps={{ htmlInput: { maxLength: 200 } }}
          />
          {(error || (formError && !quiet.includes(formError))) && (
            <Alert severity="error">{error ?? formError}</Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
        <Button variant="contained" loading={saving} disabled={!!formError} onClick={save}>
          Thêm
        </Button>
      </DialogActions>
    </Dialog>
  );
}
