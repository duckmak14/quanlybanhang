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

import { fDateTime } from 'src/utils/format-time';

import { useAuthContext } from 'src/auth/hooks';
import {
  useUsers,
  useShops,
  createUser,
  updateUser,
  errorMessage,
  resetUserPassword,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { ConfirmDialog } from 'src/components/custom-dialog';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import {
  ROLE_LABELS,
  type UserRole,
  type UserAdmin,
  type WithTemporaryPassword,
} from 'src/types/api';

import { TemporaryPasswordDialog } from '../temporary-password-dialog';

// ----------------------------------------------------------------------

type FormState = {
  username: string;
  displayName: string;
  email: string;
  phone: string;
  role: UserRole;
  shopIds: string[];
};

const EMPTY: FormState = {
  username: '',
  displayName: '',
  email: '',
  phone: '',
  role: 'Staff',
  shopIds: [],
};

/** Khớp backend `normalize_username`. */
export const USERNAME_RE = /^[a-z0-9._-]{3,50}$/;

const ROLE_HELP: Record<UserRole, string> = {
  Owner: 'Toàn quyền: mọi quán, quản lý tài khoản, xem nhật ký.',
  Manager: 'Quản lý quán được gán: duyệt nghỉ, nhập / xuất kho (khi có các module này).',
  Staff: 'Bán hàng, chấm công, xem lương của mình ở quán được gán.',
};

type Pending = { kind: 'lock' | 'unlock' | 'reset'; user: UserAdmin };

export function UserListView() {
  const settings = useSettingsContext();
  const { user: me } = useAuthContext();
  const isOwner = me?.role === 'Owner';
  const { enqueueSnackbar } = useSnackbar();
  const { users, isLoading, mutate } = useUsers(isOwner);
  const { shops } = useShops();
  const shopName = (id: string) => shops.find((s) => s.id === id)?.name ?? '?';

  const [editing, setEditing] = useState<UserAdmin | 'new' | null>(null);
  const [form, setForm] = useState<FormState>(EMPTY);
  const [saving, setSaving] = useState(false);
  const [pending, setPending] = useState<Pending | null>(null);
  const [issued, setIssued] = useState<WithTemporaryPassword | null>(null);

  const openForm = (row: UserAdmin | 'new') => {
    setEditing(row);
    setForm(
      row === 'new'
        ? { ...EMPTY, shopIds: shops.length === 1 ? [shops[0].id] : [] }
        : {
            username: row.username,
            displayName: row.displayName,
            email: row.email ?? '',
            phone: row.phone ?? '',
            role: row.role,
            shopIds: row.shopIds,
          }
    );
  };

  const usernameValid = USERNAME_RE.test(form.username.trim().toLowerCase());
  const formValid = !!form.displayName.trim() && (editing !== 'new' || usernameValid);

  const save = async () => {
    if (!editing) return;
    setSaving(true);
    const fields = {
      displayName: form.displayName.trim(),
      email: form.email.trim(),
      phone: form.phone.trim(),
      role: form.role,
      shopIds: form.shopIds,
    };
    try {
      if (editing === 'new') {
        setIssued(await createUser({ ...fields, username: form.username.trim().toLowerCase() }));
      } else {
        await updateUser(editing.id, fields);
        enqueueSnackbar(`Đã lưu ${editing.username}.`);
      }
      setEditing(null);
      mutate();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  const confirmPending = async () => {
    const target = pending;
    setPending(null);
    if (!target) return;
    try {
      if (target.kind === 'reset') {
        setIssued(await resetUserPassword(target.user.id));
      } else {
        await updateUser(target.user.id, { disabled: target.kind === 'lock' });
        enqueueSnackbar(
          target.kind === 'lock'
            ? `Đã khoá ${target.user.username}.`
            : `Đã mở khoá ${target.user.username}.`
        );
      }
      mutate();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    }
  };

  const columns: GridColDef<UserAdmin>[] = [
    // Cột thao tác đứng đầu: khổ hẹp vẫn thấy nút mà không cần cuộn ngang.
    {
      field: 'actions',
      headerName: '',
      width: 136,
      sortable: false,
      renderCell: ({ row }) => {
        const self = row.id === me?.id;
        const locked = !!row.disabledAt;
        return (
          <Stack direction="row">
            <Tooltip title="Sửa">
              <IconButton aria-label={`Sửa ${row.username}`} onClick={() => openForm(row)}>
                <Iconify icon="solar:pen-bold" />
              </IconButton>
            </Tooltip>
            {!self && (
              <Tooltip title="Đặt lại mật khẩu">
                <IconButton
                  aria-label={`Đặt lại mật khẩu ${row.username}`}
                  onClick={() => setPending({ kind: 'reset', user: row })}
                >
                  <Iconify icon="solar:key-bold" />
                </IconButton>
              </Tooltip>
            )}
            {!self && (
              <Tooltip title={locked ? 'Mở khoá' : 'Khoá'}>
                <IconButton
                  aria-label={`${locked ? 'Mở khoá' : 'Khoá'} ${row.username}`}
                  color={locked ? 'default' : 'error'}
                  onClick={() => setPending({ kind: locked ? 'unlock' : 'lock', user: row })}
                >
                  <Iconify
                    icon={locked ? 'solar:lock-keyhole-unlocked-bold' : 'solar:lock-keyhole-bold'}
                  />
                </IconButton>
              </Tooltip>
            )}
          </Stack>
        );
      },
    },
    {
      field: 'username',
      headerName: 'Tài khoản',
      flex: 1,
      minWidth: 200,
      renderCell: ({ row }) => (
        <Stack sx={{ py: 0.5 }}>
          <Typography variant="body2">
            {row.displayName}
            {row.id === me?.id && ' (bạn)'}
          </Typography>
          <Typography variant="caption" sx={{ color: 'text.secondary' }}>
            {row.username}
            {row.phone && ` · ${row.phone}`}
          </Typography>
        </Stack>
      ),
    },
    {
      field: 'role',
      headerName: 'Vai trò',
      width: 110,
      renderCell: ({ row }) => (
        <Label
          color={row.role === 'Owner' ? 'info' : row.role === 'Manager' ? 'secondary' : 'default'}
        >
          {ROLE_LABELS[row.role]}
        </Label>
      ),
    },
    {
      field: 'shopIds',
      headerName: 'Quán',
      width: 180,
      sortable: false,
      renderCell: ({ row }) =>
        row.role === 'Owner' ? (
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Mọi quán
          </Typography>
        ) : (
          <Typography variant="body2">{row.shopIds.map(shopName).join(', ') || '—'}</Typography>
        ),
    },
    {
      field: 'disabledAt',
      headerName: 'Trạng thái',
      width: 150,
      renderCell: ({ row }) =>
        row.disabledAt ? (
          <Label color="error">Đã khoá</Label>
        ) : row.mustChangePassword ? (
          <Label color="warning">Chờ đổi mật khẩu</Label>
        ) : (
          <Label color="success">Hoạt động</Label>
        ),
    },
    {
      field: 'lastLoginAt',
      headerName: 'Đăng nhập cuối',
      width: 150,
      renderCell: ({ row }) => (row.lastLoginAt ? fDateTime(row.lastLoginAt) : 'chưa đăng nhập'),
    },
  ];

  const editingSelf = editing !== 'new' && editing?.id === me?.id;

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Người dùng"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Người dùng' }]}
        action={
          isOwner && (
            <Button
              variant="contained"
              startIcon={<Iconify icon="mingcute:add-line" />}
              onClick={() => openForm('new')}
            >
              Thêm người dùng
            </Button>
          )
        }
        sx={{ mb: { xs: 3, md: 5 } }}
      />

      {!isOwner ? (
        <Alert severity="info">Chỉ Chủ quán quản lý tài khoản.</Alert>
      ) : (
        <>
          <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
            Mỗi nhân viên một tài khoản riêng. Tài khoản không xoá được, chỉ khoá: lịch sử bán hàng,
            chấm công vẫn giữ đúng người làm. Khoá hay đổi vai trò có hiệu lực ngay.
          </Typography>

          <Card>
            <DataGrid
              autoHeight
              rows={users}
              columns={columns}
              loading={isLoading}
              getRowHeight={() => 'auto'}
              disableRowSelectionOnClick
              disableColumnMenu
              hideFooter
              sx={{
                border: 0,
                '& .MuiDataGrid-cell': { py: 1, display: 'flex', alignItems: 'center' },
              }}
            />
          </Card>
        </>
      )}

      <Dialog open={!!editing} onClose={() => setEditing(null)} fullWidth maxWidth="sm">
        <DialogTitle>{editing === 'new' ? 'Thêm người dùng' : 'Sửa người dùng'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2.5} sx={{ pt: 1 }}>
            <TextField
              label="Tên đăng nhập"
              value={form.username}
              disabled={editing !== 'new'}
              onChange={(e) => setForm({ ...form, username: e.target.value })}
              error={editing === 'new' && !!form.username && !usernameValid}
              helperText={
                editing === 'new'
                  ? '3–50 ký tự: chữ thường không dấu, số, dấu chấm, gạch dưới, gạch ngang. Không đổi được sau khi tạo.'
                  : ' '
              }
            />
            <TextField
              label="Họ tên"
              value={form.displayName}
              onChange={(e) => setForm({ ...form, displayName: e.target.value })}
            />
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField
                fullWidth
                label="Số điện thoại (tuỳ chọn)"
                value={form.phone}
                onChange={(e) => setForm({ ...form, phone: e.target.value })}
              />
              <TextField
                fullWidth
                label="Email (tuỳ chọn)"
                value={form.email}
                onChange={(e) => setForm({ ...form, email: e.target.value })}
              />
            </Stack>
            <TextField
              select
              label="Vai trò"
              value={form.role}
              disabled={editingSelf}
              onChange={(e) => setForm({ ...form, role: e.target.value as UserRole })}
              helperText={
                editingSelf ? 'Không tự đổi vai trò của chính mình.' : ROLE_HELP[form.role]
              }
            >
              {(Object.keys(ROLE_LABELS) as UserRole[]).map((r) => (
                <MenuItem key={r} value={r}>
                  {ROLE_LABELS[r]}
                </MenuItem>
              ))}
            </TextField>
            {form.role !== 'Owner' && (
              <TextField
                select
                label="Quán làm việc"
                value={form.shopIds}
                onChange={(e) => {
                  const v = e.target.value as unknown as string[] | string;
                  setForm({ ...form, shopIds: typeof v === 'string' ? v.split(',') : v });
                }}
                slotProps={{
                  select: {
                    multiple: true,
                    renderValue: (selected) => (selected as string[]).map(shopName).join(', '),
                  },
                }}
                helperText="Chỉ thấy và làm việc ở các quán được chọn."
              >
                {shops.map((s) => (
                  <MenuItem key={s.id} value={s.id}>
                    {s.name}
                  </MenuItem>
                ))}
              </TextField>
            )}
            {editing === 'new' && (
              <Alert severity="info">
                Hệ thống sinh mật khẩu tạm, hiện một lần sau khi tạo. Người dùng phải đổi ở lần đăng
                nhập đầu.
              </Alert>
            )}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" variant="outlined" onClick={() => setEditing(null)}>
            Huỷ
          </Button>
          <Button variant="contained" loading={saving} disabled={!formValid} onClick={save}>
            {editing === 'new' ? 'Tạo' : 'Lưu'}
          </Button>
        </DialogActions>
      </Dialog>

      <ConfirmDialog
        open={!!pending}
        onClose={() => setPending(null)}
        cancelText="Huỷ"
        title={
          pending?.kind === 'reset'
            ? `Đặt lại mật khẩu ${pending.user.username}?`
            : pending?.kind === 'lock'
              ? `Khoá ${pending?.user.username}?`
              : `Mở khoá ${pending?.user.username}?`
        }
        content={
          pending?.kind === 'reset'
            ? 'Hệ thống sinh mật khẩu tạm mới; người này bị đăng xuất khỏi mọi phiên và phải đổi mật khẩu khi đăng nhập lại.'
            : pending?.kind === 'lock'
              ? 'Người này bị đăng xuất ngay và không đăng nhập được nữa.'
              : 'Người này đăng nhập lại được bằng mật khẩu cũ.'
        }
        action={
          <Button
            variant="contained"
            color={pending?.kind === 'lock' ? 'error' : 'primary'}
            onClick={confirmPending}
          >
            {pending?.kind === 'reset' ? 'Đặt lại' : pending?.kind === 'lock' ? 'Khoá' : 'Mở khoá'}
          </Button>
        }
      />

      <TemporaryPasswordDialog
        username={issued?.user.username}
        password={issued?.temporaryPassword}
        onClose={() => setIssued(null)}
      />
    </Container>
  );
}
