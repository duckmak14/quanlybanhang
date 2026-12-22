'use client';

import { useState } from 'react';

import Card from '@mui/material/Card';
import Chip from '@mui/material/Chip';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';
import TablePagination from '@mui/material/TablePagination';

import { paths } from 'src/routes/paths';
import { useRouter, usePathname, useSearchParams } from 'src/routes/hooks';

import { useStockDocs } from 'src/api/tenant';
import { useAuthContext } from 'src/auth/hooks';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import {
  type StockDoc,
  type StockDocKind,
  type StockDocStatus,
  STOCK_DOC_KIND_LABELS,
  STOCK_DOC_STATUS_LABELS,
} from 'src/types/api';

import { STATUS_COLORS, StockDocDialog } from './stock-doc-dialog';
import { ShopSelect, useSelectedShop } from '../../menu/components';
import { formatMoney, creatableKinds, docIdFromSearch } from '../stock-utils';

// ----------------------------------------------------------------------

const KINDS = Object.keys(STOCK_DOC_KIND_LABELS) as StockDocKind[];
const STATUSES = Object.keys(STOCK_DOC_STATUS_LABELS) as StockDocStatus[];

const KIND_ICONS: Record<StockDocKind, string> = {
  receipt: 'solar:import-bold',
  waste: 'solar:trash-bin-minimalistic-bold',
  count: 'solar:checklist-minimalistic-bold',
  transfer: 'solar:transfer-horizontal-bold',
};

type Open = { id: string } | { kind: StockDocKind } | null;

/**
 * Phiếu kho của quán (kể cả phiếu chuyển đến đã hoàn tất / huỷ): lọc theo loại, trạng thái; tạo phiếu theo quyền
 * (Q13: Nhân viên chỉ kiểm / huỷ). Mở `?doc=<id>` (link từ thẻ kho) thì hiện phiếu đó.
 */
