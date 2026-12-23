'use client';

import { useState } from 'react';

import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Divider from '@mui/material/Divider';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import ToggleButton from '@mui/material/ToggleButton';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';

import { useResponsive } from 'src/hooks/use-responsive';

import { errorMessage, useCurrentShift, returnOrderItems } from 'src/api/tenant';

import { useSubmitting } from 'src/sections/pos/dialogs';
import { MoneyField, OpenShiftDialog } from 'src/sections/checkout/components';
import { LinePicker, useChangedAlert, useSplitPreview } from 'src/sections/pos/split-dialogs';
import { pickError, validPicks, type LinePicks, pickedQuantity } from 'src/sections/pos/split';
import {
  refundError,
  refundables,
  suggestRefunds,
  toRefundInputs,
} from 'src/sections/checkout/utils';
import {
  isConflict,
  REASON_MAX,
  lineDetail,
  formatMoney,
  activeQuantity,
  isNetworkError,
} from 'src/sections/pos/utils';

import { PAYMENT_METHOD_LABELS } from 'src/types/api';
import type { Order, RefundInput, OrderLinePick } from 'src/types/api';

// ----------------------------------------------------------------------

/** Lần trả lại chờ xác nhận: giữ cố định theo lần xem trước, gửi lại vẫn đúng `version` này nên không hoàn hai lần. */
type Pending = {
  order: Order;
  lines: OrderLinePick[];
  reason: string;
  restock: boolean;
  refund: number;
  refunds: RefundInput[];
};

/**
 * Trả lại món sau khi thanh toán (Q11–Q16): chọn món, lý do, đã làm / chưa làm, chia tiền hoàn → xác nhận → gửi.
 * `order` là hoá đơn đang tự tải lại. Trả hết món thì chuyển sang huỷ hoá đơn.
 */
