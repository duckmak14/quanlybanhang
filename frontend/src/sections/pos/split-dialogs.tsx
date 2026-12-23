'use client';

import { useState, useEffect } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Divider from '@mui/material/Divider';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import ToggleButton from '@mui/material/ToggleButton';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import CardActionArea from '@mui/material/CardActionArea';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';

import { useResponsive } from 'src/hooks/use-responsive';

import type { SplitTarget } from 'src/api/tenant';
import { errorMessage, splitPayOrder, previewSplitOrder } from 'src/api/tenant';

import Iconify from 'src/components/iconify';

import { useReceiptPrint } from 'src/sections/checkout/receipt';
import { usePaperWidth } from 'src/sections/checkout/components';
import { PaymentDialog } from 'src/sections/checkout/payment-dialog';

import type {
  Shop,
  Order,
  OrderLine,
  DiningTable,
  OrderLinePick,
  OrderSplitPreview,
} from 'src/types/api';

import type { LinePicks } from './split';
import { FreeTables, useSubmitting, QuantityStepper } from './dialogs';
import { lineDetail, isConflict, formatMoney, activeQuantity, isNetworkError } from './utils';
import {
  pickError,
  splitLocks,
  validPicks,
  partialOrder,
  DISCOUNT_LOCK,
  orderPlaceName,
  pickedQuantity,
  hasOrderDiscount,
  splitPayLineLock,
  otherDineInOrders,
} from './split';

// ----------------------------------------------------------------------
// Gộp bàn, tách / chuyển món, trả riêng (docs/plans/orders-2b.md mục 5). `order` là đơn đang tự tải lại: `version` gửi đi
// luôn là bản mới nhất trên màn hình. Lỗi thì dialog mở nguyên, giữ lựa chọn.

type TableGroups = { id: string; name: string; tables: DiningTable[] }[];

/** Chọn món kèm số lượng. Bấm tên món: chọn hết / bỏ chọn dòng đó. Món đã huỷ không hiện. */
export function LinePicker({
  lines,
  value,
  onChange,
  lineLock,
}: {
  lines: OrderLine[];
  value: LinePicks;
  onChange: (value: LinePicks) => void;
  /** Lý do dòng không chọn được; `null`: chọn được. */
  lineLock?: (line: OrderLine) => string | null;
}) {
  return (
    <Stack divider={<Divider flexItem sx={{ borderStyle: 'dashed' }} />}>
      {lines
        .filter((l) => l.status !== 'void')
        .map((line) => {
          const lock = lineLock?.(line) ?? null;
          const quantity = lock ? 0 : Math.min(value[line.id] ?? 0, line.quantity);
          const set = (q: number) => onChange({ ...value, [line.id]: q });
          const detail = lineDetail(line);
          return (
            <Stack
              key={line.id}
              direction="row"
              spacing={1}
              sx={{ py: 1, alignItems: 'center', opacity: lock ? 0.6 : 1 }}
            >
              <Box
                onClick={lock ? undefined : () => set(quantity ? 0 : line.quantity)}
                sx={{ flex: 1, minWidth: 0, cursor: lock ? 'default' : 'pointer' }}
              >
                <Typography
                  variant="subtitle2"
                  sx={{ wordBreak: 'break-word', color: quantity ? 'primary.main' : 'inherit' }}
                >
                  {line.itemName}
                </Typography>
                {detail && (
                  <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }}>
                    {detail}
                  </Typography>
                )}
                {line.note && (
                  <Typography variant="caption" component="div" sx={{ fontStyle: 'italic' }}>
                    “{line.note}”
                  </Typography>
                )}
                <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }}>
                  Có {line.quantity} · {formatMoney(line.lineTotal)}
                </Typography>
                {lock && (
                  <Typography variant="caption" component="div" sx={{ color: 'warning.dark' }}>
                    {lock}
                  </Typography>
                )}
              </Box>
              {!lock && (
                <Box role="group" aria-label={`Số lượng ${line.itemName}`}>
                  <QuantityStepper value={quantity} onChange={set} min={0} max={line.quantity} />
                </Box>
              )}
            </Stack>
          );
        })}
    </Stack>
  );
}

