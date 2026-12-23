'use client';

import { useRef, useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Chip from '@mui/material/Chip';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import ToggleButton from '@mui/material/ToggleButton';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';

import { useResponsive } from 'src/hooks/use-responsive';

import { payOrder, errorMessage, useCurrentShift, recordReceiptPrint } from 'src/api/tenant';

import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import { isNetworkError } from 'src/sections/pos/utils';

import { PAYMENT_METHOD_LABELS } from 'src/types/api';
import type { Shop, Order, PaymentInput, PaymentMethod } from 'src/types/api';

import { useReceiptPrint } from './receipt';
import type { PaymentDraft } from './utils';
import { isValidBankAccount } from './vietqr';
import { MoneyField, TransferQr, usePaperWidth, OpenShiftDialog, PaperWidthToggle } from './components';
import {
  remaining,
  changeFor,
  methodsFor,
  MAX_SHARES,
  MIN_SHARES,
  totalChange,
  splitEvenly,
  MAX_PAYMENTS,
  paymentErrors,
  cashSuggestions,
  toPaymentInputs,
} from './utils';

// ----------------------------------------------------------------------

const money = (v: number) => `${v.toLocaleString('vi-VN')} đ`;

const METHOD_ICONS: Record<PaymentMethod, string> = {
  cash: 'solar:wad-of-money-bold-duotone',
  transfer: 'solar:qr-code-bold-duotone',
  delivery_app: 'solar:delivery-bold-duotone',
};

let nextKey = 1;
const newDraft = (method: PaymentMethod, amount: number | null): PaymentDraft => {
  nextKey += 1;
  return { key: nextKey, method, amount, received: null };
};

/**
 * Thanh toán đơn đang mở (Q7): một hoặc nhiều khoản, tổng phải bằng đúng số còn phải trả. Tiền mặt nhập tiền khách
 * đưa (gợi ý mệnh giá), tự tính tiền thối; chuyển khoản hiện VietQR của quán (Q6); app giao hàng chỉ đơn giao hàng.
 * Trả xong: hiện tiền thối, cho in hoá đơn.
 *
 * `charge`: chỉ thu một phần đơn (trả riêng): số tiền, tiêu đề và hàm thu riêng; QR vẫn ghi mã đơn `order` (Q10).
 * Thiếu thì thu cả đơn.
 *
 * `onConflict`: lỗi 409 (đơn đổi ở máy khác) — cha báo và tải lại đơn, dialog đóng.
 */
export function PaymentDialog({
  order,
  shop,
  charge,
  onPaid,
  onConflict,
  onClose,
}: {
  order: Order;
  shop: Shop | undefined;
  charge?: {
    total: number;
    title: string;
    pay: (payments: PaymentInput[]) => Promise<Order>;
  };
  onPaid: (order: Order) => void;
  onConflict: (error: unknown) => void;
  onClose: () => void;
}) {
  const due = charge?.total ?? order.amountDue;
  const fullScreen = !useResponsive('up', 'sm');
  const { enqueueSnackbar } = useSnackbar();
  const { shift, isLoading: shiftLoading, mutate: mutateShift } = useCurrentShift(order.shopId);
  const [drafts, setDrafts] = useState<PaymentDraft[]>(() =>
    due > 0 ? [newDraft('cash', due)] : []
  );
  const [busy, setBusy] = useState(false);
  // Chặn cả lần bấm thứ hai tới trước khi nút kịp vẽ lại thành khoá: không thu hai lần.
  const submitting = useRef(false);
  const [error, setError] = useState<string | null>(null);
  const [sharing, setSharing] = useState(false);
  const [askShift, setAskShift] = useState(false);
  const [paid, setPaid] = useState<Order | null>(null);
  const [width, setWidth] = usePaperWidth();
  const { print, printer } = useReceiptPrint();

  const methods = methodsFor(order.type);
  const errors = paymentErrors(due, drafts, order.type);
  const hasCash = drafts.some((d) => d.method === 'cash');
  const needShift = hasCash && !shiftLoading && !shift;
  const valid = !Object.keys(errors.lines).length && !errors.total && !needShift;
  const left = remaining(due, drafts);
  const bankReady = !!shop && isValidBankAccount(shop.bankBin, shop.bankAccountNo);

  const update = (key: number, patch: Partial<PaymentDraft>) =>
    setDrafts((list) => list.map((d) => (d.key === key ? { ...d, ...patch } : d)));

  const addLine = () =>
    setDrafts((list) => {
      const rest = remaining(due, list);
      const method = list.some((d) => d.method === 'transfer') ? 'cash' : 'transfer';
      return [...list, newDraft(method, rest > 0 ? rest : null)];
    });

  /** Chia đều: thay các khoản đang nhập bằng N khoản, giữ phương thức đã chọn theo thứ tự. */
  const share = (people: number) => {
    const amounts = splitEvenly(due, people);
    if (!amounts) return;
    setDrafts((list) =>
      amounts.map((amount, i) => newDraft((list[i] ?? list[0])?.method ?? 'cash', amount))
    );
  };
  const sharedBy = splitEvenly(due, drafts.length)?.every((v, i) => v === drafts[i].amount)
    ? drafts.length
    : null;

  const submit = async () => {
    if (submitting.current) return;
    submitting.current = true;
    setBusy(true);
    setError(null);
    try {
      const saved = await (charge
        ? charge.pay(toPaymentInputs(drafts))
        : payOrder(order.id, order.version, toPaymentInputs(drafts)));
      setPaid(saved);
      onPaid(saved);
    } catch (e) {
      const status = (e as { status?: number } | null)?.status;
      if (status === 409) onConflict(e);
      else if (isNetworkError(e))
        setError(
          'Không kết nối được máy chủ. Các khoản đang nhập vẫn được giữ; kiểm tra mạng rồi bấm lại (không bị thu hai lần).'
        );
      else setError(errorMessage(e));
    } finally {
      submitting.current = false;
      setBusy(false);
    }
  };

  const printReceipt = async () => {
    if (!paid) return;
    setBusy(true);
    try {
      const { reprint } = await recordReceiptPrint(paid.id);
      print({ order: paid, shop, kind: 'receipt', reprint, width });
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setBusy(false);
    }
  };

  // ------------------------------------------------------------------
  // Đã trả xong.

  if (paid) {
    const change = paid.payments.reduce(
      (sum, p) => sum + (p.kind === 'payment' ? (p.change ?? 0) : 0),
      0
    );
    return (
      <Dialog open onClose={onClose} fullWidth maxWidth="xs">
        <DialogTitle>Đã thanh toán {paid.code}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1, alignItems: 'center', textAlign: 'center' }}>
            <Iconify icon="solar:check-circle-bold" width={56} sx={{ color: 'success.main' }} />
            <Typography variant="h5">{money(paid.total)}</Typography>
            {change > 0 && (
              <Alert severity="warning" icon={false} sx={{ width: 1, justifyContent: 'center' }}>
                <Typography variant="h4">Thối khách {money(change)}</Typography>
              </Alert>
            )}
            <Stack spacing={0.5} sx={{ width: 1 }}>
              {paid.payments
                .filter((p) => p.kind === 'payment')
                .map((p) => (
                  <Stack key={p.id} direction="row" sx={{ justifyContent: 'space-between' }}>
                    <Typography variant="body2">{PAYMENT_METHOD_LABELS[p.method]}</Typography>
                    <Typography variant="body2">{money(p.amount)}</Typography>
                  </Stack>
                ))}
            </Stack>
            <PaperWidthToggle value={width} onChange={setWidth} />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            variant="outlined"
            disabled={busy}
            startIcon={<Iconify icon="solar:printer-minimalistic-bold" />}
            onClick={printReceipt}
          >
            In hoá đơn
          </Button>
          <Button variant="contained" onClick={onClose}>
            Xong
          </Button>
        </DialogActions>
        {printer}
      </Dialog>
    );
  }

  // ------------------------------------------------------------------

  return (
    <Dialog
      open
      onClose={busy ? undefined : onClose}
      fullWidth
      maxWidth="sm"
      fullScreen={fullScreen}
    >
      <DialogTitle sx={{ pb: 1 }}>
        {charge?.title ?? `Thanh toán ${order.code}`}
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          {order.tableName ? `Bàn ${order.tableName}` : `#${order.number}`}
        </Typography>
      </DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <Stack direction="row" sx={{ justifyContent: 'space-between', alignItems: 'baseline' }}>
            <Typography variant="subtitle1">Phải trả</Typography>
            <Typography variant="h4">{money(due)}</Typography>
          </Stack>

          {due === 0 && (
            <Alert severity="info">
              Đơn 0 đ (đã giảm hết): xác nhận để đóng đơn, không cần khoản thu.
            </Alert>
          )}

          {needShift && (
            <Alert
              severity="warning"
              action={
                <Button color="inherit" size="small" onClick={() => setAskShift(true)}>
                  Mở ca
                </Button>
              }
            >
              Chưa mở ca thu ngân: chưa thu được tiền mặt. Mở ca, hoặc đổi sang chuyển khoản.
            </Alert>
          )}

          {due > 0 && (
            <Stack spacing={1} sx={{ alignItems: 'flex-start' }}>
              <Button
                size="small"
                variant={sharing ? 'contained' : 'outlined'}
                aria-expanded={sharing}
                startIcon={<Iconify icon="solar:users-group-rounded-bold" />}
                disabled={due < MIN_SHARES}
                onClick={() => setSharing((v) => !v)}
              >
                Chia đều
              </Button>
              {due < MIN_SHARES && (
                <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                  Số tiền quá nhỏ để chia đều (mỗi người ít nhất 1 đ).
                </Typography>
              )}
              {sharing && (
                <>
                  <Typography variant="body2">
                    Chia cho mấy người? Tiền lẻ dồn vào khoản đầu.
                  </Typography>
                  <Stack direction="row" spacing={0.75} useFlexGap sx={{ flexWrap: 'wrap' }}>
                    {Array.from({ length: MAX_SHARES - MIN_SHARES + 1 }, (_, i) => {
                      const people = MIN_SHARES + i;
                      return (
                        <Chip
                          key={people}
                          label={people}
                          aria-label={`Chia ${people} người`}
                          color={sharedBy === people ? 'primary' : 'default'}
                          variant={sharedBy === people ? 'filled' : 'outlined'}
                          disabled={due < people}
                          onClick={() => share(people)}
                          sx={{ minWidth: 40 }}
                        />
                      );
                    })}
                  </Stack>
                </>
              )}
            </Stack>
          )}

          {drafts.map((d, index) => (
            <Card key={d.key} variant="outlined" sx={{ p: 1.5 }}>
              <Stack spacing={1.5}>
                <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
                  <ToggleButtonGroup
                    exclusive
                    size="small"
                    value={d.method}
                    onChange={(_, v: PaymentMethod | null) =>
                      v && update(d.key, { method: v, received: null })
                    }
                    sx={{ flex: 1, flexWrap: 'wrap' }}
                  >
                    {methods.map((m) => (
                      <ToggleButton key={m} value={m} sx={{ flex: 1, gap: 0.5 }}>
                        <Iconify icon={METHOD_ICONS[m]} width={18} />
                        {PAYMENT_METHOD_LABELS[m]}
                      </ToggleButton>
                    ))}
                  </ToggleButtonGroup>
                  {drafts.length > 1 && (
                    <IconButton
                      aria-label={`Bỏ khoản ${index + 1}`}
                      onClick={() => setDrafts((list) => list.filter((x) => x.key !== d.key))}
                    >
                      <Iconify icon="solar:trash-bin-trash-bold" />
                    </IconButton>
                  )}
                </Stack>

                <MoneyField
                  label={drafts.length > 1 ? `Số tiền khoản ${index + 1}` : 'Số tiền'}
                  value={d.amount}
                  onChange={(v) => update(d.key, { amount: v })}
                  error={!!errors.lines[d.key] && d.amount === null}
                />

                {d.method === 'cash' && (
                  <CashPart
                    amount={d.amount}
                    received={d.received}
                    onReceived={(v) => update(d.key, { received: v })}
                  />
                )}

                {d.method === 'transfer' &&
                  (bankReady && d.amount && d.amount > 0 ? (
                    <TransferQr
                      account={shop!}
                      amount={d.amount}
                      purpose={order.code}
                      note="Kiểm tra tiền đã về tài khoản rồi mới bấm xác nhận."
                    />
                  ) : !bankReady ? (
                    <Alert severity="info">
                      Quán chưa khai tài khoản nhận tiền (màn Quán / chi nhánh) nên không có mã QR.
                      Khách chuyển khoản theo cách khác; kiểm tra tiền đã về rồi mới xác nhận.
                    </Alert>
                  ) : null)}

                {d.method === 'delivery_app' && (
                  <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                    App giao hàng thu tiền của khách, không tính vào tiền mặt của ca.
                  </Typography>
                )}

                {errors.lines[d.key] && (
                  <Typography variant="caption" sx={{ color: 'error.main' }}>
                    {errors.lines[d.key]}
                  </Typography>
                )}
              </Stack>
            </Card>
          ))}

          {due > 0 && (
            <Box>
              <Button
                size="small"
                startIcon={<Iconify icon="mingcute:add-line" />}
                disabled={drafts.length >= MAX_PAYMENTS}
                onClick={addLine}
              >
                Thêm khoản (trả nhiều cách)
              </Button>
            </Box>
          )}

          <Stack spacing={0.5}>
            {drafts.length > 1 && (
              <Stack direction="row" sx={{ justifyContent: 'space-between' }}>
                <Typography variant="body2">Đã nhập</Typography>
                <Typography variant="body2">{money(due - left)}</Typography>
              </Stack>
            )}
            {errors.total && (
              <Typography variant="body2" sx={{ color: 'error.main' }}>
                {errors.total}
              </Typography>
            )}
            {totalChange(drafts) > 0 && (
              <Stack direction="row" sx={{ justifyContent: 'space-between' }}>
                <Typography variant="subtitle1">Tiền thối</Typography>
                <Typography variant="h5" sx={{ color: 'warning.dark' }}>
                  {money(totalChange(drafts))}
                </Typography>
              </Stack>
            )}
          </Stack>

          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" disabled={busy} onClick={onClose}>
          Đóng
        </Button>
        <Button variant="contained" size="large" disabled={!valid || busy} onClick={submit}>
          Xác nhận đã thu
        </Button>
      </DialogActions>

      {askShift && (
        <OpenShiftDialog
          shopId={order.shopId}
          onOpened={(s) => {
            mutateShift(s, { revalidate: false });
            setAskShift(false);
          }}
          onClose={() => setAskShift(false)}
        />
      )}
    </Dialog>
  );
}

// ----------------------------------------------------------------------

function CashPart({
  amount,
  received,
  onReceived,
}: {
  amount: number | null;
  received: number | null;
  onReceived: (value: number | null) => void;
}) {
  const suggestions = amount ? cashSuggestions(amount) : [];
  const change = changeFor(amount, received);
  return (
    <Stack spacing={1}>
      {suggestions.length > 0 && (
        <Stack direction="row" spacing={0.75} useFlexGap sx={{ flexWrap: 'wrap' }}>
          {suggestions.map((v) => (
            <Chip
              key={v}
              label={v === amount ? 'Đưa vừa đủ' : v.toLocaleString('vi-VN')}
              color={(received ?? amount) === v ? 'primary' : 'default'}
              variant={(received ?? amount) === v ? 'filled' : 'outlined'}
              onClick={() => onReceived(v === amount ? null : v)}
            />
          ))}
        </Stack>
      )}
      <MoneyField
        label="Khách đưa"
        value={received}
        onChange={onReceived}
        helperText={
          received !== null && amount !== null && received >= amount
            ? `Thối lại: ${money(change)}`
            : 'Để trống nếu khách đưa vừa đủ'
        }
      />
    </Stack>
  );
}
