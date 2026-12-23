import { it, expect, describe } from 'vitest';

import { businessToday } from 'src/sections/checkout/utils';

import {
  csvCell,
  slugify,
  addDays,
  buildCsv,
  rangeDays,
  formatDay,
  rangeError,
  quickRange,
  csvFileName,
  formatShare,
  formatMoney,
  isValidDate,
  formatRange,
  csvDateTime,
  formatChange,
  userLossAmount,
  formatDateTime,
  toReportFilter,
  toReportSearch,
  matchQuickRange,
  reportShopScope,
  parseReportSearch,
  formatCompactMoney,
} from '../utils';

const TZ = 'Asia/Ho_Chi_Minh';

describe('kỳ nhanh theo múi giờ + mốc đổi ngày', () => {
  it('trước 4:00 sáng giờ quán vẫn là ngày hôm trước', () => {
    // 2026-12-22 02:30 giờ VN = 2026-12-21 19:30 UTC
    const today = businessToday(new Date('2026-12-21T19:30:00Z'), TZ, 4);
    expect(today).toBe('2026-12-21');
    expect(quickRange('today', today)).toEqual({ from: '2026-12-21', to: '2026-12-21' });
  });

  it('sau mốc 4:00 là ngày mới; mốc 0 dùng nửa đêm', () => {
    expect(businessToday(new Date('2026-12-21T21:00:00Z'), TZ, 4)).toBe('2026-12-22');
    expect(businessToday(new Date('2026-12-21T17:30:00Z'), TZ, 0)).toBe('2026-12-22');
  });

  it('nút nhanh tính từ ngày kinh doanh', () => {
    const today = '2026-03-01';
    expect(quickRange('yesterday', today)).toEqual({ from: '2026-02-28', to: '2026-02-28' });
    expect(quickRange('last7', today)).toEqual({ from: '2026-02-23', to: '2026-03-01' });
    expect(quickRange('thisMonth', today)).toEqual({ from: '2026-03-01', to: '2026-03-01' });
    expect(quickRange('lastMonth', today)).toEqual({ from: '2026-02-01', to: '2026-02-28' });
    expect(quickRange('lastMonth', '2026-01-15')).toEqual({ from: '2025-12-01', to: '2025-12-31' });
    expect(quickRange('lastMonth', '2028-03-31')).toEqual({ from: '2028-02-01', to: '2028-02-29' });
  });

  it('nhận ra nút nhanh đang chọn, kỳ khác là tự chọn', () => {
    const today = '2026-12-22';
    expect(matchQuickRange({ from: '2026-12-16', to: '2026-12-22' }, today)).toBe('last7');
    expect(matchQuickRange({ from: '2026-12-01', to: '2026-12-22' }, today)).toBe('thisMonth');
    expect(matchQuickRange({ from: '2026-12-02', to: '2026-12-22' }, today)).toBeNull();
  });
});

describe('ngày và kiểm kỳ', () => {
  it('cộng ngày qua tháng / năm, đếm ngày cả hai đầu', () => {
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
    expect(addDays('2026-03-01', -1)).toBe('2026-02-28');
    expect(rangeDays({ from: '2026-12-22', to: '2026-12-22' })).toBe(1);
    expect(rangeDays({ from: '2026-01-01', to: '2026-12-31' })).toBe(365);
  });

  it('ngày hợp lệ', () => {
    expect(isValidDate('2028-02-29')).toBe(true);
    expect(isValidDate('2026-02-29')).toBe(false);
    expect(isValidDate('2026-13-01')).toBe(false);
    expect(isValidDate('22/12/2026')).toBe(false);
  });

  it('kỳ sai / quá 366 ngày giống backend', () => {
    expect(rangeError({ from: '2026-12-01', to: '2026-12-22' })).toBeNull();
    expect(rangeError({ from: '2026-12-23', to: '2026-12-22' })).toMatch('trước');
    expect(rangeError({ from: '2025-01-01', to: '2026-01-01' })).toBeNull(); // 366 ngày
    expect(rangeError({ from: '2025-01-01', to: '2026-01-02' })).toMatch('366');
    expect(rangeError({ from: '', to: '2026-01-02' })).toMatch('không hợp lệ');
  });
});

