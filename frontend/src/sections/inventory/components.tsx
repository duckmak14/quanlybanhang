'use client';

import { useState } from 'react';

import Stack from '@mui/material/Stack';
import Alert from '@mui/material/Alert';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import InputAdornment from '@mui/material/InputAdornment';

import { setStockMin, errorMessage } from 'src/api/tenant';

import { useSnackbar } from 'src/components/snackbar';

import { type BaseUnit, type Ingredient, BASE_UNIT_LABELS } from 'src/types/api';

import { useSelectedShop } from '../menu/components';
import { MAX_STOCK_MIN, formatQuantity, parseWholeNumber } from './utils';

// ----------------------------------------------------------------------

/** Nút chạm lớn cho máy tính bảng. */
export const TOUCH_SX = { minWidth: 44, minHeight: 44 };

/** Ô nhập số nguyên theo đơn vị gốc; dưới ô hiện dạng dễ đọc ("= 1,5 kg"). `onChange(null)` khi không hợp lệ. */
export function QuantityField({
  value,
  onChange,
  unit,
  min,
  max,
  label = 'Lượng',
  size,
  sx,
}: {
  value: number | null;
  onChange: (value: number | null) => void;
  unit: BaseUnit;
  min: number;
  max: number;
  label?: string;
  size?: 'small' | 'medium';
  sx?: object;
}) {
  const [text, setText] = useState(value === null ? '' : String(value));
  const parsed = parseWholeNumber(text, min, max);

  return (
    <TextField
      size={size}
      label={label}
      value={text}
      error={!!text && parsed === null}
      helperText={
        parsed !== null && parsed >= 1000 && unit !== 'pcs'
          ? `= ${formatQuantity(parsed, unit)}`
          : ' '
      }
      onChange={(e) => {
        setText(e.target.value);
        onChange(parseWholeNumber(e.target.value, min, max));
      }}
      slotProps={{
        htmlInput: { inputMode: 'numeric' },
        input: {
          endAdornment: <InputAdornment position="end">{BASE_UNIT_LABELS[unit]}</InputAdornment>,
        },
      }}
      sx={sx}
    />
  );
}

/**
 * Đặt / bỏ mức tồn tối thiểu của một nguyên liệu ở một quán (Quản lý ở quán được gán, Chủ quán mọi quán).
 * Chưa đọc được mức hiện tại (API xem tồn thuộc phần tồn kho), nên ô để trống: nhập mức mới hoặc bấm "Bỏ mức".
 */
export function StockMinDialog({
  ingredient,
  onClose,
}: {
  ingredient: Ingredient;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const { shops, shopId, select } = useSelectedShop();
  const [value, setValue] = useState<number | null>(null);
  const [saving, setSaving] = useState(false);
  const shopName = shops.find((s) => s.id === shopId)?.name ?? '';

  const save = async (minQuantity: number | null) => {
    if (!shopId) return;
    setSaving(true);
    try {
      await setStockMin(shopId, ingredient.id, minQuantity);
      enqueueSnackbar(
        minQuantity === null
          ? `Đã bỏ mức tối thiểu ${ingredient.name} ở ${shopName}.`
          : `Mức tối thiểu ${ingredient.name} ở ${shopName}: ${formatQuantity(minQuantity, ingredient.baseUnit)}.`
      );
      onClose();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>Mức tồn tối thiểu · {ingredient.name}</DialogTitle>
      <DialogContent>
        {!shopId ? (
          <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
        ) : (
          <Stack spacing={2} sx={{ pt: 1 }}>
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              Tồn dưới mức này sẽ tô đỏ ở màn Tồn kho. Mỗi quán một mức riêng
              {shops.length === 1 && ` (đang đặt cho ${shopName})`}.
            </Typography>
            {shops.length > 1 && (
              <TextField
                select
                label="Quán"
                value={shopId}
                onChange={(e) => select(e.target.value)}
              >
                {shops.map((s) => (
                  <MenuItem key={s.id} value={s.id}>
                    {s.name}
                  </MenuItem>
                ))}
              </TextField>
            )}
            <QuantityField
              label="Mức mới"
              value={value}
              onChange={setValue}
              unit={ingredient.baseUnit}
              min={0}
              max={MAX_STOCK_MIN}
            />
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Đóng
        </Button>
        <Button color="error" disabled={!shopId || saving} onClick={() => save(null)}>
          Bỏ mức
        </Button>
        <Button
          variant="contained"
          loading={saving}
          disabled={!shopId || value === null}
          onClick={() => save(value)}
        >
          Lưu
        </Button>
      </DialogActions>
    </Dialog>
  );
}
