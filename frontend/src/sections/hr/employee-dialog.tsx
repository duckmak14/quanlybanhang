'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Divider from '@mui/material/Divider';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';

import { useResponsive } from 'src/hooks/use-responsive';

import { useAuthContext } from 'src/auth/hooks';
import {
  useEmployee,
  errorMessage,
  updateEmployee,
  updateMyProfile,
  setLeaveAllowance,
  type EmployeeProfileInput,
} from 'src/api/tenant';

import Label from 'src/components/label';
import { useSnackbar } from 'src/components/snackbar';

import {
  type Gender,
  ROLE_LABELS,
  type Employee,
  GENDER_LABELS,
  type LeaveAllowance,
} from 'src/types/api';

import {
  todayIn,
  fullDate,
  formatDays,
  changedFields,
  profileFormOf,
  parseLeaveDays,
  validateProfile,
  type ProfileForm,
} from './utils';

// ----------------------------------------------------------------------

/**
 * Hồ sơ một người (Q4): Chủ quán sửa mọi trường (kể cả CCCD / STK) và phép năm; Quản lý chỉ xem; người xem hồ sơ
 * của chính mình tự sửa SĐT, địa chỉ, liên hệ khẩn cấp (`PATCH /api/me/profile`). Server lọc trường nhạy cảm.
 */
export function EmployeeDialog({
  employee,
  shopNames,
  onClose,
  onSaved,
}: {
  employee: Employee;
  shopNames: (ids: string[]) => string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { user, refreshUser } = useAuthContext();
  const fullScreen = !useResponsive('up', 'sm');
  const isOwner = user?.role === 'Owner';
  const isSelf = user?.id === employee.userId;
  const { employee: detail, mutate } = useEmployee(employee.userId);
  const current = detail ?? employee;

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="md" fullScreen={fullScreen}>
      <DialogTitle>
        {current.displayName}{' '}
        <Typography component="span" variant="body2" sx={{ color: 'text.secondary' }}>
          @{current.username} · {ROLE_LABELS[current.role]}
        </Typography>{' '}
        {current.disabledAt && <Label color="error">Đã khoá</Label>}
      </DialogTitle>
      {isOwner ? (
        <OwnerForm
          key={detail ? 'detail' : 'list'}
          employee={current}
          isSelf={isSelf}
          shopNames={shopNames}
          leave={detail?.leaveAllowance ?? null}
          timezone={user?.tenant.timezone}
          onClose={onClose}
          onSaved={async () => {
            await mutate();
            if (isSelf) refreshUser();
            onSaved();
          }}
        />
      ) : (
        <ReadOnlyProfile
          employee={current}
          isSelf={isSelf}
          shopNames={shopNames}
          leave={detail?.leaveAllowance ?? null}
          onClose={onClose}
          onSaved={async () => {
            await mutate();
            refreshUser();
            onSaved();
          }}
        />
      )}
    </Dialog>
  );
}

// ----------------------------------------------------------------------

function Field({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <Box>
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        {label}
      </Typography>
      <Typography variant="body2" sx={{ wordBreak: 'break-word' }}>
        {value || '—'}
      </Typography>
    </Box>
  );
}

const GRID_SX = {
  display: 'grid',
  gap: 2,
  gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, 1fr)', md: 'repeat(3, 1fr)' },
} as const;

type ContactForm = { phone: string; address: string; emergencyName: string; emergencyPhone: string };

const contactOf = (e: Employee): ContactForm => ({
  phone: e.phone ?? '',
  address: e.address ?? '',
  emergencyName: e.emergencyName ?? '',
  emergencyPhone: e.emergencyPhone ?? '',
});