describe('lọc trên URL', () => {
  const owner = { shops: [{ id: 's1' }, { id: 's2' }], allowAll: true };
  const manager = { shops: [{ id: 's2' }], allowAll: false };
  const today = '2026-12-22';

  it('đọc đủ tham số hợp lệ', () => {
    expect(
      parseReportSearch('?tab=items&from=2026-12-01&to=2026-12-10&shop=s2', today, owner)
    ).toEqual({
      tab: 'items',
      range: { from: '2026-12-01', to: '2026-12-10' },
      shop: 's2',
    });
  });

  it('thiếu / sai → mặc định; Quản lý không được "mọi quán" hay quán không được gán', () => {
    expect(parseReportSearch('', today, owner)).toEqual({
      tab: 'summary',
      range: { from: today, to: today },
      shop: 'all',
    });
    expect(
      parseReportSearch('?tab=x&from=2026-12-10&to=2026-12-01&shop=all', today, manager)
    ).toEqual({
      tab: 'summary',
      range: { from: today, to: today },
      shop: 's2',
    });
    expect(parseReportSearch('?shop=s1', today, manager).shop).toBe('s2');
    expect(parseReportSearch('', today, { shops: [], allowAll: false }).shop).toBe('');
  });

  it('Quản lý từ 2 quán: thêm "Mọi quán của tôi", mặc định vẫn quán đầu', () => {
    const two = [{ id: 's1' }, { id: 's2' }];
    const scope = reportShopScope('Manager', two);
    expect(scope).toMatchObject({
      allowAll: true,
      defaultAll: false,
      allLabel: 'Mọi quán của tôi',
    });
    expect(parseReportSearch('', today, scope).shop).toBe('s1');
    expect(parseReportSearch('?shop=all', today, scope).shop).toBe('all');
    expect(toReportFilter({ range: { from: today, to: today }, shop: 'all' })).toEqual({
      from: today,
      to: today,
    });
    // Một quán: không có lựa chọn gộp.
    expect(reportShopScope('Manager', [{ id: 's2' }]).allowAll).toBe(false);
    expect(
      parseReportSearch('?shop=all', today, reportShopScope('Manager', [{ id: 's2' }])).shop
    ).toBe('s2');
    expect(reportShopScope('Owner', two)).toMatchObject({
      allowAll: true,
      defaultAll: true,
      allLabel: 'Mọi quán',
    });
    expect(parseReportSearch('', today, reportShopScope('Owner', two)).shop).toBe('all');
  });

  it('ghi rồi đọc lại ra cùng trạng thái', () => {
    const state = {
      tab: 'losses' as const,
      range: { from: '2026-11-01', to: '2026-11-30' },
      shop: 'all',
    };
    expect(toReportSearch(state)).toBe('tab=losses&from=2026-11-01&to=2026-11-30&shop=all');
    expect(parseReportSearch(`?${toReportSearch(state)}`, today, owner)).toEqual(state);
  });

  it('"mọi quán" bỏ hẳn shopId; kỳ sai / chưa có quán → không gọi API', () => {
    const range = { from: '2026-12-01', to: '2026-12-22' };
    expect(toReportFilter({ range, shop: 'all' })).toEqual(range);
    expect('shopId' in (toReportFilter({ range, shop: 'all' }) ?? {})).toBe(false);
    expect(toReportFilter({ range, shop: 's1' })).toEqual({ ...range, shopId: 's1' });
    expect(toReportFilter({ range, shop: '' })).toBeNull();
    expect(
      toReportFilter({ range: { from: '2026-12-22', to: '2026-12-01' }, shop: 's1' })
    ).toBeNull();
  });
});