// ----------------------------------------------------------------------

type PreviewResult = { key: string; data?: OrderSplitPreview; error?: unknown };

/** Tiền hai phần do server tính, theo đúng `version` và món đang chọn; đổi lựa chọn thì tính lại (chờ 250 ms). */
export function useSplitPreview(order: Order, picks: OrderLinePick[], enabled: boolean) {
  const [result, setResult] = useState<PreviewResult | null>(null);
  const [attempt, setAttempt] = useState(0);
  const { id, version } = order;
  const picksKey = JSON.stringify(picks);
  const key = `${id}|${version}|${picksKey}|${attempt}`;

  useEffect(() => {
    if (!enabled) return undefined;
    let stale = false;
    const timer = window.setTimeout(async () => {
      try {
        const data = await previewSplitOrder(id, version, JSON.parse(picksKey));
        if (!stale) setResult({ key, data });
      } catch (error) {
        if (!stale) setResult({ key, error });
      }
    }, 250);
    return () => {
      stale = true;
      window.clearTimeout(timer);
    };
  }, [enabled, id, version, picksKey, key]);

  // Kết quả của lựa chọn / bản đơn cũ không được dùng.
  const current = enabled && result?.key === key ? result : null;
  return {
    preview: current?.data ?? null,
    error: current?.error,
    retry: () => setAttempt((n) => n + 1),
  };
}

function PreviewBox({
  message,
  preview,
  error,
  takenLabel,
  onRetry,
}: {
  /** Lựa chọn chưa dùng được: hiện lời nhắc thay cho số tiền. */
  message: string | null;
  preview: OrderSplitPreview | null;
  error: unknown;
  takenLabel: string;
  onRetry: () => void;
}) {
  if (message)
    return (
      <Typography variant="body2" sx={{ color: 'text.secondary' }}>
        {message}
      </Typography>
    );
  if (error)
    return (
      <Alert
        severity="error"
        action={
          <Button color="inherit" size="small" onClick={onRetry}>
            Thử lại
          </Button>
        }
      >
        {isNetworkError(error)
          ? 'Mất kết nối, chưa tính được tiền. Lựa chọn vẫn được giữ.'
          : errorMessage(error)}
      </Alert>
    );
  if (!preview)
    return (
      <Typography variant="body2" sx={{ color: 'text.secondary' }}>
        Đang tính tiền…
      </Typography>
    );
  return (
    <Stack spacing={0.5}>
      <Stack direction="row" sx={{ justifyContent: 'space-between' }}>
        <Typography variant="subtitle1">{takenLabel}</Typography>
        <Typography variant="subtitle1">{formatMoney(preview.taken.total)}</Typography>
      </Stack>
      {preview.taken.discountAmount > 0 && (
        <Typography variant="caption" sx={{ color: 'text.secondary' }}>
          {formatMoney(preview.taken.subtotal)}, giảm cả đơn −
          {formatMoney(preview.taken.discountAmount)}
        </Typography>
      )}
      <Stack direction="row" sx={{ justifyContent: 'space-between' }}>
        <Typography variant="body2">Còn lại ở đơn này</Typography>
        <Typography variant="body2">{formatMoney(preview.remaining.total)}</Typography>
      </Stack>
    </Stack>
  );
}

/** Đơn đổi ở máy khác trong lúc đang chọn: nhắc xem lại. */
export function useChangedAlert(order: Order) {
  const [openedVersion] = useState(order.version);
  return order.version === openedVersion ? null : (
    <Alert severity="warning">
      Đơn vừa thay đổi (có thể ở máy khác). Kiểm tra lại món đã chọn trước khi tiếp tục.
    </Alert>
  );
}

