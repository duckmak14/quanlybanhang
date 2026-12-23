'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Divider from '@mui/material/Divider';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';

import { useRouter, useSearchParams } from 'src/routes/hooks';

import { useResponsive } from 'src/hooks/use-responsive';

import {
  usePayroll,
  errorMessage,
  usePayAdjustments,
  voidPayAdjustment,
  fetchShopTimesheet,
  useCurrentPayRates,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import { type Me, ROLE_LABELS, type Payroll, type Payslip, type PayAdjustment } from 'src/types/api';

import { businessToday } from '../../checkout/utils';
import { TOUCH_SX } from '../../inventory/components';
import { monthOf, formatHM, monthLabel } from '../../hr/work-utils';
import { MonthStepper, PayActionDialog, PayrollOwnerPage } from '../components';
import { StatCard, CsvButton, LoadState, downloadCsv } from '../../reports/components';
import { buildCsv, csvFileName, formatMoney, type DateRange } from '../../reports/utils';
import {
  PayDialog,
  LockDialog,
  UnpayDialog,
  ReopenDialog,
  PayslipDialog,
  AdjustmentDialog,
} from '../run-dialogs';
import {
  lockBlock,
  dateTimeIn,
  parseMonth,
  reopenBlock,
  payrollTotals,
  payrollCsvColumns,
  monthlyPayrollHref,
  TIMESHEET_CSV_COLUMNS,
} from '../run-utils';

// ----------------------------------------------------------------------

/**
 * Bảng lương tháng (Q11, Q26, docs/plans/payroll.md mục 5), chỉ Chủ quán: nháp tính lại mỗi lần mở → kiểm và chốt →
 * trả từng người (VietQR / tiền mặt) → mở lại khi cần. Tháng nằm trên URL (`?month=yyyy-mm`) để màn khác liên kết tới.
 */
export function PayrollMonthView() {
  return (
    <PayrollOwnerPage heading="Bảng lương tháng">
      {(user) => <MonthPanel user={user} />}
    </PayrollOwnerPage>
  );
}

function MonthPanel({ user }: { user: Me }) {
  const router = useRouter();
  const search = useSearchParams();
  const thisMonth = monthOf(
    businessToday(new Date(), user.tenant.timezone, user.tenant.dayStartHour)
  );
  const month = parseMonth(search.get('month'), thisMonth);
  return (
    <>
      <Box sx={{ mb: 2 }}>
        <MonthStepper
          month={month}
          max={thisMonth}
          onChange={(m) => router.replace(monthlyPayrollHref(m))}
        />
      </Box>
      {/* Đổi tháng thì đóng mọi hộp thoại đang mở của tháng cũ. */}
      <RunPanel key={month} user={user} month={month} />
    </>
  );
}

type Open =
  | { kind: 'lock' | 'reopen' }
  | { kind: 'adjust'; userId: string }
  | { kind: 'pay' | 'unpay'; userId: string }
  | null;

function RunPanel({ user, month }: { user: Me; month: string }) {
  const tz = user.tenant.timezone;
  const { payroll, error, isLoading, mutate } = usePayroll(month);
  const adjustments = usePayAdjustments(month);
  const { currentRates } = useCurrentPayRates(true);
  const [open, setOpen] = useState<Open>(null);
  const [slipId, setSlipId] = useState<string | null>(null);

  const close = () => setOpen(null);
  // Thêm / huỷ thưởng phạt không tự tải lại bảng lương (mục 9.4).
  const reloadAfterAdjust = () => Promise.all([adjustments.mutate(), mutate()]);
  const slipOf = (userId: string | null) => payroll?.payslips.find((p) => p.userId === userId);
  const slip = slipOf(slipId);
  const target = open && 'userId' in open ? slipOf(open.userId) : undefined;

  if (!payroll) return <LoadState isLoading={isLoading} error={error} />;
  const locked = payroll.status === 'locked';

  return (
    <Stack spacing={2}>
      {!!error && <LoadState isLoading={false} error={error} />}
      <StatusCard
        payroll={payroll}
        timezone={tz}
        onLock={() => setOpen({ kind: 'lock' })}
        onReopen={() => setOpen({ kind: 'reopen' })}
      />
      <Totals payroll={payroll} />
      <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
        {!locked && (
          <Button
            variant="contained"
            startIcon={<Iconify icon="mingcute:add-line" />}
            onClick={() => setOpen({ kind: 'adjust', userId: '' })}
          >
            Thêm thưởng / phạt
          </Button>
        )}
        <Box sx={{ flex: 1, display: { xs: 'none', md: 'block' } }} />
        <CsvButtons payroll={payroll} user={user} />
      </Stack>
      <PayslipList
        payroll={payroll}
        onOpen={setSlipId}
        onPay={(userId) => setOpen({ kind: 'pay', userId })}
      />
      <Adjustments
        items={adjustments.adjustments}
        locked={locked}
        isLoading={adjustments.isLoading}
        error={adjustments.error}
        onChanged={reloadAfterAdjust}
      />

      {slip && (
        <PayslipDialog
          payslip={slip}
          payroll={payroll}
          timezone={tz}
          onClose={() => setSlipId(null)}
          onAdjust={() => setOpen({ kind: 'adjust', userId: slip.userId })}
          onPay={() => setOpen({ kind: 'pay', userId: slip.userId })}
          onUnpay={() => setOpen({ kind: 'unpay', userId: slip.userId })}
        />
      )}
      {open?.kind === 'lock' && <LockDialog payroll={payroll} reload={mutate} onClose={close} />}
      {open?.kind === 'reopen' && <ReopenDialog month={month} onClose={close} />}
      {open?.kind === 'adjust' && (
        <AdjustmentDialog
          month={month}
          people={currentRates}
          initialUserId={open.userId}
          onSaved={reloadAfterAdjust}
          onClose={close}
        />
      )}
      {open?.kind === 'pay' && target && (
        <PayDialog payslip={target} timezone={tz} onClose={close} />
      )}
      {open?.kind === 'unpay' && target && <UnpayDialog payslip={target} onClose={close} />}
    </Stack>
  );
}

// ----------------------------------------------------------------------

function StatusCard({
  payroll: p,
  timezone,
  onLock,
  onReopen,
}: {
  payroll: Payroll;
  timezone: string;
  onLock: () => void;
  onReopen: () => void;
}) {
  const locked = p.status === 'locked';
  const block = locked ? reopenBlock(p) : lockBlock(p);
  return (
    <Card sx={{ p: 2 }}>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={2}
        sx={{ alignItems: { sm: 'center' } }}
      >
        <Box sx={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
          <Label color={locked ? 'success' : 'warning'}>{locked ? 'Đã chốt' : 'Nháp'}</Label>
          <Typography variant="body2" sx={{ mt: 1 }}>
            {locked && p.lockedAt
              ? `${p.lockedByName ?? '—'} chốt lúc ${dateTimeIn(p.lockedAt, timezone)}. Số liệu đã lưu, sửa công hay đơn nghỉ không làm đổi phiếu.`
              : p.monthEnded
                ? 'Tính lại theo số liệu mới nhất mỗi lần mở. Chốt để lưu số và cho nhân viên xem phiếu.'
                : 'Số dự tính: tháng chưa kết thúc. Lương tháng và phụ cấp tháng đang tính cho cả tháng, giờ công tính tới hiện tại.'}
          </Typography>
          {p.reopenedAt && (
            <Typography variant="caption" component="div" sx={{ color: 'text.secondary', mt: 0.5 }}>
              Mở lại gần nhất: {p.reopenedByName ?? '—'}, {dateTimeIn(p.reopenedAt, timezone)}. Lý do:{' '}
              {p.reopenReason}
            </Typography>
          )}
          {block && (
            <Typography variant="body2" sx={{ color: 'warning.dark', mt: 0.5 }}>
              {block}
            </Typography>
          )}
        </Box>
        {locked ? (
          <Button
            variant="outlined"
            color="error"
            disabled={!!block}
            onClick={onReopen}
            sx={{ ...TOUCH_SX, flexShrink: 0 }}
          >
            Mở lại
          </Button>
        ) : (
          // Vẫn cho xem vấn đề khi chưa chốt được; nút Chốt trong hộp thoại bị khoá.
          <Button
            variant={block ? 'outlined' : 'contained'}
            onClick={onLock}
            sx={{ ...TOUCH_SX, flexShrink: 0 }}
          >
            {block ? 'Kiểm trước khi chốt' : 'Kiểm và chốt lương'}
          </Button>
        )}
      </Stack>
    </Card>
  );
}

function Totals({ payroll }: { payroll: Payroll }) {
  const t = payrollTotals(payroll.payslips);
  return (
    // Đúng 4 thẻ: 2 × 2 hoặc một hàng, không để lẻ thẻ cuối trên máy tính bảng.
    <Box
      sx={{
        display: 'grid',
        gap: 2,
        gridTemplateColumns: { xs: 'repeat(2, minmax(0, 1fr))', md: 'repeat(4, minmax(0, 1fr))' },
      }}
    >
      <StatCard
        label="Tổng thu nhập"
        value={formatMoney(t.gross)}
        hint={`${t.count} người · ${formatHM(t.workedMinutes)} giờ công`}
      />
      <StatCard label="Khấu trừ" value={formatMoney(t.deductions)} />
      <StatCard
        label="Ứng"
        value={formatMoney(t.advances)}
        hint={t.carriedDebt ? `${formatMoney(t.carriedDebt)} chuyển tháng sau` : undefined}
      />
      <StatCard
        label={payroll.monthEnded ? 'Thực lĩnh' : 'Thực lĩnh (dự tính)'}
        value={formatMoney(t.net)}
        hint={
          payroll.status === 'locked'
            ? `Đã trả ${t.paidCount}/${t.count} người · ${formatMoney(t.paidNet)}`
            : undefined
        }
      />
    </Box>
  );
}

function CsvButtons({ payroll, user }: { payroll: Payroll; user: Me }) {
  const { enqueueSnackbar } = useSnackbar();
  const [busy, setBusy] = useState(false);
  const range: DateRange = { from: payroll.from, to: payroll.to };
  const context = { range, shopLabel: 'Mọi quán' };

  const exportTimesheet = async () => {
    setBusy(true);
    try {
      const sheets = await Promise.all(
        user.shops.map(async (shop) => {
          const { rows } = await fetchShopTimesheet(shop.id, payroll.month);
          return rows.map((r) => ({ ...r, month: payroll.month, shopName: shop.name }));
        })
      );
      downloadCsv(
        csvFileName('Bảng công', range, context.shopLabel),
        buildCsv(TIMESHEET_CSV_COLUMNS, sheets.flat())
      );
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <CsvButton
        label="CSV bảng lương"
        report={payroll.status === 'locked' ? 'Bảng lương' : 'Bảng lương nháp'}
        columns={payrollCsvColumns(user.tenant.timezone)}
        rows={payroll.payslips}
        context={context}
      />
      <Button
        variant="outlined"
        loading={busy}
        disabled={!user.shops.length}
        startIcon={<Iconify icon="solar:download-minimalistic-bold" />}
        onClick={exportTimesheet}
      >
        CSV bảng công
      </Button>
    </>
  );
}

// ----------------------------------------------------------------------

function PaidLabel({ payslip: p }: { payslip: Payslip }) {
  return p.paidAt ? <Label color="success">Đã trả</Label> : <Label>Chưa trả</Label>;
}

function PayslipList({
  payroll,
  onOpen,
  onPay,
}: {
  payroll: Payroll;
  onOpen: (userId: string) => void;
  onPay: (userId: string) => void;
}) {
  const wide = useResponsive('up', 'md');
  const locked = payroll.status === 'locked';
  const { payslips } = payroll;

  if (!payslips.length)
    return (
      <Alert severity="info">
        {monthLabel(payroll.month)} chưa có ai có công, phụ cấp, thưởng / phạt hay khoản ứng.
      </Alert>
    );

  const payButton = (p: Payslip) =>
    locked &&
    !p.paidAt && (
      <Button
        size="small"
        variant="outlined"
        aria-label={`Trả lương ${p.userName}`}
        onClick={(e) => {
          e.stopPropagation();
          onPay(p.userId);
        }}
        sx={TOUCH_SX}
      >
        Trả lương
      </Button>
    );

  if (!wide)
    return (
      <Stack spacing={1.5}>
        {payslips.map((p) => (
          <Card key={p.userId} sx={{ p: 2 }}>
            <Stack direction="row" spacing={2}>
              <Box sx={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
                <Typography variant="subtitle2">{p.userName}</Typography>
                <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                  {formatHM(p.workedMinutes)} giờ công
                </Typography>
              </Box>
              <Typography variant="subtitle1" sx={{ whiteSpace: 'nowrap' }}>
                {formatMoney(p.net)}
              </Typography>
            </Stack>
            <Typography variant="body2" sx={{ color: 'text.secondary', mt: 0.5 }}>
              Thu nhập {formatMoney(p.gross)}
              {p.deductions > 0 && ` · trừ ${formatMoney(p.deductions)}`}
              {p.advances > 0 && ` · ứng ${formatMoney(p.advances)}`}
            </Typography>
            <Stack direction="row" spacing={1} sx={{ mt: 1, alignItems: 'center' }}>
              {locked && <PaidLabel payslip={p} />}
              {p.noRate && <Label color="warning">Thiếu mức lương</Label>}
              <Box sx={{ flex: 1 }} />
              <Button
                size="small"
                aria-label={`Xem phiếu của ${p.userName}`}
                onClick={() => onOpen(p.userId)}
                sx={TOUCH_SX}
              >
                Xem phiếu
              </Button>
              {payButton(p)}
            </Stack>
          </Card>
        ))}
      </Stack>
    );

  return (
    <Card>
      <TableContainer>
        <Table>
          <TableHead>
            <TableRow>
              <TableCell>Nhân viên</TableCell>
              <TableCell align="right">Công (giờ:phút)</TableCell>
              <TableCell align="right">Tổng thu nhập</TableCell>
              <TableCell align="right">Khấu trừ</TableCell>
              <TableCell align="right">Ứng</TableCell>
              <TableCell align="right">
                {payroll.monthEnded ? 'Thực lĩnh' : 'Thực lĩnh (dự tính)'}
              </TableCell>
              {locked && <TableCell>Trả lương</TableCell>}
              <TableCell width={110} />
            </TableRow>
          </TableHead>
          <TableBody>
            {payslips.map((p) => (
              <TableRow
                key={p.userId}
                hover
                onClick={() => onOpen(p.userId)}
                sx={{ cursor: 'pointer', '& td': { py: 1.25, whiteSpace: 'nowrap' } }}
              >
                <TableCell sx={{ whiteSpace: 'normal !important', overflowWrap: 'anywhere' }}>
                  <Typography variant="subtitle2">{p.userName}</Typography>
                  <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                    {ROLE_LABELS[p.role]}
                  </Typography>
                  {p.noRate && (
                    <Box>
                      <Label color="warning">Thiếu mức lương</Label>
                    </Box>
                  )}
                </TableCell>
                <TableCell align="right">{formatHM(p.workedMinutes)}</TableCell>
                <TableCell align="right">{formatMoney(p.gross)}</TableCell>
                <TableCell align="right">{formatMoney(p.deductions)}</TableCell>
                <TableCell align="right">{formatMoney(p.advances)}</TableCell>
                <TableCell align="right" sx={{ fontWeight: 600 }}>
                  {formatMoney(p.net)}
                </TableCell>
                {locked && (
                  <TableCell>{p.paidAt ? <PaidLabel payslip={p} /> : payButton(p)}</TableCell>
                )}
                <TableCell align="right">
                  <Button
                    size="small"
                    color="inherit"
                    aria-label={`Xem phiếu của ${p.userName}`}
                    sx={TOUCH_SX}
                  >
                    Xem phiếu
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </TableContainer>
    </Card>
  );
}

// ----------------------------------------------------------------------

/** Thưởng / phạt tay của tháng, kể cả khoản đã huỷ; tháng đã chốt chỉ xem. */
function Adjustments({
  items,
  locked,
  isLoading,
  error,
  onChanged,
}: {
  items: PayAdjustment[];
  locked: boolean;
  isLoading: boolean;
  error: unknown;
  onChanged: () => Promise<unknown>;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [voiding, setVoiding] = useState<PayAdjustment | null>(null);
  if (isLoading || error) return <LoadState isLoading={isLoading} error={error} />;
  return (
    <Card>
      <Typography variant="subtitle1" sx={{ p: 2, pb: 1 }}>
        Thưởng / phạt trong tháng
      </Typography>
      {!items.length && (
        <Typography variant="body2" sx={{ color: 'text.secondary', px: 2, pb: 2 }}>
          Chưa có khoản nào.
        </Typography>
      )}
      <Stack divider={<Divider />}>
        {items.map((a) => {
          const voided = !!a.voidedAt;
          return (
            <Stack
              key={a.id}
              direction="row"
              spacing={2}
              sx={{ px: 2, py: 1.25, alignItems: 'center' }}
            >
              <Box sx={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
                <Typography variant="subtitle2">{a.userName}</Typography>
                <Typography variant="body2">{a.reason}</Typography>
                <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }}>
                  {a.createdByName} ghi
                </Typography>
                {voided && (
                  <Typography variant="caption" component="div">
                    <Label color="error">Đã huỷ</Label> {a.voidedByName}: {a.voidReason}
                  </Typography>
                )}
              </Box>
              <Typography
                variant="subtitle2"
                sx={{
                  whiteSpace: 'nowrap',
                  color: voided ? 'text.secondary' : a.amount > 0 ? 'success.main' : 'error.main',
                  textDecoration: voided ? 'line-through' : undefined,
                }}
              >
                {a.amount > 0 && '+'}
                {formatMoney(a.amount)}
              </Typography>
              {!locked && !voided && (
                <Button
                  color="error"
                  aria-label={`Huỷ khoản ${formatMoney(a.amount)} của ${a.userName}`}
                  onClick={() => setVoiding(a)}
                  sx={TOUCH_SX}
                >
                  Huỷ
                </Button>
              )}
            </Stack>
          );
        })}
      </Stack>
      {voiding && (
        <PayActionDialog
          title={voiding.amount > 0 ? 'Huỷ khoản thưởng?' : 'Huỷ khoản phạt?'}
          submitLabel="Huỷ khoản này"
          color="error"
          withReason
          onClose={() => setVoiding(null)}
          onSubmit={async (reason) => {
            await voidPayAdjustment(voiding.id, reason);
            await onChanged();
            enqueueSnackbar('Đã huỷ khoản thưởng / phạt.');
          }}
        >
          <Typography variant="body2">
            {voiding.userName}: <strong>{formatMoney(voiding.amount)}</strong>, {voiding.reason}.
            Khoản đã huỷ vẫn hiện trong danh sách nhưng không tính vào lương.
          </Typography>
        </PayActionDialog>
      )}
    </Card>
  );
}
