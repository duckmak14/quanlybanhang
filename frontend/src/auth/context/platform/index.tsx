'use client';

import { useMemo, useState, useEffect, useContext, useCallback, createContext } from 'react';

import { paths } from 'src/routes/paths';
import { useRouter } from 'src/routes/hooks';

import { endpoints, platformAxios, PLATFORM_TOKEN_KEY } from 'src/utils/axios';

import { SplashScreen } from 'src/components/loading-screen';

import type { PlatformMe } from 'src/types/api';

import { isValidToken, setSessionFor } from '../jwt/utils';

// ----------------------------------------------------------------------
// Phiên của trang quản trị nền tảng: token riêng (`platformToken`), không dính phiên người dùng cửa hàng.
// ----------------------------------------------------------------------

type PlatformAuth = {
  user: PlatformMe | null;
  loading: boolean;
  login: (username: string, password: string) => Promise<PlatformMe>;
  logout: () => void;
  changePassword: (currentPassword: string, newPassword: string) => Promise<void>;
};

const PlatformAuthContext = createContext({} as PlatformAuth);

const setSession = (token: string | null) =>
  setSessionFor(platformAxios, PLATFORM_TOKEN_KEY, token);

type TokenResponse = { accessToken: string; user: PlatformMe };

export function PlatformAuthProvider({ children }: { children: React.ReactNode }) {
  const [user, setUser] = useState<PlatformMe | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    (async () => {
      try {
        const token = sessionStorage.getItem(PLATFORM_TOKEN_KEY);
        if (isValidToken(token)) {
          setSession(token);
          const res = await platformAxios.get<PlatformMe>(endpoints.platform.me);
          setUser(res.data);
          setLoading(false);
          return;
        }
      } catch (error) {
        console.error(error);
      }
      setSession(null);
      setLoading(false);
    })();
  }, []);

  const login = useCallback(async (username: string, password: string) => {
    const res = await platformAxios.post<TokenResponse>(endpoints.platform.login, {
      username,
      password,
    });
    setSession(res.data.accessToken);
    setUser(res.data.user);
    return res.data.user;
  }, []);

  const logout = useCallback(() => {
    setSession(null);
    setUser(null);
  }, []);

  const changePassword = useCallback(async (currentPassword: string, newPassword: string) => {
    const res = await platformAxios.post<TokenResponse>(endpoints.platform.password, {
      currentPassword,
      newPassword,
    });
    setSession(res.data.accessToken);
    setUser(res.data.user);
  }, []);

  const value = useMemo(
    () => ({ user, loading, login, logout, changePassword }),
    [user, loading, login, logout, changePassword]
  );

  return <PlatformAuthContext.Provider value={value}>{children}</PlatformAuthContext.Provider>;
}

export const usePlatformAuth = () => useContext(PlatformAuthContext);

/** Bắt buộc đăng nhập trang nền tảng. */
export function PlatformGuard({ children }: { children: React.ReactNode }) {
  const router = useRouter();
  const { user, loading } = usePlatformAuth();

  useEffect(() => {
    if (!loading && !user) router.replace(paths.platform.login);
  }, [loading, user, router]);

  if (loading || !user) return <SplashScreen />;
  return <>{children}</>;
}
