// ----------------------------------------------------------------------
// Hàm thuần cho các màn Kho (có test): hiển thị số lượng, đọc số người gõ, kiểm form, lọc danh sách.
// ----------------------------------------------------------------------

import type { Recipes, BaseUnit, Supplier, Ingredient, RecipeLine } from 'src/types/api';

import { normalizeSearch } from '../menu/utils';

/** Giới hạn backend: lượng công thức, hệ số đơn vị nhập. */
export const MAX_RECIPE_QUANTITY = 1_000_000_000;
export const MAX_UNIT_FACTOR = 1_000_000_000;
export const MAX_STOCK_MIN = 1_000_000_000_000;
export const MAX_UNITS = 20;
export const MAX_RECIPE_LINES = 50;
export const MAX_UNIT_NAME = 30;

const BIG_UNIT: Record<BaseUnit, string | null> = { g: 'kg', ml: 'l', pcs: null };
const SMALL_UNIT: Record<BaseUnit, string> = { g: 'g', ml: 'ml', pcs: 'cái' };

/**
 * Số lượng theo đơn vị gốc → chữ dễ đọc: từ 1.000 g / ml trở lên đổi sang kg / l.
 * 1500 g → "1,5 kg"; 250 ml → "250 ml"; 3 cái → "3 cái"; âm giữ dấu.
 */
export function formatQuantity(quantity: number, unit: BaseUnit): string {
  const big = BIG_UNIT[unit];
  if (big && Math.abs(quantity) >= 1000) {
    return `${(quantity / 1000).toLocaleString('vi-VN', { maximumFractionDigits: 3 })} ${big}`;
  }
  return `${quantity.toLocaleString('vi-VN')} ${SMALL_UNIT[unit]}`;
}

/** "1.500", " 1500 ", "1,500" → 1500. Không phải số nguyên dương trong [min, max] → null. */
export function parseWholeNumber(text: string, min: number, max: number): number | null {
  const digits = text.replace(/[\s.,]/g, '');
  if (!/^\d+$/.test(digits)) return null;
  const value = Number(digits);
  return value >= min && value <= max ? value : null;
}

/** Một đơn vị nhập đang sửa trong form (hệ số null = chưa hợp lệ). */
export type UnitDraft = { name: string; factor: number | null };

/** Lỗi đầu tiên của danh sách đơn vị nhập, hoặc null nếu hợp lệ. Khớp kiểm của backend. */
export function validateUnits(units: UnitDraft[]): string | null {
  if (units.length > MAX_UNITS) return `Tối đa ${MAX_UNITS} đơn vị nhập.`;
  const seen = new Set<string>();
  for (const u of units) {
    const name = u.name.trim();
    if (!name) return 'Tên đơn vị nhập không được trống.';
    if (name.length > MAX_UNIT_NAME) return `Tên đơn vị tối đa ${MAX_UNIT_NAME} ký tự.`;
    const key = name.toLowerCase();
    if (seen.has(key)) return `Đơn vị "${name}" bị trùng.`;
    seen.add(key);
    if (u.factor === null || u.factor < 2 || u.factor > MAX_UNIT_FACTOR) {
      return `Hệ số của "${name}" phải là số nguyên từ 2 trở lên.`;
    }
  }
  return null;
}

/** Một dòng công thức đang sửa (nguyên liệu / lượng null = chưa chọn / chưa hợp lệ). */
export type RecipeLineDraft = { ingredientId: string | null; quantity: number | null };

