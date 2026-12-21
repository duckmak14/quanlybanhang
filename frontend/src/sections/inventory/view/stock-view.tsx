'use client';

import { useMemo, useState } from 'react';

import Card from '@mui/material/Card';
import Link from '@mui/material/Link';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import TableRow from '@mui/material/TableRow';
import { useTheme } from '@mui/material/styles';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import useMediaQuery from '@mui/material/useMediaQuery';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import TableContainer from '@mui/material/TableContainer';
import TablePagination from '@mui/material/TablePagination';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';
import { RouterLink } from 'src/routes/components';

import { useAuthContext } from 'src/auth/hooks';
import { useShopStock, useStockMovements } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { type StockRow, STOCK_MOVEMENT_LABELS } from 'src/types/api';

import { formatQuantity } from '../utils';
import { TOUCH_SX, StockMinDialog } from '../components';
import { ShopSelect, useSelectedShop } from '../../menu/components';
import { formatCost, formatDelta, filterStock, formatMoney, totalStockValue } from '../stock-utils';

// ----------------------------------------------------------------------

/**
 * Tồn kho theo quán (Q12, Q14): tô đỏ dưới mức tối thiểu và tồn âm; giá vốn / giá trị chỉ Quản lý trở lên.
 * Quản lý trở lên đặt mức tối thiểu ngay tại dòng. Chạm dòng → thẻ kho.
 */
