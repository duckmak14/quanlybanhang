'use client';

import { useMemo, useState } from 'react';

import Tab from '@mui/material/Tab';
import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import MenuItem from '@mui/material/MenuItem';
import Container from '@mui/material/Container';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';

import { paths } from 'src/routes/paths';
import { useSearchParams } from 'src/routes/hooks';

import { useResponsive } from 'src/hooks/use-responsive';

import { useAuthContext } from 'src/auth/hooks';
import {
  useEmployees,
  errorMessage,
  useMyTimesheet,
  useLeaveRequests,
  createLeaveRequest,
  decideLeaveRequest,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import {
  type Me,
  type LeaveKind,
  type LeaveHalf,
  type LeaveStatus,
  type LeaveRequest,
  LEAVE_KIND_LABELS,
  LEAVE_STATUS_LABELS,
} from 'src/types/api';

import { todayIn, formatDays } from '../utils';
import { PayrollLockedAlert } from '../../payroll/components';
import {
  monthOf,
  leaveDays,
  splitAnnual,
  leaveActions,
  type LeaveForm,
  formatDayCount,
  leaveSplitLabel,
  leaveRangeLabel,
  type LeaveAction,
  validateLeaveForm,
  leaveOnBehalfPeople,
} from '../work-utils';

// ----------------------------------------------------------------------

const STATUS_COLORS: Record<LeaveStatus, 'warning' | 'success' | 'error' | 'default'> = {
  pending: 'warning',
  approved: 'success',
  rejected: 'error',
  withdrawn: 'default',
  cancelled: 'default',
};

/**
 * Đơn nghỉ (Q13, Q24–Q27). "Đơn của tôi": tạo đơn (phép năm / không lương / ốm, cả ngày / nửa ngày), xem phép còn lại
 * và phần vượt thành không lương, rút đơn chờ duyệt. "Cần duyệt" (người có đơn duyệt được): duyệt / từ chối, huỷ đơn
 * đã duyệt có lý do, Quản lý+ tạo hộ (kể cả ngày đã qua).
 */
export function LeaveView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  // `?tab=decide`: mở từ danh sách vấn đề trước khi chốt lương.
  const search = useSearchParams();
  const canDecideRole = user?.role === 'Owner' || user?.role === 'Manager';
  const [tab, setTab] = useState<'mine' | 'decide'>(
    canDecideRole && search.get('tab') === 'decide' ? 'decide' : 'mine'
  );
  const [status, setStatus] = useState<LeaveStatus | 'all'>('pending');
  const { leaveRequests, error, isLoading, mutate } = useLeaveRequests();
  const [creating, setCreating] = useState<'self' | 'behalf' | null>(null);
  const [deciding, setDeciding] = useState<{ request: LeaveRequest; action: LeaveAction } | null>(
    null
  );

  if (!user) return null;
  const mine = leaveRequests.filter((r) => r.userId === user.id);
  const decidable = leaveRequests.filter((r) => r.canDecide);
  const pendingCount = decidable.filter((r) => r.status === 'pending').length;
  const list =
    tab === 'mine' ? mine : decidable.filter((r) => status === 'all' || r.status === status);

  return (
    <Container maxWidth={settings.themeStretch ? false : 'lg'}>
      <CustomBreadcrumbs
        heading="Đơn nghỉ"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Nhân sự' },
          { name: 'Đơn nghỉ' },
        ]}
        action={
          <Button
            variant="contained"
            startIcon={<Iconify icon="mingcute:add-line" />}
            onClick={() => setCreating(tab === 'decide' ? 'behalf' : 'self')}
          >
            {tab === 'decide' ? 'Tạo hộ' : 'Xin nghỉ'}
          </Button>
        }
        sx={{ mb: { xs: 2, md: 4 } }}
      />

      {canDecideRole && (
        <Tabs value={tab} onChange={(_, v) => setTab(v)} sx={{ mb: 2 }}>
          <Tab value="mine" label="Đơn của tôi" />
          <Tab value="decide" label={pendingCount ? `Cần duyệt (${pendingCount})` : 'Cần duyệt'} />
        </Tabs>
      )}

      {tab === 'mine' && <MyLeaveSummary user={user} />}
      {tab === 'decide' && (
        <TextField
          select
          size="small"
          label="Trạng thái"
          value={status}
          onChange={(e) => setStatus(e.target.value as LeaveStatus | 'all')}
          sx={{ mb: 2, minWidth: 200 }}
        >
          <MenuItem value="all">Tất cả</MenuItem>
          {(Object.keys(LEAVE_STATUS_LABELS) as LeaveStatus[]).map((s) => (
            <MenuItem key={s} value={s}>
              {LEAVE_STATUS_LABELS[s]}
            </MenuItem>
          ))}
        </TextField>
      )}

      {error && (
        <Alert severity="error" sx={{ mb: 2 }}>
          {errorMessage(error)}
        </Alert>
      )}

      {list.some((r) => r.payrollLocked) && (
        <Box sx={{ mb: 2 }}>
          <PayrollLockedAlert
            title="Có đơn thuộc tháng đã chốt lương."
            what="Duyệt hoặc huỷ những đơn này không tự vào lương."
          />
        </Box>
      )}

      <Stack spacing={1.5}>
        {list.map((r) => (
          <LeaveCard
            key={r.id}
            request={r}
            showName={tab === 'decide'}
            actions={leaveActions(r, user).filter((a) =>
              tab === 'mine' ? a === 'withdraw' || r.canDecide : true
            )}
            onAction={(action) => setDeciding({ request: r, action })}
          />
        ))}
        {!isLoading && !list.length && (
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            {tab === 'mine' ? 'Bạn chưa có đơn nghỉ nào.' : 'Không có đơn nào.'}
          </Typography>
        )}
      </Stack>

      {creating && (
        <LeaveDialog
          user={user}
          onBehalf={creating === 'behalf'}
          onClose={() => setCreating(null)}
          onSaved={() => mutate()}
        />
      )}
      {deciding && (
        <DecideDialog
          request={deciding.request}
          action={deciding.action}
          onClose={() => setDeciding(null)}
          onSaved={() => mutate()}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

/** Phép năm của tôi trong năm nay (từ bảng công tháng này). */
function MyLeaveSummary({ user }: { user: Me }) {
  const today = todayIn(user.tenant.timezone);
  const { timesheet } = useMyTimesheet(monthOf(today));
  const leave = timesheet?.row.leave;
  if (!leave) return null;
  return (
    <Card sx={{ p: 2, mb: 2 }}>
      <Stack direction="row" spacing={3} useFlexGap sx={{ flexWrap: 'wrap' }}>
        <Stat label={`Phép năm ${leave.year}`} value={formatDayCount(leave.allowance)} />
        <Stat label="Đã dùng (đã duyệt)" value={formatDayCount(leave.annualUsed)} />
        <Stat label="Còn lại" value={formatDayCount(leave.annualRemaining)} strong />
      </Stack>
    </Card>
  );
}

function Stat({ label, value, strong }: { label: string; value: string; strong?: boolean }) {
  return (
    <Box>
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        {label}
      </Typography>
      <Typography
        variant={strong ? 'h5' : 'h6'}
        sx={{ color: strong ? 'primary.main' : undefined }}
      >
        {value}
      </Typography>
    </Box>
  );
}

const ACTION_LABELS: Record<LeaveAction, string> = {
  approve: 'Duyệt',
  reject: 'Từ chối',
  withdraw: 'Rút đơn',
  cancel: 'Huỷ đơn',
};

function LeaveCard({
  request: r,
  showName,
  actions,
  onAction,
}: {
  request: LeaveRequest;
  showName: boolean;
  actions: LeaveAction[];
  onAction: (a: LeaveAction) => void;
}) {
  return (
    <Card sx={{ p: 2 }}>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={1.5}
        sx={{ alignItems: { sm: 'center' } }}
      >
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Stack
            direction="row"
            spacing={1}
            useFlexGap
            sx={{ alignItems: 'center', flexWrap: 'wrap' }}
          >
            {showName && <Typography variant="subtitle1">{r.userName}</Typography>}
            <Label color="info" variant="soft">
              {LEAVE_KIND_LABELS[r.kind]}
            </Label>
            <Label color={STATUS_COLORS[r.status]} variant="soft">
              {LEAVE_STATUS_LABELS[r.status]}
            </Label>
            {r.payrollLocked && (
              <Label color="warning" variant="soft">
                Tháng đã chốt lương
              </Label>
            )}
          </Stack>
          <Typography variant="subtitle2" sx={{ mt: 0.5 }}>
            {leaveRangeLabel(r)} · {leaveSplitLabel(r)}
          </Typography>
          {r.reason && (
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              Lý do: {r.reason}
            </Typography>
          )}
          {r.createdBy !== r.userId && (
            <Typography variant="caption" sx={{ color: 'text.secondary' }} component="div">
              Tạo hộ bởi {r.createdByName}
            </Typography>
          )}
          {r.decidedByName && r.status !== 'pending' && (
            <Typography variant="caption" sx={{ color: 'text.secondary' }} component="div">
              {LEAVE_STATUS_LABELS[r.status]} bởi {r.decidedByName}
              {r.decisionNote ? ` · ${r.decisionNote}` : ''}
            </Typography>
          )}
        </Box>
        {!!actions.length && (
          <Stack direction="row" spacing={1}>
            {actions.map((a) => (
              <Button
                key={a}
                size="medium"
                variant={a === 'approve' ? 'contained' : 'outlined'}
                color={a === 'approve' ? 'success' : a === 'withdraw' ? 'inherit' : 'error'}
                onClick={() => onAction(a)}
                sx={{ minHeight: 44 }}
              >
                {ACTION_LABELS[a]}
              </Button>
            ))}
          </Stack>
        )}
      </Stack>
    </Card>
  );
}

// ----------------------------------------------------------------------

/** Tạo đơn của mình, hoặc tạo hộ (Quản lý+, được ngày đã qua). */
function LeaveDialog({
  user,
  onBehalf,
  onClose,
  onSaved,
}: {
  user: Me;
  onBehalf: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const fullScreen = !useResponsive('up', 'sm');
  const today = todayIn(user.tenant.timezone);
  const { employees } = useEmployees();
  const people = useMemo(
    () => (onBehalf ? leaveOnBehalfPeople(employees, user) : []),
    [employees, onBehalf, user]
  );
  const [userId, setUserId] = useState('');
  const [form, setForm] = useState<LeaveForm>({
    kind: 'annual',
    startDate: onBehalf ? today : '',
    endDate: '',
    half: '',
    reason: '',
  });
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  // Phép còn lại của chính mình, theo năm của ngày bắt đầu.
  const { timesheet } = useMyTimesheet(form.startDate ? monthOf(form.startDate) : null);
  const remaining = onBehalf ? null : (timesheet?.row.leave.annualRemaining ?? null);

  const end = form.half ? form.startDate : form.endDate || form.startDate;
  // Cờ chốt lương là của cả cửa hàng nên đọc từ bảng công của mình cũng đúng khi tạo hộ.
  const { timesheet: endTimesheet } = useMyTimesheet(end ? monthOf(end) : null);
  const lockedMonths = [
    ...new Set([timesheet, endTimesheet].flatMap((t) => (t?.payrollLocked ? [t.month] : []))),
  ];
  const days = form.startDate
    ? leaveDays(form.startDate, end, (form.half || null) as LeaveHalf | null)
    : null;
  const formError =
    (onBehalf && !userId ? 'Chọn nhân viên.' : null) ?? validateLeaveForm(form, today, onBehalf);
  const split =
    form.kind === 'annual' && days && remaining !== null ? splitAnnual(days, remaining) : null;

  const set = (key: keyof LeaveForm) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setForm((f) => ({ ...f, [key]: e.target.value }));

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const r = await createLeaveRequest({
        ...(onBehalf ? { userId } : {}),
        kind: form.kind as LeaveKind,
        startDate: form.startDate,
        ...(form.half ? { half: form.half as LeaveHalf } : { endDate: end }),
        ...(form.reason.trim() ? { reason: form.reason.trim() } : {}),
      });
      enqueueSnackbar(`Đã gửi đơn: ${leaveRangeLabel(r)} · ${leaveSplitLabel(r)}`, {
        variant: r.unpaidDays && r.kind === 'annual' ? 'warning' : 'success',
      });
      onSaved();
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const quiet = ['Chọn nhân viên.', 'Chọn ngày bắt đầu.'];

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen}>
      <DialogTitle>{onBehalf ? 'Tạo đơn nghỉ hộ' : 'Xin nghỉ'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          {onBehalf && (
            <TextField
              select
              label="Nhân viên"
              value={userId}
              onChange={(e) => setUserId(e.target.value)}
            >
              {people.map((p) => (
                <MenuItem key={p.userId} value={p.userId}>
                  {p.displayName}
                </MenuItem>
              ))}
            </TextField>
          )}
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
            <TextField
              select
              label="Loại nghỉ"
              value={form.kind}
              onChange={set('kind')}
              sx={{ flex: 1 }}
            >
              {(Object.keys(LEAVE_KIND_LABELS) as LeaveKind[]).map((k) => (
                <MenuItem key={k} value={k}>
                  {LEAVE_KIND_LABELS[k]}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              select
              label="Thời gian"
              value={form.half || 'full'}
              sx={{ flex: 1 }}
              onChange={(e) =>
                setForm((f) => ({ ...f, half: e.target.value === 'full' ? '' : e.target.value }))
              }
            >
              <MenuItem value="full">Cả ngày</MenuItem>
              <MenuItem value="am">Nửa ngày sáng</MenuItem>
              <MenuItem value="pm">Nửa ngày chiều</MenuItem>
            </TextField>
          </Stack>
          <Stack direction="row" spacing={2}>
            <TextField
              type="date"
              label={form.half ? 'Ngày' : 'Từ ngày'}
              value={form.startDate}
              onChange={set('startDate')}
              slotProps={{
                inputLabel: { shrink: true },
                htmlInput: onBehalf ? {} : { min: today },
              }}
              sx={{ flex: 1 }}
            />
            {!form.half && (
              <TextField
                type="date"
                label="Đến ngày"
                value={form.endDate || form.startDate}
                onChange={set('endDate')}
                slotProps={{ inputLabel: { shrink: true }, htmlInput: { min: form.startDate } }}
                sx={{ flex: 1 }}
              />
            )}
          </Stack>
          {form.half && (
            <Typography variant="caption" sx={{ color: 'text.secondary', mt: -1.5 }}>
              Sáng = ca bắt đầu trước 12:00, chiều = từ 12:00.
            </Typography>
          )}
          <TextField
            label="Lý do (tuỳ chọn)"
            value={form.reason}
            onChange={set('reason')}
            multiline
            minRows={2}
            slotProps={{ htmlInput: { maxLength: 500 } }}
          />

          <PayrollLockedAlert
            months={lockedMonths}
            what="Đơn tạo cho tháng này không tự vào lương."
          />
          {days !== null && !formError && (
            <Alert severity={split?.unpaidDays ? 'warning' : 'info'}>
              {formatDayCount(days)}
              {days > 1 ? ' (tính cả cuối tuần)' : ''}.
              {form.kind === 'annual' && remaining !== null && (
                <>
                  {' '}
                  Phép năm còn {formatDays(remaining)} ngày.
                  {split?.unpaidDays
                    ? ` Phần vượt ${formatDayCount(split.unpaidDays)} sẽ thành nghỉ không lương.`
                    : ''}
                </>
              )}
              {form.kind === 'annual' &&
                onBehalf &&
                ' Phần vượt phép (nếu có) thành không lương, tính lại lúc duyệt.'}
              {form.kind === 'sick' && ' Nghỉ ốm không trừ phép năm.'}
            </Alert>
          )}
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
          Gửi đơn
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------

const DECIDE_TITLES: Record<LeaveAction, string> = {
  approve: 'Duyệt đơn nghỉ',
  reject: 'Từ chối đơn nghỉ',
  withdraw: 'Rút đơn nghỉ',
  cancel: 'Huỷ đơn đã duyệt',
};

function DecideDialog({
  request: r,
  action,
  onClose,
  onSaved,
}: {
  request: LeaveRequest;
  action: LeaveAction;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [note, setNote] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const needNote = action === 'cancel';
  const hasNote = action !== 'withdraw';

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const res = await decideLeaveRequest(r.id, action, note.trim() || undefined);
      enqueueSnackbar(
        action === 'approve'
          ? `Đã duyệt: ${leaveSplitLabel(res)}`
          : `${LEAVE_STATUS_LABELS[res.status]}.`
      );
      onSaved();
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>{DECIDE_TITLES[action]}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <Typography variant="body2">
            <strong>{r.userName}</strong> · {LEAVE_KIND_LABELS[r.kind]} · {leaveRangeLabel(r)} ·{' '}
            {leaveSplitLabel(r)}
          </Typography>
          {r.payrollLocked && action !== 'reject' && action !== 'withdraw' && (
            <PayrollLockedAlert
              title="Đơn có ngày thuộc tháng đã chốt lương."
              what={`${ACTION_LABELS[action]} không tự vào lương.`}
            />
          )}
          {action === 'approve' && r.kind === 'annual' && (
            <Alert severity="info">
              Phép năm tính lại lúc duyệt: phần vượt phép thành không lương.
            </Alert>
          )}
          {action === 'approve' && (
            <Alert severity="info">
              Các ca đã xếp trong khoảng nghỉ sẽ được đánh dấu &quot;nghỉ có đơn&quot;.
            </Alert>
          )}
          {action === 'cancel' && (
            <Alert severity="warning">Huỷ đơn: các ca đã đánh dấu nghỉ trở lại thành ca làm.</Alert>
          )}
          {hasNote && (
            <TextField
              label={needNote ? 'Lý do huỷ (bắt buộc)' : 'Ghi chú (tuỳ chọn)'}
              value={note}
              onChange={(e) => setNote(e.target.value)}
              multiline
              minRows={2}
              slotProps={{ htmlInput: { maxLength: 500 } }}
            />
          )}
          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          color={action === 'approve' ? 'success' : action === 'withdraw' ? 'primary' : 'error'}
          loading={saving}
          disabled={needNote && !note.trim()}
          onClick={save}
        >
          {ACTION_LABELS[action]}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
