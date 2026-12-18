import { it, expect, describe } from 'vitest';

import { tlv, crc16, parseTlv, buildVietQr, sanitizePurpose, isValidBankAccount } from '../vietqr';

describe('crc16', () => {
  it('khớp giá trị kiểm tra chuẩn của CRC-16/CCITT-FALSE', () => {
    expect(crc16('123456789')).toBe('29B1');
    expect(crc16('')).toBe('FFFF');
  });
});

describe('tlv / parseTlv', () => {
  it('ghi độ dài 2 số', () => {
    expect(tlv('00', '01')).toBe('000201');
    expect(tlv('59', 'x'.repeat(12))).toBe(`5912${'x'.repeat(12)}`);
    expect(() => tlv('0', 'a')).toThrow();
    expect(() => tlv('01', 'x'.repeat(100))).toThrow();
  });

  it('đọc lại được', () => {
    expect(parseTlv('000201010212')).toEqual([
      ['00', '01'],
      ['01', '12'],
    ]);
    expect(() => parseTlv('0005ab')).toThrow();
  });
});

describe('sanitizePurpose', () => {
  it('bỏ dấu, ký tự lạ, tối đa 25 ký tự', () => {
    expect(sanitizePurpose('Q1-20261218-0042')).toBe('Q1-20261218-0042');
    expect(sanitizePurpose('Đơn  bàn 5 / trà đá!')).toBe('Don ban 5 tra da');
    expect(sanitizePurpose('x'.repeat(30))).toHaveLength(25);
  });
});

describe('buildVietQr', () => {
  const account = { bankBin: '970403', accountNo: '0011012345678' };

  it('dựng QR động có số tiền và nội dung, CRC đúng', () => {
    const qr = buildVietQr({ ...account, amount: 180000, purpose: 'Q1-20261218-0042' });
    // Trường 38 theo đúng cấu trúc NAPAS: GUID, (BIN + số tài khoản), mã dịch vụ.
    expect(qr).toContain('38570010A00000072701270006970403011300110123456780208QRIBFTTA');
    const fields = parseTlv(qr);
    expect(fields.map(([id]) => id)).toEqual(['00', '01', '38', '53', '54', '58', '62', '63']);
    const get = (id: string) => fields.find(([f]) => f === id)?.[1];
    expect(get('00')).toBe('01');
    expect(get('01')).toBe('12');
    expect(get('53')).toBe('704');
    expect(get('54')).toBe('180000');
    expect(get('58')).toBe('VN');
    expect(parseTlv(get('62')!)).toEqual([['08', 'Q1-20261218-0042']]);
    // CRC tính trên toàn chuỗi tới hết "6304".
    expect(qr.slice(-4)).toBe(crc16(qr.slice(0, -4)));
    expect(qr.slice(-8, -4)).toBe('6304');
  });

  it('không có số tiền → QR tĩnh, không có trường 54', () => {
    const qr = buildVietQr(account);
    const ids = parseTlv(qr).map(([id]) => id);
    expect(ids).toEqual(['00', '01', '38', '53', '58', '63']);
    expect(qr.startsWith('000201010211')).toBe(true);
  });

  it('từ chối tài khoản / số tiền sai', () => {
    expect(() => buildVietQr({ bankBin: '97040', accountNo: '0011012345678' })).toThrow();
    expect(() => buildVietQr({ bankBin: '970403', accountNo: '12' })).toThrow();
    expect(() => buildVietQr({ ...account, amount: 0 })).toThrow();
    expect(() => buildVietQr({ ...account, amount: 10.5 })).toThrow();
    expect(isValidBankAccount(null, '123456')).toBe(false);
    expect(isValidBankAccount('970403', '0011012345678')).toBe(true);
  });
});
