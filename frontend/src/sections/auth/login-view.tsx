'use client';

import { z } from 'zod';
import { useForm } from 'react-hook-form';
import { useState, useEffect } from 'react';
import { zodResolver } from '@hookform/resolvers/zod';

import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import InputAdornment from '@mui/material/InputAdornment';

import { useBoolean } from 'src/hooks/use-boolean';

import { LOGOUT_REASON_KEY } from 'src/utils/axios';

import { GuestGuard } from 'src/auth/guard';
import { useAuthContext } from 'src/auth/hooks';
import AuthClassicLayout from 'src/layouts/auth/classic';

import Iconify from 'src/components/iconify';
import FormProvider, { RHFTextField } from 'src/components/hook-form';

// ----------------------------------------------------------------------

/** Máy tại quầy nhớ mã cửa hàng lần trước để nhân viên chỉ gõ tên đăng nhập. */
const LAST_TENANT_KEY = 'lastTenantCode';

export const LoginSchema = z.object({
  tenantCode: z.string().trim().min(1, 'Nhập mã cửa hàng'),
  username: z.string().trim().min(1, 'Nhập tên đăng nhập'),
  password: z.string().min(1, 'Nhập mật khẩu'),
});

type LoginValues = z.infer<typeof LoginSchema>;

export function LoginView() {
  const { login } = useAuthContext();
  const password = useBoolean();
  const [errorMsg, setErrorMsg] = useState('');

  const methods = useForm<LoginValues>({
    resolver: zodResolver(LoginSchema),
    defaultValues: { tenantCode: '', username: '', password: '' },
  });

  const {
    setValue,
    handleSubmit,
    formState: { isSubmitting },
  } = methods;

  useEffect(() => {
    const last = localStorage.getItem(LAST_TENANT_KEY);
    if (last) setValue('tenantCode', last);
    // Bị đẩy ra giữa phiên (hết hạn, bị khoá, cửa hàng tạm khoá): hiện lý do một lần.
    const reason = sessionStorage.getItem(LOGOUT_REASON_KEY);
    if (reason) {
      setErrorMsg(reason);
      sessionStorage.removeItem(LOGOUT_REASON_KEY);
    }
  }, [setValue]);

  const onSubmit = handleSubmit(async (data) => {
    try {
      setErrorMsg('');
      await login(data.tenantCode.toLowerCase(), data.username.toLowerCase(), data.password);
      localStorage.setItem(LAST_TENANT_KEY, data.tenantCode.toLowerCase());
      // GuestGuard chuyển sang trang returnTo / Tổng quan khi đã đăng nhập.
    } catch (error: any) {
      setErrorMsg(typeof error === 'string' ? error : error?.message || 'Đăng nhập thất bại');
    }
  });

  return (
    <GuestGuard>
      <AuthClassicLayout title="Bán hàng, kho và nhân sự cho quán của bạn">
        <Stack spacing={2} sx={{ mb: 5 }}>
          <Typography variant="h4">Đăng nhập</Typography>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Mã cửa hàng do nhà cung cấp phần mềm cấp khi đăng ký.
          </Typography>
        </Stack>

        <FormProvider methods={methods} onSubmit={onSubmit}>
          <Stack spacing={2.5}>
            {!!errorMsg && <Alert severity="error">{errorMsg}</Alert>}

            <RHFTextField name="tenantCode" label="Mã cửa hàng" autoComplete="organization" />
            <RHFTextField name="username" label="Tên đăng nhập" autoComplete="username" />

            <RHFTextField
              name="password"
              label="Mật khẩu"
              autoComplete="current-password"
              type={password.value ? 'text' : 'password'}
              slotProps={{
                input: {
                  endAdornment: (
                    <InputAdornment position="end">
                      <IconButton
                        onClick={password.onToggle}
                        edge="end"
                        aria-label="Hiện / ẩn mật khẩu"
                      >
                        <Iconify
                          icon={password.value ? 'solar:eye-bold' : 'solar:eye-closed-bold'}
                        />
                      </IconButton>
                    </InputAdornment>
                  ),
                },
              }}
            />

            <Button
              fullWidth
              color="inherit"
              size="large"
              type="submit"
              variant="contained"
              loading={isSubmitting}
            >
              Đăng nhập
            </Button>
          </Stack>
        </FormProvider>
      </AuthClassicLayout>
    </GuestGuard>
  );
}
