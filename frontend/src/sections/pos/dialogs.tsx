'use client';

import { useRef, useState } from 'react';

import Box from '@mui/material/Box';
import Chip from '@mui/material/Chip';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import ToggleButton from '@mui/material/ToggleButton';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';

import Iconify from 'src/components/iconify';

import { PriceField } from 'src/sections/menu/components';

import { DELIVERY_CHANNEL_LABELS } from 'src/types/api';
import type { DiningTable, DiscountKind, DeliveryChannel } from 'src/types/api';

import type { MenuItemView } from './utils';
import {
  NOTE_MAX,
  groupRule,
  REASON_MAX,
  formatMoney,
  QUANTITY_MAX,
  estimateLine,
  optionErrors,
  toggleOption,
  discountError,
  CHANNEL_REF_MAX,
  estimateDiscount,
  defaultOptionIds,
  CUSTOMER_NOTE_MAX,
} from './utils';

// ----------------------------------------------------------------------
// Dialog của màn Bán hàng. `onSubmit` trả `true` khi xong (cha đóng dialog); lỗi thì dialog giữ nguyên lựa chọn để gửi lại.

/** Chạy `onSubmit`, khoá nút trong lúc chờ. */
export function useSubmitting() {
  const [busy, setBusy] = useState(false);
  // Chặn cả lần bấm thứ hai tới trước khi nút kịp vẽ lại thành khoá.
  const running = useRef(false);
  const submit = async (fn: () => Promise<unknown>) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    try {
      await fn();
    } finally {
      running.current = false;
      setBusy(false);
    }
  };
  return { busy, submit };
}

export type LineChoice = { variantId: string; optionIds: string[]; quantity: number; note: string };

export function QuantityStepper({
  value,
  onChange,
  min = 1,
  max = QUANTITY_MAX,
}: {
  value: number;
  onChange: (value: number) => void;
  min?: number;
  max?: number;
}) {
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
      <IconButton aria-label="Bớt" disabled={value <= min} onClick={() => onChange(value - 1)}>
        <Iconify icon="eva:minus-fill" />
      </IconButton>
      <Typography variant="h6" sx={{ minWidth: 32, textAlign: 'center' }}>
        {value}
      </Typography>
      <IconButton aria-label="Thêm" disabled={value >= max} onClick={() => onChange(value + 1)}>
        <Iconify icon="eva:plus-fill" />
      </IconButton>
    </Stack>
  );
}

/**
 * Chọn size, tuỳ chọn, số lượng, ghi chú. `item = null` (món đã rời thực đơn khi sửa): chỉ sửa số lượng / ghi chú.
 * Giá hiện ra chỉ là tạm tính; giá thật do server tính.
 */
