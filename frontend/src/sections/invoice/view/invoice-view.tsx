'use client';

import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Chip from '@mui/material/Chip';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import CardActionArea from '@mui/material/CardActionArea';

import { paths } from 'src/routes/paths';

import { useResponsive } from 'src/hooks/use-responsive';

import { useAuthContext } from 'src/auth/hooks';
import {
  useShops,
  errorMessage,
  voidPaidOrder,
  useOrderHistory,
  recordReceiptPrint,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { lineDetail } from 'src/sections/pos/utils';
import { mergedLabel } from 'src/sections/pos/split';
import { ReasonDialog } from 'src/sections/pos/dialogs';
import { Receipt, useReceiptPrint } from 'src/sections/checkout/receipt';
import { ShopSelect, useSelectedShop } from 'src/sections/menu/components';
import { DateRange, usePaperWidth, PaperWidthToggle } from 'src/sections/checkout/components';
import {
  revenueOf,
  refundedSum,
  businessToday,
  canReturnItems,
  voidRefundText,
} from 'src/sections/checkout/utils';

import type { Order, OrderLine, OrderStatus } from 'src/types/api';
import { ORDER_TYPE_LABELS, ORDER_STATUS_LABELS, PAYMENT_METHOD_LABELS } from 'src/types/api';

import { ReturnDialog } from '../return-dialog';

// ----------------------------------------------------------------------

const money = (v: number) => `${v.toLocaleString('vi-VN')} đ`;

const STATUS_COLORS: Record<OrderStatus, 'success' | 'error' | 'default' | 'info'> = {
  open: 'info',
  paid: 'success',
  voided: 'error',
  cancelled: 'default',
  merged: 'default',
};

type Filter = 'all' | Exclude<OrderStatus, 'open'>;

const FILTERS: { value: Filter; label: string }[] = [
  { value: 'all', label: 'Tất cả' },
  { value: 'paid', label: 'Đã thanh toán' },
  { value: 'voided', label: 'Đã huỷ hoá đơn' },
  { value: 'cancelled', label: 'Đơn huỷ' },
  { value: 'merged', label: 'Đã gộp' },
];

/**
 * Lịch sử hoá đơn (Q32): Quản lý trở lên xem theo khoảng ngày làm việc; Nhân viên chỉ thấy đơn đóng trong ca đang
 * mở. Xem chi tiết (mẫu hoá đơn), in lại (ghi lượt in, "IN LẠI"); trả lại món, huỷ hoá đơn (Quản lý trở lên, bắt
 * buộc lý do).
 */
export function InvoiceView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const canManage = user?.role === 'Owner' || user?.role === 'Manager';
  const timezone = user?.tenant.timezone;
  const { shops, shopId, select } = useSelectedShop();
  const today = businessToday(new Date(), timezone, user?.tenant.dayStartHour ?? 4);
  const [range, setRange] = useState({ from: today, to: today });
  const { orders, error, isLoading, mutate } = useOrderHistory(shopId, canManage ? range : {});
  const [filter, setFilter] = useState<Filter>('all');
  const [openId, setOpenId] = useState<string | null>(null);

  const visible = useMemo(
    () =>
      [...orders]
        .filter((o) => filter === 'all' || o.status === filter)
        .sort((a, b) => (b.closedAt ?? '').localeCompare(a.closedAt ?? '')),
    [orders, filter]
  );
  const revenue = revenueOf(orders);
  const selected = orders.find((o) => o.id === openId) ?? null;

  const time = (iso: string | null) =>
    iso
      ? new Date(iso).toLocaleString('vi-VN', {
          timeZone: timezone,
          hour: '2-digit',
          minute: '2-digit',
          day: '2-digit',
          month: '2-digit',
        })
      : '';

  return (
    <Container maxWidth={settings.themeStretch ? false : 'lg'}>
      <CustomBreadcrumbs
        heading="Hoá đơn"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Hoá đơn' }]}
        action={<ShopSelect shops={shops} value={shopId} onChange={select} />}
        sx={{ mb: { xs: 2, md: 3 } }}
      />

      {!shopId ? (
        <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
      ) : (
        <Stack spacing={2}>
          <Stack
            direction={{ xs: 'column', md: 'row' }}
            spacing={2}
            sx={{ alignItems: { md: 'center' }, justifyContent: 'space-between' }}
          >
            {canManage ? (
              <DateRange value={range} onChange={setRange} />
            ) : (
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Hoá đơn trong ca thu ngân đang mở. Lịch sử cũ hơn: nhờ Quản lý xem.
              </Typography>
            )}
            <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
              {FILTERS.map((f) => (
                <Chip
                  key={f.value}
                  label={f.label}
                  color={filter === f.value ? 'primary' : 'default'}
                  variant={filter === f.value ? 'filled' : 'outlined'}
                  onClick={() => setFilter(f.value)}
                />
              ))}
            </Stack>
          </Stack>

          <Typography variant="subtitle1">
            {revenue.count} hoá đơn đã thanh toán · {money(revenue.total)}
          </Typography>

          {error ? (
            <Alert severity="error">{errorMessage(error)}</Alert>
          ) : isLoading ? (
            <Typography variant="body2">Đang tải…</Typography>
          ) : !visible.length ? (
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              Chưa có hoá đơn nào.
            </Typography>
          ) : (
            <Stack spacing={1}>
              {visible.map((o) => (
                <Card key={o.id} sx={{ border: (t) => `solid 1px ${t.palette.divider}` }}>
                  <CardActionArea onClick={() => setOpenId(o.id)} sx={{ p: 1.5 }}>
                    <Stack direction="row" spacing={2} sx={{ alignItems: 'center' }}>
                      <Box sx={{ flex: 1, minWidth: 0 }}>
                        <Typography variant="subtitle2" noWrap>
                          #{o.number} ·{' '}
                          {o.tableName ? `Bàn ${o.tableName}` : ORDER_TYPE_LABELS[o.type]}
                          <Typography
                            component="span"
                            variant="caption"
                            sx={{ color: 'text.secondary', ml: 1 }}
                          >
                            {o.code}
                          </Typography>
                        </Typography>
                        <Typography
                          variant="caption"
                          component="div"
                          sx={{ color: 'text.secondary' }}
                          noWrap
                        >
                          {time(o.closedAt)}
                          {o.payments.some((p) => p.kind === 'payment')
                            ? ` · ${[
                                ...new Set(
                                  o.payments
                                    .filter((p) => p.kind === 'payment')
                                    .map((p) => PAYMENT_METHOD_LABELS[p.method])
                                ),
                              ].join(', ')}`
                            : ''}
                          {o.customerNote ? ` · ${o.customerNote}` : ''}
                        </Typography>
                        {orderLinks(o).map((text) => (
                          <Typography
                            key={text}
                            variant="caption"
                            component="div"
                            sx={{ color: 'text.secondary' }}
                          >
                            {text}
                          </Typography>
                        ))}
                        {o.status === 'paid' && o.lines.some((l) => l.returned) && (
                          <Typography
                            variant="caption"
                            component="div"
                            sx={{ color: 'warning.dark' }}
                          >
                            Có món trả lại · đã hoàn {money(refundedSum(o.payments))}
                          </Typography>
                        )}
                      </Box>
                      <Stack sx={{ alignItems: 'flex-end' }}>
                        <Typography
                          variant="subtitle2"
                          sx={{
                            whiteSpace: 'nowrap',
                            textDecoration:
                              o.status === 'voided' || o.status === 'cancelled'
                                ? 'line-through'
                                : 'none',
                          }}
                        >
                          {o.status === 'merged' ? '—' : money(o.total)}
                        </Typography>
                        <Label color={STATUS_COLORS[o.status]}>
                          {ORDER_STATUS_LABELS[o.status]}
                        </Label>
                      </Stack>
                    </Stack>
                  </CardActionArea>
                </Card>
              ))}
            </Stack>
          )}
        </Stack>
      )}

      {selected && (
        <InvoiceDialog
          key={selected.id}
          order={selected}
          mergedInto={orders.find((o) => o.id === selected.mergedInto) ?? null}
          onOpen={setOpenId}
          canManage={canManage}
          onChanged={() => mutate()}
          onClose={() => setOpenId(null)}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

/** Quan hệ với đơn khác: đã gộp vào, nhận gộp từ bàn nào, tách từ đơn nào. */
function orderLinks(o: Order): string[] {
  return [
    o.mergedIntoCode && `Đã gộp vào ${o.mergedIntoCode}`,
    mergedLabel(o),
    o.splitFromCode && `Tách từ ${o.splitFromCode}`,
  ].filter((text): text is string => !!text);
}

/** Món không còn tính tiền: khách trả lại sau thanh toán, hoặc huỷ lúc phục vụ. */
function RemovedLines({
  title,
  lines,
  time,
}: {
  title: string;
  lines: OrderLine[];
  time: (iso: string) => string;
}) {
  if (!lines.length) return null;
  return (
    <Box>
      <Typography variant="subtitle2">{title}</Typography>
      {lines.map((l) => {
        const detail = lineDetail(l);
        return (
          <Typography
            key={l.id}
            variant="body2"
            sx={{ color: 'text.secondary', wordBreak: 'break-word' }}
          >
            {l.quantity} × {l.itemName}
            {detail ? ` (${detail})` : ''}
            {l.voidedAt ? ` · ${time(l.voidedAt)}` : ''}
            {l.voidReason ? ` · ${l.voidReason}` : ''}
          </Typography>
        );
      })}
    </Box>
  );
}

function InvoiceDialog({
  order,
  mergedInto,
  onOpen,
  canManage,
  onChanged,
  onClose,
}: {
  order: Order;
  /** Đơn đã nhận gộp, nếu có trong danh sách đang xem. */
  mergedInto: Order | null;
  onOpen: (id: string) => void;
  canManage: boolean;
  onChanged: () => void;
  onClose: () => void;
}) {
  const { user } = useAuthContext();
  const { enqueueSnackbar } = useSnackbar();
  const fullScreen = !useResponsive('up', 'sm');
  const { shops } = useShops();
  const shop = shops.find((s) => s.id === order.shopId);
  const [width, setWidth] = usePaperWidth();
  const { print, printer } = useReceiptPrint();
  const [busy, setBusy] = useState(false);
  const [askVoid, setAskVoid] = useState(false);
  const [askReturn, setAskReturn] = useState(false);
  const isPaid = order.status === 'paid';
  const isMerged = order.status === 'merged';
  const timezone = user?.tenant.timezone;
  const canReturn =
    canManage && canReturnItems(order, new Date(), timezone, user?.tenant.dayStartHour ?? 4);
  const time = (iso: string) =>
    new Date(iso).toLocaleTimeString('vi-VN', {
      timeZone: timezone,
      hour: '2-digit',
      minute: '2-digit',
    });

  const reprint = async () => {
    setBusy(true);
    try {
      const result = await recordReceiptPrint(order.id);
      print({ order, shop, kind: 'receipt', reprint: result.reprint, width });
      onChanged();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm" fullScreen={fullScreen}>
      <DialogTitle>
        {isMerged ? 'Đơn' : 'Hoá đơn'} {order.code}
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          {ORDER_STATUS_LABELS[order.status]}
          {isPaid && order.receiptPrints > 0 ? ` · đã in ${order.receiptPrints} lần` : ''}
        </Typography>
      </DialogTitle>
      <DialogContent>
        <Stack spacing={2}>
          {order.cancelReason && (
            <Alert severity={order.status === 'voided' ? 'error' : 'warning'}>
              Lý do huỷ: {order.cancelReason}
            </Alert>
          )}
          {isMerged ? (
            <Alert
              severity="info"
              action={
                mergedInto && (
                  <Button color="inherit" size="small" onClick={() => onOpen(mergedInto.id)}>
                    Xem đơn
                  </Button>
                )
              }
            >
              Đã gộp vào {order.mergedIntoCode}. Món và tiền nằm ở đơn đó.
            </Alert>
          ) : (
            orderLinks(order).map((text) => (
              <Typography key={text} variant="body2" sx={{ color: 'text.secondary' }}>
                {text}
              </Typography>
            ))
          )}
          {!isMerged && (
            <Box sx={{ display: 'flex', justifyContent: 'center' }}>
              <Box
                sx={{
                  bgcolor: '#fff',
                  px: 2,
                  py: 1,
                  boxShadow: 4,
                  border: (t) => `solid 1px ${t.palette.divider}`,
                  maxWidth: 1,
                  overflowX: 'auto',
                }}
              >
                <Receipt
                  job={{ order, shop, kind: 'receipt', reprint: false, width }}
                  timezone={timezone}
                />
              </Box>
            </Box>
          )}
          <RemovedLines
            title="Khách trả lại sau khi thanh toán"
            lines={order.lines.filter((l) => l.returned)}
            time={time}
          />
          <RemovedLines
            title="Huỷ lúc phục vụ"
            lines={order.lines.filter((l) => l.status === 'void' && !l.returned)}
            time={time}
          />
          {isPaid && <PaperWidthToggle value={width} onChange={setWidth} />}
        </Stack>
      </DialogContent>
      <DialogActions sx={{ flexWrap: 'wrap', gap: 1 }}>
        {isPaid && canManage && (
          <Stack direction="row" spacing={1} sx={{ mr: 'auto' }}>
            <Button color="error" disabled={busy} onClick={() => setAskVoid(true)}>
              Huỷ hoá đơn
            </Button>
            {canReturn && (
              <Button color="warning" disabled={busy} onClick={() => setAskReturn(true)}>
                Trả lại món
              </Button>
            )}
          </Stack>
        )}
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        {isPaid && (
          <Button
            variant="contained"
            disabled={busy}
            startIcon={<Iconify icon="solar:printer-minimalistic-bold" />}
            onClick={reprint}
          >
            {order.receiptPrints > 0 ? 'In lại' : 'In hoá đơn'}
          </Button>
        )}
      </DialogActions>

      {askVoid && (
        <ReasonDialog
          title={`Huỷ hoá đơn ${order.code}`}
          description={`${voidRefundText(order.payments)} Chỉ huỷ được hoá đơn trong ngày làm việc. Tiền mặt trừ vào ca đang mở; chuyển khoản / app giao hàng chỉ ghi nhận, quán tự trả lại cho khách.`}
          confirmLabel="Huỷ hoá đơn"
          onSubmit={async (reason) => {
            try {
              await voidPaidOrder(order.id, order.version, reason);
              enqueueSnackbar('Đã huỷ hoá đơn');
              setAskVoid(false);
              onChanged();
            } catch (e) {
              enqueueSnackbar(errorMessage(e), { variant: 'error' });
              if ((e as { status?: number } | null)?.status === 409) {
                setAskVoid(false);
                onChanged();
              }
            }
          }}
          onClose={() => setAskVoid(false)}
        />
      )}
      {askReturn && isPaid && (
        <ReturnDialog
          order={order}
          onReturned={(refund) => {
            enqueueSnackbar(
              refund > 0 ? `Đã trả lại món, hoàn ${money(refund)}` : 'Đã trả lại món'
            );
            setAskReturn(false);
            onChanged();
          }}
          onConflict={(e) => {
            enqueueSnackbar(errorMessage(e), { variant: 'error' });
            onChanged();
          }}
          onReload={onChanged}
          onVoid={() => {
            setAskReturn(false);
            setAskVoid(true);
          }}
          onClose={() => setAskReturn(false)}
        />
      )}
      {printer}
    </Dialog>
  );
}