export function StockDocListView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const isManager = user?.role === 'Owner' || user?.role === 'Manager';
  const { shops, shopId, select } = useSelectedShop();
  const [kind, setKind] = useState<StockDocKind | undefined>();
  const [status, setStatus] = useState<StockDocStatus | undefined>();
  const [page, setPage] = useState(0);
  const [pageSize, setPageSize] = useState(50);
  const { docs, total, isLoading, mutate } = useStockDocs(shopId, {
    kind,
    status,
    page: page + 1,
    pageSize,
  });
  // Phiếu mở từ link `?doc=` (thẻ kho) cho tới khi đóng; phiếu mở bằng tay ở `chosen`.
  const router = useRouter();
  const pathname = usePathname();
  const linkedId = docIdFromSearch(`?${useSearchParams().toString()}`);
  const [chosen, setOpen] = useState<Open>(null);
  const open: Open = chosen ?? (linkedId ? { id: linkedId } : null);
  const timezone = user?.tenant.timezone;

  const time = (iso: string) =>
    new Date(iso).toLocaleString('vi-VN', {
      timeZone: timezone,
      hour: '2-digit',
      minute: '2-digit',
      day: '2-digit',
      month: '2-digit',
    });

  const kindText = (d: StockDoc) => {
    if (d.kind !== 'transfer') return STOCK_DOC_KIND_LABELS[d.kind];
    return d.shopId === shopId ? `Chuyển đi → ${d.toShopName}` : `Chuyển đến ← ${d.shopName}`;
  };

  const closeDoc = () => {
    setOpen(null);
    if (linkedId) router.replace(pathname);
  };

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Phiếu kho"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Kho' },
          { name: 'Phiếu kho' },
        ]}
        action={<ShopSelect shops={shops} value={shopId} onChange={select} />}
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      {!shopId ? (
        <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
      ) : (
        <Stack spacing={2}>
          <Stack direction="row" spacing={1.5} useFlexGap sx={{ flexWrap: 'wrap' }}>
            {creatableKinds(user?.role).map((k) => (
              <Button
                key={k}
                variant="contained"
                color={k === 'receipt' ? 'primary' : 'inherit'}
                size="large"
                startIcon={<Iconify icon={KIND_ICONS[k]} />}
                onClick={() => setOpen({ kind: k })}
              >
                {STOCK_DOC_KIND_LABELS[k]}
              </Button>
            ))}
          </Stack>
          {!isManager && (
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              Nhân viên tạo phiếu nháp kiểm kho / huỷ hao hụt; Quản lý hoàn tất để tính vào kho.
            </Typography>
          )}

          <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
            {([undefined, ...KINDS] as (StockDocKind | undefined)[]).map((k) => (
              <Chip
                key={k ?? 'all'}
                label={k ? STOCK_DOC_KIND_LABELS[k] : 'Mọi loại'}
                color={kind === k ? 'primary' : 'default'}
                variant={kind === k ? 'filled' : 'outlined'}
                onClick={() => {
                  setKind(k);
                  setPage(0);
                }}
                sx={{ height: 40 }}
              />
            ))}
            <span style={{ width: 16 }} />
            {([undefined, ...STATUSES] as (StockDocStatus | undefined)[]).map((s) => (
              <Chip
                key={s ?? 'all'}
                label={s ? STOCK_DOC_STATUS_LABELS[s] : 'Mọi trạng thái'}
                color={status === s ? 'primary' : 'default'}
                variant={status === s ? 'filled' : 'outlined'}
                onClick={() => {
                  setStatus(s);
                  setPage(0);
                }}
                sx={{ height: 40 }}
              />
            ))}
          </Stack>

          <Card>
            <TableContainer>
              <Table>
                <TableHead>
                  <TableRow>
                    <TableCell>Mã phiếu</TableCell>
                    <TableCell>Loại</TableCell>
                    <TableCell>Trạng thái</TableCell>
                    <TableCell>Tạo lúc</TableCell>
                    <TableCell>Người tạo</TableCell>
                    <TableCell align="right">Số dòng</TableCell>
                    {isManager && <TableCell align="right">Giá trị</TableCell>}
                  </TableRow>
                </TableHead>
                <TableBody>
                  {docs.map((d) => (
                    <TableRow
                      key={d.id}
                      hover
                      onClick={() => setOpen({ id: d.id })}
                      sx={{ cursor: 'pointer', height: 56 }}
                    >
                      <TableCell>
                        <Typography variant="subtitle2" sx={{ whiteSpace: 'nowrap' }}>
                          {d.code}
                        </Typography>
                      </TableCell>
                      <TableCell>{kindText(d)}</TableCell>
                      <TableCell>
                        <Label color={STATUS_COLORS[d.status]}>
                          {STOCK_DOC_STATUS_LABELS[d.status]}
                        </Label>
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{time(d.createdAt)}</TableCell>
                      <TableCell>{d.createdByName}</TableCell>
                      <TableCell align="right">{d.lineCount}</TableCell>
                      {/* Phiếu chuyển đến: giá trị backend ghi theo quán gửi (âm) → đảo dấu cho quán nhận. */}
                      {isManager && (
                        <TableCell align="right" sx={{ whiteSpace: 'nowrap' }}>
                          {d.kind === 'receipt' && d.totalAmount !== null
                            ? formatMoney(d.totalAmount)
                            : d.status !== 'draft' && d.totalValue !== null
                              ? formatMoney(d.shopId === shopId ? d.totalValue : -d.totalValue)
                              : '—'}
                        </TableCell>
                      )}
                    </TableRow>
                  ))}
                  {!docs.length && (
                    <TableRow>
                      <TableCell colSpan={7}>
                        <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                          {isLoading ? 'Đang tải…' : 'Chưa có phiếu nào.'}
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
          </Card>
        </Stack>
      )}

      {open && shopId && (
        <StockDocDialog
          target={open}
          shopId={shopId}
          onClose={closeDoc}
          onChanged={() => mutate()}
        />
      )}
    </Container>
  );
}