/** Một đơn đích trong danh sách chọn. */
function OrderChoice({
  order,
  selected,
  lock,
  disabled,
  onClick,
}: {
  order: Order;
  selected: boolean;
  lock: string | null;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <Card
      variant="outlined"
      sx={{
        opacity: lock ? 0.6 : 1,
        bgcolor: selected ? 'primary.lighter' : 'background.paper',
        borderColor: selected ? 'primary.main' : 'divider',
      }}
    >
      <CardActionArea
        disabled={!!lock || disabled}
        aria-pressed={selected}
        onClick={onClick}
        sx={{ p: 1.5 }}
      >
        <Stack direction="row" spacing={1} sx={{ justifyContent: 'space-between' }}>
          <Typography variant="subtitle2" noWrap>
            {orderPlaceName(order)}
          </Typography>
          <Typography variant="subtitle2" sx={{ whiteSpace: 'nowrap' }}>
            {formatMoney(order.total)}
          </Typography>
        </Stack>
        <Typography variant="caption" sx={{ color: 'text.secondary' }}>
          {lock ??
            [`#${order.number}`, `${activeQuantity(order)} món`, order.customerNote]
              .filter(Boolean)
              .join(' · ')}
        </Typography>
      </CardActionArea>
    </Card>
  );
}

const TARGET_DISCOUNT_LOCK = 'Đang giảm giá cả đơn: bỏ giảm giá trước.';
const targetLock = (order: Order) => (hasOrderDiscount(order) ? TARGET_DISCOUNT_LOCK : null);

// ----------------------------------------------------------------------