/** Quản lý / Nhân viên: xem; hồ sơ của chính mình sửa được phần liên hệ. */
function ReadOnlyProfile({
  employee,
  isSelf,
  shopNames,
  leave,
  onClose,
  onSaved,
}: {
  employee: Employee;
  isSelf: boolean;
  shopNames: (ids: string[]) => string;
  leave: LeaveAllowance | null;
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [form, setForm] = useState<ContactForm>(() => contactOf(employee));
  const [saving, setSaving] = useState(false);
  const errors = validateProfile(form);
  const changes = changedFields(form, contactOf(employee));
  const dirty = Object.keys(changes).length > 0;

  const save = async () => {
    setSaving(true);
    try {
      // Server chuẩn hoá (SĐT bỏ dấu cách…): hiện lại giá trị đã lưu.
      setForm(contactOf(await updateMyProfile(changes)));
      enqueueSnackbar('Đã lưu thông tin liên hệ.');
      await onSaved();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  const set = (key: keyof ContactForm) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setForm((f) => ({ ...f, [key]: e.target.value }));

  return (
    <>
      <DialogContent>
        <Stack spacing={3} sx={{ pt: 1 }}>
          <Box sx={GRID_SX}>
            <Field label="Chức danh" value={employee.jobTitle} />
            <Field label="Quán" value={shopNames(employee.shopIds)} />
            <Field label="Email" value={employee.email} />
            <Field label="Ngày sinh" value={employee.birthDate && fullDate(employee.birthDate)} />
            <Field label="Giới tính" value={employee.gender && GENDER_LABELS[employee.gender]} />
            <Field label="Ngày vào làm" value={employee.hiredOn && fullDate(employee.hiredOn)} />
            {employee.leftOn && <Field label="Ngày nghỉ việc" value={fullDate(employee.leftOn)} />}
            {leave && (
              <Field
                label={`Phép năm ${leave.year}`}
                value={`${formatDays(leave.days)} ngày${leave.custom ? '' : ' (mặc định)'}`}
              />
            )}
            {employee.note && <Field label="Ghi chú" value={employee.note} />}
          </Box>

          <Divider />
          {isSelf ? (
            <>
              <Typography variant="subtitle2">Liên hệ (bạn tự sửa được)</Typography>
              <Box sx={{ ...GRID_SX, gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, 1fr)' } }}>
                <TextField
                  label="Số điện thoại"
                  value={form.phone}
                  onChange={set('phone')}
                  error={!!errors.phone}
                  helperText={errors.phone}
                  slotProps={{ htmlInput: { inputMode: 'tel' } }}
                />
                <TextField
                  label="Địa chỉ"
                  value={form.address}
                  onChange={set('address')}
                  error={!!errors.address}
                  helperText={errors.address}
                />
                <TextField
                  label="Người liên hệ khẩn cấp"
                  value={form.emergencyName}
                  onChange={set('emergencyName')}
                />
                <TextField
                  label="SĐT khẩn cấp"
                  value={form.emergencyPhone}
                  onChange={set('emergencyPhone')}
                  error={!!errors.emergencyPhone}
                  helperText={errors.emergencyPhone}
                  slotProps={{ htmlInput: { inputMode: 'tel' } }}
                />
              </Box>
              <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                Số CCCD và tài khoản ngân hàng chỉ Chủ quán xem / sửa. Thông tin khác cần đổi: báo
                Chủ quán.
              </Typography>
            </>
          ) : (
            <Box sx={GRID_SX}>
              <Field label="Điện thoại" value={employee.phone} />
              <Field label="Địa chỉ" value={employee.address} />
              <Field
                label="Liên hệ khẩn cấp"
                value={[employee.emergencyName, employee.emergencyPhone].filter(Boolean).join(' · ')}
              />
            </Box>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
        {isSelf && (
          <Button
            variant="contained"
            loading={saving}
            disabled={!dirty || Object.keys(errors).length > 0}
            onClick={save}
          >
            Lưu
          </Button>
        )}
      </DialogActions>
    </>
  );
}

// ----------------------------------------------------------------------

/** Chủ quán: sửa toàn bộ hồ sơ + phép năm. */
function OwnerForm({
  employee,
  isSelf,
  shopNames,
  leave,
  timezone,
  onClose,
  onSaved,
}: {
  employee: Employee;
  isSelf: boolean;
  shopNames: (ids: string[]) => string;
  leave: LeaveAllowance | null;
  timezone: string | undefined;
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const original = profileFormOf(employee);
  const [form, setForm] = useState<ProfileForm>(original);
  // SĐT nằm ở tài khoản: Chủ quán sửa SĐT của mình ở đây, của người khác ở màn Người dùng.
  const [phone, setPhone] = useState(employee.phone ?? '');
  const [saving, setSaving] = useState(false);
  const errors = validateProfile(isSelf ? { ...form, phone } : form);
  const changes = changedFields(form, original);
  const phoneChanged = isSelf && phone.trim() !== (employee.phone ?? '');
  const dirty = Object.keys(changes).length > 0 || phoneChanged;

  const set =
    (key: keyof ProfileForm) => (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) =>
      setForm((f) => ({ ...f, [key]: e.target.value }));

  const save = async () => {
    setSaving(true);
    try {
      if (Object.keys(changes).length) {
        const input = changes as Partial<EmployeeProfileInput>;
        if (input.idNumber) input.idNumber = input.idNumber.replace(/\s/g, '');
        if (input.bankAccountNo) input.bankAccountNo = input.bankAccountNo.replace(/\s/g, '');
        // Server chuẩn hoá (CCCD, STK bỏ dấu cách, viết hoa…): hiện lại giá trị đã lưu.
        setForm(profileFormOf(await updateEmployee(employee.userId, input)));
      }
      if (phoneChanged) setPhone((await updateMyProfile({ phone: phone.trim() })).phone ?? '');
      enqueueSnackbar(`Đã lưu hồ sơ ${employee.displayName}.`);
      await onSaved();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  const text = (key: keyof ProfileForm, label: string, extra: object = {}) => (
    <TextField
      label={label}
      value={form[key]}
      onChange={set(key)}
      error={!!errors[key]}
      helperText={errors[key]}
      {...extra}
    />
  );
  const date = (key: keyof ProfileForm, label: string) =>
    text(key, label, { type: 'date', slotProps: { inputLabel: { shrink: true } } });

  return (
    <>
      <DialogContent>
        <Stack spacing={3} sx={{ pt: 1 }}>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Quán: {shopNames(employee.shopIds)}. Họ tên, email, vai trò, quán: sửa ở màn Người dùng.
          </Typography>
          <Box sx={GRID_SX}>
            {text('jobTitle', 'Chức danh', { placeholder: 'Pha chế, thu ngân…' })}
            {date('birthDate', 'Ngày sinh')}
            <TextField
              select
              label="Giới tính"
              value={form.gender}
              onChange={(e) => setForm((f) => ({ ...f, gender: e.target.value }))}
            >
              <MenuItem value="">—</MenuItem>
              {(Object.keys(GENDER_LABELS) as Gender[]).map((g) => (
                <MenuItem key={g} value={g}>
                  {GENDER_LABELS[g]}
                </MenuItem>
              ))}
            </TextField>
            {date('hiredOn', 'Ngày vào làm')}
            {date('leftOn', 'Ngày nghỉ việc')}
            {isSelf ? (
              <TextField
                label="Số điện thoại"
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                error={!!errors.phone}
                helperText={errors.phone}
                slotProps={{ htmlInput: { inputMode: 'tel' } }}
              />
            ) : (
              <Field label="Điện thoại" value={employee.phone} />
            )}
          </Box>
          {text('address', 'Địa chỉ')}
          <Box sx={{ ...GRID_SX, gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, 1fr)' } }}>
            {text('emergencyName', 'Người liên hệ khẩn cấp')}
            {text('emergencyPhone', 'SĐT khẩn cấp', {
              slotProps: { htmlInput: { inputMode: 'tel' } },
            })}
          </Box>

          <Divider />
          <Typography variant="subtitle2">Giấy tờ và tài khoản nhận lương (chỉ Chủ quán)</Typography>
          <Box sx={GRID_SX}>
            {text('idNumber', 'Số CCCD', {
              slotProps: { htmlInput: { inputMode: 'numeric', autoComplete: 'off' } },
            })}
            {text('bankBin', 'Mã ngân hàng (BIN)', {
              placeholder: '970436',
              slotProps: { htmlInput: { inputMode: 'numeric', maxLength: 6, autoComplete: 'off' } },
            })}
            {text('bankAccountNo', 'Số tài khoản', {
              slotProps: { htmlInput: { autoComplete: 'off' } },
            })}
            {text('bankAccountName', 'Tên chủ tài khoản', {
              slotProps: { htmlInput: { autoComplete: 'off' } },
            })}
          </Box>
          {text('note', 'Ghi chú', { multiline: true, minRows: 2 })}

          <Divider />
          <LeaveAllowanceEditor
            userId={employee.userId}
            leave={leave}
            timezone={timezone}
            onSaved={onSaved}
          />
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          loading={saving}
          disabled={!dirty || Object.keys(errors).length > 0}
          onClick={save}
        >
          Lưu hồ sơ
        </Button>
      </DialogActions>
    </>
  );
}

/**
 * Phép năm theo năm (Q25): số riêng hoặc theo mặc định cửa hàng. Hồ sơ chỉ trả phép năm hiện tại; năm khác chỉ biết
 * sau khi đặt (backend chưa có API đọc năm khác).
 */
function LeaveAllowanceEditor({
  userId,
  leave,
  timezone,
  onSaved,
}: {
  userId: string;
  leave: LeaveAllowance | null;
  timezone: string | undefined;
  onSaved: () => Promise<void>;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const thisYear = Number(todayIn(timezone).slice(0, 4));
  const [year, setYear] = useState(thisYear);
  const [text, setText] = useState('');
  const [saving, setSaving] = useState(false);
  const [lastSet, setLastSet] = useState<LeaveAllowance | null>(null);
  const days = parseLeaveDays(text);
  const shown = lastSet?.year === year ? lastSet : leave?.year === year ? leave : null;

  const save = async (value: number | null) => {
    setSaving(true);
    try {
      const res = await setLeaveAllowance(userId, year, value);
      setLastSet(res);
      setText('');
      enqueueSnackbar(
        `Phép năm ${res.year}: ${formatDays(res.days)} ngày${res.custom ? '' : ' (mặc định)'}.`
      );
      if (res.year === leave?.year) await onSaved();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Stack spacing={1.5}>
      <Typography variant="subtitle2">Phép năm</Typography>
      {shown ? (
        <Alert severity="info" sx={{ py: 0 }}>
          Năm {shown.year}: <strong>{formatDays(shown.days)} ngày</strong>
          {shown.custom ? ' (số riêng)' : ' (theo phép mặc định của cửa hàng)'}.
        </Alert>
      ) : (
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          Năm {year}: chưa có số riêng thì theo phép mặc định của cửa hàng.
        </Typography>
      )}
      <Stack direction={{ xs: 'column', sm: 'row' }} spacing={1.5} sx={{ alignItems: { sm: 'center' } }}>
        <TextField
          select
          size="small"
          label="Năm"
          value={year}
          onChange={(e) => setYear(Number(e.target.value))}
          sx={{ minWidth: 110 }}
        >
          {[thisYear - 1, thisYear, thisYear + 1].map((y) => (
            <MenuItem key={y} value={y}>
              {y}
            </MenuItem>
          ))}
        </TextField>
        <TextField
          size="small"
          label="Số ngày"
          value={text}
          onChange={(e) => setText(e.target.value)}
          error={!!text && days === null}
          helperText={text && days === null ? '0–366, bước 0,5' : undefined}
          slotProps={{ htmlInput: { inputMode: 'decimal' } }}
          sx={{ width: { sm: 130 } }}
        />
        <Button
          variant="outlined"
          loading={saving}
          disabled={days === null}
          onClick={() => save(days)}
        >
          Đặt số riêng
        </Button>
        <Button color="inherit" disabled={saving} onClick={() => save(null)}>
          Về mặc định
        </Button>
      </Stack>
    </Stack>
  );
}
