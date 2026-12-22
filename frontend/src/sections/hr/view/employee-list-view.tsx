'use client';

import { useMemo, useState } from 'react';

import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Switch from '@mui/material/Switch';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';
import InputAdornment from '@mui/material/InputAdornment';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { useEmployees, errorMessage } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { ROLE_LABELS, type Employee } from 'src/types/api';

import { EmployeeDialog } from '../employee-dialog';

// ----------------------------------------------------------------------

const HIDE_XS = { display: { xs: 'none', md: 'table-cell' } };

/**
 * Danh sách hồ sơ (Q4, Q16): Chủ quán thấy mọi người, Quản lý thấy mình + người cùng quán, Nhân viên chỉ mình
 * (server lọc). Chạm dòng → hồ sơ.
 */
export function EmployeeListView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const isStaff = user?.role === 'Staff';
  const { employees, error, isLoading, mutate } = useEmployees();
  const [query, setQuery] = useState('');
  const [showDisabled, setShowDisabled] = useState(false);
  const [open, setOpen] = useState<Employee | null>(null);

  const shopMap = useMemo(
    () => new Map((user?.shops ?? []).map((s) => [s.id, s.name])),
    [user?.shops]
  );
  const shopNames = (ids: string[]) =>
    ids.length ? ids.map((id) => shopMap.get(id) ?? 'quán khác').join(', ') : 'Mọi quán';

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return employees
      .filter((e) => showDisabled || !e.disabledAt)
      .filter(
        (e) =>
          !q ||
          [e.displayName, e.username, e.jobTitle ?? '', e.phone ?? ''].some((v) =>
            v.toLowerCase().includes(q)
          )
      )
      .sort((a, b) => a.displayName.localeCompare(b.displayName, 'vi'));
  }, [employees, query, showDisabled]);

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Nhân viên"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Nhân sự' },
          { name: 'Nhân viên' },
        ]}
        sx={{ mb: { xs: 3, md: 5 } }}
      />

      <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
        {isOwner &&
          'Thêm / khoá tài khoản, đổi vai trò và quán ở màn Người dùng. Số CCCD, tài khoản ngân hàng chỉ Chủ quán thấy.'}
        {user?.role === 'Manager' && 'Bạn xem hồ sơ người cùng quán (không gồm CCCD, ngân hàng).'}
        {isStaff && 'Hồ sơ của bạn. Bạn tự sửa số điện thoại, địa chỉ, liên hệ khẩn cấp.'}
      </Typography>

      {error && (
        <Alert severity="error" sx={{ mb: 2 }}>
          {errorMessage(error)}
        </Alert>
      )}

      {!isStaff && (
        <Stack
          direction={{ xs: 'column', sm: 'row' }}
          spacing={2}
          sx={{ mb: 2, alignItems: { sm: 'center' } }}
        >
          <TextField
            size="small"
            placeholder="Tìm tên, chức danh, SĐT…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            slotProps={{
              input: {
                startAdornment: (
                  <InputAdornment position="start">
                    <Iconify icon="eva:search-fill" />
                  </InputAdornment>
                ),
              },
            }}
            sx={{ minWidth: { sm: 280 } }}
          />
          <FormControlLabel
            control={
              <Switch checked={showDisabled} onChange={(e) => setShowDisabled(e.target.checked)} />
            }
            label="Hiện người đã khoá"
          />
        </Stack>
      )}

      <Card>
        <TableContainer>
          <Table>
            <TableHead>
              <TableRow>
                <TableCell>Họ tên</TableCell>
                <TableCell>Vai trò</TableCell>
                <TableCell sx={HIDE_XS}>Điện thoại</TableCell>
                <TableCell sx={HIDE_XS}>Quán</TableCell>
                <TableCell sx={HIDE_XS}>Vào làm</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {visible.map((e) => (
                <TableRow
                  key={e.userId}
                  hover
                  onClick={() => setOpen(e)}
                  sx={{ cursor: 'pointer', '& td': { py: 1.5 } }}
                >
                  <TableCell>
                    <Typography variant="subtitle2">
                      {e.displayName}
                      {e.userId === user?.id && ' (bạn)'}
                    </Typography>
                    <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                      {e.jobTitle ?? `@${e.username}`}
                    </Typography>
                  </TableCell>
                  <TableCell>
                    {e.disabledAt ? (
                      <Label color="error">Đã khoá</Label>
                    ) : (
                      <Label color={e.role === 'Staff' ? 'default' : 'info'}>
                        {ROLE_LABELS[e.role]}
                      </Label>
                    )}
                  </TableCell>
                  <TableCell sx={HIDE_XS}>{e.phone ?? '—'}</TableCell>
                  <TableCell sx={HIDE_XS}>{shopNames(e.shopIds)}</TableCell>
                  <TableCell sx={HIDE_XS}>
                    {e.hiredOn ? e.hiredOn.split('-').reverse().join('/') : '—'}
                  </TableCell>
                </TableRow>
              ))}
              {!isLoading && !visible.length && (
                <TableRow>
                  <TableCell colSpan={5}>
                    <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                      Không có ai.
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
      </Card>

      {open && (
        <EmployeeDialog
          employee={open}
          shopNames={shopNames}
          onClose={() => setOpen(null)}
          onSaved={() => mutate()}
        />
      )}
    </Container>
  );
}
