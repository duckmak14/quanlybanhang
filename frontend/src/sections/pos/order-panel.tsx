'use client';

import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Tab from '@mui/material/Tab';
import Card from '@mui/material/Card';
import Chip from '@mui/material/Chip';
import Menu from '@mui/material/Menu';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Divider from '@mui/material/Divider';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import InputAdornment from '@mui/material/InputAdornment';
import CardActionArea from '@mui/material/CardActionArea';

import { useResponsive } from 'src/hooks/use-responsive';

import { useAuthContext } from 'src/auth/hooks';
import type { OrderLineInput } from 'src/api/tenant';
import {
  useOrder,
  useShops,
  sendOrder,
  moveOrder,
  mergeOrder,
  splitOrder,
  cancelOrder,
  createOrder,
  useShopMenu,
  errorMessage,
  addOrderLines,
  voidOrderLine,
  deleteOrderLine,
  updateOrderLine,
  setOrderDiscount,
  updateOrderCustomer,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import { useReceiptPrint } from 'src/sections/checkout/receipt';
import { usePaperWidth } from 'src/sections/checkout/components';
import { PaymentDialog } from 'src/sections/checkout/payment-dialog';

import type {
  Order,
  OrderLine,
  OrderType,
  DiningTable,
  DeliveryChannel,
  OrderLineStatus,
} from 'src/types/api';
import {
  ORDER_TYPE_LABELS,
  ORDER_STATUS_LABELS,
  DELIVERY_CHANNEL_LABELS,
  ORDER_LINE_STATUS_LABELS,
} from 'src/types/api';

import type { LineChoice } from './dialogs';
import type { MenuItemView } from './utils';
import { splitLocks, mergedLabel, orderPlaceName } from './split';
import { MergeDialog, SplitDialog, SplitPayDialog } from './split-dialogs';
import { ItemDialog, MoveDialog, ReasonDialog, DiscountDialog } from './dialogs';
import {
  minPrice,
  isQuickAdd,
  filterMenu,
  lineDetail,
  isConflict,
  formatMoney,
  hasSentLines,
  countNewLines,
  isNetworkError,
  CUSTOMER_NOTE_MAX,
} from './utils';

// ----------------------------------------------------------------------

/** Đơn chưa tạo: chỉ tạo trên server khi gọi món đầu tiên (không để lại đơn rỗng chiếm bàn). */
export type OrderDraft = {
  type: OrderType;
  tableId: string | null;
  tableName: string | null;
  channel?: DeliveryChannel;
  channelRef?: string;
  customerNote?: string;
};

type DialogState =
  | { kind: 'item'; item: MenuItemView | null; line?: OrderLine }
  | { kind: 'void'; line: OrderLine }
  | { kind: 'discount'; line?: OrderLine }
  | { kind: 'move' }
  | { kind: 'merge' }
  | { kind: 'split' }
  | { kind: 'splitPay' }
  | { kind: 'cancel' }
  | { kind: 'pay' }
  | null;

const LINE_STATUS_COLORS: Record<OrderLineStatus, 'warning' | 'info' | 'success' | 'error'> = {
  new: 'warning',
  sent: 'info',
  done: 'success',
  void: 'error',
};

/** Màn một đơn: lưới món + danh sách món trong đơn và các thao tác. Màn rộng: hai cột; điện thoại: hai tab. */
export function OrderPanel({
  shopId,
  orderId,
  draft,
  tableGroups,
  busyTableIds,
  openOrders,
  onCreated,
  onChanged,
  onBack,
}: {
  shopId: string;
  orderId: string | null;
  draft: OrderDraft | null;
  tableGroups: { id: string; name: string; tables: DiningTable[] }[];
  busyTableIds: Set<string>;
  /** Đơn đang mở của quán (chọn đơn để gộp / chuyển món sang). */
  openOrders: Order[];
  onCreated: (order: Order) => void;
  /** Đơn vừa đổi: tải lại danh sách đơn của màn tổng. */
  onChanged: () => void;
  onBack: () => void;
}) {
  const { user } = useAuthContext();
  // Q8: giảm giá, huỷ món đã gửi cần Quản lý trở lên. Chỉ là giao diện, backend chặn thật.
  const canManage = user?.role === 'Owner' || user?.role === 'Manager';
  const wide = useResponsive('up', 'md');
  const { enqueueSnackbar } = useSnackbar();
  const { order: loaded, error: loadError, mutate } = useOrder(orderId);
  const { categories, isLoading: menuLoading } = useShopMenu(shopId);
  // Đơn vừa tạo từ bản nháp: hiện ngay trong lúc chờ tải đơn.
  const [created, setCreated] = useState<Order | null>(null);
  const order = loaded ?? (created && created.id === orderId ? created : undefined);
  const [customerNote, setCustomerNote] = useState(draft?.customerNote ?? '');
  // Sửa tên / SĐT khách của đơn đã tạo: `null` = không sửa (hiện giá trị của server, tự tải lại).
  const [customerEdit, setCustomerEdit] = useState<string | null>(null);
  const [dialog, setDialog] = useState<DialogState>(null);
  const { shops } = useShops();
  const shop = shops.find((s) => s.id === shopId);
  const [paperWidth] = usePaperWidth();
  const { print, printer } = useReceiptPrint();
  const [mobileTab, setMobileTab] = useState<'menu' | 'cart'>('menu');
  const [categoryId, setCategoryId] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState(false);

  const visible = useMemo(
    () => filterMenu(categories, categoryId, query),
    [categories, categoryId, query]
  );
  const itemsById = useMemo(
    () => new Map(categories.flatMap((c) => c.items).map((i) => [i.id, i] as const)),
    [categories]
  );

  const isOpen = !order || order.status === 'open';
  const editable = (!!order && order.status === 'open') || (!orderId && !!draft);

  const fail = (e: unknown) => {
    if (isConflict(e)) {
      enqueueSnackbar(`${errorMessage(e)} Đã tải lại đơn mới nhất.`, {
        variant: 'warning',
      });
      mutate();
      onChanged();
    } else if (isNetworkError(e)) {
      enqueueSnackbar(
        'Không kết nối được máy chủ. Kiểm tra mạng rồi bấm lại; lựa chọn đang nhập vẫn được giữ.',
        { variant: 'error' }
      );
    } else {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    }
  };

  /** Chạy một thao tác sửa đơn với `version` hiện tại; xong thì đóng dialog. Lỗi: dialog giữ nguyên. */
  const apply = async (fn: (o: Order) => Promise<Order>, done?: string) => {
    if (!order) return false;
    setBusy(true);
    try {
      const saved = await fn(order);
      await mutate(saved, { revalidate: false });
      onChanged();
      setDialog(null);
      if (done) enqueueSnackbar(done);
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      setBusy(false);
    }
  };

  const addLine = async (input: OrderLineInput, label: string) => {
    if (order) {
      await apply((o) => addOrderLines(o.id, o.version, [input]), `Đã thêm ${label}`);
      return;
    }
    if (!draft) return;
    setBusy(true);
    try {
      const saved = await createOrder(shopId, {
        type: draft.type,
        tableId: draft.tableId,
        channel: draft.channel ?? null,
        channelRef: draft.channelRef,
        customerNote: customerNote.trim() || undefined,
        lines: [input],
      });
      setCreated(saved);
      setDialog(null);
      enqueueSnackbar(`Đã tạo đơn ${saved.code}`);
      onCreated(saved);
    } catch (e) {
      if (isConflict(e) && draft.tableId) {
        // Máy khác vừa mở đơn ở bàn này: quay về sơ đồ bàn.
        enqueueSnackbar(`${errorMessage(e)} Chọn lại bàn.`, { variant: 'warning' });
        onBack();
      } else fail(e);
    } finally {
      setBusy(false);
    }
  };

  const pickItem = (item: MenuItemView) => {
    if (!editable || busy) return;
    if (isQuickAdd(item)) {
      addLine({ itemId: item.id, variantId: item.variants[0].id, optionIds: [] }, item.name);
    } else setDialog({ kind: 'item', item });
  };

  const submitItem = (item: MenuItemView | null, line: OrderLine | undefined, c: LineChoice) => {
    if (!line) {
      if (!item) return Promise.resolve();
      return addLine(
        {
          itemId: item.id,
          variantId: c.variantId,
          optionIds: c.optionIds,
          quantity: c.quantity,
          note: c.note || undefined,
        },
        item.name
      );
    }
    const oldOptions = line.options.map((o) => o.optionId).sort();
    const choiceChanged =
      c.variantId !== line.variantId || [...c.optionIds].sort().join() !== oldOptions.join();
    return apply((o) =>
      updateOrderLine(o.id, line.id, {
        version: o.version,
        quantity: c.quantity,
        note: c.note,
        // Chỉ gửi size / tuỳ chọn khi đổi (đổi thì server tính lại giá theo thực đơn hiện tại).
        ...(choiceChanged ? { variantId: c.variantId, optionIds: c.optionIds } : {}),
      })
    );
  };

  // ------------------------------------------------------------------

  const title = order
    ? order.tableName
      ? `Bàn ${order.tableName}`
      : ORDER_TYPE_LABELS[order.type]
    : draft?.tableName
      ? `Bàn ${draft.tableName}`
      : `${ORDER_TYPE_LABELS[draft?.type ?? 'dine_in']} · đơn mới`;
  const channel = order?.channel ?? draft?.channel;
  const channelRef = order?.channelRef ?? draft?.channelRef;

  const header = (
    <Stack direction="row" spacing={1} sx={{ alignItems: 'center', mb: 2 }}>
      <IconButton aria-label="Về màn bán hàng" onClick={onBack}>
        <Iconify icon="eva:arrow-ios-back-fill" />
      </IconButton>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography variant="h5" noWrap>
          {title}
        </Typography>
        <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }} noWrap>
          {order ? order.code : 'Chưa tạo — gọi món đầu tiên để tạo đơn'}
          {channel ? ` · ${DELIVERY_CHANNEL_LABELS[channel]} ${channelRef ?? ''}` : ''}
        </Typography>
        {order && (mergedLabel(order) || order.splitFromCode) && (
          <Typography variant="caption" component="div" sx={{ color: 'info.dark' }}>
            {[mergedLabel(order), order.splitFromCode && `Tách từ ${order.splitFromCode}`]
              .filter(Boolean)
              .join(' · ')}
          </Typography>
        )}
      </Box>
      {order && (
        <Typography variant="h6" sx={{ whiteSpace: 'nowrap' }}>
          {formatMoney(order.total)}
        </Typography>
      )}
    </Stack>
  );

  if (orderId && !order) {
    return (
      <Box sx={{ py: 2 }}>
        {header}
        {loadError ? (
          <Alert severity="error">
            Không mở được đơn: {errorMessage(loadError)}. Màn hình tự thử lại sau vài giây.
          </Alert>
        ) : (
          <Typography variant="body2">Đang tải đơn…</Typography>
        )}
      </Box>
    );
  }

  // ------------------------------------------------------------------
  // Lưới món.

  const menuPane = (
    <Stack spacing={1.5}>
      <TextField
        size="small"
        placeholder="Tìm món (gõ không dấu được)"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        slotProps={{
          input: {
            startAdornment: (
              <InputAdornment position="start">
                <Iconify icon="eva:search-fill" />
              </InputAdornment>
            ),
          },
        }}
      />
      <Stack direction="row" spacing={1} sx={{ overflowX: 'auto', pb: 0.5 }}>
        <Chip
          label="Tất cả"
          color={categoryId === null ? 'primary' : 'default'}
          variant={categoryId === null ? 'filled' : 'outlined'}
          onClick={() => setCategoryId(null)}
        />
        {categories.map((c) => (
          <Chip
            key={c.id}
            label={c.name}
            color={categoryId === c.id ? 'primary' : 'default'}
            variant={categoryId === c.id ? 'filled' : 'outlined'}
            onClick={() => setCategoryId(c.id)}
          />
        ))}
      </Stack>
      {menuLoading ? (
        <Typography variant="body2">Đang tải thực đơn…</Typography>
      ) : !visible.length ? (
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          {categories.length ? 'Không có món khớp.' : 'Quán chưa có món đang bán.'}
        </Typography>
      ) : (
        visible.map((c) => (
          <Box key={c.id}>
            <Typography variant="overline" sx={{ color: 'text.secondary' }}>
              {c.name}
            </Typography>
            <Box
              sx={{
                display: 'grid',
                gap: 1,
                gridTemplateColumns: {
                  xs: 'repeat(auto-fill, minmax(104px, 1fr))',
                  sm: 'repeat(auto-fill, minmax(140px, 1fr))',
                },
              }}
            >
              {c.items.map((item) => {
                const price = minPrice(item);
                return (
                  <Card
                    key={item.id}
                    sx={{
                      opacity: item.soldOut ? 0.45 : 1,
                      border: (theme) => `solid 1px ${theme.palette.divider}`,
                    }}
                  >
                    <CardActionArea
                      disabled={item.soldOut || !editable || busy}
                      onClick={() => pickItem(item)}
                      sx={{ p: 1.25, minHeight: 72, height: '100%' }}
                    >
                      <Typography variant="subtitle2" sx={{ wordBreak: 'break-word' }}>
                        {item.name}
                      </Typography>
                      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                        {item.soldOut
                          ? 'Hết hôm nay'
                          : price !== null
                            ? `${item.variants.length > 1 ? 'từ ' : ''}${formatMoney(price)}`
                            : ''}
                      </Typography>
                    </CardActionArea>
                  </Card>
                );
              })}
            </Box>
          </Box>
        ))
      )}
    </Stack>
  );

  // ------------------------------------------------------------------
  // Món trong đơn + thao tác.

  const lines = order?.lines ?? [];
  const pending = order ? countNewLines(order) : 0;
  const sent = order ? hasSentLines(order) : false;
  const managerHint = canManage ? '' : 'Cần tài khoản Quản lý trở lên';
  const locks = order ? splitLocks(order) : null;
  // Điện thoại không rê chuột được: lý do khoá nút hiện thành chữ dưới các nút.
  const lockReasons =
    order && editable && locks && lines.some((l) => l.status !== 'void')
      ? [...new Set([order.type === 'dine_in' ? locks.merge : null, locks.splitPay])].filter(Boolean)
      : [];
  const activeLines = lines.filter((l) => l.status !== 'void').length;

  const saveCustomer = async () => {
    if (customerEdit === null) return;
    const text = customerEdit.trim();
    if (text.length > CUSTOMER_NOTE_MAX || text === (order?.customerNote ?? '')) {
      if (text.length <= CUSTOMER_NOTE_MAX) setCustomerEdit(null);
      return;
    }
    if (await apply((o) => updateOrderCustomer(o.id, o.version, text), 'Đã lưu tên / SĐT khách'))
      setCustomerEdit(null);
  };

  const cartPane = (
    <Card sx={{ p: { xs: 1.5, sm: 2 } }}>
      {order && !isOpen && (
        <Alert severity="warning" sx={{ mb: 2 }}>
          Đơn {ORDER_STATUS_LABELS[order.status].toLowerCase()}
          {order.mergedIntoCode ? ` vào ${order.mergedIntoCode}` : ''} (có thể ở máy khác). Không
          sửa được nữa.
        </Alert>
      )}
      {order && loadError && (
        <Alert severity="warning" sx={{ mb: 2 }}>
          Mất kết nối, đang thử tải lại đơn…
        </Alert>
      )}

      {!lines.length ? (
        <Typography variant="body2" sx={{ color: 'text.secondary', py: 2, textAlign: 'center' }}>
          Chưa có món. Chọn món ở {wide ? 'bên trái' : 'tab Thực đơn'}.
        </Typography>
      ) : (
        <Stack divider={<Divider flexItem sx={{ borderStyle: 'dashed' }} />}>
          {lines.map((line) => (
            <LineRow
              key={line.id}
              line={line}
              editable={editable}
              canManage={canManage}
              onEdit={() =>
                setDialog({ kind: 'item', item: itemsById.get(line.itemId) ?? null, line })
              }
              onDelete={() =>
                apply((o) => deleteOrderLine(o.id, line.id, o.version), `Đã xoá ${line.itemName}`)
              }
              onVoid={() => setDialog({ kind: 'void', line })}
              onDiscount={() => setDialog({ kind: 'discount', line })}
            />
          ))}
        </Stack>
      )}

      <Divider sx={{ my: 1.5 }} />

      {order ? (
        <Stack spacing={0.5}>
          <SumRow label="Tạm tính" value={formatMoney(order.subtotal)} />
          {order.discountAmount > 0 && (
            <SumRow
              label={`Giảm cả đơn${order.discountKind === 'percent' ? ` ${order.discountValue}%` : ''}${
                order.discountReason ? ` (${order.discountReason})` : ''
              }`}
              value={`−${formatMoney(order.discountAmount)}`}
            />
          )}
          <SumRow label="Tổng" value={formatMoney(order.total)} strong />
          {editable ? (
            <TextField
              size="small"
              fullWidth
              sx={{ mt: 1 }}
              label="Tên / SĐT khách (không bắt buộc)"
              value={customerEdit ?? order.customerNote ?? ''}
              onChange={(e) => setCustomerEdit(e.target.value)}
              error={(customerEdit ?? '').trim().length > CUSTOMER_NOTE_MAX}
              onKeyDown={(e) => {
                if (e.key === 'Enter') saveCustomer();
              }}
              slotProps={{
                input: {
                  endAdornment:
                    customerEdit !== null && customerEdit.trim() !== (order.customerNote ?? '') ? (
                      <InputAdornment position="end">
                        <IconButton
                          size="small"
                          aria-label="Lưu tên / SĐT khách"
                          disabled={busy || customerEdit.trim().length > CUSTOMER_NOTE_MAX}
                          onClick={saveCustomer}
                        >
                          <Iconify icon="eva:checkmark-fill" />
                        </IconButton>
                      </InputAdornment>
                    ) : undefined,
                },
              }}
            />
          ) : (
            order.customerNote && (
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Khách: {order.customerNote}
              </Typography>
            )
          )}
        </Stack>
      ) : (
        <TextField
          size="small"
          fullWidth
          label="Tên / SĐT khách (không bắt buộc)"
          value={customerNote}
          onChange={(e) => setCustomerNote(e.target.value)}
          error={customerNote.trim().length > CUSTOMER_NOTE_MAX}
          helperText="Lưu khi tạo đơn (gọi món đầu tiên)."
        />
      )}

      {order && (
        <Stack spacing={1} sx={{ mt: 2 }}>
          <Button
            variant="contained"
            size="large"
            color="warning"
            disabled={!editable || !pending || busy}
            startIcon={<Iconify icon="solar:chef-hat-bold" />}
            onClick={() => apply((o) => sendOrder(o.id, o.version), 'Đã gửi bếp')}
          >
            Gửi bếp{pending ? ` (${pending} món)` : ''}
          </Button>
          <Box sx={{ display: 'grid', gap: 1, gridTemplateColumns: 'repeat(2, minmax(0, 1fr))' }}>
            <HintButton
              hint={managerHint}
              disabled={!editable || !canManage || busy || !order.subtotal}
              onClick={() => setDialog({ kind: 'discount' })}
            >
              Giảm giá đơn
            </HintButton>
            {order.type === 'dine_in' && order.tableId && (
              <HintButton disabled={!editable || busy} onClick={() => setDialog({ kind: 'move' })}>
                Chuyển bàn
              </HintButton>
            )}
            {order.type === 'dine_in' && (
              <>
                <HintButton
                  hint={locks?.merge ?? ''}
                  disabled={!editable || busy || !!locks?.merge}
                  onClick={() => setDialog({ kind: 'merge' })}
                >
                  Gộp bàn
                </HintButton>
                <HintButton
                  hint={locks?.split ?? ''}
                  disabled={!editable || busy || !!locks?.split}
                  onClick={() => setDialog({ kind: 'split' })}
                >
                  Tách / chuyển món
                </HintButton>
              </>
            )}
            <HintButton
              hint={locks?.splitPay ?? ''}
              disabled={!editable || busy || !!locks?.splitPay}
              onClick={() => setDialog({ kind: 'splitPay' })}
            >
              Trả riêng
            </HintButton>
            <HintButton
              hint={sent ? managerHint : ''}
              color="error"
              disabled={!editable || busy || (sent && !canManage)}
              onClick={() => setDialog({ kind: 'cancel' })}
            >
              Huỷ đơn
            </HintButton>
            <HintButton
              disabled={!editable || !activeLines}
              startIcon={<Iconify icon="solar:printer-minimalistic-bold" />}
              onClick={() =>
                print({
                  order,
                  shop,
                  kind: 'bill',
                  reprint: false,
                  width: paperWidth,
                })
              }
            >
              In tạm tính
            </HintButton>
          </Box>
          {lockReasons.map((reason) => (
            <Typography key={reason} variant="caption" sx={{ color: 'text.secondary' }}>
              {reason}
            </Typography>
          ))}
          <Button
            variant="contained"
            size="large"
            disabled={!editable || busy || !activeLines}
            startIcon={<Iconify icon="solar:card-bold" />}
            onClick={() => setDialog({ kind: 'pay' })}
          >
            Thanh toán {formatMoney(order.amountDue)}
          </Button>
        </Stack>
      )}
    </Card>
  );

  // ------------------------------------------------------------------

  return (
    <Box sx={{ py: { xs: 1, md: 2 } }}>
      {header}

      {wide ? (
        <Box sx={{ display: 'grid', gap: 3, gridTemplateColumns: 'minmax(0, 7fr) minmax(0, 5fr)' }}>
          {menuPane}
          <Box sx={{ position: 'sticky', top: 80, alignSelf: 'start' }}>{cartPane}</Box>
        </Box>
      ) : (
        <>
          <Tabs
            value={mobileTab}
            onChange={(_, v) => setMobileTab(v)}
            variant="fullWidth"
            sx={{ mb: 1.5 }}
          >
            <Tab value="menu" label="Thực đơn" />
            <Tab
              value="cart"
              label={`Đơn${lines.length ? ` · ${lines.filter((l) => l.status !== 'void').length} món` : ''}`}
            />
          </Tabs>
          {mobileTab === 'menu' ? menuPane : cartPane}
        </>
      )}

      {dialog?.kind === 'item' && (
        <ItemDialog
          title={dialog.line ? `Sửa: ${dialog.line.itemName}` : (dialog.item?.name ?? '')}
          item={dialog.item}
          initial={
            dialog.line
              ? {
                  variantId: dialog.line.variantId,
                  optionIds: dialog.line.options.map((o) => o.optionId),
                  quantity: dialog.line.quantity,
                  note: dialog.line.note ?? '',
                }
              : undefined
          }
          submitLabel={dialog.line ? 'Lưu' : 'Thêm vào đơn'}
          onSubmit={(c) => submitItem(dialog.item, dialog.line, c)}
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'void' && (
        <ReasonDialog
          title={`Huỷ món: ${dialog.line.itemName}`}
          description="Món đã gửi bếp. Lý do được ghi vào nhật ký."
          confirmLabel="Huỷ món"
          maxQuantity={dialog.line.quantity}
          onSubmit={(reason, quantity) =>
            apply(
              (o) =>
                voidOrderLine(o.id, dialog.line.id, {
                  version: o.version,
                  reason,
                  quantity: quantity < dialog.line.quantity ? quantity : undefined,
                }),
              `Đã huỷ ${dialog.line.itemName}`
            )
          }
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'discount' && order && (
        <DiscountDialog
          title={dialog.line ? `Giảm giá: ${dialog.line.itemName}` : 'Giảm giá cả đơn'}
          base={dialog.line ? dialog.line.unitPrice * dialog.line.quantity : order.subtotal}
          current={discountOf(dialog.line ?? order)}
          onSubmit={(input) =>
            apply(
              (o) =>
                setOrderDiscount(o.id, { version: o.version, lineId: dialog.line?.id, ...input }),
              input.kind ? 'Đã giảm giá' : 'Đã bỏ giảm giá'
            )
          }
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'move' && (
        <MoveDialog
          groups={tableGroups}
          busyTableIds={busyTableIds}
          onSubmit={(tableId) => apply((o) => moveOrder(o.id, o.version, tableId), 'Đã chuyển bàn')}
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'merge' && order && (
        <MergeDialog
          order={order}
          openOrders={openOrders}
          onSubmit={(from) =>
            apply(
              (o) => mergeOrder(o.id, o.version, { fromOrderId: from.id, fromVersion: from.version }),
              `Đã gộp ${orderPlaceName(from)} vào ${orderPlaceName(order)}`
            )
          }
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'split' && order && (
        <SplitDialog
          order={order}
          openOrders={openOrders}
          tableGroups={tableGroups}
          busyTableIds={busyTableIds}
          onSubmit={(picks, target, name) =>
            apply((o) => splitOrder(o.id, o.version, picks, target), `Đã chuyển món sang ${name}`)
          }
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'splitPay' && order && (
        <SplitPayDialog
          order={order}
          shop={shop}
          onPaid={() => {
            mutate();
            onChanged();
          }}
          onConflict={fail}
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'cancel' && order && (
        <ReasonDialog
          title={`Huỷ đơn ${order.code}`}
          description={
            sent ? 'Đơn đã có món gửi bếp: cần lý do, ghi vào nhật ký.' : 'Đơn chưa có món gửi bếp.'
          }
          confirmLabel="Huỷ đơn"
          reasonRequired={sent}
          onSubmit={async (reason) => {
            if (await apply((o) => cancelOrder(o.id, o.version, reason || undefined), 'Đã huỷ đơn'))
              onBack();
          }}
          onClose={() => setDialog(null)}
        />
      )}

      {dialog?.kind === 'pay' && order && (
        <PaymentDialog
          order={order}
          shop={shop}
          onPaid={(saved) => {
            mutate(saved, { revalidate: false });
            onChanged();
          }}
          onConflict={(e) => {
            setDialog(null);
            fail(e);
          }}
          onClose={() => {
            const paid = order.status !== 'open';
            setDialog(null);
            // Trả xong: về màn bán hàng (đơn đã đóng).
            if (paid) onBack();
          }}
        />
      )}

      {printer}
    </Box>
  );
}

// ----------------------------------------------------------------------

function discountOf(target: Order | OrderLine) {
  return target.discountKind && target.discountValue !== null
    ? { kind: target.discountKind, value: target.discountValue, reason: target.discountReason }
    : null;
}

function SumRow({ label, value, strong }: { label: string; value: string; strong?: boolean }) {
  return (
    <Stack direction="row" spacing={2} sx={{ justifyContent: 'space-between' }}>
      <Typography variant={strong ? 'subtitle1' : 'body2'} sx={{ minWidth: 0 }}>
        {label}
      </Typography>
      <Typography variant={strong ? 'subtitle1' : 'body2'} sx={{ whiteSpace: 'nowrap' }}>
        {value}
      </Typography>
    </Stack>
  );
}

/** Nút có gợi ý khi bị khoá (Tooltip cần phần tử bọc vì nút disabled không nhận chuột). */
function HintButton({
  hint,
  children,
  ...props
}: { hint?: string } & React.ComponentProps<typeof Button>) {
  return (
    <Tooltip title={hint ?? ''}>
      <Box component="span" sx={{ display: 'flex' }}>
        <Button variant="outlined" fullWidth {...props}>
          {children}
        </Button>
      </Box>
    </Tooltip>
  );
}

function LineRow({
  line,
  editable,
  canManage,
  onEdit,
  onDelete,
  onVoid,
  onDiscount,
}: {
  line: OrderLine;
  editable: boolean;
  canManage: boolean;
  onEdit: () => void;
  onDelete: () => void;
  onVoid: () => void;
  onDiscount: () => void;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const isNew = line.status === 'new';
  const isVoid = line.status === 'void';
  const detail = lineDetail(line);
  const close = (fn: () => void) => () => {
    setAnchor(null);
    fn();
  };

  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: 'flex-start', py: 1 }}>
      <Box
        sx={{ flex: 1, minWidth: 0, cursor: editable && isNew ? 'pointer' : 'default' }}
        onClick={editable && isNew ? onEdit : undefined}
      >
        <Typography
          variant="subtitle2"
          sx={{ textDecoration: isVoid ? 'line-through' : 'none', wordBreak: 'break-word' }}
        >
          {line.quantity} × {line.itemName}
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
        {line.discountAmount > 0 && (
          <Typography variant="caption" component="div" sx={{ color: 'error.main' }}>
            Giảm {line.discountKind === 'percent' ? `${line.discountValue}% ` : ''}−
            {formatMoney(line.discountAmount)}
            {line.discountReason ? ` (${line.discountReason})` : ''}
          </Typography>
        )}
        {isVoid && line.voidReason && (
          <Typography variant="caption" component="div" sx={{ color: 'error.main' }}>
            Lý do huỷ: {line.voidReason}
          </Typography>
        )}
        <Label color={LINE_STATUS_COLORS[line.status]} sx={{ mt: 0.5 }}>
          {ORDER_LINE_STATUS_LABELS[line.status]}
        </Label>
      </Box>
      <Typography variant="body2" sx={{ whiteSpace: 'nowrap', pt: 0.25 }}>
        {isVoid ? '' : formatMoney(line.lineTotal)}
      </Typography>
      {editable && !isVoid && (
        <>
          <IconButton
            size="small"
            aria-label="Thao tác món"
            onClick={(e) => setAnchor(e.currentTarget)}
          >
            <Iconify icon="eva:more-vertical-fill" />
          </IconButton>
          <Menu anchorEl={anchor} open={!!anchor} onClose={() => setAnchor(null)}>
            {isNew && <MenuItem onClick={close(onEdit)}>Sửa</MenuItem>}
            {isNew && (
              <MenuItem onClick={close(onDelete)} sx={{ color: 'error.main' }}>
                Xoá
              </MenuItem>
            )}
            <MenuItem disabled={!canManage} onClick={close(onDiscount)}>
              Giảm giá món{canManage ? '' : ' (Quản lý)'}
            </MenuItem>
            {!isNew && (
              <MenuItem disabled={!canManage} onClick={close(onVoid)} sx={{ color: 'error.main' }}>
                Huỷ món{canManage ? '' : ' (Quản lý)'}
              </MenuItem>
            )}
          </Menu>
        </>
      )}
    </Stack>
  );
}