export function ItemDialog({
  title,
  item,
  initial,
  submitLabel,
  onSubmit,
  onClose,
}: {
  title: string;
  item: MenuItemView | null;
  initial?: LineChoice;
  submitLabel: string;
  onSubmit: (choice: LineChoice) => Promise<unknown>;
  onClose: () => void;
}) {
  const [variantId, setVariantId] = useState<string>(
    initial?.variantId ?? item?.variants[0]?.id ?? ''
  );
  const [optionIds, setOptionIds] = useState<string[]>(
    initial?.optionIds ?? (item ? defaultOptionIds(item.optionGroups) : [])
  );
  const [quantity, setQuantity] = useState(initial?.quantity ?? 1);
  const [note, setNote] = useState(initial?.note ?? '');
  const { busy, submit } = useSubmitting();

  const errors = item ? optionErrors(item.optionGroups, optionIds) : [];
  const noteTooLong = note.trim().length > NOTE_MAX;
  const valid = !!variantId && !errors.length && !noteTooLong;

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" scroll="paper">
      <DialogTitle sx={{ pb: 1 }}>{title}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2.5}>
          {item && item.variants.length > 1 && (
            <Box>
              <Typography variant="subtitle2" sx={{ mb: 1 }}>
                Size
              </Typography>
              <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 1 }}>
                {item.variants.map((v) => (
                  <Chip
                    key={v.id}
                    label={`${v.name} · ${formatMoney(v.price)}`}
                    color={v.id === variantId ? 'primary' : 'default'}
                    variant={v.id === variantId ? 'filled' : 'outlined'}
                    onClick={() => setVariantId(v.id)}
                  />
                ))}
              </Stack>
            </Box>
          )}

          {item?.optionGroups
            .filter((g) => g.options.length > 0)
            .map((g) => (
              <Box key={g.id}>
                <Typography variant="subtitle2">
                  {g.name}{' '}
                  <Typography component="span" variant="caption" sx={{ color: 'text.secondary' }}>
                    ({groupRule(g)})
                  </Typography>
                </Typography>
                <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 1, mt: 1 }}>
                  {g.options.map((o) => {
                    const on = optionIds.includes(o.id);
                    return (
                      <Chip
                        key={o.id}
                        label={o.priceDelta ? `${o.name} +${formatMoney(o.priceDelta)}` : o.name}
                        color={on ? 'primary' : 'default'}
                        variant={on ? 'filled' : 'outlined'}
                        onClick={() => setOptionIds((cur) => toggleOption(g, cur, o.id))}
                      />
                    );
                  })}
                </Stack>
              </Box>
            ))}

          {!item && (
            <Alert severity="info">
              Món không còn trong thực đơn đang bán: chỉ sửa được số lượng và ghi chú.
            </Alert>
          )}

          <Stack direction="row" sx={{ alignItems: 'center', justifyContent: 'space-between' }}>
            <Typography variant="subtitle2">Số lượng</Typography>
            <QuantityStepper value={quantity} onChange={setQuantity} />
          </Stack>

          <TextField
            label="Ghi chú"
            placeholder="Ít đá, không hành…"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            error={noteTooLong}
            helperText={`${note.trim().length}/${NOTE_MAX}`}
            fullWidth
          />

          {errors.map((e) => (
            <Alert key={e} severity="warning">
              {e}
            </Alert>
          ))}
        </Stack>
      </DialogContent>
      <DialogActions sx={{ justifyContent: 'space-between' }}>
        <Typography variant="subtitle1">
          {item ? `≈ ${formatMoney(estimateLine(item, variantId, optionIds, quantity))}` : ''}
        </Typography>
        <Stack direction="row" spacing={1}>
          <Button color="inherit" onClick={onClose}>
            Đóng
          </Button>
          <Button
            variant="contained"
            disabled={!valid || busy}
            onClick={() => submit(() => onSubmit({ variantId, optionIds, quantity, note: note.trim() }))}
          >
            {submitLabel}
          </Button>
        </Stack>
      </DialogActions>
    </Dialog>
  );
}

