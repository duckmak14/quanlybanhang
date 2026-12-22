'use client';

import { useState } from 'react';

import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import { DataGrid, GridColDef } from '@mui/x-data-grid';

import { paths } from 'src/routes/paths';

import { fDate } from 'src/utils/format-time';

import { useAuthContext } from 'src/auth/hooks';
import { useShops, createShop, updateShop, errorMessage, type ShopInput } from 'src/api/tenant';

import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { type Shop, type ServiceMode, SERVICE_MODE_LABELS } from 'src/types/api';

import { StoreSettings } from '../store-settings';
import { parseIpList, MAX_ALLOWED_IPS } from '../../hr/utils';

// ----------------------------------------------------------------------

const EMPTY_FORM: ShopInput = {
  name: '',
  code: '',
  address: '',
  phone: '',
  receiptFooter: '',
  bankBin: '',
  bankAccountNo: '',
  bankAccountName: '',
  serviceMode: 'both',
};

const formOf = (shop: Shop): ShopInput => ({
  name: shop.name,
  code: shop.code,
  address: shop.address ?? '',
  phone: shop.phone ?? '',
  receiptFooter: shop.receiptFooter ?? '',
  bankBin: shop.bankBin ?? '',
  bankAccountNo: shop.bankAccountNo ?? '',
  bankAccountName: shop.bankAccountName ?? '',
  serviceMode: shop.serviceMode,
});

