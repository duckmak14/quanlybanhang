'use client';

import { useState } from 'react';

import Stack from '@mui/material/Stack';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import InputAdornment from '@mui/material/InputAdornment';

import { useAuthContext } from 'src/auth/hooks';

import Iconify from 'src/components/iconify';

import { parsePrice, formatPriceInput } from './utils';

// ----------------------------------------------------------------------

const LAST_SHOP_KEY = 'lastShopId';

/** Quán đang chọn trong các màn theo quán; nhớ lựa chọn cuối. `initial`: quán mở sẵn từ liên kết. Chỉ có quán được làm việc (Chủ quán: mọi quán). */
export function useSelectedShop(initial?: string | null) {
  const { user } = useAuthContext();
  const shops = user?.shops ?? [];
  const [chosen, setChosen] = useState<string | null>(() =>
    typeof window === 'undefined' ? null : (initial ?? localStorage.getItem(LAST_SHOP_KEY))
  );
  const shopId = shops.find((s) => s.id === chosen)?.id ?? shops[0]?.id ?? null;

  const select = (id: string) => {
    localStorage.setItem(LAST_SHOP_KEY, id);
    setChosen(id);
  };

  return { shops, shopId, select };
}

export function ShopSelect({
  shops,
  value,
  onChange,
}: {
  shops: { id: string; name: string }[];
  value: string | null;
  onChange: (id: string) => void;
}) {
  if (shops.length <= 1) return null;
  return (
    <TextField
      select
      size="small"
      label="Quán"
      value={value ?? ''}
      onChange={(e) => onChange(e.target.value)}
      sx={{ minWidth: 200 }}
    >
      {shops.map((s) => (
        <MenuItem key={s.id} value={s.id}>
          {s.name}
        </MenuItem>
      ))}
    </TextField>
  );
}

/** Ô nhập giá (đồng): gõ tự do, hiện dạng "35.000"; `onChange(null)` khi không hợp lệ. Giá trị đầu đọc một lần khi gắn
 * (đổi món khác: dùng `key` mới). */
export function PriceField({
  value,
  onChange,
  label = 'Giá',
  size,
}: {
  value: number | null;
  onChange: (value: number | null) => void;
  label?: string;
  size?: 'small' | 'medium';
}) {
  const [text, setText] = useState(value === null ? '' : formatPriceInput(value));

  return (
    <TextField
      size={size}
      label={label}
      value={text}
      error={!!text && parsePrice(text) === null}
      onChange={(e) => {
        setText(e.target.value);
        onChange(parsePrice(e.target.value));
      }}
      onBlur={() => {
        const parsed = parsePrice(text);
        if (parsed !== null) setText(formatPriceInput(parsed));
      }}
      slotProps={{
        htmlInput: { inputMode: 'numeric' },
        input: { endAdornment: <InputAdornment position="end">đ</InputAdornment> },
      }}
    />
  );
}

/** Nút lên / xuống đổi thứ tự hiển thị. */
export function ReorderButtons({
  label,
  onUp,
  onDown,
}: {
  label: string;
  onUp: (() => void) | null;
  onDown: (() => void) | null;
}) {
  return (
    <Stack direction="row">
      <IconButton
        size="small"
        aria-label={`Đưa ${label} lên`}
        disabled={!onUp}
        onClick={onUp ?? undefined}
      >
        <Iconify icon="eva:arrow-ios-upward-fill" />
      </IconButton>
      <IconButton
        size="small"
        aria-label={`Đưa ${label} xuống`}
        disabled={!onDown}
        onClick={onDown ?? undefined}
      >
        <Iconify icon="eva:arrow-ios-downward-fill" />
      </IconButton>
    </Stack>
  );
}
