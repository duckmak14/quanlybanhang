'use client';

import { useState, type ReactNode } from 'react';

import Box from '@mui/material/Box';
import Tab from '@mui/material/Tab';
import Card from '@mui/material/Card';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Divider from '@mui/material/Divider';
import Container from '@mui/material/Container';
import ButtonBase from '@mui/material/ButtonBase';
import Typography from '@mui/material/Typography';

import { paths } from 'src/routes/paths';

import {
  useKitchen,
  useStations,
  errorMessage,
  setKitchenLineDone,
  setKitchenOrderDone,
} from 'src/api/tenant';

import Label from 'src/components/label';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { isConflict, isNetworkError } from 'src/sections/pos/utils';
import { ShopSelect, useSelectedShop } from 'src/sections/menu/components';

import type { KitchenLine, KitchenOrder } from 'src/types/api';

import {
  isLate,
  doneAgo,
  lineDetail,
  orderPlace,
  countItems,
  pickStation,
  oldestSentAt,
  minutesSince,
  formatMinutes,
} from '../utils';

// ----------------------------------------------------------------------

const STATION_KEY = 'kitchenStationId';

type KitchenTab = 'pending' | 'done';

/** Màn Bếp / Bar: món đã gửi tới trạm, chạm để báo xong, hoàn tác trong 30 phút. Dùng trên tablet ở quầy pha chế. */
export function KitchenView() {
  const settings = useSettingsContext();
  const { enqueueSnackbar } = useSnackbar();
  const { shops, shopId, select } = useSelectedShop();
  const { stations } = useStations();
  const [savedStation, setSavedStation] = useState<string | null>(() =>
    typeof window === 'undefined' ? null : localStorage.getItem(STATION_KEY)
  );
  const stationId = pickStation(stations, savedStation);
  const { board, error, mutate } = useKitchen(shopId, stationId);
  const [tab, setTab] = useState<KitchenTab>('pending');
  const [busy, setBusy] = useState<string | null>(null);

  // Giờ server của lần tải gần nhất (đổi mỗi 4 giây), để thời gian chờ không lệch theo đồng hồ của máy.
  const now = board ? Date.parse(board.now) : 0;
  const activeStations = stations.filter((s) => s.active);

  const chooseStation = (id: string) => {
    localStorage.setItem(STATION_KEY, id);
    setSavedStation(id);
  };

  const run = async (key: string, action: () => Promise<unknown>) => {
    setBusy(key);
    try {
      await action();
    } catch (e) {
      if (isNetworkError(e)) {
        enqueueSnackbar('Không kết nối được máy chủ. Kiểm tra mạng rồi bấm lại.', { variant: 'error' });
      } else {
        enqueueSnackbar(`${errorMessage(e)}${isConflict(e) ? ' Đã tải lại.' : ''}`, { variant: 'warning' });
      }
    } finally {
      setBusy(null);
      mutate();
    }
  };

  const lineDone = (line: KitchenLine, done: boolean) =>
    run(line.id, () => setKitchenLineDone(line.orderId, line.id, done));

  const orderDone = (order: KitchenOrder) =>
    stationId ? run(order.id, () => setKitchenOrderDone(order.id, stationId)) : undefined;

  const orders = (tab === 'pending' ? board?.pending : board?.done) ?? [];

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'} sx={{ px: { xs: 1, sm: 2 } }}>
      <CustomBreadcrumbs
        heading="Bếp / Bar"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Bếp / Bar' }]}
        action={<ShopSelect shops={shops} value={shopId} onChange={select} />}
        sx={{ mb: { xs: 1, md: 2 } }}
      />

      {!shopId && (
        <Alert severity="info">Bạn chưa được gán quán nào. Nhờ Chủ quán gán quán ở màn Người dùng.</Alert>
      )}
      {shopId && !stationId && stations.length > 0 && (
        <Alert severity="info">Cửa hàng chưa có trạm nào đang dùng. Chủ quán thêm trạm ở màn Thực đơn.</Alert>
      )}

      {shopId && stationId && (
        <>
          {activeStations.length > 1 && (
            <Tabs
              value={stationId}
              onChange={(_, v: string) => chooseStation(v)}
              variant="scrollable"
              scrollButtons="auto"
              sx={{ mb: 1 }}
            >
              {activeStations.map((s) => (
                <Tab key={s.id} value={s.id} label={s.name} sx={{ fontSize: 18, minHeight: 56 }} />
              ))}
            </Tabs>
          )}

          <Tabs value={tab} onChange={(_, v: KitchenTab) => setTab(v)} variant="fullWidth" sx={{ mb: 2 }}>
            <Tab
              value="pending"
              label={`Chờ làm (${countItems(board?.pending ?? [])})`}
              sx={{ fontSize: 18, minHeight: 56 }}
            />
            <Tab
              value="done"
              label={`Vừa xong (${countItems(board?.done ?? [])})`}
              sx={{ fontSize: 18, minHeight: 56 }}
            />
          </Tabs>

          {error && (
            <Alert severity="error" sx={{ mb: 2 }}>
              Không tải được món (mất mạng?). Màn hình tự thử lại sau vài giây.
            </Alert>
          )}

          {board && orders.length === 0 && (
            <Typography variant="h6" color="text.secondary" sx={{ textAlign: 'center', py: 6 }}>
              {tab === 'pending' ? 'Chưa có món chờ.' : 'Chưa có món xong trong 30 phút gần nhất.'}
            </Typography>
          )}

          {tab === 'pending' && orders.length > 0 && (
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
              Chạm vào món để báo xong. Hoàn tác ở tab &quot;Vừa xong&quot; trong 30 phút.
            </Typography>
          )}

          <Box
            sx={{
              display: 'grid',
              gap: 2,
              alignItems: 'start',
              gridTemplateColumns: {
                xs: 'minmax(0, 1fr)',
                sm: 'repeat(2, minmax(0, 1fr))',
                lg: 'repeat(3, minmax(0, 1fr))',
                xl: 'repeat(4, minmax(0, 1fr))',
              },
            }}
          >
            {orders.map((order) =>
              tab === 'pending' ? (
                <PendingCard
                  key={order.id}
                  order={order}
                  now={now}
                  busy={busy}
                  onLineDone={(line) => lineDone(line, true)}
                  onOrderDone={() => orderDone(order)}
                />
              ) : (
                <DoneCard
                  key={order.id}
                  order={order}
                  now={now}
                  busy={busy}
                  onUndo={(line) => lineDone(line, false)}
                />
              )
            )}
          </Box>
        </>
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

function OrderHeader({ order, right }: { order: KitchenOrder; right: ReactNode }) {
  return (
    <Box sx={{ px: 2, pt: 1.5, pb: 1 }}>
      <Stack direction="row" spacing={1} sx={{ alignItems: 'flex-start' }}>
        <Box sx={{ flexGrow: 1, minWidth: 0 }}>
          <Typography variant="h4" component="div" sx={{ lineHeight: 1.2 }}>
            #{order.number}
          </Typography>
          <Typography variant="h6" component="div" sx={{ wordBreak: 'break-word' }}>
            {orderPlace(order)}
          </Typography>
          {order.customerNote && (
            <Typography variant="body1" color="text.secondary" sx={{ wordBreak: 'break-word' }}>
              {order.customerNote}
            </Typography>
          )}
        </Box>
        {right}
      </Stack>
    </Box>
  );
}

function LineText({ line }: { line: KitchenLine }) {
  const detail = lineDetail(line);
  return (
    <Box sx={{ minWidth: 0, flexGrow: 1 }}>
      <Typography variant="h6" component="div" sx={{ wordBreak: 'break-word' }}>
        <Box component="span" sx={{ color: 'primary.main', mr: 1 }}>
          {line.quantity} ×
        </Box>
        {line.itemName}
      </Typography>
      {detail && (
        <Typography variant="body1" color="text.secondary" sx={{ wordBreak: 'break-word' }}>
          {detail}
        </Typography>
      )}
      {line.note && (
        <Typography variant="body1" sx={{ color: 'warning.dark', fontWeight: 600, wordBreak: 'break-word' }}>
          Ghi chú: {line.note}
        </Typography>
      )}
    </Box>
  );
}

function PendingCard({
  order,
  now,
  busy,
  onLineDone,
  onOrderDone,
}: {
  order: KitchenOrder;
  now: number;
  busy: string | null;
  onLineDone: (line: KitchenLine) => void;
  onOrderDone: () => void;
}) {
  const sentAt = oldestSentAt(order);
  const late = isLate(sentAt, now);

  return (
    <Card sx={{ border: 2, borderColor: late ? 'error.main' : 'divider' }}>
      <OrderHeader
        order={order}
        right={
          <Label variant="filled" color={late ? 'error' : 'default'} sx={{ fontSize: 16, height: 32, px: 1.5 }}>
            {formatMinutes(minutesSince(sentAt, now))}
          </Label>
        }
      />
      <Divider />
      {order.lines.map((line) => {
        const lineLate = isLate(line.sentAt, now);
        return (
          <ButtonBase
            key={line.id}
            disabled={busy !== null}
            onClick={() => onLineDone(line)}
            sx={{
              display: 'flex',
              width: 1,
              textAlign: 'left',
              alignItems: 'flex-start',
              gap: 1,
              px: 2,
              py: 1.5,
              minHeight: 64,
              borderBottom: 1,
              borderColor: 'divider',
              opacity: busy === line.id ? 0.4 : 1,
              '&:hover': { bgcolor: 'action.hover' },
            }}
          >
            <LineText line={line} />
            <Typography
              variant="body2"
              sx={{ flexShrink: 0, color: lineLate ? 'error.main' : 'text.secondary', pt: 0.5 }}
            >
              {formatMinutes(minutesSince(line.sentAt, now))}
            </Typography>
          </ButtonBase>
        );
      })}
      {order.lines.length > 1 && (
        <Box sx={{ p: 1.5 }}>
          <Button
            fullWidth
            size="large"
            variant="contained"
            color="success"
            disabled={busy !== null}
            onClick={onOrderDone}
            sx={{ minHeight: 52, fontSize: 17 }}
          >
            Xong cả đơn
          </Button>
        </Box>
      )}
    </Card>
  );
}

function DoneCard({
  order,
  now,
  busy,
  onUndo,
}: {
  order: KitchenOrder;
  now: number;
  busy: string | null;
  onUndo: (line: KitchenLine) => void;
}) {
  return (
    <Card sx={{ border: 2, borderColor: 'divider', bgcolor: 'background.neutral' }}>
      <OrderHeader order={order} right={null} />
      <Divider />
      {order.lines.map((line) => (
        <Stack
          key={line.id}
          direction="row"
          spacing={1}
          sx={{ alignItems: 'center', px: 2, py: 1.5, borderBottom: 1, borderColor: 'divider' }}
        >
          <Box sx={{ minWidth: 0, flexGrow: 1 }}>
            <LineText line={line} />
            <Typography variant="body2" color="text.secondary">
              {doneAgo(minutesSince(line.doneAt, now))}
            </Typography>
          </Box>
          <Button
            variant="outlined"
            size="large"
            disabled={busy !== null}
            onClick={() => onUndo(line)}
            sx={{ flexShrink: 0, minHeight: 48 }}
          >
            Hoàn tác
          </Button>
        </Stack>
      ))}
    </Card>
  );
}
