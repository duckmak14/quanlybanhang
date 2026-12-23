'use client';

import qrcode from 'qrcode-generator';
import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import ToggleButton from '@mui/material/ToggleButton';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import InputAdornment from '@mui/material/InputAdornment';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';

import { openShift, errorMessage } from 'src/api/tenant';

import { useSnackbar } from 'src/components/snackbar';

import type { CashShift } from 'src/types/api';

import { buildVietQr } from './vietqr';
import type { PaperWidth } from './utils';
import { MAX_CASH, parseMoney, PAPER_WIDTH_KEY, parsePaperWidth } from './utils';

// ----------------------------------------------------------------------

/**
 * Ô nhập tiền (đồng), điều khiển hoàn toàn từ `value`: đang gõ thì giữ chữ đã gõ, rời ô thì hiện "50.000".
 * Không hợp lệ → `onChange(null)`.
 */
export function MoneyField({
  value,
  onChange,
  label,
  max = MAX_CASH,
  error,
  helperText,
  autoFocus,
  size = 'small',
}: {
  value: number | null;
  onChange: (value: number | null) => void;
  label: string;
  max?: number;
  error?: boolean;
  helperText?: React.ReactNode;
  autoFocus?: boolean;
  size?: 'small' | 'medium';
}) {
  const [typing, setTyping] = useState<string | null>(null);
  const text = typing ?? (value === null ? '' : value.toLocaleString('vi-VN'));
  return (
    <TextField
      size={size}
      label={label}
      value={text}
      autoFocus={autoFocus}
      fullWidth
      error={error || (!!text && parseMoney(text, max) === null)}
      helperText={helperText}
      onFocus={(e) => {
        setTyping(text);
        e.target.select();
      }}
      onBlur={() => setTyping(null)}
      onChange={(e) => {
        setTyping(e.target.value);
        onChange(parseMoney(e.target.value, max));
      }}
      slotProps={{
        htmlInput: { inputMode: 'numeric' },
        input: { endAdornment: <InputAdornment position="end">đ</InputAdornment> },
      }}
    />
  );
}

// ----------------------------------------------------------------------

/** Ảnh QR vẽ bằng SVG ngay trên máy (gói `qrcode-generator`), mức sửa lỗi M, viền trắng 4 ô. */
export function QrCode({ text, size = 200 }: { text: string; size?: number | string }) {
  const { path, count } = useMemo(() => {
    const qr = qrcode(0, 'M');
    qr.addData(text, 'Byte');
    qr.make();
    const n = qr.getModuleCount();
    let d = '';
    for (let row = 0; row < n; row += 1) {
      for (let col = 0; col < n; col += 1) {
        if (qr.isDark(row, col)) d += `M${col} ${row}h1v1h-1z`;
      }
    }
    return { path: d, count: n };
  }, [text]);
  const quiet = 4;
  const box = count + quiet * 2;
  return (
    <svg
      role="img"
      aria-label="Mã QR"
      width={size}
      height={size}
      viewBox={`${-quiet} ${-quiet} ${box} ${box}`}
      shapeRendering="crispEdges"
      style={{ display: 'block' }}
    >
      <rect x={-quiet} y={-quiet} width={box} height={box} fill="#fff" />
      <path d={path} fill="#000" />
    </svg>
  );
}