/** Lỗi đầu tiên của công thức đang sửa, hoặc null. Danh sách rỗng hợp lệ (= bỏ công thức). */
export function validateRecipeLines(
  lines: RecipeLineDraft[],
  ingredients: Pick<Ingredient, 'id' | 'name' | 'active'>[]
): string | null {
  if (lines.length > MAX_RECIPE_LINES) return `Tối đa ${MAX_RECIPE_LINES} nguyên liệu.`;
  const seen = new Set<string>();
  for (const l of lines) {
    if (!l.ingredientId) return 'Chọn nguyên liệu cho mọi dòng.';
    const ing = ingredients.find((i) => i.id === l.ingredientId);
    const name = ing?.name ?? 'Nguyên liệu';
    if (seen.has(l.ingredientId)) return `${name} bị lặp, gộp thành một dòng.`;
    seen.add(l.ingredientId);
    if (ing && !ing.active) return `${name} đã ngừng dùng, bỏ dòng này hoặc dùng lại nguyên liệu.`;
    if (l.quantity === null || l.quantity < 1 || l.quantity > MAX_RECIPE_QUANTITY) {
      return `Lượng ${name} phải là số nguyên dương.`;
    }
  }
  return null;
}

/** "Cà phê 20 g · Sữa đặc 30 ml"; rỗng → "". */
export function recipeSummary(
  lines: Pick<RecipeLine, 'ingredientName' | 'quantity' | 'baseUnit'>[]
) {
  return lines
    .map((l) => `${l.ingredientName} ${formatQuantity(l.quantity, l.baseUnit)}`)
    .join(' · ');
}

/** "bao = 25 kg" cho một đơn vị nhập. */
export function unitLabel(unit: { name: string; factor: number }, baseUnit: BaseUnit) {
  return `${unit.name} = ${formatQuantity(unit.factor, baseUnit)}`;
}

// ----------------------------------------------------------------------
// Lọc.

export function filterIngredients(
  list: Ingredient[],
  { query, showInactive }: { query: string; showInactive: boolean }
) {
  const q = normalizeSearch(query);
  return list.filter(
    (i) => (showInactive || i.active) && (!q || normalizeSearch(i.name).includes(q))
  );
}

export function filterSuppliers(
  list: Supplier[],
  { query, showInactive }: { query: string; showInactive: boolean }
) {
  const q = normalizeSearch(query);
  return list.filter(
    (s) =>
      (showInactive || s.active) &&
      (!q || normalizeSearch(`${s.name} ${s.phone ?? ''}`).includes(q))
  );
}

export type RecipeFilter = { query: string; missingOnly: boolean; showInactive: boolean };

/**
 * Lọc công thức: tìm theo tên món / nhóm (hoặc tên size / tuỳ chọn); `missingOnly` chỉ giữ size / tuỳ chọn chưa có
 * công thức; ẩn món / nhóm / size / tuỳ chọn đã ngừng trừ khi `showInactive`. Món / nhóm không còn dòng nào bị bỏ.
 */
export function filterRecipes(
  recipes: Recipes,
  { query, missingOnly, showInactive }: RecipeFilter
) {
  const q = normalizeSearch(query);
  const pick = <T extends { name: string; active: boolean }>(
    parent: T,
    targets: Recipes['items'][number]['variants']
  ) => {
    if (!showInactive && !parent.active) return [];
    const parentHit = !q || normalizeSearch(parent.name).includes(q);
    return targets.filter(
      (t) =>
        (showInactive || t.active) &&
        (!missingOnly || !t.hasRecipe) &&
        (parentHit || normalizeSearch(t.name).includes(q))
    );
  };
  return {
    items: recipes.items
      .map((item) => ({ ...item, variants: pick(item, item.variants) }))
      .filter((item) => item.variants.length > 0),
    optionGroups: recipes.optionGroups
      .map((g) => ({ ...g, options: pick(g, g.options) }))
      .filter((g) => g.options.length > 0),
  };
}

/** Số size / tuỳ chọn đang bán (món / nhóm cũng đang bán) chưa có công thức. */
export function countMissingRecipes(recipes: Recipes) {
  const count = (parentActive: boolean, targets: { active: boolean; hasRecipe: boolean }[]) =>
    parentActive ? targets.filter((t) => t.active && !t.hasRecipe).length : 0;
  return (
    recipes.items.reduce((n, i) => n + count(i.active, i.variants), 0) +
    recipes.optionGroups.reduce((n, g) => n + count(g.active, g.options), 0)
  );
}
