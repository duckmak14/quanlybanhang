'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import MenuItem from '@mui/material/MenuItem';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import TableContainer from '@mui/material/TableContainer';
import FormControlLabel from '@mui/material/FormControlLabel';

import { useResponsive } from 'src/hooks/use-responsive';

import {
  copyWorkWeek,
  errorMessage,
  createWorkShift,
  updateWorkShift,
  deleteWorkShift,
  useShiftTemplates,
  createShiftTemplate,
  updateShiftTemplate,
  type UpdateWorkShiftInput,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import type { WorkShift, ShiftTemplate, CopyWeekResult } from 'src/types/api';

import {
  addDays,
  dayMonth,
  weekLabel,
  weekdayShort,
  shiftMinutes,
  formatDuration,
  formatShiftTime,
  validateTemplate,
  type TemplateForm,
  validateShiftTime,
} from './utils';

// ----------------------------------------------------------------------

const TIME_INPUT = { type: 'time', slotProps: { inputLabel: { shrink: true }, htmlInput: { step: 300 } } };

/** Thời lượng ca để hiện dưới ô giờ. */
function durationHint(start: string, end: string, brk: string) {
  const total = shiftMinutes(start, end);
  if (total === null) return ' ';
  const work = total - (Number(brk) || 0);
  return `Ca ${formatDuration(total)}${work > 0 && work !== total ? `, làm ${formatDuration(work)}` : ''}`;
}

export type ShiftTarget =
  | { mode: 'new'; userId: string; workDate: string }
  | { mode: 'edit'; shift: WorkShift };

/**
 * Xếp ca mới (từ ca mẫu hoặc giờ tự đặt) / sửa / xoá ca. Lỗi backend (trùng giờ kể cả quán khác, ca đã chấm công,
 * người không gán quán) hiện ngay trong hộp.
 */
export function ShiftDialog({
  shopId,
  target,
  people,
  onClose,
  onSaved,
}: {
  shopId: string;
  target: ShiftTarget;
  people: { userId: string; displayName: string }[];
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const fullScreen = !useResponsive('up', 'sm');
  const { templates } = useShiftTemplates(shopId);
  const active = templates.filter((t) => t.active);
  const editing = target.mode === 'edit' ? target.shift : null;
  const locked = !!editing?.hasAttendance;

  const [userId, setUserId] = useState(editing?.userId ?? (target.mode === 'new' ? target.userId : ''));
  const [workDate, setWorkDate] = useState(
    editing?.workDate ?? (target.mode === 'new' ? target.workDate : '')
  );
  // Ca mới: '' = chưa chọn, 'custom' = giờ tự đặt, còn lại id ca mẫu.
  const [templateId, setTemplateId] = useState(editing ? 'custom' : '');
  const [form, setForm] = useState({
    startTime: editing?.startTime ?? '',
    endTime: editing?.endTime ?? '',
    breakMinutes: String(editing?.breakMinutes ?? 0),
    name: editing?.name ?? '',
  });
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const template = active.find((t) => t.id === templateId) ?? null;
  const usingTemplate = !editing && !!template;
  const timeError = usingTemplate ? null : validateShiftTime(form);
  const ready = !!userId && !!workDate && (usingTemplate || (templateId !== '' && !timeError));

  const pickTemplate = (id: string) => {
    setTemplateId(id);
    const t = active.find((x) => x.id === id);
    if (t)
      setForm({
        startTime: t.startTime,
        endTime: t.endTime,
        breakMinutes: String(t.breakMinutes),
        name: t.name,
      });
  };

  // Danh sách người: thêm người của ca đang sửa nếu không còn trong danh sách xếp được.
  const options =
    editing && !people.some((p) => p.userId === editing.userId)
      ? [...people, { userId: editing.userId, displayName: editing.userName }]
      : people;

  const run = async (fn: () => Promise<unknown>, done: string) => {
    setSaving(true);
    setError(null);
    try {
      await fn();
      enqueueSnackbar(done);
      onSaved();
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const save = () => {
    const brk = Number(form.breakMinutes) || 0;
    if (!editing) {
      const input = usingTemplate
        ? { userId, workDate, templateId: template!.id }
        : {
            userId,
            workDate,
            startTime: form.startTime,
            endTime: form.endTime,
            breakMinutes: brk,
            ...(form.name.trim() ? { name: form.name.trim() } : {}),
          };
      run(() => createWorkShift(shopId, input), 'Đã xếp ca.');
      return;
    }
    const input: UpdateWorkShiftInput = {};
    if (userId !== editing.userId) input.userId = userId;
    if (workDate !== editing.workDate) input.workDate = workDate;
    if (form.startTime !== editing.startTime) input.startTime = form.startTime;
    if (form.endTime !== editing.endTime) input.endTime = form.endTime;
    if (brk !== editing.breakMinutes) input.breakMinutes = brk;
    if (form.name.trim() !== (editing.name ?? '')) input.name = form.name.trim();
    if (!Object.keys(input).length) {
      onClose();
      return;
    }
    run(() => updateWorkShift(editing.id, input), 'Đã sửa ca.');
  };

  const setField = (key: keyof typeof form) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setForm((f) => ({ ...f, [key]: e.target.value }));

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen}>
      <DialogTitle>{editing ? 'Sửa ca' : 'Xếp ca'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          {editing?.leaveRequestId && (
            <Alert severity="warning">Ca này nằm trong đơn nghỉ đã duyệt (nghỉ có đơn).</Alert>
          )}
          {locked && (
            <Alert severity="info">
              Ca đã có lượt chấm công: chỉ sửa được giờ, không đổi người / ngày, không xoá.
            </Alert>
          )}
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
            <TextField
              select
              label="Nhân viên"
              value={userId}
              disabled={locked || !!editing?.leaveRequestId}
              onChange={(e) => setUserId(e.target.value)}
              sx={{ flex: 1 }}
            >
              {options.map((p) => (
                <MenuItem key={p.userId} value={p.userId}>
                  {p.displayName}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              type="date"
              label="Ngày bắt đầu ca"
              value={workDate}
              disabled={locked}
              onChange={(e) => setWorkDate(e.target.value)}
              slotProps={{ inputLabel: { shrink: true } }}
              sx={{ width: { sm: 190 } }}
            />
          </Stack>

          <TextField
            select
            label={editing ? 'Lấy giờ từ ca mẫu (tuỳ chọn)' : 'Ca'}
            value={editing ? '' : templateId}
            onChange={(e) => pickTemplate(e.target.value)}
            helperText={
              !active.length ? 'Quán chưa có ca mẫu: đặt giờ tự do hoặc thêm ở nút "Ca mẫu".' : ' '
            }
          >
            {active.map((t) => (
              <MenuItem key={t.id} value={t.id}>
                {t.name} · {formatShiftTime(t.startTime, t.endTime)}
              </MenuItem>
            ))}
            {!editing && <MenuItem value="custom">Giờ tự đặt…</MenuItem>}
          </TextField>

          {(editing || templateId === 'custom') && (
            <>
              <Stack direction="row" spacing={2}>
                <TextField
                  label="Giờ vào"
                  value={form.startTime}
                  onChange={setField('startTime')}
                  {...TIME_INPUT}
                  sx={{ flex: 1 }}
                />
                <TextField
                  label="Giờ ra"
                  value={form.endTime}
                  onChange={setField('endTime')}
                  {...TIME_INPUT}
                  sx={{ flex: 1 }}
                />
              </Stack>
              <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
                <TextField
                  label="Nghỉ giữa ca (phút)"
                  value={form.breakMinutes}
                  onChange={setField('breakMinutes')}
                  slotProps={{ htmlInput: { inputMode: 'numeric' } }}
                  sx={{ width: { sm: 180 } }}
                />
                <TextField
                  label="Tên ca (tuỳ chọn)"
                  value={form.name}
                  onChange={setField('name')}
                  slotProps={{ htmlInput: { maxLength: 50 } }}
                  sx={{ flex: 1 }}
                />
              </Stack>
              <Typography
                variant="caption"
                sx={{ color: timeError && form.startTime && form.endTime ? 'error.main' : 'text.secondary' }}
              >
                {timeError && form.startTime && form.endTime
                  ? timeError
                  : durationHint(form.startTime, form.endTime, form.breakMinutes)}
                {' · Giờ ra ≤ giờ vào: ca qua nửa đêm, tính vào ngày bắt đầu.'}
              </Typography>
            </>
          )}

          {usingTemplate && (
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              {formatShiftTime(template!.startTime, template!.endTime)} · nghỉ {template!.breakMinutes}{' '}
              phút. {durationHint(template!.startTime, template!.endTime, String(template!.breakMinutes))}
            </Typography>
          )}

          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        {editing && !locked && (
          <Button
            color="error"
            disabled={saving}
            onClick={() =>
              confirmDelete
                ? run(() => deleteWorkShift(editing.id), 'Đã xoá ca.')
                : setConfirmDelete(true)
            }
            sx={{ mr: 'auto' }}
          >
            {confirmDelete ? 'Bấm lần nữa để xoá' : 'Xoá ca'}
          </Button>
        )}
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Huỷ
        </Button>
        <Button variant="contained" loading={saving} disabled={!ready} onClick={save}>
          {editing ? 'Lưu' : 'Xếp ca'}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------

/** Chép mọi ca của tuần trước sang tuần đang xem; hiện danh sách ca bỏ qua (trùng giờ, không còn gán quán…). */
export function CopyWeekDialog({
  shopId,
  shopName,
  monday,
  onClose,
  onSaved,
}: {
  shopId: string;
  shopName: string;
  monday: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const fromWeek = addDays(monday, -7);
  const [result, setResult] = useState<CopyWeekResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const copy = async () => {
    setSaving(true);
    setError(null);
    try {
      setResult(await copyWorkWeek(shopId, fromWeek, monday));
      onSaved();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>Chép lịch tuần trước</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          {!result ? (
            <Typography variant="body2">
              Chép mọi ca của <strong>{shopName}</strong> tuần {weekLabel(fromWeek)} sang tuần{' '}
              <strong>{weekLabel(monday)}</strong> (cùng người, cùng giờ). Ca đã có ở tuần này được
              giữ; ca trùng giờ hoặc người không còn làm ở quán sẽ bỏ qua.
            </Typography>
          ) : (
            <>
              <Alert severity={result.skipped.length ? 'warning' : 'success'}>
                Đã chép {result.created} ca
                {result.skipped.length ? `, bỏ qua ${result.skipped.length} ca.` : '.'}
              </Alert>
              {!!result.skipped.length && (
                <TableContainer>
                  <Table size="small">
                    <TableHead>
                      <TableRow>
                        <TableCell>Ngày</TableCell>
                        <TableCell>Nhân viên</TableCell>
                        <TableCell>Lý do</TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {result.skipped.map((s, i) => (
                        <TableRow key={`${s.userId}-${s.workDate}-${i}`}>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {weekdayShort(s.workDate)} {dayMonth(s.workDate)}
                            {s.name && (
                              <Typography variant="caption" sx={{ display: 'block' }}>
                                {s.name}
                              </Typography>
                            )}
                          </TableCell>
                          <TableCell>{s.userName}</TableCell>
                          <TableCell>{s.reason}</TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </TableContainer>
              )}
            </>
          )}
          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          {result ? 'Đóng' : 'Huỷ'}
        </Button>
        {!result && (
          <Button variant="contained" loading={saving} onClick={copy}>
            Chép
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------

const EMPTY_TEMPLATE: TemplateForm & { sortOrder: string; active: boolean } = {
  name: '',
  startTime: '',
  endTime: '',
  breakMinutes: '0',
  sortOrder: '0',
  active: true,
};

/** Ca mẫu của quán: thêm / sửa / ngừng (không xoá). Sửa ca mẫu không đổi các ca đã xếp. */
export function TemplatesDialog({
  shopId,
  shopName,
  canEdit,
  onClose,
}: {
  shopId: string;
  shopName: string;
  canEdit: boolean;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const fullScreen = !useResponsive('up', 'sm');
  const { templates, isLoading, mutate } = useShiftTemplates(shopId);
  const [editing, setEditing] = useState<ShiftTemplate | 'new' | null>(null);
  const [form, setForm] = useState(EMPTY_TEMPLATE);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const formError = validateTemplate(form);
  const sortOk = /^-?\d+$/.test(form.sortOrder.trim());

  const open = (t: ShiftTemplate | 'new') => {
    setEditing(t);
    setError(null);
    setForm(
      t === 'new'
        ? { ...EMPTY_TEMPLATE, sortOrder: String(templates.length) }
        : {
            name: t.name,
            startTime: t.startTime,
            endTime: t.endTime,
            breakMinutes: String(t.breakMinutes),
            sortOrder: String(t.sortOrder),
            active: t.active,
          }
    );
  };

  const save = async () => {
    if (!editing) return;
    setSaving(true);
    setError(null);
    const input = {
      name: form.name.trim(),
      startTime: form.startTime,
      endTime: form.endTime,
      breakMinutes: Number(form.breakMinutes) || 0,
      sortOrder: Number(form.sortOrder),
      active: form.active,
    };
    try {
      if (editing === 'new') await createShiftTemplate(shopId, input);
      else await updateShiftTemplate(editing.id, input);
      enqueueSnackbar(`Đã lưu ca mẫu ${input.name}.`);
      setEditing(null);
      mutate();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const setField = (key: keyof TemplateForm | 'sortOrder') => (e: React.ChangeEvent<HTMLInputElement>) =>
    setForm((f) => ({ ...f, [key]: e.target.value }));

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen}>
      <DialogTitle>Ca mẫu · {shopName}</DialogTitle>
      <DialogContent>
        {!editing ? (
          <Stack spacing={2}>
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              Ca mẫu giúp xếp lịch nhanh. Sửa ca mẫu không đổi các ca đã xếp.
            </Typography>
            <TableContainer>
              <Table size="small">
                <TableHead>
                  <TableRow>
                    <TableCell>Ca</TableCell>
                    <TableCell>Giờ</TableCell>
                    <TableCell>Nghỉ</TableCell>
                    {canEdit && <TableCell width={48} />}
                  </TableRow>
                </TableHead>
                <TableBody>
                  {templates.map((t) => (
                    <TableRow key={t.id}>
                      <TableCell>
                        {t.name} {!t.active && <Label>Đã ngừng</Label>}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {formatShiftTime(t.startTime, t.endTime)}
                      </TableCell>
                      <TableCell>{t.breakMinutes} phút</TableCell>
                      {canEdit && (
                        <TableCell>
                          <IconButton aria-label={`Sửa ca mẫu ${t.name}`} onClick={() => open(t)}>
                            <Iconify icon="solar:pen-bold" />
                          </IconButton>
                        </TableCell>
                      )}
                    </TableRow>
                  ))}
                  {!isLoading && !templates.length && (
                    <TableRow>
                      <TableCell colSpan={4}>
                        <Typography variant="body2" sx={{ color: 'text.secondary', py: 1 }}>
                          Chưa có ca mẫu.
                        </Typography>
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          </Stack>
        ) : (
          <Stack spacing={2.5} sx={{ pt: 1 }}>
            <TextField
              label="Tên ca"
              value={form.name}
              onChange={setField('name')}
              placeholder="Sáng, Chiều, Tối…"
              slotProps={{ htmlInput: { maxLength: 50 } }}
            />
            <Stack direction="row" spacing={2}>
              <TextField
                label="Giờ vào"
                value={form.startTime}
                onChange={setField('startTime')}
                {...TIME_INPUT}
                sx={{ flex: 1 }}
              />
              <TextField
                label="Giờ ra"
                value={form.endTime}
                onChange={setField('endTime')}
                {...TIME_INPUT}
                sx={{ flex: 1 }}
              />
            </Stack>
            <Stack direction="row" spacing={2}>
              <TextField
                label="Nghỉ giữa ca (phút)"
                value={form.breakMinutes}
                onChange={setField('breakMinutes')}
                slotProps={{ htmlInput: { inputMode: 'numeric' } }}
                sx={{ flex: 1 }}
              />
              <TextField
                label="Thứ tự"
                value={form.sortOrder}
                onChange={setField('sortOrder')}
                error={!sortOk}
                slotProps={{ htmlInput: { inputMode: 'numeric' } }}
                sx={{ width: 110 }}
              />
            </Stack>
            <Typography
              variant="caption"
              sx={{ color: formError && form.startTime && form.endTime ? 'error.main' : 'text.secondary' }}
            >
              {formError && form.startTime && form.endTime && form.name.trim()
                ? formError
                : durationHint(form.startTime, form.endTime, form.breakMinutes)}
              {' · Giờ ra ≤ giờ vào: ca qua nửa đêm.'}
            </Typography>
            <FormControlLabel
              control={
                <Switch
                  checked={form.active}
                  onChange={(e) => setForm((f) => ({ ...f, active: e.target.checked }))}
                />
              }
              label="Đang dùng"
            />
            {error && <Alert severity="error">{error}</Alert>}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        {!editing ? (
          <>
            {canEdit && (
              <Button
                startIcon={<Iconify icon="mingcute:add-line" />}
                onClick={() => open('new')}
                sx={{ mr: 'auto' }}
              >
                Thêm ca mẫu
              </Button>
            )}
            <Button color="inherit" variant="outlined" onClick={onClose}>
              Đóng
            </Button>
          </>
        ) : (
          <>
            <Button color="inherit" variant="outlined" onClick={() => setEditing(null)}>
              Quay lại
            </Button>
            <Button
              variant="contained"
              loading={saving}
              disabled={!!formError || !sortOk}
              onClick={save}
            >
              Lưu
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}

/** Ô nhỏ mô tả ngày, dùng trong tiêu đề cột. */
export function DayHeader({ date, today }: { date: string; today: boolean }) {
  return (
    <Box sx={{ textAlign: 'center', color: today ? 'primary.main' : undefined }}>
      <Typography variant="subtitle2">{weekdayShort(date)}</Typography>
      <Typography variant="caption">{dayMonth(date)}</Typography>
    </Box>
  );
}