/** Gộp đơn khác vào đơn này (Q3, Q4): chọn đơn, xem rõ bàn nào về trống rồi mới gộp. */
export function MergeDialog({
  order,
  openOrders,
  onSubmit,
  onClose,
}: {
  order: Order;
  openOrders: Order[];
  onSubmit: (from: Order) => Promise<unknown>;
  onClose: () => void;
}) {
  const [fromId, setFromId] = useState<string | null>(null);
  const { busy, submit } = useSubmitting();
  const fullScreen = !useResponsive('up', 'sm');
  const candidates = otherDineInOrders(openOrders, order);
  const from = candidates.find((o) => o.id === fromId && !targetLock(o));
  const lock = splitLocks(order).merge;
  const here = orderPlaceName(order);

  return (
    <Dialog
      open
      onClose={busy ? undefined : onClose}
      fullWidth
      maxWidth="sm"
      fullScreen={fullScreen}
      scroll="paper"
    >
      <DialogTitle>Gộp vào {here}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={1.5}>
          {lock && <Alert severity="warning">{lock}</Alert>}
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Chọn đơn cần gộp vào {here}:
          </Typography>
          {!candidates.length && (
            <Alert severity="info">Không có đơn tại chỗ nào khác đang mở.</Alert>
          )}
          {candidates.map((o) => (
            <OrderChoice
              key={o.id}
              order={o}
              selected={o.id === from?.id}
              lock={targetLock(o)}
              disabled={busy}
              onClick={() => setFromId(o.id)}
            />
          ))}
        </Stack>
      </DialogContent>
      {from && (
        <Alert severity="info" sx={{ mx: 2, mt: 2 }}>
          Toàn bộ món của <b>{orderPlaceName(from)}</b> chuyển sang <b>{here}</b>.{' '}
          {from.tableName ? (
            <b>Bàn {from.tableName} về trống</b>
          ) : (
            'Đơn kia đóng lại'
          )}
          . Tổng mới {formatMoney(order.total + from.total)}.
        </Alert>
      )}
      <DialogActions>
        <Button color="inherit" disabled={busy} onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          disabled={!from || !!lock || busy}
          onClick={() => from && submit(() => onSubmit(from))}
        >
          Gộp vào {here}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------

/** Tách / chuyển món sang bàn trống hoặc đơn tại chỗ đang mở (Q6). */
export function SplitDialog({
  order,
  openOrders,
  tableGroups,
  busyTableIds,
  onSubmit,
  onClose,
}: {
  order: Order;
  openOrders: Order[];
  tableGroups: TableGroups;
  busyTableIds: Set<string>;
  onSubmit: (lines: OrderLinePick[], target: SplitTarget, targetName: string) => Promise<unknown>;
  onClose: () => void;
}) {
  const [picks, setPicks] = useState<LinePicks>({});
  const [mode, setMode] = useState<'table' | 'order'>('table');
  const [tableId, setTableId] = useState<string | null>(null);
  const [toId, setToId] = useState<string | null>(null);
  const { busy, submit } = useSubmitting();
  const fullScreen = !useResponsive('up', 'sm');
  const changed = useChangedAlert(order);

  const lines = validPicks(order.lines, picks);
  const problem = pickError(order, lines);
  const { preview, error, retry } = useSplitPreview(order, lines, !problem);

  const locks = splitLocks(order);
  const candidates = otherDineInOrders(openOrders, order);
  // Bàn vừa có đơn / đơn vừa đóng ở máy khác thì phải chọn lại nơi nhận.
  const table = tableGroups
    .flatMap((g) => g.tables)
    .find((t) => t.id === tableId && !busyTableIds.has(t.id));
  const to = candidates.find((o) => o.id === toId && !targetLock(o));
  const target: { value: SplitTarget; name: string } | null =
    mode === 'table'
      ? table
        ? { value: { tableId: table.id }, name: `Bàn ${table.name}` }
        : null
      : to && !locks.transfer
        ? { value: { toOrderId: to.id, toVersion: to.version }, name: orderPlaceName(to) }
        : null;

  return (
    <Dialog
      open
      onClose={busy ? undefined : onClose}
      fullWidth
      maxWidth="sm"
      fullScreen={fullScreen}
      scroll="paper"
    >
      <DialogTitle>Tách / chuyển món · {orderPlaceName(order)}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          {changed}
          <LinePicker lines={order.lines} value={picks} onChange={setPicks} />
          <Divider />
          <Typography variant="subtitle1">Chuyển sang</Typography>
          <ToggleButtonGroup
            exclusive
            fullWidth
            size="small"
            value={mode}
            onChange={(_, v: 'table' | 'order' | null) => v && setMode(v)}
          >
            <ToggleButton value="table">Bàn trống</ToggleButton>
            <ToggleButton value="order">Đơn đang mở</ToggleButton>
          </ToggleButtonGroup>
          {mode === 'table' && (
            <FreeTables
              groups={tableGroups}
              busyTableIds={busyTableIds}
              selected={table?.id ?? null}
              disabled={busy}
              onPick={(t) => setTableId(t.id)}
            />
          )}
          {mode === 'order' && locks.transfer === DISCOUNT_LOCK && (
            <Alert severity="warning">{DISCOUNT_LOCK} Tách sang bàn trống vẫn được.</Alert>
          )}
          {mode === 'order' && !locks.transfer && (
            <Stack spacing={1}>
              {!candidates.length && (
                <Alert severity="info">Không có đơn tại chỗ nào khác đang mở.</Alert>
              )}
              {candidates.map((o) => (
                <OrderChoice
                  key={o.id}
                  order={o}
                  selected={o.id === to?.id}
                  lock={targetLock(o)}
                  disabled={busy}
                  onClick={() => setToId(o.id)}
                />
              ))}
            </Stack>
          )}
        </Stack>
      </DialogContent>
      <Box sx={{ px: 3, pt: 2 }}>
        <PreviewBox
          message={problem}
          preview={preview}
          error={error}
          takenLabel={`Chuyển ${pickedQuantity(lines)} suất`}
          onRetry={retry}
        />
      </Box>
      <DialogActions>
        <Button color="inherit" disabled={busy} onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          disabled={!preview || !target || busy}
          onClick={() => target && submit(() => onSubmit(lines, target.value, target.name))}
        >
          {target ? `Chuyển sang ${target.name}` : 'Chọn nơi nhận'}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------

/**
 * Trả riêng (Q7): chọn món → thu tiền bằng màn thanh toán có sẵn → in hoá đơn của đơn mới → về đơn gốc.
 * Lúc thu tiền, món / số tiền / `version` được giữ cố định theo lần xem trước: đơn đổi ở máy khác thì server trả 409.
 */
export function SplitPayDialog({
  order,
  shop,
  onPaid,
  onConflict,
  onClose,
}: {
  order: Order;
  shop: Shop | undefined;
  /** Đã thu xong: tải lại đơn gốc (dialog còn mở để in). */
  onPaid: () => void;
  /** 409: báo lỗi và tải lại đơn; dialog về bước chọn món. */
  onConflict: (error: unknown) => void;
  onClose: () => void;
}) {
  const [picks, setPicks] = useState<LinePicks>({});
  const [charge, setCharge] = useState<{
    order: Order;
    lines: OrderLinePick[];
    total: number;
  } | null>(null);
  // Lần thu trước mất kết nối nên không biết server đã ghi chưa.
  const [uncertain, setUncertain] = useState(false);
  const fullScreen = !useResponsive('up', 'sm');
  const changed = useChangedAlert(order);
  const [paperWidth] = usePaperWidth();
  const { print, printer } = useReceiptPrint();

  const lineLock = (line: OrderLine) => splitPayLineLock(order, line);
  const lines = validPicks(order.lines, picks, lineLock);
  const problem = pickError(order, lines);
  const { preview, error, retry } = useSplitPreview(order, lines, !problem && !charge);

  if (charge) {
    return (
      <PaymentDialog
        order={charge.order}
        shop={shop}
        charge={{
          total: charge.total,
          title: `Trả riêng · ${charge.order.code}`,
          pay: async (payments) => {
            try {
              const paid = await splitPayOrder(charge.order.id, {
                version: charge.order.version,
                lines: charge.lines,
                expectedTotal: charge.total,
                payments,
              });
              setUncertain(false);
              return paid;
            } catch (e) {
              if (isNetworkError(e)) setUncertain(true);
              // Có thể lần trước đã thu: buộc chọn lại món, tránh thu hai lần.
              else if (isConflict(e) && uncertain) setPicks({});
              throw e;
            }
          },
        }}
        onPaid={onPaid}
        onConflict={(e) => {
          setCharge(null);
          onConflict(e);
        }}
        onClose={onClose}
      />
    );
  }

  return (
    <Dialog
      open
      onClose={onClose}
      fullWidth
      maxWidth="sm"
      fullScreen={fullScreen}
      scroll="paper"
    >
      <DialogTitle>Trả riêng · {orderPlaceName(order)}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          {uncertain ? (
            <Alert severity="warning">
              Lần thu trước bị mất kết nối và có thể đã được ghi. Xem lại món còn trên đơn và màn
              Hoá đơn trước khi thu tiếp.
            </Alert>
          ) : (
            changed
          )}
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Chọn món khách này trả. Phần còn lại vẫn mở ở đơn này.
          </Typography>
          <LinePicker lines={order.lines} value={picks} onChange={setPicks} lineLock={lineLock} />
        </Stack>
      </DialogContent>
      <Box sx={{ px: 3, pt: 2 }}>
        <PreviewBox
          message={problem}
          preview={preview}
          error={error}
          takenLabel={`Trả riêng ${pickedQuantity(lines)} suất`}
          onRetry={retry}
        />
      </Box>
      <DialogActions sx={{ flexWrap: 'wrap', gap: 1 }}>
        <Button
          variant="outlined"
          disabled={!preview}
          startIcon={<Iconify icon="solar:printer-minimalistic-bold" />}
          onClick={() =>
            preview &&
            print({
              order: partialOrder(order, lines, preview.taken),
              shop,
              kind: 'bill',
              partial: true,
              reprint: false,
              width: paperWidth,
            })
          }
          sx={{ mr: 'auto' }}
        >
          In tạm tính
        </Button>
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          disabled={!preview}
          onClick={() => preview && setCharge({ order, lines, total: preview.taken.total })}
        >
          Thu tiền
        </Button>
      </DialogActions>
      {printer}
    </Dialog>
  );
}