/** Nhập lý do (huỷ món đã gửi, huỷ đơn). `maxQuantity > 1`: chọn số lượng huỷ. */
export function ReasonDialog({
  title,
  description,
  confirmLabel,
  reasonRequired = true,
  maxQuantity,
  onSubmit,
  onClose,
}: {
  title: string;
  description?: string;
  confirmLabel: string;
  reasonRequired?: boolean;
  maxQuantity?: number;
  onSubmit: (reason: string, quantity: number) => Promise<unknown>;
  onClose: () => void;
}) {
  const [reason, setReason] = useState('');
  const [quantity, setQuantity] = useState(maxQuantity ?? 1);
  const { busy, submit } = useSubmitting();
  const text = reason.trim();
  const valid = (!reasonRequired || !!text) && text.length <= REASON_MAX;

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>{title}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          {description && (
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              {description}
            </Typography>
          )}
          {maxQuantity && maxQuantity > 1 && (
            <Stack direction="row" sx={{ alignItems: 'center', justifyContent: 'space-between' }}>
              <Typography variant="subtitle2">Số lượng huỷ</Typography>
              <QuantityStepper value={quantity} onChange={setQuantity} max={maxQuantity} />
            </Stack>
          )}
          <TextField
            autoFocus
            label={reasonRequired ? 'Lý do' : 'Lý do (không bắt buộc)'}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            error={text.length > REASON_MAX}
            helperText={`${text.length}/${REASON_MAX}`}
            fullWidth
            multiline
            minRows={2}
          />
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          color="error"
          disabled={!valid || busy}
          onClick={() => submit(() => onSubmit(text, quantity))}
        >
          {confirmLabel}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

/** Giảm giá dòng / cả đơn: % hoặc số tiền, bắt buộc lý do. `current`: đang có giảm → cho bỏ giảm. */
export function DiscountDialog({
  title,
  base,
  current,
  onSubmit,
  onClose,
}: {
  title: string;
  /** Số tiền được giảm (để tạm tính). */
  base: number;
  current: { kind: DiscountKind; value: number; reason: string | null } | null;
  onSubmit: (input: { kind: DiscountKind | null; value?: number; reason?: string }) => Promise<unknown>;
  onClose: () => void;
}) {
  const [kind, setKind] = useState<DiscountKind>(current?.kind ?? 'percent');
  const [percent, setPercent] = useState(
    current?.kind === 'percent' ? String(current.value) : ''
  );
  const [amount, setAmount] = useState<number | null>(
    current?.kind === 'amount' ? current.value : null
  );
  const [reason, setReason] = useState(current?.reason ?? '');
  const { busy, submit } = useSubmitting();

  const value = kind === 'percent' ? (/^\d+$/.test(percent) ? Number(percent) : null) : amount;
  const error = discountError(kind, value);
  const text = reason.trim();
  const valid = !error && !!text && text.length <= REASON_MAX;

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>{title}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <ToggleButtonGroup
            exclusive
            fullWidth
            size="small"
            value={kind}
            onChange={(_, v: DiscountKind | null) => v && setKind(v)}
          >
            <ToggleButton value="percent">Phần trăm</ToggleButton>
            <ToggleButton value="amount">Số tiền</ToggleButton>
          </ToggleButtonGroup>
          {kind === 'percent' ? (
            <TextField
              label="Phần trăm (1–100)"
              value={percent}
              onChange={(e) => setPercent(e.target.value.trim())}
              error={!!percent && !!error}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
          ) : (
            <PriceField key="amount" label="Số tiền giảm" value={amount} onChange={setAmount} />
          )}
          <TextField
            label="Lý do"
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            error={text.length > REASON_MAX}
            helperText={`${text.length}/${REASON_MAX}`}
            fullWidth
          />
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            {value !== null && !error
              ? `Giảm tạm tính: ${formatMoney(estimateDiscount(kind, value, base))} trên ${formatMoney(base)}`
              : `Được giảm tối đa ${formatMoney(base)}`}
          </Typography>
        </Stack>
      </DialogContent>
      <DialogActions sx={{ flexWrap: 'wrap', gap: 1 }}>
        {current && (
          <Button
            color="warning"
            disabled={busy}
            onClick={() => submit(() => onSubmit({ kind: null }))}
            sx={{ mr: 'auto' }}
          >
            Bỏ giảm giá
          </Button>
        )}
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          disabled={!valid || busy}
          onClick={() => submit(() => onSubmit({ kind, value: value ?? undefined, reason: text }))}
        >
          Áp dụng
        </Button>
      </DialogActions>
    </Dialog>
  );
}

