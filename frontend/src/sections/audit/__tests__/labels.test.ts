import { it, expect, describe } from 'vitest';

import { auditActionLabel, formatAuditValue, summarizeAuditChanges } from '../labels';

describe('Nhãn nhật ký', () => {
  it('nhãn hành động, mã lạ giữ nguyên', () => {
    expect(auditActionLabel('user.update')).toBe('Sửa tài khoản');
    expect(auditActionLabel('future.thing')).toBe('future.thing');
  });

  it('tóm tắt thay đổi: sửa, tạo, xoá, tên trường tiếng Việt', () => {
    expect(
      summarizeAuditChanges('user.update', {
        displayName: { from: 'a', to: 'b' },
        disabledAt: { from: null, to: 'x' },
      })
    ).toBe('Họ tên: a → b; Khoá lúc: — → x');
    expect(summarizeAuditChanges('user.create', { shopIds: { to: ['s1'] } })).toBe('Quán: ["s1"]');
    expect(summarizeAuditChanges('shop.update', { name: { from: 'r' } })).toBe('Tên: r');
    expect(summarizeAuditChanges('auth.change_password', {})).toBe('');
  });

  it('lý do hỗ trợ của nền tảng là chuỗi trơn', () => {
    expect(summarizeAuditChanges('user.reset_password', { reason: 'quên mật khẩu' } as never)).toBe(
      'Lý do: quên mật khẩu'
    );
  });

  it('đăng nhập thất bại hiện lý do', () => {
    expect(summarizeAuditChanges('auth.login_failed', { reason: 'wrong_password' } as never)).toBe(
      'sai mật khẩu'
    );
    expect(summarizeAuditChanges('auth.login_failed', { reason: 'tenant_inactive' } as never)).toBe(
      'cửa hàng tạm khoá / hết hạn'
    );
  });

  it('giá trị dài bị cắt', () => {
    expect(formatAuditValue('x'.repeat(100), 10)).toBe(`${'x'.repeat(9)}…`);
  });
});
