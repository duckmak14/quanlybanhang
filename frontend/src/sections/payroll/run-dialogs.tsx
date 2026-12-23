'use client';

import { useState, useEffect } from 'react';

import Box from '@mui/material/Box';
import Link from '@mui/material/Link';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Checkbox from '@mui/material/Checkbox';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import ToggleButton from '@mui/material/ToggleButton';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import FormControlLabel from '@mui/material/FormControlLabel';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';

import { paths } from 'src/routes/paths';
import { RouterLink } from 'src/routes/components';

import { useResponsive } from 'src/hooks/use-responsive';

import {
  lockPayroll,
  useEmployees,
  reopenPayroll,
  markPayslipPaid,
  usePayrollIssues,
  unmarkPayslipPaid,
  createPayAdjustment,
} from 'src/api/tenant';

import Label from 'src/components/label';
import { useSnackbar } from 'src/components/snackbar';

import {
  type Payroll,
  type Payslip,
  type PaidMethod,
  type PayrollIssue,
  PAID_METHOD_LABELS,
  type EmployeePayRate,
} from 'src/types/api';

import { MAX_PAY_AMOUNT } from './utils';
import { formatMoney } from '../reports/utils';
import { PayslipDetail } from './payslip-detail';
import { LoadState } from '../reports/components';
import { PersonSelect, PayActionDialog } from './components';
import { MoneyField, TransferQr } from '../checkout/components';
import { formatHM, monthLabel, toLocalInput, fromLocalInput } from '../hr/work-utils';
import {
  qrBlock,
  issueHref,
  issueText,
  lockBlock,
  dateTimeIn,
  ISSUE_INFO,
  groupIssues,
  paidAtError,
  signedAmount,
  payrollTotals,
  salaryPurpose,
} from './run-utils';

// ----------------------------------------------------------------------

