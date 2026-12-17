import type { Me } from 'src/types/api';

// ----------------------------------------------------------------------

export type AuthUser = Me;

export type AuthUserType = AuthUser | null;

export type AuthStateType = {
  loading: boolean;
  user: AuthUserType;
};

export type JWTContextType = {
  user: AuthUserType;
  method: 'jwt';
  loading: boolean;
  authenticated: boolean;
  unauthenticated: boolean;
  /** Trả người dùng vừa đăng nhập. */
  login: (tenantCode: string, username: string, password: string) => Promise<AuthUser>;
  /** Đọc lại `/auth/me`. */
  refreshUser: () => Promise<void>;
  logout: () => Promise<void>;
  /** Đổi mật khẩu của chính mình; nhận token mới (các phiên khác bị đăng xuất). */
  changePassword: (currentPassword: string, newPassword: string) => Promise<void>;
};