/** Các bàn chưa có đơn, gom theo khu vực; bấm một bàn để chọn. */
export function FreeTables({
  groups,
  busyTableIds,
  selected,
  disabled,
  onPick,
}: {
  groups: { id: string; name: string; tables: DiningTable[] }[];
  /** Bàn đang có đơn mở. */
  busyTableIds: Set<string>;
  selected?: string | null;
  disabled?: boolean;
  onPick: (table: DiningTable) => void;
}) {
  const free = groups
    .map((g) => ({ ...g, tables: g.tables.filter((t) => !busyTableIds.has(t.id)) }))
    .filter((g) => g.tables.length > 0);

  if (!free.length) return <Alert severity="info">Không còn bàn trống.</Alert>;
  return (
    <Stack spacing={2}>
      {free.map((g) => (
        <Box key={g.id}>
          <Typography variant="subtitle2" sx={{ mb: 1 }}>
            {g.name}
          </Typography>
          <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 1 }}>
            {g.tables.map((t) => (
              <Button
                key={t.id}
                variant={selected === t.id ? 'contained' : 'outlined'}
                aria-pressed={selected === undefined ? undefined : selected === t.id}
                disabled={disabled}
                onClick={() => onPick(t)}
              >
                {t.name}
              </Button>
            ))}
          </Stack>
        </Box>
      ))}
    </Stack>
  );
}

/** Chọn bàn trống để chuyển đơn (Q22). */
export function MoveDialog({
  groups,
  busyTableIds,
  onSubmit,
  onClose,
}: {
  groups: { id: string; name: string; tables: DiningTable[] }[];
  /** Bàn đang có đơn mở. */
  busyTableIds: Set<string>;
  onSubmit: (tableId: string) => Promise<unknown>;
  onClose: () => void;
}) {
  const { busy, submit } = useSubmitting();

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" scroll="paper">
      <DialogTitle>Chuyển sang bàn trống</DialogTitle>
      <DialogContent dividers>
        <FreeTables
          groups={groups}
          busyTableIds={busyTableIds}
          disabled={busy}
          onPick={(t) => submit(() => onSubmit(t.id))}
        />
      </DialogContent>
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
      </DialogActions>
    </Dialog>
  );
}

export type DeliveryInfo = { channel: DeliveryChannel; channelRef: string; customerNote: string };

/** Thông tin đơn giao hàng mới: kênh + mã đơn của kênh (bắt buộc), tên / SĐT khách. */
export function DeliveryDialog({
  onSubmit,
  onClose,
}: {
  onSubmit: (info: DeliveryInfo) => void;
  onClose: () => void;
}) {
  const [channel, setChannel] = useState<DeliveryChannel>('grab');
  const [channelRef, setChannelRef] = useState('');
  const [customerNote, setCustomerNote] = useState('');
  const ref = channelRef.trim();
  const customer = customerNote.trim();
  const valid = !!ref && ref.length <= CHANNEL_REF_MAX && customer.length <= CUSTOMER_NOTE_MAX;

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>Đơn giao hàng mới</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <TextField
            select
            label="Kênh"
            value={channel}
            onChange={(e) => setChannel(e.target.value as DeliveryChannel)}
          >
            {(Object.keys(DELIVERY_CHANNEL_LABELS) as DeliveryChannel[]).map((c) => (
              <MenuItem key={c} value={c}>
                {DELIVERY_CHANNEL_LABELS[c]}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            autoFocus
            label="Mã đơn của kênh"
            value={channelRef}
            onChange={(e) => setChannelRef(e.target.value)}
            error={ref.length > CHANNEL_REF_MAX}
            helperText={`${ref.length}/${CHANNEL_REF_MAX}`}
          />
          <TextField
            label="Tên / SĐT khách (không bắt buộc)"
            value={customerNote}
            onChange={(e) => setCustomerNote(e.target.value)}
            error={customer.length > CUSTOMER_NOTE_MAX}
          />
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          disabled={!valid}
          onClick={() => onSubmit({ channel, channelRef: ref, customerNote: customer })}
        >
          Tiếp tục
        </Button>
      </DialogActions>
    </Dialog>
  );
}
