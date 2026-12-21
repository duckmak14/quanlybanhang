// ----------------------------------------------------------------------
// Hàm thuần cho màn Tồn kho / Phiếu kho (có test): giá vốn, lọc tồn, dòng phiếu nháp, kiểm form, quyền giao diện.
// ----------------------------------------------------------------------

import type { StockDocInput, StockDocLineInput } from 'src/api/tenant';

import type {
  BaseUnit,
  StockRow,
  UserRole,
  Ingredient,
  WasteReason,
  StockDocKind,
  StockDocLine,
  StockDocDetail,
} from 'src/types/api';

import { formatQuantity } from './utils';
import { normalizeSearch } from '../menu/utils';

/** Giới hạn backend (`routes/stock_docs.rs`). */
export const MAX_DOC_LINES = 200;
export const MAX_INPUT_QUANTITY = 1_000_000_000;
export const MAX_BASE_QUANTITY = 1_000_000_000_000;
export const MAX_AMOUNT = 1_000_000_000_000;
export const MAX_LINE_NOTE = 200;
export const MAX_DOC_NOTE = 500;
export const MAX_INVOICE_NO = 50;

/** 35000 → "35.000 đ"; âm giữ dấu. */
export function formatMoney(value: number): string {
  return `${value.toLocaleString('vi-VN')} đ`;
}

/** "450.000", "450000 đ" → 450000. Không phải số nguyên trong [0, max] → null. */
export function parseMoney(text: string, max = MAX_AMOUNT): number | null {
  const digits = text.replace(/[\s.,đ₫]/gi, '');
  if (!/^\d+$/.test(digits)) return null;
  const value = Number(digits);
  return value <= max ? value : null;
}

/**
 * Giá vốn (`avgCostPerK` = đồng / 1.000 đơn vị gốc) → chữ theo đơn vị dễ đọc:
 * g → "đ/kg", ml → "đ/l", cái → "đ/cái" (chia 1.000, làm tròn).
 */
export function formatCost(avgCostPerK: number, unit: BaseUnit): string {
  if (unit === 'pcs') return `${formatMoney(Math.round(avgCostPerK / 1000))}/cái`;
  return `${formatMoney(avgCostPerK)}/${unit === 'g' ? 'kg' : 'l'}`;
}

/** Biến động / chênh lệch có dấu: +1,5 kg, −200 g, 0 g. */
export function formatDelta(quantity: number, unit: BaseUnit): string {
  if (quantity > 0) return `+${formatQuantity(quantity, unit)}`;
  if (quantity < 0) return `−${formatQuantity(-quantity, unit)}`;
  return formatQuantity(0, unit);
}

// ----------------------------------------------------------------------
// Tồn kho.

export type StockFilter = { query: string; belowMinOnly: boolean; showInactive: boolean };

/**
 * Lọc tồn: tìm theo tên; `belowMinOnly` giữ dòng dưới mức hoặc âm; nguyên liệu ngừng dùng ẩn trừ khi `showInactive`
 * hoặc còn tồn khác 0 (để không giấu hàng còn trong kho). Dòng âm / dưới mức đưa lên đầu, còn lại giữ thứ tự backend.
 */
export function filterStock(rows: StockRow[], { query, belowMinOnly, showInactive }: StockFilter) {
  const q = normalizeSearch(query);
  const alert = (r: StockRow) => r.belowMin || r.quantity < 0;
  return rows
    .filter(
      (r) =>
        (showInactive || r.active || r.quantity !== 0) &&
        (!belowMinOnly || alert(r)) &&
        (!q || normalizeSearch(r.name).includes(q))
    )
    .map((r, i) => ({ r, i }))
    .sort((a, b) => Number(alert(b.r)) - Number(alert(a.r)) || a.i - b.i)
    .map(({ r }) => r);
}

/** Tổng giá trị tồn (bỏ dòng `null` — Nhân viên không có giá trị). */
export function totalStockValue(rows: StockRow[]): number {
  return rows.reduce((sum, r) => sum + (r.value ?? 0), 0);
}

// ----------------------------------------------------------------------
// Quyền giao diện (Q13; quyền thật ở backend).

const isManagerRole = (role: UserRole | undefined) => role === 'Owner' || role === 'Manager';

/** Loại phiếu được tạo: Quản lý trở lên mọi loại; Nhân viên chỉ kiểm / huỷ. */
export function creatableKinds(role: UserRole | undefined): StockDocKind[] {
  return isManagerRole(role) ? ['receipt', 'waste', 'count', 'transfer'] : ['count', 'waste'];
}

export type DocPermissions = {
  /** Sửa / xoá nháp. */
  canEdit: boolean;
  canComplete: boolean;
  /** Huỷ phiếu đã hoàn tất. */
  canCancel: boolean;
};

