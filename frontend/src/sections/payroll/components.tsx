'use client';

import { useState, type ReactNode } from 'react';

import Link from '@mui/material/Link';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import AlertTitle from '@mui/material/AlertTitle';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';

import { paths } from 'src/routes/paths';
import { RouterLink } from 'src/routes/components';

import { errorMessage } from 'src/api/tenant';
import { useAuthContext } from 'src/auth/hooks';

import Iconify from 'src/components/iconify';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { type Me, ROLE_LABELS, type EmployeePayRate } from 'src/types/api';

import { TOUCH_SX } from '../inventory/components';
import { PAY_TEXT_MAX, isPayrollLocked } from './utils';
import { addMonths, monthLabel } from '../hr/work-utils';
import { lockedMonthOf, monthlyPayrollHref } from './run-utils';

// ----------------------------------------------------------------------
// Dùng chung cho các màn Lương (T3, T4).

/** Khung màn chỉ dành cho Chủ quán: vai trò khác thấy thông báo, `children` không chạy nên không gọi API nào. */
export function PayrollOwnerPage({
  heading,
  children,
}: {
  heading: string;
  children: (user: Me) => ReactNode;
}) {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading={heading}
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Lương' },
          { name: heading },
        ]}
        sx={{ mb: { xs: 2, md: 4 } }}
      />
      {user?.role === 'Owner' ? (
        children(user)
      ) : (
        <Alert severity="info">Chỉ Chủ quán xem và sửa lương.</Alert>
      )}
    </Container>
  );
}

/** Lùi / tiến từng tháng (`yyyy-mm`); `max`: tháng cuối xem được. */
export function MonthStepper({
  month,
  onChange,
  max,
}: {
  month: string;
  onChange: (month: string) => void;
  max?: string;
}) {
  return (
    <Stack direction="row" spacing={0.5} sx={{ alignItems: 'center' }}>
      <IconButton
        aria-label="Tháng trước"
        onClick={() => onChange(addMonths(month, -1))}
        sx={TOUCH_SX}
      >
        <Iconify icon="eva:arrow-ios-back-fill" />
      </IconButton>
      <Typography variant="subtitle1" sx={{ minWidth: 130, textAlign: 'center' }}>
        {monthLabel(month)}
      </Typography>
      <IconButton
        aria-label="Tháng sau"
        disabled={!!max && month >= max}
        onClick={() => onChange(addMonths(month, 1))}
        sx={TOUCH_SX}
      >
        <Iconify icon="eva:arrow-ios-forward-fill" />
      </IconButton>
    </Stack>
  );
}

/** Chọn nhân viên; `allLabel`: thêm lựa chọn "mọi người" (giá trị rỗng) để lọc. */
export function PersonSelect({
  people,
  value,
  onChange,
  allLabel,
  size,
}: {
  people: EmployeePayRate[];
  value: string;
  onChange: (userId: string) => void;
  allLabel?: string;
  size?: 'small' | 'medium';
}) {
  return (
    <TextField
      select
      size={size}
      label="Nhân viên"
      // Danh sách chưa tải xong: để trống, tránh cảnh báo giá trị ngoài danh sách.
      value={people.some((p) => p.userId === value) ? value : ''}
      onChange={(e) => onChange(e.target.value)}
      slotProps={
        allLabel ? { inputLabel: { shrink: true }, select: { displayEmpty: true } } : undefined
      }
      sx={{ minWidth: { sm: 240 } }}
    >
      {allLabel && <MenuItem value="">{allLabel}</MenuItem>}
      {people.map((p) => (
        <MenuItem key={p.userId} value={p.userId}>
          {p.userName}
          {p.disabledAt ? ' (đã khoá)' : p.role !== 'Staff' ? ` (${ROLE_LABELS[p.role]})` : ''}
        </MenuItem>
      ))}
    </TextField>
  );
}

/** Liên kết sang Bảng lương tháng, mở sẵn `month`. */
export function MonthlyPayrollLink({ month }: { month?: string | null }) {
  return (
    <Link component={RouterLink} href={monthlyPayrollHref(month)} sx={{ fontWeight: 600 }}>
      Mở Bảng lương tháng
    </Link>
  );
}

