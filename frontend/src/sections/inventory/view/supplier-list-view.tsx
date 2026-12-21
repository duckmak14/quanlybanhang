'use client';

import { useMemo, useState } from 'react';

import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import Tooltip from '@mui/material/Tooltip';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import TableContainer from '@mui/material/TableContainer';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { errorMessage, useSuppliers, createSupplier, updateSupplier } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import type { Supplier } from 'src/types/api';

import { TOUCH_SX } from '../components';
import { filterSuppliers } from '../utils';

// ----------------------------------------------------------------------

export function SupplierListView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const canView = isOwner || user?.role === 'Manager';
  const { suppliers, isLoading, mutate } = useSuppliers(canView);

  const [query, setQuery] = useState('');
  const [showInactive, setShowInactive] = useState(false);
  const [editing, setEditing] = useState<Supplier | 'new' | null>(null);

  const visible = useMemo(
    () => filterSuppliers(suppliers, { query, showInactive }),
    [suppliers, query, showInactive]
  );

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Nhà cung cấp"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Kho' },
          { name: 'Nhà cung cấp' },
        ]}
        action={
          isOwner && (
            <Button
              variant="contained"
              size="large"
              startIcon={<Iconify icon="mingcute:add-line" />}
              onClick={() => setEditing('new')}
            >
              Thêm nhà cung cấp
            </Button>
          )
        }
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      {!canView ? (
        <Alert severity="info">Chỉ Chủ quán và Quản lý xem nhà cung cấp.</Alert>
      ) : (
        <>
          <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
            Nhà cung cấp dùng chung cho mọi quán, chọn khi nhập kho (không bắt buộc).
            {!isOwner && ' Chỉ Chủ quán thêm / sửa.'}
          </Typography>

          <Stack
            direction={{ xs: 'column', sm: 'row' }}
            spacing={2}
            sx={{ mb: 2, alignItems: { sm: 'center' } }}
          >
            <TextField
              label="Tìm theo tên / SĐT"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <FormControlLabel
              control={
                <Switch
                  checked={showInactive}
                  onChange={(e) => setShowInactive(e.target.checked)}
                />
              }
              label="Hiện nhà cung cấp đã ngừng"
            />
          </Stack>

          <Card>
            <TableContainer>
              <Table>
                <TableHead>
                  <TableRow>
                    <TableCell>Tên</TableCell>
                    <TableCell>Điện thoại</TableCell>
                    <TableCell>Ghi chú</TableCell>
                    <TableCell>Trạng thái</TableCell>
                    {isOwner && <TableCell width={64} />}
                  </TableRow>
                </TableHead>
                <TableBody>
                  {visible.map((s) => (
                    <TableRow key={s.id} hover>
                      <TableCell>
                        <Typography variant="subtitle2">{s.name}</Typography>
                      </TableCell>
                      <TableCell>
                        {s.phone ? <a href={`tel:${s.phone}`}>{s.phone}</a> : '—'}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'pre-line' }}>{s.note ?? '—'}</TableCell>
                      <TableCell>
                        {s.active ? (
                          <Label color="success">Đang dùng</Label>
                        ) : (
                          <Label color="default">Ngừng</Label>
                        )}
                      </TableCell>
                      {isOwner && (
                        <TableCell>
                          <Tooltip title="Sửa">
                            <IconButton
                              sx={TOUCH_SX}
                              aria-label={`Sửa ${s.name}`}
                              onClick={() => setEditing(s)}
                            >
                              <Iconify icon="solar:pen-bold" />
                            </IconButton>
                          </Tooltip>
                        </TableCell>
                      )}
                    </TableRow>
                  ))}
                  {!visible.length && (
                    <TableRow>
                      <TableCell colSpan={5}>
                        <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                          {isLoading ? 'Đang tải…' : 'Chưa có nhà cung cấp nào.'}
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

      {editing && (
        <SupplierDialog
          supplier={editing === 'new' ? null : editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            mutate();
          }}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

function SupplierDialog({
  supplier,
  onClose,
  onSaved,
}: {
  supplier: Supplier | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [name, setName] = useState(supplier?.name ?? '');
  const [phone, setPhone] = useState(supplier?.phone ?? '');
  const [note, setNote] = useState(supplier?.note ?? '');
  const [active, setActive] = useState(supplier?.active ?? true);
  const [saving, setSaving] = useState(false);

  const save = async () => {
    setSaving(true);
    try {
      const input = { name: name.trim(), phone: phone.trim(), note: note.trim(), active };
      if (supplier) await updateSupplier(supplier.id, input);
      else await createSupplier(input);
      enqueueSnackbar(`Đã lưu ${input.name}.`);
      onSaved();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>{supplier ? `Sửa ${supplier.name}` : 'Thêm nhà cung cấp'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          <TextField label="Tên" value={name} onChange={(e) => setName(e.target.value)} />
          <TextField
            label="Điện thoại (tuỳ chọn)"
            value={phone}
            onChange={(e) => setPhone(e.target.value)}
            slotProps={{ htmlInput: { inputMode: 'tel' } }}
          />
          <TextField
            label="Ghi chú (tuỳ chọn)"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            multiline
            minRows={2}
          />
          {supplier && (
            <FormControlLabel
              control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
              label={active ? 'Đang dùng' : 'Ngừng (ẩn khi chọn nhà cung cấp)'}
            />
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" size="large" onClick={onClose}>
          Huỷ
        </Button>
        <Button
          variant="contained"
          size="large"
          loading={saving}
          disabled={!name.trim()}
          onClick={save}
        >
          {supplier ? 'Lưu' : 'Tạo'}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
