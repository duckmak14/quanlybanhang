'use client';

import { useState } from 'react';

import Card from '@mui/material/Card';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import CardHeader from '@mui/material/CardHeader';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import CardContent from '@mui/material/CardContent';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import TableContainer from '@mui/material/TableContainer';
import FormControlLabel from '@mui/material/FormControlLabel';

import { useAuthContext } from 'src/auth/hooks';
import { useStations, saveStation, errorMessage, updateTenantSettings } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import type { Station } from 'src/types/api';

import { formatDays, parseMinutes, parseLeaveDays } from '../hr/utils';

// ----------------------------------------------------------------------
// Cài đặt chung của cửa hàng (Chủ quán): mốc đổi ngày làm việc, trạm chế biến.

const HOURS = Array.from({ length: 13 }, (_, h) => h);

export function StoreSettings() {
  return (
    <Stack spacing={3}>
      <DayStartCard />
      <HrSettingsCard />
      <StationsCard />
    </Stack>
  );
}

function DayStartCard() {
  const { user, refreshUser } = useAuthContext();
  const { enqueueSnackbar } = useSnackbar();
  const current = user?.tenant.dayStartHour ?? 4;
  const [hour, setHour] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const value = hour ?? current;

  const save = async () => {
    setSaving(true);
    try {
      await updateTenantSettings({ dayStartHour: value });
      await refreshUser();
      setHour(null);
      enqueueSnackbar('Đã lưu mốc đổi ngày.');
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Card>
      <CardHeader title="Ngày làm việc" />
      <CardContent>
        <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
          Đơn và &quot;hết món hôm nay&quot; tính theo ngày làm việc. Trước mốc này vẫn tính là ngày
          hôm trước (ví dụ mốc 4:00: đơn lúc 1 giờ sáng thuộc ngày hôm trước).
        </Typography>
        <Stack
          direction={{ xs: 'column', sm: 'row' }}
          spacing={2}
          sx={{ alignItems: { sm: 'center' } }}
        >
          <TextField
            select
            label="Mốc đổi ngày"
            value={value}
            onChange={(e) => setHour(Number(e.target.value))}
            sx={{ minWidth: 200 }}
          >
            {HOURS.map((h) => (
              <MenuItem key={h} value={h}>
                {`${h}:00`}
              </MenuItem>
            ))}
          </TextField>
          <Button variant="contained" loading={saving} disabled={value === current} onClick={save}>
            Lưu
          </Button>
        </Stack>
      </CardContent>
    </Card>
  );
}

/** Nhân sự (Q10, Q28): du di muộn / sớm, chấm vào sớm tối đa, phép năm mặc định. */
function HrSettingsCard() {
  const { user, refreshUser } = useAuthContext();
  const { enqueueSnackbar } = useSnackbar();
  const tenant = user?.tenant;
  const initial = {
    lateGraceMinutes: String(tenant?.lateGraceMinutes ?? 5),
    earlyCheckinMinutes: String(tenant?.earlyCheckinMinutes ?? 60),
    defaultLeaveDays: formatDays(tenant?.defaultLeaveDays ?? 12),
  };
  const [form, setForm] = useState<typeof initial | null>(null);
  const [saving, setSaving] = useState(false);
  const value = form ?? initial;

  const grace = parseMinutes(value.lateGraceMinutes, 0, 60);
  const early = parseMinutes(value.earlyCheckinMinutes, 0, 240);
  const leave = parseLeaveDays(value.defaultLeaveDays, 60);
  const valid = grace !== null && early !== null && leave !== null;
  const dirty =
    grace !== tenant?.lateGraceMinutes ||
    early !== tenant?.earlyCheckinMinutes ||
    leave !== tenant?.defaultLeaveDays;

  const set = (key: keyof typeof initial) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setForm({ ...value, [key]: e.target.value });

  const save = async () => {
    if (!valid) return;
    setSaving(true);
    try {
      await updateTenantSettings({
        lateGraceMinutes: grace,
        earlyCheckinMinutes: early,
        defaultLeaveDays: leave,
      });
      await refreshUser();
      setForm(null);
      enqueueSnackbar('Đã lưu cài đặt nhân sự.');
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Card>
      <CardHeader title="Nhân sự" />
      <CardContent>
        <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
          Muộn / về sớm trong khoảng du di thì không tính. Nhân viên chấm vào được sớm nhất trước
          giờ ca theo số phút dưới đây. Phép năm mặc định áp cho người chưa có số riêng (sửa từng
          người ở màn Nhân viên). IP của quán (đánh dấu chấm công &quot;ngoài quán&quot;): sửa ở
          từng quán phía trên.
        </Typography>
        <Stack
          direction={{ xs: 'column', sm: 'row' }}
          spacing={2}
          sx={{ alignItems: { sm: 'flex-start' } }}
        >
          <TextField
            label="Du di muộn / sớm (phút)"
            value={value.lateGraceMinutes}
            onChange={set('lateGraceMinutes')}
            error={grace === null}
            helperText="0–60"
            slotProps={{ htmlInput: { inputMode: 'numeric' } }}
          />
          <TextField
            label="Chấm vào sớm tối đa (phút)"
            value={value.earlyCheckinMinutes}
            onChange={set('earlyCheckinMinutes')}
            error={early === null}
            helperText="0–240"
            slotProps={{ htmlInput: { inputMode: 'numeric' } }}
          />
          <TextField
            label="Phép năm mặc định (ngày)"
            value={value.defaultLeaveDays}
            onChange={set('defaultLeaveDays')}
            error={leave === null}
            helperText="0–60, bước 0,5"
            slotProps={{ htmlInput: { inputMode: 'decimal' } }}
          />
          <Button
            variant="contained"
            loading={saving}
            disabled={!valid || !dirty}
            onClick={save}
            sx={{ mt: { sm: 1 } }}
          >
            Lưu
          </Button>
        </Stack>
      </CardContent>
    </Card>
  );
}

function StationsCard() {
  const { enqueueSnackbar } = useSnackbar();
  const { stations, isLoading, mutate } = useStations();
  const [editing, setEditing] = useState<Station | 'new' | null>(null);
  const [name, setName] = useState('');
  const [active, setActive] = useState(true);
  const [saving, setSaving] = useState(false);

  const open = (s: Station | 'new') => {
    setEditing(s);
    setName(s === 'new' ? '' : s.name);
    setActive(s === 'new' ? true : s.active);
  };

  const save = async () => {
    if (!editing) return;
    setSaving(true);
    try {
      await saveStation(editing === 'new' ? null : editing.id, { name: name.trim(), active });
      enqueueSnackbar(`Đã lưu ${name.trim()}.`);
      setEditing(null);
      mutate();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Card>
      <CardHeader
        title="Trạm chế biến"
        action={
          <Button
            variant="contained"
            startIcon={<Iconify icon="mingcute:add-line" />}
            onClick={() => open('new')}
          >
            Thêm trạm
          </Button>
        }
      />
      <CardContent>
        <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
          Món được báo tới màn Bếp / Bar của trạm gán cho danh mục (màn Thực đơn › Danh mục). Trạm
          dùng chung cho mọi quán.
        </Typography>
        <TableContainer>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell>Trạm</TableCell>
                <TableCell>Trạng thái</TableCell>
                <TableCell width={56} />
              </TableRow>
            </TableHead>
            <TableBody>
              {stations.map((s) => (
                <TableRow key={s.id} hover>
                  <TableCell>{s.name}</TableCell>
                  <TableCell>
                    {s.active ? <Label color="success">Đang dùng</Label> : <Label>Đã ngừng</Label>}
                  </TableCell>
                  <TableCell>
                    <Tooltip title="Sửa">
                      <IconButton aria-label={`Sửa ${s.name}`} onClick={() => open(s)}>
                        <Iconify icon="solar:pen-bold" />
                      </IconButton>
                    </Tooltip>
                  </TableCell>
                </TableRow>
              ))}
              {!isLoading && !stations.length && (
                <TableRow>
                  <TableCell colSpan={3}>
                    <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                      Chưa có trạm.
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
      </CardContent>

      <Dialog open={!!editing} onClose={() => setEditing(null)} fullWidth maxWidth="xs">
        <DialogTitle>{editing === 'new' ? 'Thêm trạm' : 'Sửa trạm'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField label="Tên trạm" value={name} onChange={(e) => setName(e.target.value)} />
            <FormControlLabel
              control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
              label="Đang dùng"
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" variant="outlined" onClick={() => setEditing(null)}>
            Huỷ
          </Button>
          <Button variant="contained" loading={saving} disabled={!name.trim()} onClick={save}>
            Lưu
          </Button>
        </DialogActions>
      </Dialog>
    </Card>
  );
}
