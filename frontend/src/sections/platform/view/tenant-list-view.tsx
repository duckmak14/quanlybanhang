'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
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

import { fDate, fDateTime } from 'src/utils/format-time';

import { errorMessage } from 'src/api/tenant';
import { PlatformGuard, usePlatformAuth } from 'src/auth/context/platform';
import {
  useTenants,
  createTenant,
  updateTenant,
  useTenantUsers,
  resetTenantUserPassword,
} from 'src/api/platform';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import { USERNAME_RE } from 'src/sections/user/view/user-list-view';
import { ChangePasswordForm } from 'src/sections/auth/change-password-form';
import { TemporaryPasswordDialog } from 'src/sections/user/temporary-password-dialog';

import {
  ROLE_LABELS,
  type TenantUser,
  type TenantAdmin,
  type TenantStatus,
  TENANT_STATUS_LABELS,
} from 'src/types/api';

// ----------------------------------------------------------------------

/** Khớp backend `normalize_tenant_code`. */
const CODE_RE = /^[a-z0-9](?:[a-z0-9-]{1,28}[a-z0-9])$/;

/** "2027-01-31" (ngày, giờ máy) → ISO cuối ngày đó; rỗng → null (không hết hạn). */
function dayToExpiry(day: string) {
  if (!day) return null;
  const d = new Date(`${day}T23:59:59`);
  return d.toISOString();
}