export function ReturnDialog({
  order,
  onReturned,
  onConflict,
  onReload,
  onVoid,
  onClose,
}: {
  order: Order;
  onReturned: (refund: number) => void;
  /** 409: báo lỗi và tải lại hoá đơn. */
  onConflict: (error: unknown) => void;
  onReload: () => void;
  onVoid: () => void;
  onClose: () => void;
}) {
  const [picks, setPicks] = useState<LinePicks>({});
  const [reason, setReason] = useState('');
  const [restock, setRestock] = useState(false);
  // Tiền hoàn sửa tay, chỉ dùng khi tiền hoàn và các khoản chưa đổi.
  const [edited, setEdited] = useState<{
    key: string;
    amounts: Record<string, number | null>;
  } | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  // Lần gửi trước mất kết nối nên không biết server đã ghi chưa.
  const [uncertain, setUncertain] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [askShift, setAskShift] = useState(false);
  const { busy, submit } = useSubmitting();
  const fullScreen = !useResponsive('up', 'sm');
  const changed = useChangedAlert(order);
  const { shift, isLoading: shiftLoading, mutate: mutateShift } = useCurrentShift(order.shopId);

  const lines = validPicks(order.lines, picks);
  const returnAll = pickedQuantity(lines) >= activeQuantity(order);
  const problem = pickError(order, lines);
  const {
    preview,
    error: previewError,
    retry,
  } = useSplitPreview(order, lines, !problem && !pending);

  const paid = refundables(order.payments);
  // Không dùng `taken.total`: giảm theo % có thể lệch 1 đ.
  const refund = preview ? order.total - preview.remaining.total : null;
  const key = `${order.version}|${refund}`;
  const amounts = edited?.key === key ? edited.amounts : suggestRefunds(refund ?? 0, paid);
  const splitProblem = refund === null ? null : refundError(refund, paid, amounts);
  const refunds = toRefundInputs(paid, amounts);
  const hasCash = (list: RefundInput[]) =>
    list.some((r) => paid.find((p) => p.paymentId === r.paymentId)?.method === 'cash');
  const needShift = refund !== null && hasCash(refunds) && !shiftLoading && !shift;
  const text = reason.trim();
  const ready =
    refund !== null && !splitProblem && !needShift && !!text && text.length <= REASON_MAX;

  const shiftAlert = (
    <Alert
      severity="warning"
      action={
        <Button color="inherit" size="small" onClick={() => setAskShift(true)}>
          Mở ca
        </Button>
      }
    >
      Chưa mở ca thu ngân: chưa hoàn được tiền mặt.
    </Alert>
  );
  const shiftDialog = askShift && (
    <OpenShiftDialog
      shopId={order.shopId}
      onOpened={() => {
        setAskShift(false);
        setError(null);
        mutateShift();
      }}
      onClose={() => setAskShift(false)}
    />
  );

  // ------------------------------------------------------------------
  // Bước 2: xác nhận.

  if (pending) {
    const back = () => {
      setPending(null);
      setError(null);
      // Lần trước có thể đã ghi: buộc chọn lại món theo hoá đơn mới nhất.
      if (uncertain) setPicks({});
    };
    const outdated = !busy && order.version !== pending.order.version;
    const send = async () => {
      setError(null);
      try {
        await returnOrderItems(pending.order.id, {
          version: pending.order.version,
          lines: pending.lines,
          reason: pending.reason,
          restock: pending.restock,
          refunds: pending.refunds,
        });
        onReturned(pending.refund);
      } catch (e) {
        if (isConflict(e)) {
          setPending(null);
          if (uncertain) setPicks({});
          onConflict(e);
        } else if (isNetworkError(e)) {
          setUncertain(true);
          setError(
            'Mất kết nối, chưa rõ đã ghi hay chưa. Kiểm tra mạng rồi bấm lại: nếu lần trước đã ghi thì không bị hoàn hai lần.'
          );
          onReload();
        } else {
          setError(errorMessage(e));
          mutateShift();
        }
      }
    };

    return (
      <Dialog
        open
        onClose={busy ? undefined : onClose}
        fullWidth
        maxWidth="sm"
        fullScreen={fullScreen}
      >
        <DialogTitle>Xác nhận trả lại món · {order.code}</DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            <Stack spacing={0.5}>
              {pending.lines.map((p) => {
                const line = pending.order.lines.find((l) => l.id === p.lineId);
                const detail = line ? lineDetail(line) : '';
                return (
                  <Typography key={p.lineId} variant="body2">
                    <b>{p.quantity} ×</b> {line?.itemName}
                    {detail ? ` (${detail})` : ''}
                  </Typography>
                );
              })}
            </Stack>
            <Typography variant="body2">Lý do: {pending.reason}</Typography>
            <Typography variant="body2">
              {pending.restock
                ? 'Món chưa làm: cộng lại nguyên liệu vào kho.'
                : 'Món đã làm: không cộng lại kho.'}
            </Typography>
            <Divider />
            <Stack direction="row" sx={{ justifyContent: 'space-between', alignItems: 'baseline' }}>
              <Typography variant="subtitle1">Hoàn cho khách</Typography>
              <Typography variant="h4">{formatMoney(pending.refund)}</Typography>
            </Stack>
            {pending.refunds.map((r) => {
              const method = pending.order.payments.find((p) => p.id === r.paymentId)?.method;
              return (
                <Stack key={r.paymentId} direction="row" sx={{ justifyContent: 'space-between' }}>
                  <Typography variant="body2">
                    {method ? PAYMENT_METHOD_LABELS[method] : ''}
                    {method === 'cash' ? ' (trừ vào ca đang mở)' : ' (quán tự chuyển trả khách)'}
                  </Typography>
                  <Typography variant="body2" sx={{ whiteSpace: 'nowrap' }}>
                    {formatMoney(r.amount)}
                  </Typography>
                </Stack>
              );
            })}
            {outdated ? (
              <Alert severity="warning">
                {uncertain
                  ? 'Hoá đơn đã thay đổi: lần gửi trước có thể đã được ghi. Đóng lại và xem món trả lại trên hoá đơn trước khi làm tiếp.'
                  : 'Hoá đơn vừa thay đổi ở máy khác. Quay lại để kiểm tra món và tiền hoàn.'}
              </Alert>
            ) : (
              error && <Alert severity="error">{error}</Alert>
            )}
            {!outdated && hasCash(pending.refunds) && !shiftLoading && !shift && shiftAlert}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" disabled={busy} onClick={back}>
            Quay lại
          </Button>
          <Button
            variant="contained"
            color="error"
            disabled={busy || outdated}
            onClick={() => submit(send)}
          >
            {pending.refund > 0 ? `Hoàn ${formatMoney(pending.refund)}` : 'Trả lại món'}
          </Button>
        </DialogActions>
        {shiftDialog}
      </Dialog>
    );
  }

  // ------------------------------------------------------------------
  // Bước 1: chọn món, lý do, chia tiền hoàn.

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen} scroll="paper">
      <DialogTitle>Trả lại món · {order.code}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          {uncertain ? (
            <Alert severity="warning">
              Lần gửi trước bị mất kết nối và có thể đã được ghi. Xem món trả lại và các khoản hoàn
              trên hoá đơn trước khi làm tiếp.
            </Alert>
          ) : (
            changed
          )}
          <LinePicker lines={order.lines} value={picks} onChange={setPicks} />
          <Divider />
          <TextField
            label="Lý do"
            required
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            error={text.length > REASON_MAX}
            helperText={`${text.length}/${REASON_MAX}`}
            fullWidth
          />
          <Stack spacing={1}>
            <ToggleButtonGroup
              exclusive
              fullWidth
              size="small"
              value={restock}
              onChange={(_, v: boolean | null) => v !== null && setRestock(v)}
            >
              <ToggleButton value={false}>Đã làm</ToggleButton>
              <ToggleButton value>Chưa làm</ToggleButton>
            </ToggleButtonGroup>
            <Typography variant="caption" sx={{ color: 'text.secondary' }}>
              {restock
                ? 'Món chưa làm: nguyên liệu được cộng lại vào kho.'
                : 'Món đã làm: không cộng lại kho, giá vốn tính vào báo cáo Food cost.'}
            </Typography>
          </Stack>

          {refund !== null && refund > 0 && paid.length > 1 && (
            <Stack spacing={1.5}>
              <Typography variant="subtitle2">Hoàn theo khoản đã trả</Typography>
              {paid.map((p) => (
                <MoneyField
                  key={p.paymentId}
                  label={PAYMENT_METHOD_LABELS[p.method]}
                  value={amounts[p.paymentId] ?? null}
                  max={p.amount}
                  onChange={(v) => setEdited({ key, amounts: { ...amounts, [p.paymentId]: v } })}
                  helperText={`Còn hoàn được ${formatMoney(p.amount)}`}
                />
              ))}
              {splitProblem && <Alert severity="error">{splitProblem}</Alert>}
            </Stack>
          )}
          {needShift && shiftAlert}
        </Stack>
      </DialogContent>
      <Stack spacing={0.5} sx={{ px: 3, pt: 2 }}>
        {returnAll ? (
          <Alert
            severity="info"
            action={
              <Button color="inherit" size="small" onClick={onVoid}>
                Huỷ hoá đơn
              </Button>
            }
          >
            Trả lại hết mọi món thì dùng Huỷ hoá đơn.
          </Alert>
        ) : problem ? (
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            {problem}
          </Typography>
        ) : previewError ? (
          <Alert
            severity="error"
            action={
              <Button
                color="inherit"
                size="small"
                onClick={() => {
                  onReload();
                  retry();
                }}
              >
                Thử lại
              </Button>
            }
          >
            {isNetworkError(previewError)
              ? 'Mất kết nối, chưa tính được tiền hoàn. Lựa chọn vẫn được giữ.'
              : errorMessage(previewError)}
          </Alert>
        ) : !preview || refund === null ? (
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Đang tính tiền…
          </Typography>
        ) : (
          <>
            <Stack direction="row" sx={{ justifyContent: 'space-between' }}>
              <Typography variant="subtitle1">
                Hoàn cho khách ({pickedQuantity(lines)} suất)
              </Typography>
              <Typography variant="subtitle1">{formatMoney(refund)}</Typography>
            </Stack>
            {paid.length === 1 && refund > 0 && (
              <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                Hoàn bằng {PAYMENT_METHOD_LABELS[paid[0].method].toLowerCase()}
              </Typography>
            )}
            <Stack direction="row" sx={{ justifyContent: 'space-between' }}>
              <Typography variant="body2">Hoá đơn còn lại</Typography>
              <Typography variant="body2">{formatMoney(preview.remaining.total)}</Typography>
            </Stack>
            {!text && (
              <Typography variant="caption" sx={{ color: 'warning.dark' }}>
                Nhập lý do để tiếp tục.
              </Typography>
            )}
          </>
        )}
      </Stack>
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          disabled={!ready}
          onClick={() => {
            if (refund === null) return;
            setUncertain(false);
            setError(null);
            setPending({ order, lines, reason: text, restock, refund, refunds });
          }}
        >
          Tiếp tục
        </Button>
      </DialogActions>
      {shiftDialog}
    </Dialog>
  );
}