/** Kiểm trước khi chốt (Q26): liệt kê vấn đề, xác nhận rồi chốt. Tháng chưa chốt được thì vẫn xem được, khoá nút. */
export function LockDialog({
  payroll,
  reload,
  onClose,
}: {
  payroll: Payroll;
  /** Tải lại bảng lương nháp (hàm cố định): số trong hộp phải là số sẽ chốt. */
  reload: () => Promise<unknown>;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const { month } = payroll;
  const { issues, error, isValidating } = usePayrollIssues(month);
  const [seen, setSeen] = useState(false);
  const [ready, setReady] = useState(false);
  const block = lockBlock(payroll);
  const totals = payrollTotals(payroll.payslips);

  useEffect(() => {
    // Lỗi tải lại hiện ở màn sau hộp; backend vẫn tính lại từ đầu lúc chốt.
    reload().finally(() => setReady(true));
  }, [reload]);

  return (
    <PayActionDialog
      title={`Kiểm trước khi chốt lương ${monthLabel(month).toLowerCase()}`}
      submitLabel="Chốt lương"
      maxWidth="sm"
      disabled={!!block || !!error || isValidating || !ready || (!!issues.length && !seen)}
      onClose={onClose}
      onSubmit={async () => {
        await lockPayroll(month);
        enqueueSnackbar(`Đã chốt lương ${monthLabel(month).toLowerCase()}.`);
      }}
    >
      {block && <Alert severity="info">{block}</Alert>}
      <LoadState isLoading={isValidating || !ready} error={error} />
      {!isValidating && !error && !issues.length && (
        <Alert severity="success">Không có vấn đề nào cần xử lý.</Alert>
      )}
      {groupIssues(issues).map((g) => (
        <IssueGroup key={g.kind} month={month} items={g.items} />
      ))}
      <Typography variant="body2">
        {totals.count} phiếu lương, tổng thực lĩnh <strong>{formatMoney(totals.net)}</strong>. Chốt
        xong, mỗi người xem được phiếu của mình; mức lương, thưởng / phạt và khoản ứng của tháng này
        không sửa được nữa trừ khi mở lại.
      </Typography>
      {!block && !!issues.length && (
        <FormControlLabel
          control={<Checkbox checked={seen} onChange={(e) => setSeen(e.target.checked)} />}
          label={`Tôi đã xem ${issues.length} vấn đề trên và vẫn chốt`}
        />
      )}
    </PayActionDialog>
  );
}

function IssueGroup({ month, items }: { month: string; items: PayrollIssue[] }) {
  const info = ISSUE_INFO[items[0].kind];
  return (
    <Box>
      <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
        <Typography variant="subtitle2">{info.title}</Typography>
        {items.length > 1 && <Label color="warning">{items.length}</Label>}
      </Stack>
      <Typography variant="caption" component="div" sx={{ color: 'text.secondary', mb: 0.5 }}>
        {info.hint}
      </Typography>
      {items.map((issue, i) => (
        <Stack
          key={i}
          direction="row"
          spacing={2}
          sx={{ py: 0.5, alignItems: 'baseline', justifyContent: 'space-between' }}
        >
          <Typography variant="body2" sx={{ minWidth: 0, overflowWrap: 'anywhere' }}>
            {issueText(issue)}
          </Typography>
          <Link
            component={RouterLink}
            href={issueHref(issue, month)}
            variant="body2"
            sx={{ flexShrink: 0 }}
          >
            {info.link}
          </Link>
        </Stack>
      ))}
    </Box>
  );
}

export function ReopenDialog({ month, onClose }: { month: string; onClose: () => void }) {
  const { enqueueSnackbar } = useSnackbar();
  return (
    <PayActionDialog
      title={`Mở lại kỳ lương ${monthLabel(month).toLowerCase()}?`}
      submitLabel="Mở lại"
      color="error"
      withReason
      onClose={onClose}
      onSubmit={async (reason) => {
        await reopenPayroll(month, reason);
        enqueueSnackbar(`Đã mở lại kỳ lương ${monthLabel(month).toLowerCase()}.`);
      }}
    >
      <Typography variant="body2">
        Các phiếu đã chốt bị bỏ, bảng lương về nháp và tính lại theo số liệu hiện tại. Nhân viên
        không thấy phiếu tháng này cho tới khi chốt lại.
      </Typography>
    </PayActionDialog>
  );
}

// ----------------------------------------------------------------------

/** Thưởng / phạt tay (Q9). `onSaved`: tải lại danh sách và bảng lương. */
export function AdjustmentDialog({
  month,
  people,
  initialUserId,
  onSaved,
  onClose,
}: {
  month: string;
  people: EmployeePayRate[];
  initialUserId: string;
  onSaved: () => Promise<unknown>;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [userId, setUserId] = useState(initialUserId);
  const [kind, setKind] = useState<'bonus' | 'penalty'>('bonus');
  const [amount, setAmount] = useState<number | null>(null);
  return (
    <PayActionDialog
      title={`Thưởng / phạt ${monthLabel(month).toLowerCase()}`}
      submitLabel="Lưu"
      withReason
      disabled={!userId || !amount}
      onClose={onClose}
      onSubmit={async (reason) => {
        const saved = await createPayAdjustment({
          userId,
          month,
          amount: signedAmount(kind, amount ?? 0),
          reason,
        });
        await onSaved();
        enqueueSnackbar(
          `Đã ghi ${kind === 'bonus' ? 'thưởng' : 'phạt'} ${formatMoney(Math.abs(saved.amount))} cho ${saved.userName}.`
        );
      }}
    >
      <PersonSelect people={people} value={userId} onChange={setUserId} />
      <ToggleButtonGroup
        exclusive
        fullWidth
        color={kind === 'bonus' ? 'success' : 'error'}
        value={kind}
        onChange={(_, v) => v && setKind(v)}
        aria-label="Thưởng hay phạt"
      >
        <ToggleButton value="bonus">Thưởng</ToggleButton>
        <ToggleButton value="penalty">Phạt / khấu trừ</ToggleButton>
      </ToggleButtonGroup>
      <MoneyField
        size="medium"
        label="Số tiền"
        value={amount}
        onChange={setAmount}
        max={MAX_PAY_AMOUNT}
        error={amount === 0}
      />
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        Lý do hiện trên phiếu lương của nhân viên.
      </Typography>
    </PayActionDialog>
  );
}

// ----------------------------------------------------------------------

/** Trả lương một người (Q17): chuyển khoản kèm VietQR từ hồ sơ, hoặc tiền mặt; Chủ quán tự xác nhận đã trả. */
export function PayDialog({
  payslip: p,
  timezone,
  onClose,
}: {
  payslip: Payslip;
  timezone: string;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const { employees, error, isLoading } = useEmployees();
  const account = employees.find((e) => e.userId === p.userId)?.sensitive ?? null;
  const block = qrBlock(p.net, account);
  const loaded = !isLoading && !error;

  // Chưa chọn: chuyển khoản khi có mã, không thì tiền mặt.
  const [picked, setPicked] = useState<PaidMethod | null>(null);
  const method = picked ?? (loaded && block ? 'cash' : 'transfer');
  const [now] = useState(() => toLocalInput(new Date().toISOString(), timezone));
  const [paidAt, setPaidAt] = useState(now);
  const paidIso = fromLocalInput(paidAt, timezone);
  const timeError = paidAtError(paidIso, p.month, new Date());

  return (
    <PayActionDialog
      title={`Trả lương ${p.userName}`}
      submitLabel="Xác nhận đã trả"
      maxWidth="sm"
      disabled={!!timeError}
      onClose={onClose}
      onSubmit={async () => {
        await markPayslipPaid(p.month, p.userId, {
          method,
          // Không đổi giờ thì để máy chủ ghi giờ bấm xác nhận.
          ...(paidAt !== now && paidIso ? { paidAt: paidIso } : {}),
        });
        enqueueSnackbar(`Đã đánh dấu trả lương cho ${p.userName}.`);
      }}
    >
      <Stack direction="row" spacing={2} sx={{ alignItems: 'baseline' }}>
        <Typography variant="body2" sx={{ flex: 1 }}>
          Thực lĩnh {monthLabel(p.month).toLowerCase()}
        </Typography>
        <Typography variant="h5">{formatMoney(p.net)}</Typography>
      </Stack>
      <ToggleButtonGroup
        exclusive
        fullWidth
        color="primary"
        value={method}
        onChange={(_, v) => v && setPicked(v)}
        aria-label="Cách trả"
      >
        <ToggleButton value="transfer">{PAID_METHOD_LABELS.transfer}</ToggleButton>
        <ToggleButton value="cash">{PAID_METHOD_LABELS.cash}</ToggleButton>
      </ToggleButtonGroup>
      <LoadState isLoading={isLoading} error={error} />
      {loaded && block && (
        <Alert severity={p.net > 0 ? 'warning' : 'info'}>
          {block}{' '}
          {p.net > 0 && (
            <Link component={RouterLink} href={paths.dashboard.hr.employees}>
              Mở hồ sơ nhân viên
            </Link>
          )}
        </Alert>
      )}
      {loaded && !block && method === 'transfer' && account && (
        <TransferQr
          account={account}
          amount={p.net}
          purpose={salaryPurpose(p.month, p.userName)}
          note="Đối chiếu tên và số tài khoản trước khi chuyển. Chuyển xong mới bấm xác nhận."
        />
      )}
      <TextField
        type="datetime-local"
        label="Trả lúc"
        value={paidAt}
        onChange={(e) => setPaidAt(e.target.value)}
        error={!!timeError}
        helperText={timeError}
        slotProps={{ inputLabel: { shrink: true }, htmlInput: { max: now } }}
      />
    </PayActionDialog>
  );
}

export function UnpayDialog({ payslip: p, onClose }: { payslip: Payslip; onClose: () => void }) {
  const { enqueueSnackbar } = useSnackbar();
  return (
    <PayActionDialog
      title="Bỏ đánh dấu đã trả?"
      submitLabel="Bỏ đánh dấu"
      color="error"
      withReason
      onClose={onClose}
      onSubmit={async (reason) => {
        await unmarkPayslipPaid(p.month, p.userId, reason);
        enqueueSnackbar(`Đã bỏ đánh dấu trả lương của ${p.userName}.`);
      }}
    >
      <Typography variant="body2">
        {p.userName}: <strong>{formatMoney(p.net)}</strong>. Việc này chỉ đổi trạng thái trên phần
        mềm, không lấy lại tiền đã trả.
      </Typography>
    </PayActionDialog>
  );
}

// ----------------------------------------------------------------------

/** Phiếu của một người: các dòng, thêm thưởng / phạt khi nháp, trả lương khi đã chốt. */
export function PayslipDialog({
  payslip: p,
  payroll,
  timezone,
  onAdjust,
  onPay,
  onUnpay,
  onClose,
}: {
  payslip: Payslip;
  payroll: Payroll;
  timezone: string;
  onAdjust: () => void;
  onPay: () => void;
  onUnpay: () => void;
  onClose: () => void;
}) {
  const fullScreen = !useResponsive('up', 'sm');
  const locked = payroll.status === 'locked';
  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen}>
      <DialogTitle>
        {p.userName}
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          {monthLabel(p.month)} · {formatHM(p.workedMinutes)} giờ công
          {p.overtimeMinutes > 0 && `, trong đó làm thêm ${formatHM(p.overtimeMinutes)}`}
        </Typography>
      </DialogTitle>
      <DialogContent>
        <Stack spacing={2}>
          {p.noRate && (
            <Alert severity="warning">
              Có ngày chưa có mức lương nên giờ công những ngày đó chưa ra tiền.{' '}
              <Link component={RouterLink} href={paths.dashboard.payroll.rates}>
                Nhập mức lương
              </Link>
            </Alert>
          )}
          <PayslipDetail
            payslip={p}
            netLabel={payroll.monthEnded ? 'Thực lĩnh' : 'Thực lĩnh (dự tính)'}
          />
          {p.paidAt && p.paidMethod && (
            <Alert severity="success">
              Đã trả {PAID_METHOD_LABELS[p.paidMethod].toLowerCase()} lúc{' '}
              {dateTimeIn(p.paidAt, timezone)}
              {p.paidByName && `, ${p.paidByName} ghi`}.
            </Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
        {!locked && (
          <Button variant="contained" onClick={onAdjust}>
            Thêm thưởng / phạt
          </Button>
        )}
        {locked && p.paidAt && (
          <Button color="error" variant="outlined" onClick={onUnpay}>
            Bỏ đánh dấu đã trả
          </Button>
        )}
        {locked && !p.paidAt && (
          <Button variant="contained" onClick={onPay}>
            Trả lương
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
