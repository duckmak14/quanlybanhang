// ----------------------------------------------------------------------
// VietQR (chuẩn NAPAS dựa trên EMVCo Merchant-Presented QR): dựng chuỗi ngay trên máy, không gọi dịch vụ ngoài
// (không gửi số tài khoản / số tiền ra ngoài). Hàm thuần, có test.
// ----------------------------------------------------------------------

/** GUID của NAPAS trong trường 38 (Merchant Account Information). */
const NAPAS_GUID = 'A000000727';
/** Dịch vụ chuyển nhanh NAPAS247 tới số tài khoản. */
const SERVICE_TO_ACCOUNT = 'QRIBFTTA';
/** Mã tiền tệ VND (ISO 4217) và mã quốc gia. */
const CURRENCY_VND = '704';
const COUNTRY_VN = 'VN';
/** Nội dung chuyển khoản (trường 62-08) tối đa 25 ký tự. */
export const VIETQR_PURPOSE_MAX = 25;

/** Một trường EMVCo: ID 2 số + độ dài 2 số + giá trị. */
export function tlv(id: string, value: string): string {
  if (!/^\d{2}$/.test(id)) throw new Error(`ID trường không hợp lệ: ${id}`);
  if (value.length > 99) throw new Error(`Trường ${id} quá dài`);
  return `${id}${String(value.length).padStart(2, '0')}${value}`;
}

/** CRC-16/CCITT-FALSE (đa thức 0x1021, khởi tạo 0xFFFF), 4 ký tự hex in hoa. */
export function crc16(text: string): string {
  let crc = 0xffff;
  for (let i = 0; i < text.length; i += 1) {
    crc ^= text.charCodeAt(i) << 8;
    for (let bit = 0; bit < 8; bit += 1) {
      crc = crc & 0x8000 ? (crc << 1) ^ 0x1021 : crc << 1;
      crc &= 0xffff;
    }
  }
  return crc.toString(16).toUpperCase().padStart(4, '0');
}

/** Nội dung chuyển khoản: bỏ dấu, chỉ giữ A-Z a-z 0-9 khoảng trắng và `-`, tối đa 25 ký tự. */
export function sanitizePurpose(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/đ/g, 'd')
    .replace(/Đ/g, 'D')
    .replace(/[^A-Za-z0-9 -]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, VIETQR_PURPOSE_MAX);
}

export type VietQrInput = {
  /** Mã BIN ngân hàng 6 số. */
  bankBin: string;
  /** Số tài khoản 4–19 chữ / số. */
  accountNo: string;
  /** Số tiền (đồng, số nguyên > 0). Không có: QR tĩnh, người chuyển tự nhập tiền. */
  amount?: number;
  /** Nội dung chuyển khoản, ví dụ mã đơn. */
  purpose?: string;
};

/** Tài khoản đủ để dựng VietQR (giống kiểm tra của backend T1). */
export function isValidBankAccount(bankBin: string | null, accountNo: string | null): boolean {
  return (
    !!bankBin && /^\d{6}$/.test(bankBin) && !!accountNo && /^[A-Za-z0-9]{4,19}$/.test(accountNo)
  );
}

/** Chuỗi VietQR hoàn chỉnh (kèm CRC). Có số tiền → QR động (`010212`), không có → QR tĩnh (`010211`). */
export function buildVietQr({ bankBin, accountNo, amount, purpose }: VietQrInput): string {
  if (!isValidBankAccount(bankBin, accountNo)) throw new Error('Tài khoản nhận tiền không hợp lệ');
  if (
    amount !== undefined &&
    (!Number.isInteger(amount) || amount <= 0 || amount > 9_999_999_999_999)
  )
    throw new Error('Số tiền không hợp lệ');

  const beneficiary = tlv('00', bankBin) + tlv('01', accountNo);
  const merchant = tlv('00', NAPAS_GUID) + tlv('01', beneficiary) + tlv('02', SERVICE_TO_ACCOUNT);
  const text = purpose ? sanitizePurpose(purpose) : '';

  const body =
    tlv('00', '01') +
    tlv('01', amount !== undefined ? '12' : '11') +
    tlv('38', merchant) +
    tlv('53', CURRENCY_VND) +
    (amount !== undefined ? tlv('54', String(amount)) : '') +
    tlv('58', COUNTRY_VN) +
    (text ? tlv('62', tlv('08', text)) : '');

  // CRC tính trên cả chuỗi kể cả "6304".
  const withCrcHeader = `${body}6304`;
  return withCrcHeader + crc16(withCrcHeader);
}

/** Đọc chuỗi EMVCo thành danh sách (id, giá trị) — để test / kiểm lại. Sai cấu trúc thì ném lỗi. */
export function parseTlv(text: string): [string, string][] {
  const out: [string, string][] = [];
  let i = 0;
  while (i < text.length) {
    const id = text.slice(i, i + 2);
    const len = Number(text.slice(i + 2, i + 4));
    if (!/^\d{2}$/.test(id) || !Number.isInteger(len) || i + 4 + len > text.length)
      throw new Error(`Sai cấu trúc ở vị trí ${i}`);
    out.push([id, text.slice(i + 4, i + 4 + len)]);
    i += 4 + len;
  }
  return out;
}
