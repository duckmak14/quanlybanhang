'use client';

import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Tab from '@mui/material/Tab';
import Card from '@mui/material/Card';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import CardActionArea from '@mui/material/CardActionArea';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { useShops, useOpenOrders, useShopTables } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { ShopSelect, useSelectedShop } from 'src/sections/menu/components';

import { DELIVERY_CHANNEL_LABELS } from 'src/types/api';
import type { Order, DiningTable } from 'src/types/api';

import { mergedLabel } from '../split';
import { OrderPanel } from '../order-panel';
import { DeliveryDialog } from '../dialogs';
import type { OrderDraft } from '../order-panel';
import { groupTables, formatMoney, countNewLines, ordersByTable, activeQuantity } from '../utils';

// ----------------------------------------------------------------------

type PosTab = 'table' | 'counter' | 'takeaway' | 'delivery';

type Selection = { kind: 'order'; id: string } | { kind: 'draft'; draft: OrderDraft } | null;

/** Màn Bán hàng: sơ đồ bàn + đơn mang đi / giao hàng; bấm vào để mở màn đơn. Dùng được trên điện thoại. */
export function PosView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const { shops, shopId, select } = useSelectedShop();
  const { shops: shopDetails } = useShops();
  const { orders, error: ordersError, mutate: mutateOrders } = useOpenOrders(shopId);
  const { areas, tables } = useShopTables(shopId);
  const [selection, setSelection] = useState<Selection>(null);
  const [chosenTab, setChosenTab] = useState<PosTab | null>(null);
  const [askDelivery, setAskDelivery] = useState(false);

  const timezone = user?.tenant.timezone;
  const serviceMode = shopDetails.find((s) => s.id === shopId)?.serviceMode ?? 'both';
  const tableGroups = useMemo(() => groupTables(areas, tables), [areas, tables]);
  const byTable = useMemo(() => ordersByTable(orders), [orders]);
  const lists = useMemo(
    () => ({
      counter: orders.filter((o) => o.type === 'dine_in' && !o.tableId),
      takeaway: orders.filter((o) => o.type === 'takeaway'),
      delivery: orders.filter((o) => o.type === 'delivery'),
    }),
    [orders]
  );

  // Tại bàn: ẩn khi quán chỉ phục vụ tại quầy. Tại quầy (ăn tại chỗ không bàn): ẩn khi quán chỉ phục vụ tại bàn,
  // trừ khi vẫn còn đơn loại đó đang mở.
  const tabs: PosTab[] = [
    ...(serviceMode !== 'counter' ? (['table'] as const) : []),
    ...(serviceMode !== 'table' || lists.counter.length ? (['counter'] as const) : []),
    'takeaway',
    'delivery',
  ];
  const tab = chosenTab && tabs.includes(chosenTab) ? chosenTab : tabs[0];

  const changeShop = (id: string) => {
    setSelection(null);
    select(id);
  };

  const openDraft = (draft: OrderDraft) => setSelection({ kind: 'draft', draft });

  const openTable = (table: DiningTable) => {
    const order = byTable.get(table.id);
    if (order) setSelection({ kind: 'order', id: order.id });
    else openDraft({ type: 'dine_in', tableId: table.id, tableName: table.name });
  };

  const createNew = (type: Exclude<PosTab, 'table'>) => {
    if (type === 'delivery') setAskDelivery(true);
    else openDraft({ type: type === 'counter' ? 'dine_in' : type, tableId: null, tableName: null });
  };

  if (shopId && selection) {
    return (
      <Container maxWidth={settings.themeStretch ? false : 'xl'} sx={{ px: { xs: 1, sm: 2 } }}>
        <OrderPanel
          shopId={shopId}
          orderId={selection.kind === 'order' ? selection.id : null}
          draft={selection.kind === 'draft' ? selection.draft : null}
          tableGroups={tableGroups}
          busyTableIds={new Set(byTable.keys())}
          openOrders={orders}
          onCreated={(order) => {
            setSelection({ kind: 'order', id: order.id });
            mutateOrders();
          }}
          onChanged={() => mutateOrders()}
          onBack={() => {
            setSelection(null);
            mutateOrders();
          }}
        />
      </Container>
    );
  }

  const listTab = tab === 'table' ? null : tab;

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Bán hàng"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Bán hàng' }]}
        action={<ShopSelect shops={shops} value={shopId} onChange={changeShop} />}
        sx={{ mb: { xs: 2, md: 3 } }}
      />

      {!shopId ? (
        <Alert severity="info">
          Bạn chưa được gán quán nào. Nhờ Chủ quán gán quán ở màn Người dùng.
        </Alert>
      ) : (
        <>
          {ordersError && (
            <Alert severity="error" sx={{ mb: 2 }}>
              Không tải được danh sách đơn (mất mạng?). Màn hình tự thử lại sau vài giây.
            </Alert>
          )}

          <Tabs
            value={tab}
            onChange={(_, v: PosTab) => setChosenTab(v)}
            variant="scrollable"
            allowScrollButtonsMobile
            sx={{ mb: 2 }}
          >
            {tabs.map((t) => (
              <Tab
                key={t}
                value={t}
                label={TAB_LABELS[t]}
                iconPosition="end"
                icon={
                  t === 'table' ? (
                    <Label color="primary">{byTable.size}</Label>
                  ) : (
                    <Label color={lists[t].length ? 'primary' : 'default'}>{lists[t].length}</Label>
                  )
                }
              />
            ))}
          </Tabs>

          {tab === 'table' &&
            (!tableGroups.length ? (
              <Alert severity="info">
                Quán chưa có bàn. Quản lý thêm bàn ở màn Bàn, hoặc dùng tab Mang đi / Giao hàng.
              </Alert>
            ) : (
              <Stack spacing={3}>
                {tableGroups.map((g) => (
                  <Box key={g.id}>
                    <Typography variant="subtitle1" sx={{ mb: 1 }}>
                      {g.name}
                    </Typography>
                    <Box sx={GRID_SX}>
                      {g.tables.map((t) => (
                        <TableCard
                          key={t.id}
                          table={t}
                          order={byTable.get(t.id)}
                          onClick={() => openTable(t)}
                        />
                      ))}
                    </Box>
                  </Box>
                ))}
              </Stack>
            ))}

          {listTab && (
            <Stack spacing={2}>
              <Box>
                <Button
                  variant="contained"
                  startIcon={<Iconify icon="mingcute:add-line" />}
                  onClick={() => createNew(listTab)}
                >
                  {NEW_LABELS[listTab]}
                </Button>
              </Box>
              {!lists[listTab].length ? (
                <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                  Chưa có đơn nào đang mở.
                </Typography>
              ) : (
                <Box sx={GRID_SX}>
                  {lists[listTab].map((o) => (
                    <OrderCard
                      key={o.id}
                      order={o}
                      timezone={timezone}
                      onClick={() => setSelection({ kind: 'order', id: o.id })}
                    />
                  ))}
                </Box>
              )}
            </Stack>
          )}
        </>
      )}

      {askDelivery && (
        <DeliveryDialog
          onClose={() => setAskDelivery(false)}
          onSubmit={(info) => {
            setAskDelivery(false);
            openDraft({ type: 'delivery', tableId: null, tableName: null, ...info });
          }}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

const TAB_LABELS: Record<PosTab, string> = {
  table: 'Tại bàn',
  counter: 'Tại quầy',
  takeaway: 'Mang đi',
  delivery: 'Giao hàng',
};

const NEW_LABELS: Record<Exclude<PosTab, 'table'>, string> = {
  counter: 'Đơn tại chỗ mới',
  takeaway: 'Đơn mang đi mới',
  delivery: 'Đơn giao hàng mới',
};

const GRID_SX = {
  display: 'grid',
  gap: 1.5,
  gridTemplateColumns: {
    xs: 'repeat(auto-fill, minmax(104px, 1fr))',
    sm: 'repeat(auto-fill, minmax(150px, 1fr))',
  },
} as const;

/** Số đơn ngắn (`#42`) cho thẻ bàn / đơn; mã đầy đủ hiện ở màn đơn. */
function shortNumber(order: Order) {
  return `#${order.number}`;
}

function TableCard({
  table,
  order,
  onClick,
}: {
  table: DiningTable;
  order: Order | undefined;
  onClick: () => void;
}) {
  const pending = order ? countNewLines(order) : 0;
  return (
    <Card
      sx={{
        bgcolor: order ? 'primary.lighter' : 'background.paper',
        border: (theme) => `solid 1px ${order ? theme.palette.primary.main : theme.palette.divider}`,
      }}
    >
      <CardActionArea onClick={onClick} sx={{ p: 1.5, minHeight: 88 }}>
        <Typography variant="subtitle1" noWrap>
          {table.name}
        </Typography>
        {order ? (
          <>
            <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }} noWrap>
              {shortNumber(order)} · {activeQuantity(order)} món
            </Typography>
            {mergedLabel(order) && (
              <Typography variant="caption" component="div" sx={{ color: 'info.dark' }} noWrap>
                {mergedLabel(order)}
              </Typography>
            )}
            <Typography variant="subtitle2" sx={{ color: 'primary.darker' }} noWrap>
              {formatMoney(order.total)}
            </Typography>
            {pending > 0 && (
              <Label color="warning" sx={{ mt: 0.5 }}>
                {pending} chưa gửi
              </Label>
            )}
          </>
        ) : (
          <Typography variant="caption" sx={{ color: 'text.disabled' }}>
            Trống{table.seats ? ` · ${table.seats} chỗ` : ''}
          </Typography>
        )}
      </CardActionArea>
    </Card>
  );
}

