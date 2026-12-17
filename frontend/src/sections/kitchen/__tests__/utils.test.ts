import { it, expect, describe } from 'vitest';

import type { Station, KitchenLine, KitchenOrder } from 'src/types/api';

import {
  isLate,
  doneAgo,
  lineDetail,
  orderPlace,
  countItems,
  pickStation,
  oldestSentAt,
  minutesSince,
  formatMinutes,
} from '../utils';

// ----------------------------------------------------------------------

const T0 = Date.parse('2026-12-18T03:00:00Z');
const at = (minutesAfter: number) => new Date(T0 + minutesAfter * 60_000).toISOString();

function line(partial: Partial<KitchenLine> = {}): KitchenLine {
  return {
    id: 'l1',
    orderId: 'o1',
    itemName: 'Trà sữa',
    variantName: 'M',
    options: [],
    quantity: 1,
    note: null,
    sentAt: at(0),
    doneAt: null,
    ...partial,
  };
}

function order(partial: Partial<KitchenOrder> = {}): KitchenOrder {
  return {
    id: 'o1',
    code: 'Q1-20261218-0001',
    number: 1,
    type: 'dine_in',
    tableName: null,
    areaName: null,
    channel: null,
    channelRef: null,
    customerNote: null,
    lines: [line()],
    ...partial,
  };
}

describe('thời gian chờ', () => {
  it('đếm phút trọn, không âm', () => {
    expect(minutesSince(at(0), T0 + 59_000)).toBe(0);
    expect(minutesSince(at(0), T0 + 5 * 60_000 + 30_000)).toBe(5);
    expect(minutesSince(at(3), T0)).toBe(0);
    expect(minutesSince(null, T0)).toBe(0);
  });

  it('định dạng phút / giờ', () => {
    expect(formatMinutes(0)).toBe('< 1 phút');
    expect(formatMinutes(9)).toBe('9 phút');
    expect(formatMinutes(60)).toBe('1 giờ');
    expect(formatMinutes(65)).toBe('1 giờ 5 phút');
  });

  it('trễ từ phút thứ 10', () => {
    expect(isLate(at(0), T0 + 9 * 60_000 + 59_000)).toBe(false);
    expect(isLate(at(0), T0 + 10 * 60_000)).toBe(true);
    expect(isLate(null, T0 + 60 * 60_000)).toBe(false);
  });

  it('món gửi sớm nhất của đơn', () => {
    const o = order({ lines: [line({ sentAt: at(5) }), line({ sentAt: at(1) }), line({ sentAt: null })] });
    expect(oldestSentAt(o)).toBe(at(1));
    expect(oldestSentAt(order({ lines: [] }))).toBeNull();
  });
});

describe('hiển thị đơn / món', () => {
  it('nơi giao món', () => {
    expect(orderPlace(order({ tableName: 'Bàn 3', areaName: 'Tầng 1' }))).toBe('Bàn 3 · Tầng 1');
    expect(orderPlace(order({ tableName: 'Bàn 3' }))).toBe('Bàn 3');
    expect(orderPlace(order())).toBe('Tại quầy');
    expect(orderPlace(order({ type: 'takeaway' }))).toBe('Mang đi');
    expect(orderPlace(order({ type: 'delivery', channel: 'grab', channelRef: 'GF-12' }))).toBe('GrabFood · GF-12');
    expect(orderPlace(order({ type: 'delivery', channel: 'be' }))).toBe('beFood');
  });

  it('size + tuỳ chọn', () => {
    const options = [
      { groupId: 'g', groupName: 'Đường', optionId: 'a', optionName: '50%', priceDelta: 0 },
      { groupId: 't', groupName: 'Topping', optionId: 'b', optionName: 'Trân châu', priceDelta: 5000 },
    ];
    expect(lineDetail({ variantName: 'L', options })).toBe('L, 50%, Trân châu');
    expect(lineDetail({ variantName: '', options: [] })).toBe('');
  });

  it('đếm số lượng món', () => {
    expect(countItems([order({ lines: [line({ quantity: 2 }), line({ quantity: 3 })] }), order()])).toBe(6);
    expect(countItems([])).toBe(0);
  });
});

describe('chọn trạm', () => {
  const stations: Station[] = [
    { id: 'bep', name: 'Bếp', sortOrder: 0, active: true },
    { id: 'cu', name: 'Cũ', sortOrder: 1, active: false },
    { id: 'bar', name: 'Bar', sortOrder: 2, active: true },
  ];

  it('giữ trạm đã lưu nếu còn dùng, ngược lại trạm đầu', () => {
    expect(pickStation(stations, 'bar')).toBe('bar');
    expect(pickStation(stations, 'cu')).toBe('bep');
    expect(pickStation(stations, null)).toBe('bep');
    expect(pickStation([], 'bar')).toBeNull();
  });
});

describe('vừa xong', () => {
  it('mô tả lúc xong', () => {
    expect(doneAgo(0)).toBe('Vừa xong');
    expect(doneAgo(5)).toBe('Xong 5 phút trước');
  });
});
