'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import TableContainer from '@mui/material/TableContainer';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { useShifts, closeShift, errorMessage, useCurrentShift } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { ShopSelect, useSelectedShop } from 'src/sections/menu/components';
import { businessToday, SHIFT_NOTE_MAX } from 'src/sections/checkout/utils';
import {
  DateRange,
  MoneyField,
  usePaperWidth,
  OpenShiftDialog,
  PaperWidthToggle,
} from 'src/sections/checkout/components';

import type { CashShift } from 'src/types/api';

// ----------------------------------------------------------------------

const money = (v: number | null) => (v === null ? '—' : `${v.toLocaleString('vi-VN')} đ`);

/**
 * Ca thu ngân (Q20): mở ca, xem ca đang mở, chốt ca. Nhân viên đếm "mù" (không thấy số hệ thống tính — backend trả
 * `null`); Quản lý trở lên thấy số tính, chênh lệch và danh sách ca theo ngày làm việc.
 */
export function ShiftView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const canManage = user?.role === 'Owner' || user?.role === 'Manager';
  const timezone = user?.tenant.timezone;
  const { shops, shopId, select } = useSelectedShop();
  const { shift, isLoading, error, mutate } = useCurrentShift(shopId);
  const [dialog, setDialog] = useState<'open' | 'close' | null>(null);
  const [closed, setClosed] = useState<CashShift | null>(null);
  const [width, setWidth] = usePaperWidth();
  const today = businessToday(new Date(), timezone, user?.tenant.dayStartHour ?? 4);
  const [range, setRange] = useState({ from: today, to: today });
  const {
    shifts,
    mutate: mutateShifts,
    error: listError,
  } = useShifts(canManage ? shopId : null, range);

  const time = (iso: string | null) =>
    iso
      ? new Date(iso).toLocaleString('vi-VN', {
          timeZone: timezone,
          hour: '2-digit',
          minute: '2-digit',
          day: '2-digit',
          month: '2-digit',
        })
      : '—';

  return (
    <Container maxWidth={settings.themeStretch ? false : 'lg'}>
      <CustomBreadcrumbs
        heading="Ca thu ngân"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Ca thu ngân' }]}
        action={<ShopSelect shops={shops} value={shopId} onChange={select} />}
        sx={{ mb: { xs: 2, md: 3 } }}
      />

      {!shopId ? (
        <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
      ) : (
        <Stack spacing={3}>
          {closed && (
            <Alert
              severity={closed.difference ? 'warning' : 'success'}
              onClose={() => setClosed(null)}
            >
              Đã chốt ca. Đếm được {money(closed.countedCash)}
              {closed.difference !== null &&
                ` · hệ thống tính ${money(closed.expectedCash)} · chênh lệch ${money(closed.difference)}`}
              .
            </Alert>
          )}

          <Card sx={{ p: { xs: 2, md: 3 } }}>
            {isLoading ? (
              <Typography variant="body2">Đang tải…</Typography>
            ) : error ? (
              <Alert severity="error">Không tải được ca: {errorMessage(error)}</Alert>
            ) : !shift ? (
              <Stack spacing={2} sx={{ alignItems: 'flex-start' }}>
                <Typography variant="h6">Chưa mở ca</Typography>
                <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                  Phải có ca đang mở mới thu được tiền mặt. Chuyển khoản / app giao hàng vẫn thu
                  được.
                </Typography>
                <Button
                  variant="contained"
                  startIcon={<Iconify icon="solar:play-bold" />}
                  onClick={() => setDialog('open')}
                >
                  Mở ca
                </Button>
              </Stack>
            ) : (
              <Stack spacing={2}>
                <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
                  <Typography variant="h6">Ca đang mở</Typography>
                  <Label color="success">Đang mở</Label>
                </Stack>
                <Box
                  sx={{
                    display: 'grid',
                    gap: 2,
                    gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(4, 1fr)' },
                  }}
                >
                  <Stat label="Người mở" value={shift.openedByName} />
                  <Stat label="Mở lúc" value={time(shift.openedAt)} />
                  <Stat label="Tiền đầu ca" value={money(shift.openingCash)} />
                  {canManage && (
                    <>
                      <Stat
                        label="Tiền mặt hệ thống tính"
                        value={money(shift.expectedCash)}
                        strong
                      />
                      <Stat label="Thu tiền mặt" value={money(shift.cashIn)} />
                      <Stat label="Hoàn tiền mặt" value={money(shift.cashRefund)} />
                      <Stat
                        label="Chuyển khoản (thu / hoàn)"
                        value={`${money(shift.transferIn)} / ${money(shift.transferRefund)}`}
                      />
                      <Stat
                        label="App giao hàng (thu / hoàn)"
                        value={`${money(shift.deliveryAppIn)} / ${money(shift.deliveryAppRefund)}`}
                      />
                    </>
                  )}
                </Box>
                {!canManage && (
                  <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                    Cuối ca: đếm tiền mặt trong két và nhập số đếm được. Số hệ thống tính chỉ Quản
                    lý xem được.
                  </Typography>
                )}
                <Box>
                  <Button
                    variant="contained"
                    color="warning"
                    startIcon={<Iconify icon="solar:lock-keyhole-bold" />}
                    onClick={() => setDialog('close')}
                  >
                    Chốt ca
                  </Button>
                </Box>
              </Stack>
            )}
          </Card>

          <Card sx={{ p: 2 }}>
            <Stack
              direction={{ xs: 'column', sm: 'row' }}
              spacing={2}
              sx={{ alignItems: { sm: 'center' }, justifyContent: 'space-between' }}
            >
              <Box>
                <Typography variant="subtitle1">Máy in của máy này</Typography>
                <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                  Khổ giấy dùng khi in hoá đơn / phiếu tạm tính trên máy (trình duyệt) này.
                </Typography>
              </Box>
              <PaperWidthToggle value={width} onChange={setWidth} />
            </Stack>
          </Card>

          {canManage && (
            <Card>
              <Stack
                direction={{ xs: 'column', sm: 'row' }}
                spacing={2}
                sx={{ p: 2, alignItems: { sm: 'center' } }}
              >
                <Typography variant="h6" sx={{ flex: 1 }}>
                  Các ca
                </Typography>
                <DateRange value={range} onChange={setRange} />
              </Stack>
              {listError && (
                <Alert severity="error" sx={{ mx: 2, mb: 2 }}>
                  {errorMessage(listError)}
                </Alert>
              )}
              <TableContainer sx={{ overflowX: 'auto' }}>
                <Table size="small" sx={{ minWidth: 820 }}>
                  <TableHead>
                    <TableRow>
                      <TableCell>Mở lúc</TableCell>
                      <TableCell>Người mở / chốt</TableCell>
                      <TableCell>Chốt lúc</TableCell>
                      <TableCell align="right">Đầu ca</TableCell>
                      <TableCell align="right">Hệ thống tính</TableCell>
                      <TableCell align="right">Đếm được</TableCell>
                      <TableCell align="right">Chênh lệch</TableCell>
                      <TableCell>Ghi chú</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {!shifts.length && (
                      <TableRow>
                        <TableCell colSpan={8} sx={{ color: 'text.secondary' }}>
                          Không có ca nào trong khoảng ngày này.
                        </TableCell>
                      </TableRow>
                    )}
                    {shifts.map((s) => (
                      <TableRow key={s.id}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{time(s.openedAt)}</TableCell>
                        <TableCell>
                          {s.openedByName}
                          {s.closedByName && s.closedByName !== s.openedByName
                            ? ` / ${s.closedByName}`
                            : ''}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {s.closedAt ? time(s.closedAt) : <Label color="success">Đang mở</Label>}
                        </TableCell>
                        <TableCell align="right">{money(s.openingCash)}</TableCell>
                        <TableCell align="right">{money(s.expectedCash)}</TableCell>
                        <TableCell align="right">{money(s.countedCash)}</TableCell>
                        <TableCell align="right">
                          {s.difference === null ? (
                            '—'
                          ) : (
                            <Label
                              color={
                                s.difference === 0
                                  ? 'success'
                                  : s.difference < 0
                                    ? 'error'
                                    : 'warning'
                              }
                            >
                              {s.difference > 0 ? '+' : ''}
                              {money(s.difference)}
                            </Label>
                          )}
                        </TableCell>
                        <TableCell sx={{ maxWidth: 220 }}>{s.note ?? ''}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            </Card>
          )}
        </Stack>
      )}

      {dialog === 'open' && shopId && (
        <OpenShiftDialog
          shopId={shopId}
          onOpened={(s) => {
            setDialog(null);
            setClosed(null);
            mutate(s, { revalidate: false });
            mutateShifts();
          }}
          onClose={() => setDialog(null)}
        />
      )}
      {dialog === 'close' && shopId && (
        <CloseShiftDialog
          shopId={shopId}
          onClosed={(s) => {
            setDialog(null);
            setClosed(s);
            mutate(null, { revalidate: true });
            mutateShifts();
          }}
          onClose={() => setDialog(null)}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

function Stat({ label, value, strong }: { label: string; value: string; strong?: boolean }) {
  return (
    <Box>
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        {label}
      </Typography>
      <Typography variant={strong ? 'subtitle1' : 'body1'}>{value}</Typography>
    </Box>
  );
}

/** Chốt ca: nhập tiền đếm được + ghi chú. Không hiện số hệ thống tính (đếm "mù"). */
function CloseShiftDialog({
  shopId,
  onClosed,
  onClose,
}: {
  shopId: string;
  onClosed: (shift: CashShift) => void;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [counted, setCounted] = useState<number | null>(null);
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const text = note.trim();

  const submit = async () => {
    if (counted === null) return;
    setBusy(true);
    setError(null);
    try {
      const shift = await closeShift(shopId, counted, text || undefined);
      enqueueSnackbar('Đã chốt ca');
      onClosed(shift);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>Chốt ca</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Đếm toàn bộ tiền mặt trong két (kể cả tiền đầu ca) rồi nhập. Chênh lệch được ghi lại,
            không chặn chốt ca.
          </Typography>
          <MoneyField
            label="Tiền mặt đếm được"
            value={counted}
            onChange={setCounted}
            autoFocus
            size="medium"
          />
          <TextField
            label="Ghi chú (không bắt buộc)"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            error={text.length > SHIFT_NOTE_MAX}
            helperText={`${text.length}/${SHIFT_NOTE_MAX}`}
            multiline
            minRows={2}
          />
          {error && <Alert severity="error">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        <Button
          variant="contained"
          color="warning"
          disabled={counted === null || text.length > SHIFT_NOTE_MAX || busy}
          onClick={submit}
        >
          Chốt ca
        </Button>
      </DialogActions>
    </Dialog>
  );
}