export function ShopListView() {
  const settings = useSettingsContext();
  const { user, refreshUser } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const { enqueueSnackbar } = useSnackbar();
  const { shops, isLoading, mutate } = useShops();

  const [editing, setEditing] = useState<Shop | 'new' | null>(null);
  const [form, setForm] = useState<ShopInput>(EMPTY_FORM);
  const [saving, setSaving] = useState(false);
  // IP công cộng của quán (Q8, Q32), mỗi dòng / dấu phẩy một IP.
  const [ipText, setIpText] = useState('');
  const ipList = parseIpList(ipText);
  const ipsOf = (row: Shop | 'new') => (row === 'new' ? [] : (row.allowedIps ?? []));

  const field =
    (key: keyof ShopInput) => (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) =>
      setForm((f) => ({ ...f, [key]: e.target.value }));

  const openForm = (row: Shop | 'new') => {
    setEditing(row);
    setForm(row === 'new' ? EMPTY_FORM : formOf(row));
    setIpText(ipsOf(row).join('\n'));
  };

  const save = async () => {
    if (!editing) return;
    setSaving(true);
    try {
      const input = Object.fromEntries(
        Object.entries(form).map(([k, v]) => [k, typeof v === 'string' ? v.trim() : v])
      ) as ShopInput;
      if (ipList.ips.join(',') !== ipsOf(editing).join(',')) input.allowedIps = ipList.ips;
      if (editing === 'new') {
        await createShop(input);
      } else {
        // Mã quán bắt buộc: để trống thì giữ mã cũ.
        const { code, ...rest } = input;
        await updateShop(editing.id, code ? input : rest);
      }
      enqueueSnackbar(`Đã lưu ${input.name}.`);
      setEditing(null);
      mutate();
      // Danh sách quán trong `me` (menu, tổng quan) cũng đổi.
      refreshUser();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  const columns: GridColDef<Shop>[] = [
    {
      field: 'actions',
      headerName: '',
      width: 64,
      sortable: false,
      renderCell: ({ row }) => (
        <Tooltip title="Sửa">
          <IconButton aria-label={`Sửa ${row.name}`} onClick={() => openForm(row)}>
            <Iconify icon="solar:pen-bold" />
          </IconButton>
        </Tooltip>
      ),
    },
    { field: 'code', headerName: 'Mã', width: 90 },
    { field: 'name', headerName: 'Tên quán', flex: 1, minWidth: 180 },
    {
      field: 'serviceMode',
      headerName: 'Phục vụ',
      width: 170,
      renderCell: ({ row }) => SERVICE_MODE_LABELS[row.serviceMode],
    },
    {
      field: 'address',
      headerName: 'Địa chỉ',
      flex: 1.5,
      minWidth: 220,
      renderCell: ({ row }) => row.address ?? '—',
    },
    {
      field: 'phone',
      headerName: 'Điện thoại',
      width: 130,
      renderCell: ({ row }) => row.phone ?? '—',
    },
    {
      field: 'createdAt',
      headerName: 'Tạo ngày',
      width: 130,
      renderCell: ({ row }) => fDate(row.createdAt),
    },
  ];

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Quán / chi nhánh"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Quán / chi nhánh' }]}
        action={
          isOwner && (
            <Button
              variant="contained"
              startIcon={<Iconify icon="mingcute:add-line" />}
              onClick={() => openForm('new')}
            >
              Thêm quán
            </Button>
          )
        }
        sx={{ mb: { xs: 3, md: 5 } }}
      />

      {!isOwner ? (
        <Alert severity="info">Chỉ Chủ quán quản lý quán / chi nhánh.</Alert>
      ) : (
        <>
          <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
            Mỗi quán có kho, hoá đơn, ca làm riêng. Nhân viên và Quản lý chỉ làm việc ở quán được
            gán (màn Người dùng).
          </Typography>
          <Card sx={{ mb: 5 }}>
            <DataGrid
              autoHeight
              rows={shops}
              columns={columns}
              loading={isLoading}
              disableRowSelectionOnClick
              disableColumnMenu
              hideFooter
              sx={{ border: 0 }}
            />
          </Card>

          <Typography variant="h5" sx={{ mb: 2 }}>
            Cài đặt cửa hàng
          </Typography>
          <StoreSettings />
        </>
      )}

      <Dialog open={!!editing} onClose={() => setEditing(null)} fullWidth maxWidth="sm">
        <DialogTitle>{editing === 'new' ? 'Thêm quán' : 'Sửa quán'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2.5} sx={{ pt: 1 }}>
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField
                label="Tên quán"
                value={form.name}
                onChange={field('name')}
                sx={{ flex: 1 }}
              />
              <TextField
                label="Mã quán"
                value={form.code}
                onChange={(e) => setForm((f) => ({ ...f, code: e.target.value.toUpperCase() }))}
                placeholder={editing === 'new' ? 'Tự cấp' : undefined}
                helperText="1–6 chữ / số, đứng đầu mã đơn"
                slotProps={{ htmlInput: { maxLength: 6 } }}
                sx={{ width: { sm: 180 } }}
              />
            </Stack>
            <TextField
              select
              label="Chế độ phục vụ"
              value={form.serviceMode}
              onChange={(e) =>
                setForm((f) => ({ ...f, serviceMode: e.target.value as ServiceMode }))
              }
            >
              {(Object.keys(SERVICE_MODE_LABELS) as ServiceMode[]).map((m) => (
                <MenuItem key={m} value={m}>
                  {SERVICE_MODE_LABELS[m]}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              label="Địa chỉ (tuỳ chọn)"
              value={form.address}
              onChange={field('address')}
              multiline
              minRows={2}
            />
            <TextField
              label="Điện thoại (tuỳ chọn)"
              value={form.phone}
              onChange={field('phone')}
              inputMode="tel"
            />
            <TextField
              label="Lời chào cuối hoá đơn (tuỳ chọn)"
              value={form.receiptFooter}
              onChange={field('receiptFooter')}
              placeholder="Cảm ơn quý khách, hẹn gặp lại!"
              multiline
              minRows={2}
            />
            <Typography variant="subtitle2">
              Tài khoản nhận chuyển khoản (VietQR, tuỳ chọn)
            </Typography>
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField
                label="Mã ngân hàng (BIN)"
                value={form.bankBin}
                onChange={field('bankBin')}
                helperText="6 chữ số, ví dụ 970436"
                inputMode="numeric"
                slotProps={{ htmlInput: { maxLength: 6 } }}
                sx={{ width: { sm: 200 } }}
              />
              <TextField
                label="Số tài khoản"
                value={form.bankAccountNo}
                onChange={field('bankAccountNo')}
                sx={{ flex: 1 }}
              />
            </Stack>
            <TextField
              label="Tên chủ tài khoản"
              value={form.bankAccountName}
              onChange={field('bankAccountName')}
            />
            <Typography variant="subtitle2">IP mạng của quán (chấm công, tuỳ chọn)</Typography>
            <TextField
              label="IP công cộng"
              value={ipText}
              onChange={(e) => setIpText(e.target.value)}
              multiline
              minRows={2}
              placeholder="113.161.1.2"
              error={!!ipList.error}
              helperText={
                ipList.error ??
                `Tối đa ${MAX_ALLOWED_IPS} IP, mỗi dòng một IP. Chấm công từ IP khác vẫn được nhưng bị đánh dấu "ngoài quán"; để trống: không kiểm. Xem IP của mạng quán ở trang quản trị modem / nhà mạng.`
              }
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" variant="outlined" onClick={() => setEditing(null)}>
            Huỷ
          </Button>
          <Button variant="contained" loading={saving} disabled={!form.name.trim() || !!ipList.error}
            onClick={save}>
            {editing === 'new' ? 'Tạo' : 'Lưu'}
          </Button>
        </DialogActions>
      </Dialog>
    </Container>
  );
}