/**
 * Dải cảnh báo ở Chấm công, Đơn nghỉ, Bảng công khi tháng đã chốt lương (Q12). Không nêu số tiền: Quản lý và Nhân viên
 * cũng thấy. `months`: `yyyy-mm`, rỗng thì không hiện; `title`: thay câu đầu khi không biết đúng tháng nào.
 */
export function PayrollLockedAlert({
  months = [],
  title,
  what = 'Sửa ở đây không tự vào lương.',
}: {
  months?: string[];
  title?: string;
  what?: string;
}) {
  const { user } = useAuthContext();
  if (!months.length && !title) return null;
  return (
    <Alert severity="warning">
      {title ?? `${months.map(monthLabel).join(', ')} đã chốt lương.`} {what}{' '}
      {user?.role === 'Owner' ? (
        <>
          Muốn tính lại thì mở lại kỳ lương, hoặc thêm thưởng / phạt vào tháng sau.{' '}
          <MonthlyPayrollLink month={months[months.length - 1]} />
        </>
      ) : (
        'Cần tính lại lương thì báo Chủ quán.'
      )}
    </Alert>
  );
}

/** Lỗi khi ghi dữ liệu lương. Tháng đã chốt: backend nêu tháng và cách xử lý, ở đây thêm `lockedHint` nếu cần. */
export function PayErrorAlert({ error, lockedHint }: { error: unknown; lockedHint?: string }) {
  if (!error) return null;
  if (!isPayrollLocked(error)) return <Alert severity="error">{errorMessage(error)}</Alert>;
  return (
    <Alert severity="warning">
      <AlertTitle>Kỳ lương đã chốt</AlertTitle>
      {errorMessage(error)}
      {lockedHint && ` ${lockedHint}`} <MonthlyPayrollLink month={lockedMonthOf(error)} />
    </Alert>
  );
}

/** Mức lương / phụ cấp có hiệu lực kéo dài nên vướng cả tháng chốt sau ngày áp dụng. */
export const EFFECTIVE_LOCKED_HINT =
  'Mức lương và phụ cấp áp dụng từ một ngày trở đi nên ảnh hưởng mọi tháng sau ngày đó.';

/** Hộp thoại nhập liệu / xác nhận: giữ lỗi trong hộp, gửi xong thì đóng. `reason`: bắt buộc nhập lý do. */
export function PayActionDialog({
  title,
  children,
  submitLabel,
  color = 'primary',
  disabled,
  withReason,
  lockedHint,
  maxWidth = 'xs',
  onSubmit,
  onClose,
}: {
  title: string;
  children?: ReactNode;
  submitLabel: string;
  color?: 'primary' | 'error';
  disabled?: boolean;
  withReason?: boolean;
  lockedHint?: string;
  maxWidth?: 'xs' | 'sm';
  onSubmit: (reason: string) => Promise<void>;
  onClose: () => void;
}) {
  const [reason, setReason] = useState('');
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      await onSubmit(reason.trim());
      onClose();
    } catch (e) {
      setError(e);
      setBusy(false);
    }
  };

  return (
    <Dialog open onClose={busy ? undefined : onClose} fullWidth maxWidth={maxWidth}>
      <DialogTitle>{title}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          {children}
          {withReason && (
            <TextField
              label="Lý do (bắt buộc)"
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              multiline
              minRows={2}
              slotProps={{ htmlInput: { maxLength: PAY_TEXT_MAX } }}
            />
          )}
          <PayErrorAlert error={error} lockedHint={lockedHint} />
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" disabled={busy} onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          color={color}
          loading={busy}
          disabled={disabled || (withReason && !reason.trim())}
          onClick={submit}
        >
          {submitLabel}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

/** Ô ngày `yyyy-mm-dd`. */
export function DateField({
  label,
  value,
  onChange,
  max,
  error,
  helperText,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  max?: string;
  error?: boolean;
  helperText?: ReactNode;
}) {
  return (
    <TextField
      type="date"
      label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      error={error}
      helperText={helperText}
      slotProps={{ inputLabel: { shrink: true }, htmlInput: { max } }}
    />
  );
}
