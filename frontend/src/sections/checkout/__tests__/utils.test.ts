import { it, expect, describe } from 'vitest';

import type { Order } from 'src/types/api';

import type { PaymentDraft } from '../utils';
import {
  paidSum,
  changeFor,
  remaining,
  revenueOf,
  parseMoney,
  methodsFor,
  splitEvenly,
  showsNumber,
  totalChange,
  businessToday,
  paymentErrors,
  cashSuggestions,
  parsePaperWidth,
  toPaymentInputs,
} from '../utils';

const draft = (key: number, p: Partial<PaymentDraft>): PaymentDraft => ({
  key,
  method: 'cash',
  amount: null,
  received: null,
  ...p,
});

describe('tiền thối, gợi ý tiền mặt', () => {
  it('đọc số tiền nhập tay', () => {
    expect(parseMoney('50.000')).toBe(50000);
    expect(parseMoney(' 1,200,000 đ')).toBe(1200000);
    expect(parseMoney('')).toBeNull();
    expect(parseMoney('12a')).toBeNull();
    expect(parseMoney('1001', 1000)).toBeNull();
  });

  it('tiền thối không âm, chưa nhập là 0', () => {
    expect(changeFor(45000, 50000)).toBe(5000);
    expect(changeFor(45000, 40000)).toBe(0);
    expect(changeFor(45000, null)).toBe(0);
    expect(changeFor(null, 50000)).toBe(0);
  });

  it('gợi ý: đúng số tiền rồi làm tròn lên theo mệnh giá', () => {
    expect(cashSuggestions(45000)).toEqual([45000, 50000, 60000, 100000, 200000]);
    expect(cashSuggestions(123000)).toEqual([123000, 130000, 140000, 150000, 200000]);
    expect(cashSuggestions(100000)).toEqual([100000, 200000, 500000]);
    expect(cashSuggestions(0)).toEqual([]);
  });
});

describe('chia khoản', () => {
  it('cộng tổng, còn thiếu / thừa, tiền thối chỉ của tiền mặt', () => {
    const drafts = [
      draft(1, { amount: 30000, received: 50000 }),
      draft(2, { method: 'transfer', amount: 20000 }),
      draft(3, { method: 'transfer', amount: null }),
    ];
    expect(paidSum(drafts)).toBe(50000);
    expect(remaining(60000, drafts)).toBe(10000);
    expect(totalChange(drafts)).toBe(20000);
  });

  it('kiểm lỗi từng khoản và tổng', () => {
    const ok = paymentErrors(
      50000,
      [draft(1, { amount: 30000 }), draft(2, { method: 'transfer', amount: 20000 })],
      'takeaway'
    );
    expect(ok).toEqual({ lines: {}, total: null });

    const bad = paymentErrors(
      50000,
      [
        draft(1, { amount: 30000, received: 20000 }),
        draft(2, { method: 'delivery_app', amount: 10000 }),
        draft(3, { method: 'transfer', amount: null }),
      ],
      'dine_in'
    );
    expect(Object.keys(bad.lines)).toEqual(['1', '2', '3']);
    expect(bad.total).toContain('Còn thiếu 10.000');

    expect(paymentErrors(50000, [draft(1, { amount: 60000 })], 'takeaway').total).toContain('Thừa');
    expect(paymentErrors(50000, [], 'takeaway').total).not.toBeNull();
    // Đơn 0 đ: trả với danh sách rỗng.
    expect(paymentErrors(0, [], 'takeaway')).toEqual({ lines: {}, total: null });
    // App giao hàng hợp lệ ở đơn giao hàng.
    expect(
      paymentErrors(1000, [draft(1, { method: 'delivery_app', amount: 1000 })], 'delivery').lines
    ).toEqual({});
    expect(
      paymentErrors(
        11,
        Array.from({ length: 11 }, (_, i) => draft(i, { amount: 1 })),
        'takeaway'
      ).total
    ).toContain('Tối đa');
  });

  it('chỉ gửi received khi khách đưa nhiều hơn', () => {
    expect(
      toPaymentInputs([
        draft(1, { amount: 30000, received: 50000 }),
        draft(2, { amount: 10000, received: 10000 }),
        draft(3, { method: 'transfer', amount: 5000, received: 9000 }),
      ])
    ).toEqual([
      { method: 'cash', amount: 30000, received: 50000 },
      { method: 'cash', amount: 10000 },
      { method: 'transfer', amount: 5000 },
    ]);
  });

  it('app giao hàng chỉ cho đơn giao hàng', () => {
    expect(methodsFor('delivery')).toContain('delivery_app');
    expect(methodsFor('dine_in')).not.toContain('delivery_app');
  });
});

describe('in, lịch sử', () => {
  it('khổ giấy mặc định 80 mm', () => {
    expect(parsePaperWidth('58')).toBe(58);
    expect(parsePaperWidth('80')).toBe(80);
    expect(parsePaperWidth(null)).toBe(80);
    expect(parsePaperWidth('abc')).toBe(80);
  });

  it('in số #n khi đơn không có bàn', () => {
    expect(showsNumber({ tableId: null })).toBe(true);
    expect(showsNumber({ tableId: 't1' })).toBe(false);
  });

  it('doanh thu chỉ tính đơn đã thanh toán', () => {
    const o = (status: Order['status'], total: number) => ({ status, total }) as Order;
    expect(revenueOf([o('paid', 10), o('voided', 20), o('paid', 5), o('cancelled', 7)])).toEqual({
      count: 2,
      total: 15,
    });
  });

  it('ngày làm việc theo múi giờ và mốc đổi ngày', () => {
    // 2026-12-18 02:30 giờ VN (19:30 UTC hôm trước): trước 4:00 → vẫn là ngày 17.
    expect(businessToday(new Date('2026-12-17T19:30:00Z'), 'Asia/Ho_Chi_Minh', 4)).toBe(
      '2026-12-17'
    );
    // 05:00 giờ VN → ngày 18.
    expect(businessToday(new Date('2026-12-17T22:00:00Z'), 'Asia/Ho_Chi_Minh', 4)).toBe(
      '2026-12-18'
    );
  });
});

describe('chia đều', () => {
  it('tiền lẻ dồn vào khoản đầu, tổng luôn đúng', () => {
    expect(splitEvenly(100000, 3)).toEqual([33334, 33333, 33333]);
    expect(splitEvenly(90000, 2)).toEqual([45000, 45000]);
    for (let n = 2; n <= 10; n += 1) {
      const shares = splitEvenly(123457, n)!;
      expect(shares).toHaveLength(n);
      expect(shares.reduce((a, b) => a + b, 0)).toBe(123457);
      expect(shares[0]).toBeGreaterThanOrEqual(shares[1]);
    }
  });

  it('không chia khi mỗi người chưa đủ 1 đ hoặc số người ngoài 2–10', () => {
    expect(splitEvenly(3, 3)).toEqual([1, 1, 1]);
    expect(splitEvenly(2, 3)).toBeNull();
    expect(splitEvenly(0, 2)).toBeNull();
    expect(splitEvenly(100000, 1)).toBeNull();
    expect(splitEvenly(100000, 11)).toBeNull();
  });
});
