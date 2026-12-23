'use client';

import { useState, type ReactNode } from 'react';

import Box from '@mui/material/Box';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Divider from '@mui/material/Divider';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';

import { useResponsive } from 'src/hooks/use-responsive';

import {
  usePayRates,
  createPayRate,
  deletePayRate,
  useAllowanceTypes,
  useEmployeeAllowances,
  createEmployeeAllowance,
  deleteEmployeeAllowance,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import {
  ROLE_LABELS,
  type PayRate,
  type PayKind,
  PAY_KIND_LABELS,
  type EmployeePayRate,
  type EmployeeAllowance,
  ALLOWANCE_BASIS_LABELS,
} from 'src/types/api';

import { fullDate } from '../hr/utils';
import { LoadState } from '../reports/components';
import { TOUCH_SX } from '../inventory/components';
import { MoneyField } from '../checkout/components';
import { DateField, PayActionDialog, EFFECTIVE_LOCKED_HINT } from './components';
import {
  rowBefore,
  PAY_TEXT_MAX,
  resumesAfter,
  formatPayRate,
  effectiveRows,
  MAX_PAY_AMOUNT,
  effectiveState,
  formatAllowance,
  groupAllowances,
  canStopAllowance,
  type AllowanceGroup,
  type EffectiveState,
} from './utils';

// ----------------------------------------------------------------------

const STATE_LABELS: Record<
  EffectiveState,
  { text: string; color: 'success' | 'info' | 'default' }
> = {
  current: { text: 'Đang áp dụng', color: 'success' },
  next: { text: 'Sắp áp dụng', color: 'info' },
  past: { text: 'Đã qua', color: 'default' },
};

/** Lương của một người: lịch sử mức lương và phụ cấp; mỗi thao tác một hộp nhỏ, lưu ngay. */
export function EmployeePayDialog({
  person,
  today,
  onClose,
}: {
  person: EmployeePayRate;
  /** Ngày kinh doanh hôm nay. */
  today: string;
  onClose: () => void;
}) {
  const fullScreen = !useResponsive('up', 'md');
  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="md" fullScreen={fullScreen}>
      <DialogTitle>
        Lương của {person.userName}
        <Typography variant="body2" component="div" sx={{ color: 'text.secondary' }}>
          {ROLE_LABELS[person.role]}
          {person.disabledAt && ' · tài khoản đã khoá, vẫn nhập được cho tháng còn công'}
        </Typography>
      </DialogTitle>
      <DialogContent>
        <Stack spacing={3} divider={<Divider />}>
          <RatesSection person={person} today={today} />
          <AllowancesSection person={person} today={today} />
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
      </DialogActions>
    </Dialog>
  );
}

function SectionHead({ title, action }: { title: string; action: ReactNode }) {
  return (
    <Stack
      direction="row"
      spacing={1}
      sx={{ mb: 1.5, alignItems: 'center', justifyContent: 'space-between' }}
    >
      <Typography variant="h6">{title}</Typography>
      {action}
    </Stack>
  );
}

/** Một dòng lịch sử: số tiền, ngày áp dụng, trạng thái, người nhập, nút xoá. */
function HistoryRow({
  primary,
  row,
  state,
  note,
  deleteLabel,
  onDelete,
}: {
  primary: string;
  row: { effectiveFrom: string; createdByName: string };
  state: EffectiveState;
  note?: string | null;
  deleteLabel: string;
  onDelete: () => void;
}) {
  const label = STATE_LABELS[state];
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: 'center', py: 0.5 }}>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Stack
          direction="row"
          spacing={1}
          useFlexGap
          sx={{ alignItems: 'center', flexWrap: 'wrap' }}
        >
          <Typography
            variant="subtitle2"
            sx={{ color: state === 'past' ? 'text.secondary' : undefined }}
          >
            {primary}
          </Typography>
          <Label color={label.color}>{label.text}</Label>
        </Stack>
        <Typography
          variant="caption"
          component="div"
          sx={{ color: 'text.secondary', overflowWrap: 'anywhere' }}
        >
          Từ {fullDate(row.effectiveFrom)} · {row.createdByName} nhập
          {note ? ` · ${note}` : ''}
        </Typography>
      </Box>
      <Tooltip title="Xoá dòng nhập nhầm">
        <IconButton aria-label={deleteLabel} onClick={onDelete} sx={TOUCH_SX}>
          <Iconify icon="solar:trash-bin-trash-bold" />
        </IconButton>
      </Tooltip>
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Mức lương.

