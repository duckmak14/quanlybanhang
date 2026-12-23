'use client';

import { useMemo, useState, useEffect, useCallback } from 'react';

import axios, { endpoints } from 'src/utils/axios';

import { CONFIG } from 'src/config-global';

import { AuthContext } from './auth-context';
import type { AuthUser, AuthStateType } from '../../types';
import { setSession, STORAGE_KEY, isValidToken } from './utils';

// ----------------------------------------------------------------------
// Người dùng cửa hàng: POST /api/auth/login → { accessToken, user }, GET /api/auth/me khi tải lại trang.
// ----------------------------------------------------------------------

const DEV_USER: AuthUser = {
  id: 'dev',
  username: 'dev',
  displayName: 'Dev User',
  email: null,
  phone: null,
  role: 'Owner',
  mustChangePassword: false,
  tenant: {
    id: 'dev',
    code: 'dev',
    name: 'Cửa hàng thử',
    status: 'trial',
    expiresAt: null,
    timezone: 'Asia/Ho_Chi_Minh',
    dayStartHour: 4,
    lateGraceMinutes: 5,
    earlyCheckinMinutes: 60,
    defaultLeaveDays: 12,
    standardWorkdays: 26,
    overtimeMultiplier: 1,
    latePenaltyAmount: 0,
    absencePenaltyAmount: 0,
  },
  shops: [{ id: 'dev', name: 'Quán chính' }],
};

type Props = {
  children: React.ReactNode;
};

export function AuthProvider({ children }: Props) {
  const [state, setState] = useState<AuthStateType>({ loading: true, user: null });

  const initialize = useCallback(async () => {
    if (CONFIG.auth.skip) {
      setState({ loading: false, user: DEV_USER });
      return;
    }

    try {
      const accessToken = sessionStorage.getItem(STORAGE_KEY);
      if (isValidToken(accessToken)) {
        setSession(accessToken);
        const res = await axios.get<AuthUser>(endpoints.auth.me);
        setState({ loading: false, user: res.data });
        return;
      }
    } catch (error) {
      console.error(error);
    }
    setSession(null);
    setState({ loading: false, user: null });
  }, []);

  useEffect(() => {
    initialize();
  }, [initialize]);

  const login = useCallback(async (tenantCode: string, username: string, password: string) => {
    const res = await axios.post<{ accessToken: string; user: AuthUser }>(endpoints.auth.login, {
      tenantCode,
      username,
      password,
    });
    setSession(res.data.accessToken);
    setState({ loading: false, user: res.data.user });
    return res.data.user;
  }, []);

  const refreshUser = useCallback(async () => {
    const res = await axios.get<AuthUser>(endpoints.auth.me);
    setState({ loading: false, user: res.data });
  }, []);

  const logout = useCallback(async () => {
    setSession(null);
    setState({ loading: false, user: CONFIG.auth.skip ? DEV_USER : null });
  }, []);

  const changePassword = useCallback(async (currentPassword: string, newPassword: string) => {
    const res = await axios.post<{ accessToken: string; user: AuthUser }>(endpoints.auth.password, {
      currentPassword,
      newPassword,
    });
    setSession(res.data.accessToken);
    setState({ loading: false, user: res.data.user });
  }, []);

  const status = state.loading ? 'loading' : state.user ? 'authenticated' : 'unauthenticated';

  const value = useMemo(
    () => ({
      user: state.user,
      method: 'jwt' as const,
      loading: status === 'loading',
      authenticated: status === 'authenticated',
      unauthenticated: status === 'unauthenticated',
      login,
      logout,
      changePassword,
      refreshUser,
    }),
    [state.user, status, login, logout, changePassword, refreshUser]
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}
