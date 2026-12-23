import { it, expect, describe } from 'vitest';

import type { Order, OrderLine } from 'src/types/api';

import {
  pickError,
  splitLocks,
  validPicks,
  mergedLabel,
  SINGLE_LOCK,
  DINE_IN_LOCK,
  partialOrder,
  DISCOUNT_LOCK,
  orderPlaceName,
  splitPayLineLock,
  otherDineInOrders,
} from '../split';

const line = (id: string, p: Partial<OrderLine> = {}): OrderLine =>
  ({
    id,
    status: 'sent',
    quantity: 1,
    unitPrice: 30000,
    discountKind: null,
    discountValue: null,
    discountAmount: 0,
    lineTotal: 30000 * (p.quantity ?? 1),
    ...p,
  }) as OrderLine;

const order = (p: Partial<Order> = {}): Order =>
  ({
    id: 'o1',
    shopId: 's1',
    number: 1,
    type: 'dine_in',
    status: 'open',
    tableId: 't1',
    tableName: '1',
    discountKind: null,
    mergedTables: [],
    payments: [],
    lines: [line('a', { quantity: 2 }), line('b')],
    ...p,
  }) as Order;

describe('điều kiện khoá nút', () => {
  it('đơn tại chỗ bình thường: dùng được hết', () => {
    expect(splitLocks(order())).toEqual({
      merge: null,
      split: null,
      transfer: null,
      splitPay: null,
    });
  });

  it('giảm giá cả đơn: khoá gộp và chuyển sang đơn đang mở, vẫn tách sang bàn trống / trả riêng', () => {
    expect(splitLocks(order({ discountKind: 'percent' }))).toEqual({
      merge: DISCOUNT_LOCK,
      split: null,
      transfer: DISCOUNT_LOCK,
      splitPay: null,
    });
  });

  it('còn một suất (không kể món huỷ): khoá tách, trả riêng; vẫn gộp được', () => {
    const locks = splitLocks(
      order({ lines: [line('a'), line('x', { status: 'void', quantity: 3 })] })
    );
    expect(locks).toEqual({
      merge: null,
      split: SINGLE_LOCK,
      transfer: SINGLE_LOCK,
      splitPay: SINGLE_LOCK,
    });
  });

  it('mang đi / giao hàng: chỉ trả riêng', () => {
    (['takeaway', 'delivery'] as const).forEach((type) =>
      expect(splitLocks(order({ type, tableId: null }))).toEqual({
        merge: DINE_IN_LOCK,
        split: DINE_IN_LOCK,
        transfer: DINE_IN_LOCK,
        splitPay: null,
      })
    );
  });
});

describe('tên nơi, đơn đích', () => {
  it('tên bàn / quầy và nhãn gộp', () => {
    expect(orderPlaceName(order({ tableName: '5' }))).toBe('Bàn 5');
    expect(orderPlaceName(order({ tableName: null, number: 12 }))).toBe('Tại quầy #12');
    expect(mergedLabel(order())).toBeNull();
    expect(mergedLabel(order({ mergedTables: ['5', '7'] }))).toBe('Gộp từ Bàn 5, Bàn 7');
  });

  it('chỉ đơn tại chỗ đang mở khác, cùng quán; bàn theo số, quầy ở cuối', () => {
    const list = [
      order(),
      order({ id: 'quay', tableName: null, number: 3 }),
      order({ id: 'b10', tableName: '10' }),
      order({ id: 'b2', tableName: '2' }),
      order({ id: 'mang-di', type: 'takeaway' }),
      order({ id: 'quan-khac', shopId: 's2' }),
      order({ id: 'da-gop', status: 'merged' }),
    ];
    expect(otherDineInOrders(list, order()).map((o) => o.id)).toEqual(['b2', 'b10', 'quay']);
  });
});

describe('món chọn', () => {
  it('bỏ món huỷ / rời đơn, giảm số lượng vượt quá', () => {
    const lines = [line('a', { quantity: 2 }), line('b'), line('x', { status: 'void' })];
    expect(validPicks(lines, { a: 5, b: 0, x: 1, gone: 1 })).toEqual([{ lineId: 'a', quantity: 2 }]);
  });

  it('trả riêng tại bàn: món chưa gửi bị khoá; không bàn thì không', () => {
    const fresh = line('a', { status: 'new' });
    const atTable = order({ lines: [fresh, line('b')] });
    expect(validPicks(atTable.lines, { a: 1, b: 1 }, (l) => splitPayLineLock(atTable, l))).toEqual([
      { lineId: 'b', quantity: 1 },
    ]);
    expect(splitPayLineLock(order({ tableId: null }), fresh)).toBeNull();
  });

  it('phải chọn ít nhất một và để lại ít nhất một suất', () => {
    const o = order();
    expect(pickError(o, [])).not.toBeNull();
    expect(pickError(o, [{ lineId: 'a', quantity: 2 }])).toBeNull();
    expect(
      pickError(o, [
        { lineId: 'a', quantity: 2 },
        { lineId: 'b', quantity: 1 },
      ])
    ).not.toBeNull();
  });
});

describe('phiếu tạm tính phần đã chọn', () => {
  const taken = { subtotal: 26667, discountAmount: 0, total: 26667 };

  it('giảm dòng theo số tiền: phần tách làm tròn xuống (ví dụ plan mục 3)', () => {
    const o = order({
      lines: [
        line('a', {
          quantity: 3,
          discountKind: 'amount',
          discountValue: 10000,
          discountAmount: 10000,
          lineTotal: 80000,
        }),
        line('b'),
      ],
    });
    const part = partialOrder(o, [{ lineId: 'a', quantity: 1 }], taken);
    expect(part.lines).toHaveLength(1);
    expect(part.lines[0]).toMatchObject({ quantity: 1, discountAmount: 3333, lineTotal: 26667 });
    expect(part).toMatchObject({ ...taken, amountDue: 26667 });
    // Không đổi đơn gốc.
    expect(o.lines[0].quantity).toBe(3);
  });

  it('giảm dòng theo %: giữ %; lấy cả dòng: giữ nguyên', () => {
    const a = line('a', {
      quantity: 2,
      discountKind: 'percent',
      discountValue: 15,
      discountAmount: 9000,
      lineTotal: 51000,
    });
    const part = partialOrder(
      order({ lines: [a, line('b')] }),
      [
        { lineId: 'a', quantity: 1 },
        { lineId: 'b', quantity: 1 },
      ],
      taken
    );
    expect(part.lines[0]).toMatchObject({ discountAmount: 4500, lineTotal: 25500 });
    expect(part.lines[1]).toEqual(line('b'));
  });
});