function expiryToDay(iso: string | null) {
  if (!iso) return '';
  const d = new Date(iso);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

type CreateForm = {
  code: string;
  name: string;
  shopName: string;
  ownerUsername: string;
  ownerDisplayName: string;
  ownerPhone: string;
  status: TenantStatus;
  expiresDay: string;
};

const EMPTY: CreateForm = {
  code: '',
  name: '',
  shopName: '',
  ownerUsername: '',
  ownerDisplayName: '',
  ownerPhone: '',
  status: 'trial',
  expiresDay: '',
};

type Issued = { username: string; password: string; note?: string };

export function TenantListView() {
  return (
    <PlatformGuard>
      <TenantList />
    </PlatformGuard>
  );
}

function TenantList() {
  const { user, logout, changePassword } = usePlatformAuth();
  const { enqueueSnackbar } = useSnackbar();
  const { tenants, isLoading, mutate } = useTenants();

  const [creating, setCreating] = useState(false);
  const [form, setForm] = useState<CreateForm>(EMPTY);
  const [editing, setEditing] = useState<TenantAdmin | null>(null);
  const [edit, setEdit] = useState({
    name: '',
    status: 'trial' as TenantStatus,
    expiresDay: '',
    plan: '',
  });
  const [support, setSupport] = useState<TenantAdmin | null>(null);
  const [saving, setSaving] = useState(false);
  const [issued, setIssued] = useState<Issued | null>(null);
  const [passwordOpen, setPasswordOpen] = useState(false);

  const code = form.code.trim().toLowerCase();
  const createValid =
    CODE_RE.test(code) &&
    !!form.name.trim() &&
    USERNAME_RE.test(form.ownerUsername.trim().toLowerCase()) &&
    !!form.ownerDisplayName.trim();

  const create = async () => {
    setSaving(true);
    try {
      const res = await createTenant({
        code,
        name: form.name.trim(),
        shopName: form.shopName.trim(),
        ownerUsername: form.ownerUsername.trim().toLowerCase(),
        ownerDisplayName: form.ownerDisplayName.trim(),
        ownerPhone: form.ownerPhone.trim(),
        status: form.status,
        expiresAt: dayToExpiry(form.expiresDay),
      });
      setCreating(false);
      setIssued({
        username: res.ownerUsername,
        password: res.temporaryPassword,
        note: `Gửi kèm mã cửa hàng: ${res.tenant.code}.`,
      });
      mutate();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  const openEdit = (row: TenantAdmin) => {
    setEditing(row);
    setEdit({
      name: row.name,
      status: row.status,
      expiresDay: expiryToDay(row.expiresAt),
      plan: row.plan,
    });
  };

  const saveEdit = async () => {
    if (!editing) return;
    setSaving(true);
    try {
      await updateTenant(editing.id, {
        name: edit.name.trim(),
        status: edit.status,
        plan: edit.plan.trim(),
        expiresAt: dayToExpiry(edit.expiresDay),
      });
      enqueueSnackbar(`Đã lưu ${editing.code}.`);
      setEditing(null);
      mutate();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  const columns: GridColDef<TenantAdmin>[] = [
    {
      field: 'actions',
      headerName: '',
      width: 96,
      sortable: false,
      renderCell: ({ row }) => (
        <Stack direction="row">
          <Tooltip title="Sửa / gia hạn / khoá">
            <IconButton aria-label={`Sửa ${row.code}`} onClick={() => openEdit(row)}>
              <Iconify icon="solar:pen-bold" />
            </IconButton>
          </Tooltip>
          <Tooltip title="Hỗ trợ tài khoản">
            <IconButton aria-label={`Hỗ trợ ${row.code}`} onClick={() => setSupport(row)}>
              <Iconify icon="solar:user-id-bold" />
            </IconButton>
          </Tooltip>
        </Stack>
      ),
    },
    {
      field: 'code',
      headerName: 'Cửa hàng',
      flex: 1,
      minWidth: 200,
      renderCell: ({ row }) => (
        <Stack sx={{ py: 0.5 }}>
          <Typography variant="body2">{row.name}</Typography>
          <Typography variant="caption" sx={{ color: 'text.secondary' }}>
            {row.code}
          </Typography>
        </Stack>
      ),
    },
    {
      field: 'status',
      headerName: 'Trạng thái',
      width: 150,
      renderCell: ({ row }) => (
        <Stack spacing={0.5} sx={{ alignItems: 'flex-start' }}>
          <Label
            color={
              row.status === 'suspended' ? 'error' : row.status === 'trial' ? 'warning' : 'success'
            }
          >
            {TENANT_STATUS_LABELS[row.status]}
          </Label>
          {row.status !== 'suspended' && !row.active && <Label color="error">Hết hạn</Label>}
        </Stack>
      ),
    },
    { field: 'plan', headerName: 'Gói', width: 100 },
    {
      field: 'expiresAt',
      headerName: 'Hạn dùng',
      width: 120,
      renderCell: ({ row }) => (row.expiresAt ? fDate(row.expiresAt) : 'không hạn'),
    },
    {
      field: 'createdAt',
      headerName: 'Tạo ngày',
      width: 120,
      renderCell: ({ row }) => fDate(row.createdAt),
    },
  ];

  return (
    <Container maxWidth="xl" sx={{ py: { xs: 3, md: 5 } }}>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={2}
        sx={{ mb: { xs: 3, md: 5 }, justifyContent: 'space-between', alignItems: { sm: 'center' } }}
      >
        <Box>
          <Typography variant="h4">Cửa hàng thuê dịch vụ</Typography>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Đăng nhập: {user?.username}
          </Typography>
        </Box>
        <Stack direction="row" spacing={1}>
          <Button
            variant="contained"
            startIcon={<Iconify icon="mingcute:add-line" />}
            onClick={() => {
              setForm(EMPTY);
              setCreating(true);
            }}
          >
            Tạo cửa hàng
          </Button>
          <Button color="inherit" variant="outlined" onClick={() => setPasswordOpen(true)}>
            Đổi mật khẩu
          </Button>
          <Button color="error" onClick={logout}>
            Đăng xuất
          </Button>
        </Stack>
      </Stack>

      <Card>
        <DataGrid
          autoHeight
          rows={tenants}
          columns={columns}
          loading={isLoading}
          getRowHeight={() => 'auto'}
          disableRowSelectionOnClick
          disableColumnMenu
          sx={{
            border: 0,
            '& .MuiDataGrid-cell': { py: 1, display: 'flex', alignItems: 'center' },
          }}
        />
      </Card>

      <Dialog open={creating} onClose={() => setCreating(false)} fullWidth maxWidth="sm">
        <DialogTitle>Tạo cửa hàng</DialogTitle>
        <DialogContent>
          <Stack spacing={2.5} sx={{ pt: 1 }}>
            <TextField
              label="Mã cửa hàng"
              value={form.code}
              onChange={(e) => setForm({ ...form, code: e.target.value })}
              error={!!form.code && !CODE_RE.test(code)}
              helperText="Nhân viên gõ khi đăng nhập; sau này là tên miền con. 3–30 ký tự: chữ thường không dấu, số, gạch ngang."
            />
            <TextField
              label="Tên cửa hàng"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
            />
            <TextField
              label="Tên quán đầu tiên (tuỳ chọn)"
              value={form.shopName}
              onChange={(e) => setForm({ ...form, shopName: e.target.value })}
              helperText="Bỏ trống: trùng tên cửa hàng."
            />
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField
                fullWidth
                label="Tên đăng nhập Chủ quán"
                value={form.ownerUsername}
                onChange={(e) => setForm({ ...form, ownerUsername: e.target.value })}
                error={
                  !!form.ownerUsername && !USERNAME_RE.test(form.ownerUsername.trim().toLowerCase())
                }
              />
              <TextField
                fullWidth
                label="Họ tên Chủ quán"
                value={form.ownerDisplayName}
                onChange={(e) => setForm({ ...form, ownerDisplayName: e.target.value })}
              />
            </Stack>
            <TextField
              label="Điện thoại Chủ quán (tuỳ chọn)"
              value={form.ownerPhone}
              onChange={(e) => setForm({ ...form, ownerPhone: e.target.value })}
            />
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField
                select
                fullWidth
                label="Trạng thái"
                value={form.status}
                onChange={(e) => setForm({ ...form, status: e.target.value as TenantStatus })}
              >
                {(['trial', 'active'] as TenantStatus[]).map((s) => (
                  <MenuItem key={s} value={s}>
                    {TENANT_STATUS_LABELS[s]}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                fullWidth
                type="date"
                label="Hạn dùng (tuỳ chọn)"
                value={form.expiresDay}
                onChange={(e) => setForm({ ...form, expiresDay: e.target.value })}
                slotProps={{ inputLabel: { shrink: true } }}
              />
            </Stack>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" variant="outlined" onClick={() => setCreating(false)}>
            Huỷ
          </Button>
          <Button variant="contained" loading={saving} disabled={!createValid} onClick={create}>
            Tạo
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog open={!!editing} onClose={() => setEditing(null)} fullWidth maxWidth="sm">
        <DialogTitle>Sửa cửa hàng {editing?.code}</DialogTitle>
        <DialogContent>
          <Stack spacing={2.5} sx={{ pt: 1 }}>
            <TextField
              label="Tên cửa hàng"
              value={edit.name}
              onChange={(e) => setEdit({ ...edit, name: e.target.value })}
            />
            <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
              <TextField
                select
                fullWidth
                label="Trạng thái"
                value={edit.status}
                onChange={(e) => setEdit({ ...edit, status: e.target.value as TenantStatus })}
                helperText={
                  edit.status === 'suspended'
                    ? 'Mọi người dùng bị đăng xuất; dữ liệu giữ nguyên.'
                    : ' '
                }
              >
                {(Object.keys(TENANT_STATUS_LABELS) as TenantStatus[]).map((s) => (
                  <MenuItem key={s} value={s}>
                    {TENANT_STATUS_LABELS[s]}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                fullWidth
                label="Gói"
                value={edit.plan}
                onChange={(e) => setEdit({ ...edit, plan: e.target.value })}
              />
            </Stack>
            <TextField
              type="date"
              label="Hạn dùng"
              value={edit.expiresDay}
              onChange={(e) => setEdit({ ...edit, expiresDay: e.target.value })}
              helperText="Bỏ trống: không hết hạn. Hết hạn thì không đăng nhập được, dữ liệu giữ nguyên."
              slotProps={{ inputLabel: { shrink: true } }}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" variant="outlined" onClick={() => setEditing(null)}>
            Huỷ
          </Button>
          <Button
            variant="contained"
            loading={saving}
            disabled={!edit.name.trim() || !edit.plan.trim()}
            onClick={saveEdit}
          >
            Lưu
          </Button>
        </DialogActions>
      </Dialog>

      <SupportDialog tenant={support} onClose={() => setSupport(null)} onIssued={setIssued} />

      <Dialog open={passwordOpen} onClose={() => setPasswordOpen(false)} fullWidth maxWidth="xs">
        <DialogTitle>Đổi mật khẩu</DialogTitle>
        <DialogContent>
          {passwordOpen && (
            <ChangePasswordForm
              changePassword={changePassword}
              onCancel={() => setPasswordOpen(false)}
              onDone={() => {
                setPasswordOpen(false);
                enqueueSnackbar('Đã đổi mật khẩu.');
              }}
            />
          )}
        </DialogContent>
      </Dialog>

      <TemporaryPasswordDialog
        username={issued?.username}
        password={issued?.password}
        note={issued?.note}
        onClose={() => setIssued(null)}
      />
    </Container>
  );
}

// ----------------------------------------------------------------------

type SupportProps = {
  tenant: TenantAdmin | null;
  onClose: () => void;
  onIssued: (issued: Issued) => void;
};

/** Hỗ trợ: đặt lại mật khẩu cho một tài khoản của cửa hàng. Bắt buộc lý do; Chủ quán thấy trong nhật ký. */
function SupportDialog({ tenant, onClose, onIssued }: SupportProps) {
  const { enqueueSnackbar } = useSnackbar();
  const { users, isLoading } = useTenantUsers(tenant?.id ?? null);
  const [target, setTarget] = useState<TenantUser | null>(null);
  const [reason, setReason] = useState('');
  const [saving, setSaving] = useState(false);

  const close = () => {
    setTarget(null);
    setReason('');
    onClose();
  };

  const reset = async () => {
    if (!tenant || !target) return;
    setSaving(true);
    try {
      const res = await resetTenantUserPassword(tenant.id, target.id, reason.trim());
      onIssued({
        username: res.user.username,
        password: res.temporaryPassword,
        note: `Mã cửa hàng: ${tenant.code}.`,
      });
      close();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={!!tenant} onClose={close} fullWidth maxWidth="sm">
      <DialogTitle>Hỗ trợ tài khoản · {tenant?.code}</DialogTitle>
      <DialogContent>
        <Alert severity="info" sx={{ mb: 2 }}>
          Mọi lần xem và đặt lại mật khẩu ở đây đều ghi vào nhật ký của cửa hàng, Chủ quán xem được.
        </Alert>
        {isLoading ? (
          <Typography variant="body2">Đang tải…</Typography>
        ) : (
          <TextField
            select
            fullWidth
            label="Tài khoản"
            value={target?.id ?? ''}
            onChange={(e) => setTarget(users.find((u) => u.id === e.target.value) ?? null)}
            sx={{ mb: 2 }}
          >
            {users.map((u) => (
              <MenuItem key={u.id} value={u.id}>
                {u.displayName} ({u.username}) · {ROLE_LABELS[u.role]}
                {u.disabledAt && ' · đã khoá'}
                {u.lastLoginAt && ` · đăng nhập ${fDateTime(u.lastLoginAt)}`}
              </MenuItem>
            ))}
          </TextField>
        )}
        <TextField
          fullWidth
          multiline
          minRows={2}
          label="Lý do (bắt buộc)"
          value={reason}
          onChange={(e) => setReason(e.target.value)}
          helperText="Ví dụ: Chủ quán gọi điện báo quên mật khẩu, đã xác minh qua số điện thoại đăng ký."
        />
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={close}>
          Đóng
        </Button>
        <Button
          variant="contained"
          loading={saving}
          disabled={!target || !reason.trim()}
          onClick={reset}
        >
          Đặt lại mật khẩu
        </Button>
      </DialogActions>
    </Dialog>
  );
}