function RatesSection({ person, today }: { person: EmployeePayRate; today: string }) {
  const { enqueueSnackbar } = useSnackbar();
  const { payRates, error, isLoading } = usePayRates(person.userId);
  const [adding, setAdding] = useState(false);
  const [deleting, setDeleting] = useState<PayRate | null>(null);
  const { current } = effectiveRows(payRates, today);
  const ready = !isLoading && !error;
  const previous = deleting && rowBefore(payRates, deleting);

  return (
    <Box>
      <SectionHead
        title="Mức lương"
        action={
          <Button
            variant="contained"
            startIcon={<Iconify icon="mingcute:add-line" />}
            disabled={!ready}
            onClick={() => setAdding(true)}
          >
            Thêm mức
          </Button>
        }
      />
      <LoadState isLoading={isLoading} error={error} />
      {ready && !current && (
        <Alert severity="warning" sx={{ mb: 1 }}>
          {payRates.length
            ? 'Chưa có mức lương đang áp dụng: các ngày trước mức đầu tiên không được tính lương.'
            : 'Chưa có mức lương: phiếu lương sẽ không có tiền công.'}
        </Alert>
      )}
      {payRates.map((r) => (
        <HistoryRow
          key={r.id}
          primary={formatPayRate(r)}
          row={r}
          note={r.note}
          state={effectiveState(r, current?.id ?? null, today)}
          deleteLabel={`Xoá mức lương từ ${fullDate(r.effectiveFrom)}`}
          onDelete={() => setDeleting(r)}
        />
      ))}

      {adding && (
        <AddRateDialog
          person={person}
          rates={payRates}
          today={today}
          onClose={() => setAdding(false)}
        />
      )}
      {deleting && (
        <PayActionDialog
          title="Xoá mức lương?"
          submitLabel="Xoá"
          color="error"
          lockedHint={EFFECTIVE_LOCKED_HINT}
          onClose={() => setDeleting(null)}
          onSubmit={async () => {
            await deletePayRate(deleting.id);
            enqueueSnackbar('Đã xoá mức lương.');
          }}
        >
          <Typography variant="body2">
            {person.userName}: <strong>{formatPayRate(deleting)}</strong> từ{' '}
            {fullDate(deleting.effectiveFrom)}.
          </Typography>
          <Alert severity={previous ? 'info' : 'warning'}>
            {previous
              ? `Từ ngày này sẽ tính theo mức trước đó: ${formatPayRate(previous)}.`
              : 'Không có mức nào trước đó: từ ngày này sẽ không có mức lương cho tới mức kế tiếp.'}
          </Alert>
        </PayActionDialog>
      )}
    </Box>
  );
}

