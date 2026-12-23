'use client';

import { useState } from 'react';

import Card from '@mui/material/Card';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Switch from '@mui/material/Switch';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';
import FormControlLabel from '@mui/material/FormControlLabel';

import { useAllowanceTypes, createAllowanceType, updateAllowanceType } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import { type AllowanceType, type AllowanceBasis, ALLOWANCE_BASIS_LABELS } from 'src/types/api';

import { PayActionDialog } from './components';
import { LoadState } from '../reports/components';
import { TOUCH_SX } from '../inventory/components';

// ----------------------------------------------------------------------

/** Danh mục phụ cấp: thêm, sửa, ngừng dùng (không xoá, phiếu cũ vẫn cần tên). */
export function AllowanceTypesTab() {
  const { allowanceTypes, error, isLoading, mutate } = useAllowanceTypes(true);
  const [editing, setEditing] = useState<AllowanceType | 'new' | null>(null);

  return (
    <>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={2}
        sx={{ mb: 2, alignItems: { sm: 'center' }, justifyContent: 'space-between' }}
      >
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          Các loại phụ cấp của cửa hàng. Số tiền đặt riêng cho từng người ở tab Nhân viên.
        </Typography>
        <Button
          variant="contained"
          startIcon={<Iconify icon="mingcute:add-line" />}
          onClick={() => setEditing('new')}
          sx={{ flexShrink: 0 }}
        >
          Thêm loại
        </Button>
      </Stack>
      <LoadState isLoading={isLoading} error={error} />
      {!isLoading && !error && (
        <Card>
          <TableContainer>
            <Table>
              <TableHead>
                <TableRow>
                  <TableCell>Phụ cấp</TableCell>
                  <TableCell>Cách tính</TableCell>
                  <TableCell>Trạng thái</TableCell>
                  <TableCell width={64} />
                </TableRow>
              </TableHead>
              <TableBody>
                {allowanceTypes.map((t) => (
                  <TableRow key={t.id} hover>
                    <TableCell sx={{ overflowWrap: 'anywhere' }}>{t.name}</TableCell>
                    <TableCell>{ALLOWANCE_BASIS_LABELS[t.basis]}</TableCell>
                    <TableCell>
                      {t.active ? (
                        <Label color="success">Đang dùng</Label>
                      ) : (
                        <Label>Đã ngừng</Label>
                      )}
                    </TableCell>
                    <TableCell>
                      <Tooltip title="Sửa">
                        <IconButton
                          aria-label={`Sửa ${t.name}`}
                          onClick={() => setEditing(t)}
                          sx={TOUCH_SX}
                        >
                          <Iconify icon="solar:pen-bold" />
                        </IconButton>
                      </Tooltip>
                    </TableCell>
                  </TableRow>
                ))}
                {!allowanceTypes.length && (
                  <TableRow>
                    <TableCell colSpan={4}>
                      <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                        Chưa có loại phụ cấp, ví dụ: Ăn trưa, Gửi xe, Điện thoại.
                      </Typography>
                    </TableCell>
                  </TableRow>
                )}
              </TableBody>
            </Table>
          </TableContainer>
        </Card>
      )}
      {editing && (
        <AllowanceTypeDialog
          type={editing === 'new' ? null : editing}
          onSaved={mutate}
          onClose={() => setEditing(null)}
        />
      )}
    </>
  );
}

function AllowanceTypeDialog({
  type,
  onSaved,
  onClose,
}: {
  type: AllowanceType | null;
  onSaved: () => Promise<unknown>;
  onClose: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [name, setName] = useState(type?.name ?? '');
  const [basis, setBasis] = useState<AllowanceBasis>(type?.basis ?? 'monthly');
  const [active, setActive] = useState(type?.active ?? true);

  return (
    <PayActionDialog
      title={type ? 'Sửa loại phụ cấp' : 'Thêm loại phụ cấp'}
      submitLabel="Lưu"
      disabled={!name.trim()}
      onClose={onClose}
      onSubmit={async () => {
        const input = { name: name.trim(), basis, active };
        const saved = await (type
          ? updateAllowanceType(type.id, input)
          : createAllowanceType(input));
        await onSaved();
        enqueueSnackbar(`Đã lưu ${saved.name}.`);
      }}
    >
      <TextField
        label="Tên phụ cấp"
        value={name}
        onChange={(e) => setName(e.target.value)}
        slotProps={{ htmlInput: { maxLength: 50 } }}
      />
      <TextField
        select
        label="Cách tính"
        value={basis}
        onChange={(e) => setBasis(e.target.value as AllowanceBasis)}
        helperText={
          type
            ? 'Đã gán cho nhân viên thì không đổi được cách tính.'
            : 'Theo ngày đi làm: nhân với số ngày có chấm công trong tháng.'
        }
      >
        {(Object.keys(ALLOWANCE_BASIS_LABELS) as AllowanceBasis[]).map((b) => (
          <MenuItem key={b} value={b}>
            {ALLOWANCE_BASIS_LABELS[b]}
          </MenuItem>
        ))}
      </TextField>
      {type && (
        <>
          <FormControlLabel
            control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
            label="Đang dùng"
          />
          {!active && (
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              Ngừng dùng: không gán mới được. Người đang hưởng vẫn hưởng cho tới khi dừng ở từng
              người.
            </Typography>
          )}
        </>
      )}
    </PayActionDialog>
  );
}
