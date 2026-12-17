'use client';

import Alert from '@mui/material/Alert';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';

import { useCopyToClipboard } from 'src/hooks/use-copy-to-clipboard';

import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

// ----------------------------------------------------------------------

type Props = {
  /** Có `password` thì mở. */
  password?: string;
  username?: string;
  /** Ghi thêm, ví dụ mã cửa hàng cần gửi kèm. */
  note?: string;
  onClose: () => void;
};

/** Mật khẩu tạm chỉ hiện một lần (tạo tài khoản / đặt lại mật khẩu / tạo cửa hàng). */
export function TemporaryPasswordDialog({ password, username, note, onClose }: Props) {
  const { copy } = useCopyToClipboard();
  const { enqueueSnackbar } = useSnackbar();

  return (
    <Dialog open={!!password} onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>Mật khẩu tạm của {username}</DialogTitle>
      <DialogContent>
        <Alert severity="warning" sx={{ mb: 2 }}>
          Mật khẩu chỉ hiện một lần. Gửi cho người dùng qua kênh riêng; họ phải đổi ở lần đăng nhập
          đầu.
          {note && ` ${note}`}
        </Alert>
        <TextField
          fullWidth
          value={password ?? ''}
          slotProps={{
            input: {
              readOnly: true,
              sx: { fontFamily: 'monospace' },
              endAdornment: (
                <IconButton
                  aria-label="Chép mật khẩu tạm"
                  onClick={() => {
                    copy(password ?? '');
                    enqueueSnackbar('Đã chép mật khẩu tạm');
                  }}
                >
                  <Iconify icon="solar:copy-bold" />
                </IconButton>
              ),
            },
          }}
        />
      </DialogContent>
      <DialogActions>
        <Button variant="contained" onClick={onClose}>
          Đã lưu mật khẩu
        </Button>
      </DialogActions>
    </Dialog>
  );
}
