import type { AxiosInstance } from 'axios';

import axios, { TENANT_TOKEN_KEY } from 'src/utils/axios';

// ----------------------------------------------------------------------

export const STORAGE_KEY = TENANT_TOKEN_KEY;

function jwtDecode(token: string): { exp?: number } {
  const base64 = token.split('.')[1].replace(/-/g, '+').replace(/_/g, '/');
  const json = decodeURIComponent(
    window
      .atob(base64)
      .split('')
      .map((c) => `%${`00${c.charCodeAt(0).toString(16)}`.slice(-2)}`)
      .join('')
  );
  return JSON.parse(json);
}

export const isValidToken = (accessToken: string | null): accessToken is string => {
  if (!accessToken) return false;
  try {
    const { exp } = jwtDecode(accessToken);
    return !exp || exp > Date.now() / 1000;
  } catch {
    return false;
  }
};

/** Lưu / xoá token của một phiên (`instance` + khoá sessionStorage riêng). */
export const setSessionFor = (instance: AxiosInstance, key: string, accessToken: string | null) => {
  if (accessToken) {
    sessionStorage.setItem(key, accessToken);
    instance.defaults.headers.common.Authorization = `Bearer ${accessToken}`;
  } else {
    sessionStorage.removeItem(key);
    delete instance.defaults.headers.common.Authorization;
  }
};

export const setSession = (accessToken: string | null) =>
  setSessionFor(axios, STORAGE_KEY, accessToken);
