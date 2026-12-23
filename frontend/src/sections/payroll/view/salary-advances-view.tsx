'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';

import { useSearchParams } from 'src/routes/hooks';

import {
  useSalaryAdvances,
  voidSalaryAdvance,
  useCurrentPayRates,
  createSalaryAdvance,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import type { Me, SalaryAdvance, EmployeePayRate } from 'src/types/api';

import { fullDate } from '../../hr/utils';
import { parseMonth } from '../run-utils';
import { formatMoney } from '../../reports/utils';
import { businessToday } from '../../checkout/utils';
import { TOUCH_SX } from '../../inventory/components';
import { MoneyField } from '../../checkout/components';
import { monthOf, monthLabel } from '../../hr/work-utils';
import { StatCard, LoadState } from '../../reports/components';
import {
  advanceError,
  PAY_TEXT_MAX,
  advanceTotals,
  MAX_PAY_AMOUNT,
  type AdvanceForm,
  defaultAdvanceDate,
} from '../utils';
import {
  DateField,
  MonthStepper,
  PersonSelect,
  PayActionDialog,
  PayrollOwnerPage,
  MonthlyPayrollLink,
} from '../components';

// ----------------------------------------------------------------------

const HIDE_XS = { display: { xs: 'none', md: 'table-cell' } };
const ONLY_XS = { display: { md: 'none' } };

/** Ứng lương theo tháng (Q10), chỉ Chủ quán: thêm, huỷ có lý do; tháng đã chốt chỉ xem. */
export function SalaryAdvancesView() {
  return (
    <PayrollOwnerPage heading="Ứng lương">
      {(user) => <AdvancesPanel user={user} />}
    </PayrollOwnerPage>
  );
}

function AdvancesPanel({ user }: { user: Me }) {
  const { enqueueSnackbar } = useSnackbar();
  const today = businessToday(new Date(), user.tenant.timezone, user.tenant.dayStartHour);
  const search = useSearchParams();
  const [month, setMonth] = useState(() => parseMonth(search.get('month'), monthOf(today)));
  const [userId, setUserId] = useState('');
  const [adding, setAdding] = useState(false);
  const [voiding, setVoiding] = useState<SalaryAdvance | null>(null);

  const { currentRates } = useCurrentPayRates(true);
  const { advances, locked, error, isLoading, mutate } = useSalaryAdvances(
    month,
    userId || undefined
  );
  const { count, total } = advanceTotals(advances);
  const ready = !isLoading && !error;

  return (
    <>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={2}
        useFlexGap
        sx={{ mb: 2, alignItems: { sm: 'center' }, flexWrap: 'wrap' }}
      >
        <MonthStepper month={month} onChange={setMonth} max={monthOf(today)} />
        <PersonSelect
          size="small"
          people={currentRates}
          value={userId}
          onChange={setUserId}
          allLabel="Mọi người"
        />
        <Box sx={{ flex: 1, display: { xs: 'none', sm: 'block' } }} />
        {!locked && (
          <Button
            variant="contained"
            startIcon={<Iconify icon="mingcute:add-line" />}
            disabled={!ready}
            onClick={() => setAdding(true)}
          >
            Ghi khoản ứng
          </Button>
        )}
      </Stack>

      {locked && (
        <Alert severity="warning" sx={{ mb: 2 }}>
          {monthLabel(month)} đã chốt lương nên chỉ xem được. Cần mở lại kỳ lương trước khi thêm
          hoặc huỷ khoản ứng. <MonthlyPayrollLink month={month} />
        </Alert>
      )}

      <LoadState isLoading={isLoading} error={error} />
      {ready && (
        <>
          <Box sx={{ mb: 2, maxWidth: { sm: 320 } }}>
            <StatCard
              label="Tổng ứng trong tháng"
              value={formatMoney(total)}
              hint={`${count} khoản, không gồm khoản đã huỷ`}
            />
          </Box>
          <Card>
            <TableContainer>
              <Table>
                <TableHead>
                  <TableRow>
                    <TableCell sx={HIDE_XS}>Ngày ứng</TableCell>
                    <TableCell sx={{ width: { xs: 1, md: 'auto' } }}>Nhân viên</TableCell>
                    <TableCell align="right">Số tiền</TableCell>
                    <TableCell sx={HIDE_XS}>Ghi chú</TableCell>
                    <TableCell sx={HIDE_XS}>Người ghi</TableCell>
                    {!locked && <TableCell width={88} />}
                  </TableRow>
                </TableHead>
                <TableBody>
                  {advances.map((a) => (
                    <AdvanceRow
                      key={a.id}
                      advance={a}
                      locked={locked}
                      onVoid={() => setVoiding(a)}
                    />
                  ))}
                  {!advances.length && (
                    <TableRow>
                      <TableCell colSpan={6}>
                        <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                          Không có khoản ứng nào.
                        </Typography>
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          </Card>
        </>
      )}

      {adding && (
        <AddAdvanceDialog
          people={currentRates}
          initial={{
            userId,
            advancedOn: defaultAdvanceDate(month, today),
            amount: null,
            note: '',
          }}
          today={today}
          onClose={() => setAdding(false)}
          onSaved={async (a) => {
            await mutate();
            // Ghi cho tháng khác thì chuyển sang tháng đó để thấy khoản vừa ghi.
            setMonth(monthOf(a.advancedOn));
          }}
        />
      )}
      {voiding && (
        <PayActionDialog
          title="Huỷ khoản ứng?"
          submitLabel="Huỷ khoản ứng"
          color="error"
          withReason
          onClose={() => setVoiding(null)}
          onSubmit={async (reason) => {
            await voidSalaryAdvance(voiding.id, reason);
            await mutate();
            enqueueSnackbar('Đã huỷ khoản ứng.');
          }}
        >
          <Typography variant="body2">
            {voiding.userName}: <strong>{formatMoney(voiding.amount)}</strong> ngày{' '}
            {fullDate(voiding.advancedOn)}. Khoản đã huỷ vẫn hiện trong danh sách nhưng không trừ
            vào lương.
          </Typography>
        </PayActionDialog>
      )}
    </>
  );
}

function AdvanceRow({
  advance: a,
  locked,
  onVoid,
}: {
  advance: SalaryAdvance;
  locked: boolean;
  onVoid: () => void;
}) {
  const voided = !!a.voidedAt;
  return (
    <TableRow hover sx={{ '& td': { py: 1.5, color: voided ? 'text.secondary' : undefined } }}>
      <TableCell sx={HIDE_XS}>{fullDate(a.advancedOn)}</TableCell>
      <TableCell sx={{ overflowWrap: 'anywhere' }}>
        <Typography variant="subtitle2">{a.userName}</Typography>
        <Typography variant="caption" component="div" sx={{ ...ONLY_XS, color: 'text.secondary' }}>
          {fullDate(a.advancedOn)} · {a.createdByName} ghi{a.note ? ` · ${a.note}` : ''}
        </Typography>
        {voided && (
          <Typography variant="caption" component="div">
            <Label color="error">Đã huỷ</Label> {a.voidedByName}: {a.voidReason}
          </Typography>
        )}
      </TableCell>
      <TableCell
        align="right"
        sx={{ whiteSpace: 'nowrap', textDecoration: voided ? 'line-through' : undefined }}
      >
        {formatMoney(a.amount)}
      </TableCell>
      <TableCell sx={{ ...HIDE_XS, overflowWrap: 'anywhere' }}>{a.note ?? '—'}</TableCell>
      <TableCell sx={HIDE_XS}>{a.createdByName}</TableCell>
      {!locked && (
        <TableCell sx={{ pl: 0 }}>
          {!voided && (
            <Button
              color="error"
              aria-label={`Huỷ khoản ứng ${formatMoney(a.amount)} của ${a.userName}`}
              onClick={onVoid}
              sx={TOUCH_SX}
            >
              Huỷ
            </Button>
          )}
        </TableCell>
      )}
    </TableRow>
  );
}

function AddAdvanceDialog({
  people,
  initial,
  today,
  onSaved,
  onClose,
}: {
  people: EmployeePayRate[];
  initial: AdvanceForm;
  today: string;
  onSaved: (advance: SalaryAdvance) => Promise<void>;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [form, setForm] = useState(initial);
  const future = form.advancedOn > today;

  return (
    <PayActionDialog
      title="Ghi khoản ứng lương"
      submitLabel="Lưu"
      disabled={advanceError(form, today) !== null}
      onClose={onClose}
      onSubmit={async () => {
        const saved = await createSalaryAdvance({
          userId: form.userId,
          advancedOn: form.advancedOn,
          amount: form.amount ?? 0,
          ...(form.note.trim() ? { note: form.note.trim() } : {}),
        });
        await onSaved(saved);
        enqueueSnackbar(`Đã ghi ứng ${formatMoney(saved.amount)} cho ${saved.userName}.`);
      }}
    >
      <PersonSelect
        people={people}
        value={form.userId}
        onChange={(userId) => setForm({ ...form, userId })}
      />
      <MoneyField
        size="medium"
        label="Số tiền ứng"
        value={form.amount}
        onChange={(amount) => setForm({ ...form, amount })}
        max={MAX_PAY_AMOUNT}
        error={form.amount === 0}
      />
      <DateField
        label="Ngày ứng"
        value={form.advancedOn}
        onChange={(advancedOn) => setForm({ ...form, advancedOn })}
        max={today}
        error={future}
        helperText={
          future ? 'Ngày ứng không được ở tương lai.' : 'Trừ vào lương của tháng có ngày này.'
        }
      />
      <TextField
        label="Ghi chú (tuỳ chọn)"
        value={form.note}
        onChange={(e) => setForm({ ...form, note: e.target.value })}
        slotProps={{ htmlInput: { maxLength: PAY_TEXT_MAX } }}
      />
    </PayActionDialog>
  );
}