/** Mã VietQR kèm thông tin để đối chiếu; `account` phải qua `isValidBankAccount` trước. */
export function TransferQr({
  account,
  amount,
  purpose,
  note,
}: {
  account: {
    bankBin: string | null;
    bankAccountNo: string | null;
    bankAccountName: string | null;
  };
  amount: number;
  purpose: string;
  note: string;
}) {
  const text = buildVietQr({
    bankBin: account.bankBin!,
    accountNo: account.bankAccountNo!,
    amount,
    purpose,
  });
  return (
    <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ alignItems: 'center' }}>
      <Box
        sx={{
          p: 0.5,
          bgcolor: '#fff',
          borderRadius: 1,
          border: (t) => `solid 1px ${t.palette.divider}`,
        }}
      >
        <QrCode text={text} size={180} />
      </Box>
      <Stack spacing={0.5} sx={{ minWidth: 0 }}>
        <Typography variant="subtitle2">Quét bằng app ngân hàng</Typography>
        <Typography variant="body2">{account.bankAccountName || '—'}</Typography>
        <Typography variant="body2">
          STK {account.bankAccountNo} · BIN {account.bankBin}
        </Typography>
        <Typography variant="body2">Số tiền: {amount.toLocaleString('vi-VN')} đ</Typography>
        <Typography variant="body2">Nội dung: {purpose}</Typography>
        <Typography variant="caption" sx={{ color: 'text.secondary' }}>
          {note}
        </Typography>
      </Stack>
    </Stack>
  );
}

// ----------------------------------------------------------------------

/** Khổ giấy in của máy này (Q29), lưu localStorage. */
export function usePaperWidth() {
  const [width, setWidth] = useState<PaperWidth>(() =>
    typeof window === 'undefined' ? 80 : parsePaperWidth(localStorage.getItem(PAPER_WIDTH_KEY))
  );
  const change = (value: PaperWidth) => {
    localStorage.setItem(PAPER_WIDTH_KEY, String(value));
    setWidth(value);
  };
  return [width, change] as const;
}

export function PaperWidthToggle({
  value,
  onChange,
}: {
  value: PaperWidth;
  onChange: (value: PaperWidth) => void;
}) {
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
      <Typography variant="caption" sx={{ color: 'text.secondary', whiteSpace: 'nowrap' }}>
        Khổ giấy
      </Typography>
      <ToggleButtonGroup
        exclusive
        size="small"
        value={value}
        onChange={(_, v: PaperWidth | null) => v && onChange(v)}
      >
        <ToggleButton value={58}>58 mm</ToggleButton>
        <ToggleButton value={80}>80 mm</ToggleButton>
      </ToggleButtonGroup>
    </Stack>
  );
}

// ----------------------------------------------------------------------

/** Mở ca thu ngân: nhập tiền đầu ca (Q20). */
export function OpenShiftDialog({
  shopId,
  onOpened,
  onClose,
}: {
  shopId: string;
  onOpened: (shift: CashShift) => void;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [cash, setCash] = useState<number | null>(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    if (cash === null) return;
    setBusy(true);
    setError(null);
    try {
      const shift = await openShift(shopId, cash);
      enqueueSnackbar('Đã mở ca');
      onOpened(shift);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>Mở ca thu ngân</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Đếm tiền lẻ có sẵn trong két rồi nhập vào. Mỗi quán chỉ có một ca đang mở.
          </Typography>
          <MoneyField label="Tiền đầu ca" value={cash} onChange={setCash} autoFocus size="medium" />
          {error && (
            <Typography variant="body2" sx={{ color: 'error.main' }}>
              {error}
            </Typography>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" onClick={onClose}>
          Đóng
        </Button>
        <Button variant="contained" disabled={cash === null || busy} onClick={submit}>
          Mở ca
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------

/** Khoảng ngày làm việc `yyyy-mm-dd` (backend giới hạn tối đa 31 ngày). */
export function DateRange({
  value,
  onChange,
}: {
  value: { from: string; to: string };
  onChange: (value: { from: string; to: string }) => void;
}) {
  return (
    <Stack direction="row" spacing={1}>
      <TextField
        size="small"
        type="date"
        label="Từ ngày"
        value={value.from}
        onChange={(e) => e.target.value && onChange({ ...value, from: e.target.value })}
        slotProps={{ inputLabel: { shrink: true } }}
      />
      <TextField
        size="small"
        type="date"
        label="Đến ngày"
        value={value.to}
        onChange={(e) => e.target.value && onChange({ ...value, to: e.target.value })}
        slotProps={{ inputLabel: { shrink: true } }}
      />
    </Stack>
  );
}
