'use client';

import { useState, useEffect } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';

import { paths } from 'src/routes/paths';
import { useRouter } from 'src/routes/hooks';

import { LOGOUT_REASON_KEY } from 'src/utils/axios';

import { errorMessage } from 'src/api/tenant';
import { usePlatformAuth } from 'src/auth/context/platform';

import { SplashScreen } from 'src/components/loading-screen';

// ----------------------------------------------------------------------

export function PlatformLoginView() {
  const router = useRouter();
  const { user, loading, login } = usePlatformAuth();
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState('');
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!loading && user) router.replace(paths.platform.root);
  }, [loading, user, router]);

  useEffect(() => {
    const reason = sessionStorage.getItem(LOGOUT_REASON_KEY);
    if (reason) {
      setError(reason);
      sessionStorage.removeItem(LOGOUT_REASON_KEY);
    }
  }, []);

  if (loading || user) return <SplashScreen />;

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setSubmitting(true);
    setError('');
    try {
      await login(username.trim().toLowerCase(), password);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Box
      sx={{
        minHeight: '100vh',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        p: 2,
      }}
    >
      <Card sx={{ p: { xs: 2.5, md: 4 }, width: 1, maxWidth: 420 }}>
        <Typography variant="h5" sx={{ mb: 1 }}>
          Quản trị nền tảng
        </Typography>
        <Typography variant="body2" sx={{ color: 'text.secondary', mb: 3 }}>
          Dành cho nhà cung cấp phần mềm: tạo và quản lý cửa hàng thuê dịch vụ.
        </Typography>
        <form onSubmit={submit}>
          <Stack spacing={2.5}>
            {error && <Alert severity="error">{error}</Alert>}
            <TextField
              label="Tên đăng nhập"
              autoComplete="username"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
            />
            <TextField
              type="password"
              label="Mật khẩu"
              autoComplete="current-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
            />
            <Button
              type="submit"
              size="large"
              variant="contained"
              color="inherit"
              loading={submitting}
              disabled={!username.trim() || !password}
            >
              Đăng nhập
            </Button>
          </Stack>
        </form>
      </Card>
    </Box>
  );
}