function OrderCard({
  order,
  timezone,
  onClick,
}: {
  order: Order;
  timezone: string | undefined;
  onClick: () => void;
}) {
  const pending = countNewLines(order);
  const time = new Date(order.createdAt).toLocaleTimeString('vi-VN', {
    hour: '2-digit',
    minute: '2-digit',
    timeZone: timezone,
  });
  return (
    <Card sx={{ border: (theme) => `solid 1px ${theme.palette.divider}` }}>
      <CardActionArea onClick={onClick} sx={{ p: 1.5, minHeight: 88 }}>
        <Stack direction="row" spacing={1} sx={{ justifyContent: 'space-between' }}>
          <Typography variant="subtitle1">{shortNumber(order)}</Typography>
          <Typography variant="caption" sx={{ color: 'text.secondary' }}>
            {time}
          </Typography>
        </Stack>
        {order.type === 'delivery' && order.channel && (
          <Typography variant="caption" component="div" noWrap>
            {DELIVERY_CHANNEL_LABELS[order.channel]} · {order.channelRef}
          </Typography>
        )}
        {order.customerNote && (
          <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }} noWrap>
            {order.customerNote}
          </Typography>
        )}
        <Typography variant="subtitle2" sx={{ color: 'primary.darker' }} noWrap>
          {formatMoney(order.total)} · {activeQuantity(order)} món
        </Typography>
        {pending > 0 && (
          <Label color="warning" sx={{ mt: 0.5 }}>
            {pending} chưa gửi
          </Label>
        )}
      </CardActionArea>
    </Card>
  );
}
