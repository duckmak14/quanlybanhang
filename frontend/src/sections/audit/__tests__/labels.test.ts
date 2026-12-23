import { it, expect, describe } from 'vitest';

import {
  auditActionLabel,
  formatAuditValue,
  AUDIT_TARGET_TYPES,
  summarizeAuditChanges,
} from '../labels';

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

  it('tạm chặn đăng nhập hiện phạm vi và IP', () => {
    expect(auditActionLabel('login.throttled')).toBe('Tạm chặn đăng nhập (sai quá nhiều lần)');
    expect(
      summarizeAuditChanges('login.throttled', { scope: 'acct_ip', ip: '10.0.0.1' } as never)
    ).toBe('tài khoản này từ một máy (IP 10.0.0.1)');
  });

  it('nhân sự: nhãn hành động, trường; CCCD / STK chỉ ghi "đã đổi"', () => {
    expect(auditActionLabel('employee.update')).toBe('Sửa hồ sơ nhân viên');
    expect(auditActionLabel('leave_allowance.update')).toBe('Sửa phép năm');
    expect(auditActionLabel('shift.create')).toBe('Xếp ca');
    expect(auditActionLabel('shift.copy_week')).toBe('Chép lịch tuần');
    expect(auditActionLabel('shift_template.update')).toBe('Sửa ca mẫu');
    expect(
      summarizeAuditChanges('employee.update', {
        jobTitle: { from: null, to: 'Pha chế' },
        idNumber: 'đã đổi',
      } as never)
    ).toBe('Chức danh: — → Pha chế; Số CCCD: đã đổi');
    expect(
      summarizeAuditChanges('leave_allowance.update', {
        days: { from: 12, to: 14 },
        custom: { from: false, to: true },
      })
    ).toBe('Số ngày: 12 → 14; Số riêng: false → true');
    expect(
      summarizeAuditChanges('shift.update', { startTime: { from: '07:00', to: '08:00' } })
    ).toBe('Giờ vào: 07:00 → 08:00');
  });

  it('nhãn chấm công và đơn nghỉ (T4)', () => {
    expect(auditActionLabel('attendance.create')).toBe('Thêm tay lượt chấm công');
    expect(auditActionLabel('attendance.edit')).toBe('Sửa lượt chấm công');
    expect(auditActionLabel('attendance.approve')).toBe('Duyệt lượt ngoài lịch');
    expect(auditActionLabel('attendance.void')).toBe('Huỷ lượt chấm công');
    expect(auditActionLabel('leave.approve')).toBe('Duyệt đơn nghỉ');
    expect(auditActionLabel('leave.reject')).toBe('Từ chối đơn nghỉ');
    expect(auditActionLabel('leave.cancel')).toBe('Huỷ đơn nghỉ đã duyệt');
    expect(AUDIT_TARGET_TYPES.attendance).toBe('Lượt chấm công');
    expect(AUDIT_TARGET_TYPES.leave_request).toBe('Đơn nghỉ');
    expect(
      summarizeAuditChanges('attendance.edit', {
        overtimeMinutes: { from: 0, to: 30 },
        workedMinutes: { from: 480, to: 510 },
        reason: { to: 'ở lại dọn kho' },
      })
    ).toBe('Làm thêm (phút): 0 → 30; Công (phút): 480 → 510; Lý do: ở lại dọn kho');
    expect(
      summarizeAuditChanges('leave.cancel', {
        status: { from: 'approved', to: 'cancelled' },
        freedShifts: { to: 2 },
      })
    ).toBe('Trạng thái: approved → cancelled; Số ca trả lại: 2');
  });

  it('nhãn lương: hành động, đối tượng, trường; "kind" khác nghĩa với đơn nghỉ', () => {
    expect(auditActionLabel('pay_rate.create')).toBe('Thêm mức lương');
    expect(auditActionLabel('allowance.delete')).toBe('Xoá dòng phụ cấp');
    expect(auditActionLabel('advance.void')).toBe('Huỷ khoản ứng lương');
    expect(auditActionLabel('payroll.lock')).toBe('Chốt lương tháng');
    [
      'pay_rate',
      'allowance_type',
      'employee_allowance',
      'pay_adjustment',
      'salary_advance',
    ].forEach((t) => expect(AUDIT_TARGET_TYPES[t]).toBeTruthy());
    expect(
      summarizeAuditChanges('pay_rate.create', {
        kind: { to: 'hourly' },
        amount: { to: 25000 },
        effectiveFrom: { to: '2026-12-01' },
      })
    ).toBe('Cách tính lương: hourly; Số tiền (đ): 25000; Áp dụng từ: 2026-12-01');
    expect(summarizeAuditChanges('leave.approve', { kind: { to: 'annual' } })).toBe(
      'Loại nghỉ: annual'
    );
    expect(
      summarizeAuditChanges('tenant.update_settings', { latePenaltyAmount: { from: 0, to: 20000 } })
    ).toBe('Phạt muộn / sớm (đ / lần): 0 → 20000');
  });

  it('giá trị dài bị cắt', () => {
    expect(formatAuditValue('x'.repeat(100), 10)).toBe(`${'x'.repeat(9)}…`);
  });
});
