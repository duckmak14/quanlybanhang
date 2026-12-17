import { it, expect, describe } from 'vitest';
import { zodResolver } from '@hookform/resolvers/zod';

import { LoginSchema } from '../login-view';

// ----------------------------------------------------------------------

type Values = { tenantCode: string; username: string; password: string };

async function resolve(values: Values) {
  const resolver = zodResolver(LoginSchema);
  return resolver(values, undefined, { fields: {}, shouldUseNativeValidation: false });
}

describe('LoginSchema qua zodResolver', () => {
  it('báo thiếu cả ba trường khi bỏ trống', async () => {
    const { errors } = await resolve({ tenantCode: '', username: '', password: '' });
    expect(errors.tenantCode?.message).toBe('Nhập mã cửa hàng');
    expect(errors.username?.message).toBe('Nhập tên đăng nhập');
    expect(errors.password?.message).toBe('Nhập mật khẩu');
  });

  it('chỉ có khoảng trắng vẫn là trống', async () => {
    const { errors } = await resolve({ tenantCode: '  ', username: ' ', password: 'x' });
    expect(errors.tenantCode).toBeDefined();
    expect(errors.username).toBeDefined();
  });

  it('nhận dữ liệu hợp lệ, cắt khoảng trắng', async () => {
    const { values, errors } = await resolve({
      tenantCode: ' quan-a ',
      username: ' an ',
      password: 'x',
    });
    expect(errors).toEqual({});
    expect(values).toEqual({ tenantCode: 'quan-a', username: 'an', password: 'x' });
  });
});
