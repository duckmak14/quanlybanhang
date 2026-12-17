'use client';

import Card from '@mui/material/Card';
import Stack from '@mui/material/Stack';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';

import { fDate } from 'src/utils/format-time';

import { useAuthContext } from 'src/auth/hooks';

import Label from 'src/components/label';
import { useSettingsContext } from 'src/components/settings';

import { ROLE_LABELS, TENANT_STATUS_LABELS } from 'src/types/api';

// ----------------------------------------------------------------------
// Trang chờ: các module bán hàng / kho / nhân sự sẽ hiện ở đây.

export function OverviewView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  if (!user) return null;

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <Typography variant="h4" sx={{ mb: { xs: 3, md: 5 } }}>
        Xin chào, {user.displayName}
      </Typography>

      <Card sx={{ p: 3 }}>
        <Stack spacing={1.5}>
          <Stack direction="row" spacing={1} sx={{ alignItems: 'center', flexWrap: 'wrap' }}>
            <Typography variant="h6">{user.tenant.name}</Typography>
            <Label color={user.tenant.status === 'trial' ? 'warning' : 'success'}>
              {TENANT_STATUS_LABELS[user.tenant.status]}
            </Label>
          </Stack>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Mã cửa hàng: <b>{user.tenant.code}</b> · Vai trò: {ROLE_LABELS[user.role]}
            {user.tenant.expiresAt && ` · Hạn dùng: ${fDate(user.tenant.expiresAt)}`}
          </Typography>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Quán làm việc:{' '}
            {user.shops.length
              ? user.shops.map((s) => s.name).join(', ')
              : 'chưa được gán quán nào'}
          </Typography>
        </Stack>
      </Card>
    </Container>
  );
}