/**
 * Quyền trên một phiếu. `myShopIds`: quán được làm việc (`me.shops`). Thao tác chỉ ở quán phiếu (quán gửi với phiếu
 * chuyển); quán nhận chỉ xem. Nháp: người tạo hoặc Quản lý. Hoàn tất / huỷ: Quản lý trở lên.
 */
export function docPermissions(
  doc: Pick<StockDocDetail, 'shopId' | 'status' | 'createdBy'>,
  user: { id: string; role: UserRole } | null | undefined,
  myShopIds: string[]
): DocPermissions {
  const atShop = !!user && myShopIds.includes(doc.shopId);
  const manager = atShop && isManagerRole(user?.role);
  return {
    canEdit: doc.status === 'draft' && atShop && (manager || doc.createdBy === user?.id),
    canComplete: doc.status === 'draft' && manager,
    canCancel: doc.status === 'done' && manager,
  };
}

// ----------------------------------------------------------------------
// Dòng phiếu đang sửa.

export type LineDraft = {
  /** Khoá React (dòng mới chưa có id). */
  key: string;
  ingredientId: string | null;
  /** Đơn vị nhập; `null` = đơn vị gốc. */
  unitId: string | null;
  /** Theo đơn vị đang chọn (nhập / huỷ / chuyển). */
  inputQuantity: number | null;
  /** Thành tiền dòng (nhập). */
  amount: number | null;
  /** Số đếm được, đơn vị gốc (kiểm). */
  counted: number | null;
  reason: WasteReason | null;
  note: string;
};

let keySeq = 0;
const newKey = () => {
  keySeq += 1;
  return `new-${keySeq}`;
};

export function emptyLine(kind: StockDocKind): LineDraft {
  return {
    key: newKey(),
    ingredientId: null,
    unitId: null,
    inputQuantity: null,
    amount: null,
    counted: null,
    reason: kind === 'waste' ? 'spoiled' : null,
    note: '',
  };
}

/**
 * Dòng phiếu đã lưu → dòng sửa. Backend chỉ chụp tên + hệ số đơn vị (không lưu id), nên tìm lại đơn vị theo tên +
 * hệ số trong nguyên liệu hiện tại. Không tìm thấy (đơn vị đã đổi / xoá) → `missingUnit`: người dùng phải chọn lại.
 */
export function draftFromLine(
  line: StockDocLine,
  ingredients: Pick<Ingredient, 'id' | 'units'>[]
): LineDraft & { missingUnit: boolean } {
  let unitId: string | null = null;
  let missingUnit = false;
  if (line.unitName !== null) {
    const units = ingredients.find((i) => i.id === line.ingredientId)?.units ?? [];
    const unit = units.find((u) => u.name === line.unitName && u.factor === line.unitFactor);
    if (unit) unitId = unit.id;
    else missingUnit = true;
  }
  return {
    key: line.id,
    ingredientId: line.ingredientId,
    unitId,
    inputQuantity: missingUnit ? null : line.inputQuantity,
    amount: line.amount,
    counted: line.counted,
    reason: line.reason,
    note: line.note ?? '',
    missingUnit,
  };
}

/** Hệ số của đơn vị đang chọn (1 = đơn vị gốc). */
export function unitFactorOf(
  draft: Pick<LineDraft, 'unitId'>,
  ingredient: Pick<Ingredient, 'units'> | undefined
): number {
  if (!draft.unitId) return 1;
  return ingredient?.units.find((u) => u.id === draft.unitId)?.factor ?? 1;
}

/** Đơn giá theo đơn vị đang nhập (Q20): thành tiền / số lượng, làm tròn; thiếu số → null. */
export function unitPrice(amount: number | null, inputQuantity: number | null): number | null {
  if (amount === null || !inputQuantity) return null;
  return Math.round(amount / inputQuantity);
}

/** Dòng gửi backend: chỉ trường thuộc loại phiếu (trường thừa → 400). Gọi sau `validateDocLines`. */
export function toLineInput(kind: StockDocKind, d: LineDraft): StockDocLineInput {
  const ingredientId = d.ingredientId ?? '';
  const note = d.note.trim() || null;
  switch (kind) {
    case 'receipt':
      return { ingredientId, unitId: d.unitId, inputQuantity: d.inputQuantity, amount: d.amount };
    case 'waste':
      return {
        ingredientId,
        unitId: d.unitId,
        inputQuantity: d.inputQuantity,
        reason: d.reason,
        note,
      };
    case 'transfer':
      return { ingredientId, unitId: d.unitId, inputQuantity: d.inputQuantity };
    default:
      return { ingredientId, counted: d.counted, note };
  }
}

export type HeaderDraft = {
  toShopId: string | null;
  supplierId: string | null;
  supplierInvoiceNo: string;
  /** `yyyy-mm-dd` hoặc rỗng. */
  supplierInvoiceDate: string;
  note: string;
};

