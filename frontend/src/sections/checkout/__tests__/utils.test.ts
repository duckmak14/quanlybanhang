import { it, expect, describe } from 'vitest';

import type { Order, Payment } from 'src/types/api';

import type { PaymentDraft } from '../utils';
import {
  paidSum,
  changeFor,
  remaining,
  revenueOf,
  parseMoney,
  methodsFor,
  refundError,
  refundables,
  refundedSum,
  splitEvenly,
  showsNumber,
  totalChange,
  businessToday,
  paymentErrors,
  canReturnItems,
  suggestRefunds,
  toRefundInputs,
  voidRefundText,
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

describe('hoàn tiền khi trả lại món', () => {
  const payment = (id: string, p: Partial<Payment>) =>
    ({ id, kind: 'payment', method: 'cash', amount: 0, refundOf: null, ...p }) as Payment;
  const payments = [
    payment('ck', { method: 'transfer', amount: 60000 }),
    payment('tm', { amount: 40000 }),
    payment('tm2', { amount: 17000 }),
    payment('r1', { kind: 'refund', amount: 10000, refundOf: 'tm' }),
    payment('r2', { kind: 'refund', amount: 5000, refundOf: 'tm' }),
    payment('r3', { kind: 'refund', amount: 17000, refundOf: 'tm2' }),
  ];
  const paid = refundables(payments);

  it('phần chưa hoàn = đã trả − mọi lần hoàn, bỏ khoản đã hoàn hết', () => {
    expect(paid).toEqual([
      { paymentId: 'ck', method: 'transfer', amount: 60000 },
      { paymentId: 'tm', method: 'cash', amount: 25000 },
    ]);
    expect(refundedSum(payments)).toBe(32000);
  });

  it('chia sẵn: tiền mặt trước, không vượt phần chưa hoàn, tổng đúng', () => {
    expect(suggestRefunds(20000, paid)).toEqual({ tm: 20000, ck: 0 });
    expect(suggestRefunds(31500, paid)).toEqual({ tm: 25000, ck: 6500 });
    expect(suggestRefunds(0, paid)).toEqual({ tm: 0, ck: 0 });
    expect(refundError(31500, paid, suggestRefunds(31500, paid))).toBeNull();
  });

  it('kiểm khi sửa tay: vượt khoản, thiếu, thừa; ô trống là 0 đ', () => {
    expect(refundError(31500, paid, { tm: 25001, ck: 6499 })).toContain('vượt');
    expect(refundError(31500, paid, { tm: null, ck: 30000 })).toContain('Còn thiếu 1.500');
    expect(refundError(31500, paid, { tm: 1500, ck: 31000 })).toContain('Thừa 1.000');
    expect(refundError(31500, paid, { tm: null, ck: 31500 })).toBeNull();
  });

  it('gửi API: bỏ khoản 0 đ, tiền hoàn 0 đ thì rỗng', () => {
    expect(toRefundInputs(paid, { tm: null, ck: 31500 })).toEqual([
      { paymentId: 'ck', amount: 31500 },
    ]);
    expect(toRefundInputs(paid, suggestRefunds(0, paid))).toEqual([]);
  });

  it('huỷ hoá đơn chỉ báo phần chưa hoàn', () => {
    const text = voidRefundText(payments);
    expect(text).toContain('Hoàn cho khách 85.000 đ (chuyển khoản 60.000 đ, tiền mặt 25.000 đ)');
    expect(text).toContain('32.000 đ đã hoàn trước đó');
    expect(voidRefundText([payment('a', { amount: 5000 })])).toBe(
      'Hoàn cho khách 5.000 đ (tiền mặt 5.000 đ).'
    );
    expect(voidRefundText([])).toContain('Không còn tiền');
  });

  it('chỉ hoá đơn đã trả trong ngày làm việc hôm nay', () => {
    const can = (status: Order['status'], paidAt: string | null) =>
      canReturnItems({ status, paidAt }, new Date('2026-12-17T19:30:00Z'), 'Asia/Ho_Chi_Minh', 4);
    // Bây giờ 02:30 ngày 18 giờ VN = ngày làm việc 17.
    expect(can('paid', '2026-12-17T03:00:00Z')).toBe(true);
    expect(can('paid', '2026-12-16T20:00:00Z')).toBe(false);
    expect(can('voided', '2026-12-17T03:00:00Z')).toBe(false);
    expect(can('open', null)).toBe(false);
  });
});
