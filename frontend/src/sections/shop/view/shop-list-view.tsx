'use client';

import { useState } from 'react';

import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Tooltip from '@mui/material/Tooltip';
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
import { useShops, createShop, updateShop, errorMessage } from 'src/api/tenant';

import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import type { Shop } from 'src/types/api';

// ----------------------------------------------------------------------

export function ShopListView() {
  const settings = useSettingsContext();
  const { user, refreshUser } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const { enqueueSnackbar } = useSnackbar();
  const { shops, isLoading, mutate } = useShops();

  const [editing, setEditing] = useState<Shop | 'new' | null>(null);
  const [name, setName] = useState('');
  const [address, setAddress] = useState('');
  const [saving, setSaving] = useState(false);

  const openForm = (row: Shop | 'new') => {
    setEditing(row);
    setName(row === 'new' ? '' : row.name);
    setAddress(row === 'new' ? '' : (row.address ?? ''));
  };

  const save = async () => {
    if (!editing) return;
    setSaving(true);
    try {
      const input = { name: name.trim(), address: address.trim() };
      if (editing === 'new') await createShop(input);
      else await updateShop(editing.id, input);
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
    { field: 'name', headerName: 'Tên quán', flex: 1, minWidth: 180 },
    {
      field: 'address',
      headerName: 'Địa chỉ',
      flex: 1.5,
      minWidth: 220,
      renderCell: ({ row }) => row.address ?? '—',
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
          <Card>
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
        </>
      )}

      <Dialog open={!!editing} onClose={() => setEditing(null)} fullWidth maxWidth="sm">
        <DialogTitle>{editing === 'new' ? 'Thêm quán' : 'Sửa quán'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2.5} sx={{ pt: 1 }}>
            <TextField label="Tên quán" value={name} onChange={(e) => setName(e.target.value)} />
            <TextField
              label="Địa chỉ (tuỳ chọn)"
              value={address}
              onChange={(e) => setAddress(e.target.value)}
              multiline
              minRows={2}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" variant="outlined" onClick={() => setEditing(null)}>
            Huỷ
          </Button>
          <Button variant="contained" loading={saving} disabled={!name.trim()} onClick={save}>
            {editing === 'new' ? 'Tạo' : 'Lưu'}
          </Button>
        </DialogActions>
      </Dialog>
    </Container>
  );
}