/** Đầu phiếu gửi backend: NCC chỉ phiếu nhập, quán nhận chỉ phiếu chuyển. */
export function toDocInput(
  kind: StockDocKind,
  header: HeaderDraft,
  lines: LineDraft[]
): StockDocInput {
  return {
    toShopId: kind === 'transfer' ? header.toShopId : null,
    supplierId: kind === 'receipt' ? header.supplierId : null,
    supplierInvoiceNo: kind === 'receipt' ? header.supplierInvoiceNo.trim() || null : null,
    supplierInvoiceDate: kind === 'receipt' ? header.supplierInvoiceDate || null : null,
    note: header.note.trim() || null,
    lines: lines.map((l) => toLineInput(kind, l)),
  };
}

/** Lỗi đầu tiên của đầu phiếu, hoặc null. */
export function validateDocHeader(
  kind: StockDocKind,
  header: HeaderDraft,
  shopId: string
): string | null {
  if (kind === 'transfer') {
    if (!header.toShopId) return 'Chọn quán nhận.';
    if (header.toShopId === shopId) return 'Quán nhận phải khác quán gửi.';
  }
  if (header.note.trim().length > MAX_DOC_NOTE)
    return `Ghi chú phiếu tối đa ${MAX_DOC_NOTE} ký tự.`;
  if (kind === 'receipt' && header.supplierInvoiceNo.trim().length > MAX_INVOICE_NO) {
    return `Số hoá đơn NCC tối đa ${MAX_INVOICE_NO} ký tự.`;
  }
  return null;
}

/**
 * Lỗi đầu tiên của các dòng, hoặc null. Khớp kiểm của backend. `forComplete`: hoàn tất cần ít nhất một dòng
 * (lưu nháp rỗng được).
 */
export function validateDocLines(
  kind: StockDocKind,
  lines: LineDraft[],
  ingredients: Pick<Ingredient, 'id' | 'name' | 'active' | 'units' | 'baseUnit'>[],
  { forComplete = false } = {}
): string | null {
  if (forComplete && !lines.length) return 'Phiếu chưa có dòng nào.';
  if (lines.length > MAX_DOC_LINES) return `Tối đa ${MAX_DOC_LINES} dòng mỗi phiếu.`;
  const seen = new Set<string>();
  for (const l of lines) {
    if (!l.ingredientId) return 'Chọn nguyên liệu cho mọi dòng.';
    const ing = ingredients.find((i) => i.id === l.ingredientId);
    const name = ing?.name ?? 'Nguyên liệu';
    if (seen.has(l.ingredientId)) return `${name} bị lặp, gộp thành một dòng.`;
    seen.add(l.ingredientId);
    if (ing && !ing.active) return `${name} đã ngừng dùng, bỏ dòng này.`;
    if (l.note.trim().length > MAX_LINE_NOTE)
      return `Ghi chú ${name} tối đa ${MAX_LINE_NOTE} ký tự.`;
    if (kind === 'count') {
      if (l.counted === null || l.counted < 0 || l.counted > MAX_BASE_QUANTITY) {
        return `Nhập số đếm được của ${name}.`;
      }
      continue;
    }
    if (l.inputQuantity === null || l.inputQuantity < 1 || l.inputQuantity > MAX_INPUT_QUANTITY) {
      return `Số lượng ${name} phải là số nguyên dương.`;
    }
    if (l.inputQuantity * unitFactorOf(l, ing) > MAX_BASE_QUANTITY) {
      return `Số lượng ${name} quá lớn.`;
    }
    if (kind === 'receipt' && (l.amount === null || l.amount < 0 || l.amount > MAX_AMOUNT)) {
      return `Nhập thành tiền của ${name}.`;
    }
    if (kind === 'waste') {
      if (!l.reason) return `Chọn lý do huỷ ${name}.`;
      if (l.reason === 'other' && !l.note.trim()) return `Lý do "Khác" của ${name} cần ghi chú.`;
    }
  }
  return null;
}

/** Tổng thành tiền các dòng (phiếu nhập đang sửa). */
export function totalAmount(lines: Pick<LineDraft, 'amount'>[]): number {
  return lines.reduce((sum, l) => sum + (l.amount ?? 0), 0);
}

/** Chênh lệch kiểm kho (đếm − máy); chưa hoàn tất → null. */
export function countDifference(line: Pick<StockDocLine, 'counted' | 'expected'>): number | null {
  if (line.counted === null || line.expected === null) return null;
  return line.counted - line.expected;
}

/** Mã phiếu đọc từ `?doc=` trên thanh địa chỉ (link từ thẻ kho). */
export function docIdFromSearch(search: string): string | null {
  const id = new URLSearchParams(search).get('doc');
  return id && /^[0-9a-f-]{36}$/i.test(id) ? id : null;
}