describe('CSV', () => {
  it('ô: số giữ nguyên, bọc nháy khi cần, chặn công thức Excel', () => {
    expect(csvCell(125000)).toBe('125000');
    expect(csvCell(-3000)).toBe('-3000');
    expect(csvCell(null)).toBe('');
    expect(csvCell('Trà sữa, size L')).toBe('"Trà sữa, size L"');
    expect(csvCell('Ly "to"')).toBe('"Ly ""to"""');
    expect(csvCell('dòng 1\ndòng 2')).toBe('"dòng 1\ndòng 2"');
    expect(csvCell('=SUM(A1)')).toBe("'=SUM(A1)");
    expect(csvCell('-giảm')).toBe("'-giảm");
  });

  it('có BOM, dấu phẩy, CRLF', () => {
    const csv = buildCsv(
      [
        { label: 'Món', value: (r: { name: string; qty: number }) => r.name },
        { label: 'Số lượng', value: (r) => r.qty },
      ],
      [
        { name: 'Cà phê', qty: 3 },
        { name: 'Bạc xỉu, đá', qty: 1 },
      ]
    );
    expect(csv.charCodeAt(0)).toBe(0xfeff);
    expect(csv.slice(1)).toBe('Món,Số lượng\r\nCà phê,3\r\n"Bạc xỉu, đá",1\r\n');
  });

  it('tên file có kỳ + quán, không dấu', () => {
    expect(slugify('Món bán chạy')).toBe('mon-ban-chay');
    expect(slugify('Đường Láng #2')).toBe('duong-lang-2');
    expect(csvFileName('Tổng quan', { from: '2026-12-01', to: '2026-12-22' }, 'Mọi quán')).toBe(
      'bao-cao-tong-quan_2026-12-01_2026-12-22_moi-quan.csv'
    );
    expect(csvFileName('Thanh toán', { from: '2026-12-22', to: '2026-12-22' }, 'Quán 1')).toBe(
      'bao-cao-thanh-toan_2026-12-22_quan-1.csv'
    );
  });
});

describe('định dạng', () => {
  it('tiền, % so kỳ trước, tỷ trọng', () => {
    expect(formatMoney(1250000)).toBe('1.250.000 đ');
    expect(formatChange(12.5)).toBe('+12,5 %');
    expect(formatChange(-3)).toBe('−3 %');
    expect(formatChange(0)).toBe('0 %');
    expect(formatChange(null)).toBeNull();
    expect(formatShare(3, 8)).toBe('37,5 %');
    expect(formatShare(3, 0)).toBe('—');
  });

  it('ngày, kỳ', () => {
    expect(formatDay('2026-12-05')).toBe('05/12');
    expect(formatRange({ from: '2026-12-01', to: '2026-12-22' })).toBe('01/12/2026 – 22/12/2026');
    expect(formatRange({ from: '2026-12-22', to: '2026-12-22' })).toBe('22/12/2026');
  });
});

describe('giờ theo múi giờ quán, tiền gọn', () => {
  it('UTC → giờ Việt Nam', () => {
    expect(csvDateTime('2026-12-21T19:30:00Z', TZ)).toBe('2026-12-22 02:30');
    expect(formatDateTime('2026-12-21T19:30:00Z', TZ)).toBe('22/12 02:30');
  });

  it('tiền gọn trên trục', () => {
    expect(formatCompactMoney(850000)).toBe('850k');
    expect(formatCompactMoney(1250000)).toBe('1,3tr');
    expect(formatCompactMoney(3500000000)).toBe('3,5tỷ');
    expect(formatCompactMoney(-2000)).toBe('−2k');
    expect(formatCompactMoney(0)).toBe('0');
  });
});

describe('thất thoát theo người', () => {
  it('cộng cả món trả lại: người chỉ có món trả lại vẫn lên biểu đồ', () => {
    const none = {
      voidedLinesAmount: 0,
      returnedLinesAmount: 0,
      cancelledAmount: 0,
      discountAmount: 0,
    };
    expect(userLossAmount(none)).toBe(0);
    expect(userLossAmount({ ...none, returnedLinesAmount: 31500 })).toBe(31500);
    expect(
      userLossAmount({
        voidedLinesAmount: 1,
        returnedLinesAmount: 20,
        cancelledAmount: 300,
        discountAmount: 4000,
      })
    ).toBe(4321);
  });
});