export function StockView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const isManager = user?.role === 'Owner' || user?.role === 'Manager';
  const { shops, shopId, select } = useSelectedShop();
  const shop = shops.find((s) => s.id === shopId);
  const { stock, isLoading, mutate } = useShopStock(shopId);

  const [query, setQuery] = useState('');
  const [belowMinOnly, setBelowMinOnly] = useState(false);
  const [showInactive, setShowInactive] = useState(false);
  const [minFor, setMinFor] = useState<StockRow | null>(null);
  const [cardFor, setCardFor] = useState<StockRow | null>(null);

  const visible = useMemo(
    () => filterStock(stock, { query, belowMinOnly, showInactive }),
    [stock, query, belowMinOnly, showInactive]
  );
  const alerts = stock.filter((r) => r.belowMin || r.quantity < 0).length;
  const colSpan = isManager ? 6 : 3;

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Tồn kho"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Kho' },
          { name: 'Tồn kho' },
        ]}
        action={<ShopSelect shops={shops} value={shopId} onChange={select} />}
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      {!shopId ? (
        <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
      ) : (
        <>
          {alerts > 0 && (
            <Alert severity="warning" sx={{ mb: 2 }}>
              {alerts} nguyên liệu dưới mức tối thiểu hoặc tồn âm ở {shop?.name}.
            </Alert>
          )}

          <Stack
            direction={{ xs: 'column', sm: 'row' }}
            spacing={2}
            useFlexGap
            sx={{ mb: 2, alignItems: { sm: 'center' }, flexWrap: 'wrap' }}
          >
            <TextField
              label="Tìm nguyên liệu"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <FormControlLabel
              control={
                <Switch
                  checked={belowMinOnly}
                  onChange={(e) => setBelowMinOnly(e.target.checked)}
                />
              }
              label="Chỉ dưới mức / âm"
            />
            <FormControlLabel
              control={
                <Switch
                  checked={showInactive}
                  onChange={(e) => setShowInactive(e.target.checked)}
                />
              }
              label="Hiện nguyên liệu ngừng dùng"
            />
            {isManager && (
              <Typography variant="subtitle1" sx={{ ml: { sm: 'auto' } }}>
                Giá trị tồn: {formatMoney(totalStockValue(stock))}
              </Typography>
            )}
          </Stack>

          <Card>
            <TableContainer>
              <Table>
                <TableHead>
                  <TableRow>
                    <TableCell>Nguyên liệu</TableCell>
                    <TableCell align="right">Tồn</TableCell>
                    <TableCell>Mức tối thiểu</TableCell>
                    {isManager && <TableCell align="right">Giá vốn</TableCell>}
                    {isManager && <TableCell align="right">Giá trị</TableCell>}
                    {isManager && <TableCell width={64} />}
                  </TableRow>
                </TableHead>
                <TableBody>
                  {visible.map((r) => {
                    const negative = r.quantity < 0;
                    const alert = negative || r.belowMin;
                    return (
                      <TableRow
                        key={r.ingredientId}
                        hover
                        onClick={() => setCardFor(r)}
                        sx={{
                          cursor: 'pointer',
                          height: 56,
                          ...(alert && { bgcolor: 'error.lighter' }),
                        }}
                      >
                        <TableCell>
                          <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
                            <Typography variant="subtitle2">{r.name}</Typography>
                            {!r.active && <Label color="default">Ngừng</Label>}
                          </Stack>
                        </TableCell>
                        <TableCell align="right">
                          <Stack
                            direction="row"
                            spacing={1}
                            sx={{ alignItems: 'center', justifyContent: 'flex-end' }}
                          >
                            {negative && <Label color="error">Âm</Label>}
                            {!negative && r.belowMin && <Label color="error">Dưới mức</Label>}
                            <Typography
                              variant="subtitle2"
                              sx={{ color: alert ? 'error.main' : 'text.primary' }}
                            >
                              {formatQuantity(r.quantity, r.baseUnit)}
                            </Typography>
                          </Stack>
                        </TableCell>
                        <TableCell>
                          {r.minQuantity === null ? '—' : formatQuantity(r.minQuantity, r.baseUnit)}
                        </TableCell>
                        {isManager && (
                          <TableCell align="right">
                            {r.avgCostPerK === null ? '—' : formatCost(r.avgCostPerK, r.baseUnit)}
                          </TableCell>
                        )}
                        {isManager && (
                          <TableCell align="right">
                            {r.value === null ? '—' : formatMoney(r.value)}
                          </TableCell>
                        )}
                        {isManager && (
                          <TableCell>
                            <Button
                              size="small"
                              sx={TOUCH_SX}
                              aria-label={`Mức tối thiểu ${r.name}`}
                              onClick={(e) => {
                                e.stopPropagation();
                                setMinFor(r);
                              }}
                            >
                              Mức
                            </Button>
                          </TableCell>
                        )}
                      </TableRow>
                    );
                  })}
                  {!visible.length && (
                    <TableRow>
                      <TableCell colSpan={colSpan}>
                        <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                          {isLoading ? 'Đang tải…' : 'Không có nguyên liệu nào.'}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          </Card>
        </>
      )}

      {minFor && shop && (
        <StockMinDialog
          ingredient={{ id: minFor.ingredientId, name: minFor.name, baseUnit: minFor.baseUnit }}
          shop={shop}
          current={minFor.minQuantity}
          onSaved={() => mutate()}
          onClose={() => setMinFor(null)}
        />
      )}
      {cardFor && shop && (
        <StockCardDialog
          row={cardFor}
          shop={shop}
          showValue={isManager}
          timezone={user?.tenant.timezone}
          onClose={() => setCardFor(null)}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

/** Thẻ kho một nguyên liệu ở một quán: mới nhất trước, phân trang; link tới phiếu kho. */
function StockCardDialog({
  row,
  shop,
  showValue,
  timezone,
  onClose,
}: {
  row: StockRow;
  shop: { id: string; name: string };
  showValue: boolean;
  timezone: string | undefined;
  onClose: () => void;
}) {
  const theme = useTheme();
  const fullScreen = useMediaQuery(theme.breakpoints.down('md'));
  const [page, setPage] = useState(0);
  const [pageSize, setPageSize] = useState(50);
  const { movements, total, isLoading } = useStockMovements(
    shop.id,
    row.ingredientId,
    page + 1,
    pageSize
  );

  const time = (iso: string) =>
    new Date(iso).toLocaleString('vi-VN', {
      timeZone: timezone,
      hour: '2-digit',
      minute: '2-digit',
      day: '2-digit',
      month: '2-digit',
      year: 'numeric',
    });

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="lg" fullScreen={fullScreen}>
      <DialogTitle>
        Thẻ kho · {row.name} · {shop.name}
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          Tồn hiện tại: {formatQuantity(row.quantity, row.baseUnit)}
          {showValue && row.value !== null && ` · Giá trị ${formatMoney(row.value)}`}
        </Typography>
      </DialogTitle>
      <DialogContent sx={{ px: { xs: 0, md: 3 } }}>
        <TableContainer>
          <Table>
            <TableHead>
              <TableRow>
                <TableCell>Thời gian</TableCell>
                <TableCell>Loại</TableCell>
                <TableCell>Chứng từ</TableCell>
                <TableCell align="right">Số lượng</TableCell>
                <TableCell align="right">Tồn sau</TableCell>
                {showValue && <TableCell align="right">Giá trị</TableCell>}
                {showValue && <TableCell align="right">Giá trị tồn</TableCell>}
                <TableCell>Người ghi</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {movements.map((m) => (
                <TableRow key={m.id} sx={{ height: 52 }}>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>{time(m.createdAt)}</TableCell>
                  <TableCell>{STOCK_MOVEMENT_LABELS[m.kind]}</TableCell>
                  <TableCell>
                    {m.docId && m.docCode && (
                      <Link
                        component={RouterLink}
                        href={`${paths.dashboard.inventory.stockDocs}/?doc=${m.docId}`}
                      >
                        {m.docCode}
                      </Link>
                    )}
                    {m.orderCode && (
                      <Link component={RouterLink} href={paths.dashboard.orders}>
                        Đơn {m.orderCode}
                      </Link>
                    )}
                  </TableCell>
                  <TableCell
                    align="right"
                    sx={{
                      whiteSpace: 'nowrap',
                      color: m.quantityDelta < 0 ? 'error.main' : 'success.dark',
                    }}
                  >
                    {formatDelta(m.quantityDelta, row.baseUnit)}
                  </TableCell>
                  <TableCell
                    align="right"
                    sx={{ whiteSpace: 'nowrap', color: m.balance < 0 ? 'error.main' : undefined }}
                  >
                    {formatQuantity(m.balance, row.baseUnit)}
                  </TableCell>
                  {showValue && (
                    <TableCell align="right" sx={{ whiteSpace: 'nowrap' }}>
                      {m.valueDelta === null ? '—' : formatMoney(m.valueDelta)}
                    </TableCell>
                  )}
                  {showValue && (
                    <TableCell align="right" sx={{ whiteSpace: 'nowrap' }}>
                      {m.valueBalance === null ? '—' : formatMoney(m.valueBalance)}
                    </TableCell>
                  )}
                  <TableCell>{m.createdByName}</TableCell>
                </TableRow>
              ))}
              {!movements.length && (
                <TableRow>
                  <TableCell colSpan={8}>
                    <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                      {isLoading ? 'Đang tải…' : 'Chưa có biến động nào.'}
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
        <TablePagination
          component="div"
          count={total}
          page={page}
          rowsPerPage={pageSize}
          rowsPerPageOptions={[20, 50, 100, 200]}
          onPageChange={(_, p) => setPage(p)}
          onRowsPerPageChange={(e) => {
            setPageSize(Number(e.target.value));
            setPage(0);
          }}
          labelRowsPerPage="Dòng mỗi trang"
          labelDisplayedRows={({ from, to, count }) => `${from}–${to} / ${count}`}
        />
      </DialogContent>
      <DialogActions>
        <Button
          variant="outlined"
          color="inherit"
          size="large"
          startIcon={<Iconify icon="eva:close-fill" />}
          onClick={onClose}
        >
          Đóng
        </Button>
      </DialogActions>
    </Dialog>
  );
}