function AddRateDialog({
  person,
  rates,
  today,
  onClose,
}: {
  person: EmployeePayRate;
  rates: PayRate[];
  today: string;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [kind, setKind] = useState<PayKind>(rates[0]?.kind ?? 'hourly');
  const [amount, setAmount] = useState<number | null>(null);
  const [from, setFrom] = useState(today);
  const [note, setNote] = useState('');
  const duplicate = rates.some((r) => r.effectiveFrom === from);

  return (
    <PayActionDialog
      title={`Thêm mức lương · ${person.userName}`}
      submitLabel="Lưu"
      disabled={!amount || !from || duplicate}
      lockedHint={EFFECTIVE_LOCKED_HINT}
      onClose={onClose}
      onSubmit={async () => {
        const rate = await createPayRate(person.userId, {
          kind,
          amount: amount ?? 0,
          effectiveFrom: from,
          ...(note.trim() ? { note: note.trim() } : {}),
        });
        enqueueSnackbar(`Đã lưu ${formatPayRate(rate)} từ ${fullDate(rate.effectiveFrom)}.`);
      }}
    >
      <TextField
        select
        label="Cách tính lương"
        value={kind}
        onChange={(e) => setKind(e.target.value as PayKind)}
      >
        {(Object.keys(PAY_KIND_LABELS) as PayKind[]).map((k) => (
          <MenuItem key={k} value={k}>
            {PAY_KIND_LABELS[k]}
          </MenuItem>
        ))}
      </TextField>
      <MoneyField
        size="medium"
        label={kind === 'hourly' ? 'Số tiền mỗi giờ' : 'Số tiền mỗi tháng'}
        value={amount}
        onChange={setAmount}
        max={MAX_PAY_AMOUNT}
        error={amount === 0}
      />
      <DateField
        label="Áp dụng từ ngày"
        value={from}
        onChange={setFrom}
        error={duplicate}
        helperText={
          duplicate
            ? 'Đã có mức áp dụng từ ngày này. Xoá mức đó trước nếu nhập nhầm.'
            : rates.length
              ? 'Đổi giữa tháng: mỗi ngày tính theo mức đang áp dụng của ngày đó.'
              : 'Mức đầu tiên: chọn ngày vào làm hoặc đầu kỳ, vì ngày trước đó không được tính lương.'
        }
      />
      <TextField
        label="Ghi chú (tuỳ chọn)"
        value={note}
        onChange={(e) => setNote(e.target.value)}
        slotProps={{ htmlInput: { maxLength: PAY_TEXT_MAX } }}
      />
    </PayActionDialog>
  );
}

// ----------------------------------------------------------------------
// Phụ cấp.

type AllowanceAction =
  | { kind: 'assign'; group: AllowanceGroup | null }
  | { kind: 'stop'; group: AllowanceGroup }
  | { kind: 'delete'; group: AllowanceGroup; row: EmployeeAllowance };

function AllowancesSection({ person, today }: { person: EmployeePayRate; today: string }) {
  const { allowances, error, isLoading, mutate } = useEmployeeAllowances(person.userId);
  const [action, setAction] = useState<AllowanceAction | null>(null);
  const groups = groupAllowances(allowances, today);
  const ready = !isLoading && !error;
  const close = () => setAction(null);

  return (
    <Box>
      <SectionHead
        title="Phụ cấp"
        action={
          <Button
            variant="contained"
            startIcon={<Iconify icon="mingcute:add-line" />}
            disabled={!ready}
            onClick={() => setAction({ kind: 'assign', group: null })}
          >
            Thêm phụ cấp
          </Button>
        }
      />
      <LoadState isLoading={isLoading} error={error} />
      {ready && !groups.length && (
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          Chưa có phụ cấp.
        </Typography>
      )}
      <Stack spacing={2}>
        {groups.map((g) => (
          <Box
            key={g.typeId}
            sx={{ p: 1.5, borderRadius: 1, border: (t) => `1px solid ${t.palette.divider}` }}
          >
            <Stack
              direction={{ xs: 'column', sm: 'row' }}
              spacing={1}
              sx={{ mb: 0.5, alignItems: { sm: 'center' }, justifyContent: 'space-between' }}
            >
              <Box>
                <Typography variant="subtitle1">
                  {g.typeName}
                  {!g.typeActive && ' (loại đã ngừng dùng)'}
                </Typography>
                <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                  {g.current?.amount
                    ? `Đang hưởng ${formatAllowance(g.current)}`
                    : 'Hiện không hưởng'}
                </Typography>
              </Box>
              <Stack direction="row" spacing={1}>
                {g.typeActive && (
                  <Button
                    variant="outlined"
                    color="inherit"
                    onClick={() => setAction({ kind: 'assign', group: g })}
                    sx={TOUCH_SX}
                  >
                    Đổi mức
                  </Button>
                )}
                {canStopAllowance(g) && (
                  <Button
                    variant="outlined"
                    color="error"
                    onClick={() => setAction({ kind: 'stop', group: g })}
                    sx={TOUCH_SX}
                  >
                    Dừng
                  </Button>
                )}
              </Stack>
            </Stack>
            {g.history.map((row) => (
              <HistoryRow
                key={row.id}
                primary={formatAllowance(row)}
                row={row}
                state={effectiveState(row, g.current?.id ?? null, today)}
                deleteLabel={`Xoá ${g.typeName} từ ${fullDate(row.effectiveFrom)}`}
                onDelete={() => setAction({ kind: 'delete', group: g, row })}
              />
            ))}
          </Box>
        ))}
      </Stack>

      {action?.kind === 'assign' && (
        <AssignAllowanceDialog
          person={person}
          group={action.group}
          groups={groups}
          today={today}
          onSaved={mutate}
          onClose={close}
        />
      )}
      {action?.kind === 'stop' && (
        <StopAllowanceDialog
          person={person}
          group={action.group}
          today={today}
          onSaved={mutate}
          onClose={close}
        />
      )}
      {action?.kind === 'delete' && (
        <DeleteAllowanceDialog {...action} person={person} onSaved={mutate} onClose={close} />
      )}
    </Box>
  );
}

type AllowanceDialogProps = {
  person: EmployeePayRate;
  onSaved: () => Promise<unknown>;
  onClose: () => void;
};

const DUPLICATE_ALLOWANCE = 'Đã có dòng áp dụng từ ngày này. Xoá dòng đó trước nếu nhập nhầm.';

/** `group`: đổi mức loại đang có; `null`: chọn loại trong danh mục. */
function AssignAllowanceDialog({
  person,
  group,
  groups,
  today,
  onSaved,
  onClose,
}: AllowanceDialogProps & {
  group: AllowanceGroup | null;
  groups: AllowanceGroup[];
  today: string;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const { allowanceTypes, isLoading, error } = useAllowanceTypes(true);
  const types = allowanceTypes.filter((t) => t.active);
  const [typeId, setTypeId] = useState(group?.typeId ?? '');
  const [amount, setAmount] = useState<number | null>(null);
  const [from, setFrom] = useState(today);
  const type = types.find((t) => t.id === typeId);
  const duplicate = !!groups
    .find((g) => g.typeId === typeId)
    ?.history.some((h) => h.effectiveFrom === from);

  return (
    <PayActionDialog
      title={group ? `Đổi mức ${group.typeName}` : `Thêm phụ cấp · ${person.userName}`}
      submitLabel="Lưu"
      disabled={!type || !amount || !from || duplicate}
      lockedHint={EFFECTIVE_LOCKED_HINT}
      onClose={onClose}
      onSubmit={async () => {
        const row = await createEmployeeAllowance(person.userId, {
          allowanceTypeId: typeId,
          amount: amount ?? 0,
          effectiveFrom: from,
        });
        await onSaved();
        enqueueSnackbar(
          `Đã lưu ${row.typeName}: ${formatAllowance(row)} từ ${fullDate(row.effectiveFrom)}.`
        );
      }}
    >
      {error && <LoadState isLoading={false} error={error} />}
      {!isLoading && !error && !types.length && (
        <Alert severity="info">
          Chưa có loại phụ cấp đang dùng. Thêm loại ở tab Danh mục phụ cấp trước.
        </Alert>
      )}
      {!group && (
        <TextField
          select
          label="Loại phụ cấp"
          value={type ? typeId : ''}
          disabled={!types.length}
          onChange={(e) => setTypeId(e.target.value)}
        >
          {types.map((t) => (
            <MenuItem key={t.id} value={t.id}>
              {t.name}
            </MenuItem>
          ))}
        </TextField>
      )}
      <MoneyField
        size="medium"
        label={type?.basis === 'per_workday' ? 'Số tiền mỗi ngày đi làm' : 'Số tiền mỗi tháng'}
        value={amount}
        onChange={setAmount}
        max={MAX_PAY_AMOUNT}
        error={amount === 0}
        helperText={type && `Cách tính: ${ALLOWANCE_BASIS_LABELS[type.basis].toLowerCase()}`}
      />
      <DateField
        label="Áp dụng từ ngày"
        value={from}
        onChange={setFrom}
        error={duplicate}
        helperText={duplicate ? DUPLICATE_ALLOWANCE : undefined}
      />
    </PayActionDialog>
  );
}

/** Dừng = thêm dòng 0 đ, giữ nguyên các ngày trước. */
function StopAllowanceDialog({
  person,
  group,
  today,
  onSaved,
  onClose,
}: AllowanceDialogProps & { group: AllowanceGroup; today: string }) {
  const { enqueueSnackbar } = useSnackbar();
  const [from, setFrom] = useState(today);
  const duplicate = group.history.some((h) => h.effectiveFrom === from);
  const resumed = from ? resumesAfter(group, from) : null;

  return (
    <PayActionDialog
      title={`Dừng ${group.typeName}`}
      submitLabel="Dừng phụ cấp"
      color="error"
      disabled={!from || duplicate}
      lockedHint={EFFECTIVE_LOCKED_HINT}
      onClose={onClose}
      onSubmit={async () => {
        await createEmployeeAllowance(person.userId, {
          allowanceTypeId: group.typeId,
          amount: 0,
          effectiveFrom: from,
        });
        await onSaved();
        enqueueSnackbar(`Đã dừng ${group.typeName} từ ${fullDate(from)}.`);
      }}
    >
      <Typography variant="body2">
        {person.userName} không hưởng {group.typeName} từ ngày dưới đây; các ngày trước giữ nguyên.
      </Typography>
      <DateField
        label="Dừng từ ngày"
        value={from}
        onChange={setFrom}
        error={duplicate}
        helperText={duplicate ? DUPLICATE_ALLOWANCE : undefined}
      />
      {resumed && (
        <Alert severity="warning">
          Đã có mức {formatAllowance(resumed)} từ {fullDate(resumed.effectiveFrom)}: sẽ hưởng lại từ
          ngày đó. Muốn dừng hẳn thì xoá dòng này.
        </Alert>
      )}
    </PayActionDialog>
  );
}

function DeleteAllowanceDialog({
  person,
  group,
  row,
  onSaved,
  onClose,
}: AllowanceDialogProps & { group: AllowanceGroup; row: EmployeeAllowance }) {
  const { enqueueSnackbar } = useSnackbar();
  const previous = rowBefore(group.history, row);
  return (
    <PayActionDialog
      title="Xoá dòng phụ cấp?"
      submitLabel="Xoá"
      color="error"
      lockedHint={EFFECTIVE_LOCKED_HINT}
      onClose={onClose}
      onSubmit={async () => {
        await deleteEmployeeAllowance(row.id);
        await onSaved();
        enqueueSnackbar(`Đã xoá dòng ${group.typeName}.`);
      }}
    >
      <Typography variant="body2">
        {person.userName}: {group.typeName}, <strong>{formatAllowance(row)}</strong> từ{' '}
        {fullDate(row.effectiveFrom)}.
      </Typography>
      <Alert severity="info">
        {previous?.amount
          ? `Từ ngày này sẽ hưởng theo dòng trước đó: ${formatAllowance(previous)}.`
          : 'Từ ngày này sẽ không hưởng phụ cấp này (trước đó không có mức nào hoặc đã dừng).'}
        {row.amount > 0 && ' Chỉ xoá khi nhập nhầm; muốn thôi trả thì dùng Dừng.'}
      </Alert>
    </PayActionDialog>
  );
}
