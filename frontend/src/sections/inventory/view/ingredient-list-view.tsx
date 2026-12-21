'use client';

import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import TableContainer from '@mui/material/TableContainer';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { errorMessage, useIngredients, createIngredient, updateIngredient } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { type BaseUnit, type Ingredient, BASE_UNIT_LABELS } from 'src/types/api';

import { TOUCH_SX, QuantityField, StockMinDialog } from '../components';
import {
  unitLabel,
  validateUnits,
  MAX_UNIT_NAME,
  type UnitDraft,
  MAX_UNIT_FACTOR,
  filterIngredients,
} from '../utils';

// ----------------------------------------------------------------------

export function IngredientListView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const canSetMin = user?.role === 'Owner' || user?.role === 'Manager';
  const { ingredients, isLoading, mutate } = useIngredients();

  const [query, setQuery] = useState('');
  const [showInactive, setShowInactive] = useState(false);
  const [editing, setEditing] = useState<Ingredient | 'new' | null>(null);
  const [minFor, setMinFor] = useState<Ingredient | null>(null);

  const visible = useMemo(
    () => filterIngredients(ingredients, { query, showInactive }),
    [ingredients, query, showInactive]
  );

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Nguyên liệu"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Kho' },
          { name: 'Nguyên liệu' },
        ]}
        action={
          isOwner && (
            <Button
              variant="contained"
              size="large"
              startIcon={<Iconify icon="mingcute:add-line" />}
              onClick={() => setEditing('new')}
            >
              Thêm nguyên liệu
            </Button>
          )
        }
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
        Nguyên liệu dùng chung cho mọi quán. Số lượng tính theo đơn vị gốc (g, ml, cái); đơn vị nhập
        (bao, thùng…) dùng khi nhập kho.
        {!isOwner && ' Chỉ Chủ quán thêm / sửa nguyên liệu.'}
      </Typography>

      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={2}
        sx={{ mb: 2, alignItems: { sm: 'center' } }}
      >
        <TextField
          label="Tìm nguyên liệu"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <FormControlLabel
          control={
            <Switch checked={showInactive} onChange={(e) => setShowInactive(e.target.checked)} />
          }
          label="Hiện nguyên liệu đã ngừng"
        />
      </Stack>

      <Card>
        <TableContainer>
          <Table>
            <TableHead>
              <TableRow>
                <TableCell>Nguyên liệu</TableCell>
                <TableCell>Đơn vị gốc</TableCell>
                <TableCell>Đơn vị nhập</TableCell>
                <TableCell>Trạng thái</TableCell>
                {(isOwner || canSetMin) && <TableCell width={120} />}
              </TableRow>
            </TableHead>
            <TableBody>
              {visible.map((i) => (
                <TableRow key={i.id} hover>
                  <TableCell>
                    <Typography variant="subtitle2">{i.name}</Typography>
                  </TableCell>
                  <TableCell>{BASE_UNIT_LABELS[i.baseUnit]}</TableCell>
                  <TableCell>
                    {i.units.map((u) => unitLabel(u, i.baseUnit)).join(' · ') || '—'}
                  </TableCell>
                  <TableCell>
                    {i.active ? (
                      <Label color="success">Đang dùng</Label>
                    ) : (
                      <Label color="default">Ngừng</Label>
                    )}
                  </TableCell>
                  {(isOwner || canSetMin) && (
                    <TableCell align="right" sx={{ whiteSpace: 'nowrap' }}>
                      {canSetMin && (
                        <Tooltip title="Mức tồn tối thiểu">
                          <IconButton
                            sx={TOUCH_SX}
                            aria-label={`Mức tối thiểu ${i.name}`}
                            onClick={() => setMinFor(i)}
                          >
                            <Iconify icon="solar:bell-bing-bold" />
                          </IconButton>
                        </Tooltip>
                      )}
                      {isOwner && (
                        <Tooltip title="Sửa">
                          <IconButton
                            sx={TOUCH_SX}
                            aria-label={`Sửa ${i.name}`}
                            onClick={() => setEditing(i)}
                          >
                            <Iconify icon="solar:pen-bold" />
                          </IconButton>
                        </Tooltip>
                      )}
                    </TableCell>
                  )}
                </TableRow>
              ))}
              {!visible.length && (
                <TableRow>
                  <TableCell colSpan={5}>
                    <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                      {isLoading ? 'Đang tải…' : 'Chưa có nguyên liệu nào.'}
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
      </Card>

      {editing && (
        <IngredientDialog
          ingredient={editing === 'new' ? null : editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            mutate();
          }}
        />
      )}
      {minFor && <StockMinDialog ingredient={minFor} onClose={() => setMinFor(null)} />}
    </Container>
  );
}

// ----------------------------------------------------------------------

type UnitRow = UnitDraft & { key: string };

let rowSeq = 0;
const newKey = () => {
  rowSeq += 1;
  return `u-${rowSeq}`;
};

function IngredientDialog({
  ingredient,
  onClose,
  onSaved,
}: {
  ingredient: Ingredient | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [name, setName] = useState(ingredient?.name ?? '');
  const [baseUnit, setBaseUnit] = useState<BaseUnit>(ingredient?.baseUnit ?? 'g');
  const [active, setActive] = useState(ingredient?.active ?? true);
  const [units, setUnits] = useState<UnitRow[]>(
    ingredient?.units.map((u) => ({ key: u.id, name: u.name, factor: u.factor })) ?? []
  );
  const [saving, setSaving] = useState(false);

  const unitError = validateUnits(units);
  const valid = !!name.trim() && !unitError;
  const setUnit = (key: string, patch: Partial<UnitRow>) =>
    setUnits((rows) => rows.map((r) => (r.key === key ? { ...r, ...patch } : r)));

  const save = async () => {
    setSaving(true);
    try {
      const input = {
        name: name.trim(),
        baseUnit,
        active,
        units: units.map((u) => ({ name: u.name.trim(), factor: u.factor ?? 0 })),
      };
      if (ingredient) await updateIngredient(ingredient.id, input);
      else await createIngredient(input);
      enqueueSnackbar(`Đã lưu ${input.name}.`);
      onSaved();
    } catch (e) {
      // Ví dụ: ngừng dùng khi còn trong công thức, đổi đơn vị gốc khi đã có phiếu kho, trùng tên.
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>{ingredient ? `Sửa ${ingredient.name}` : 'Thêm nguyên liệu'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
            <TextField
              fullWidth
              label="Tên nguyên liệu"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
            <TextField
              select
              label="Đơn vị gốc"
              value={baseUnit}
              onChange={(e) => setBaseUnit(e.target.value as BaseUnit)}
              helperText={ingredient ? 'Không đổi được khi đã có phiếu kho' : ' '}
              sx={{ minWidth: 160 }}
            >
              {(Object.keys(BASE_UNIT_LABELS) as BaseUnit[]).map((u) => (
                <MenuItem key={u} value={u}>
                  {BASE_UNIT_LABELS[u]}
                </MenuItem>
              ))}
            </TextField>
          </Stack>

          <Stack spacing={1}>
            <Typography variant="subtitle2">Đơn vị nhập (tuỳ chọn)</Typography>
            <Typography variant="caption" sx={{ color: 'text.secondary' }}>
              Ví dụ: bao = 25.000 g, thùng = 24 cái. Hệ số là số {BASE_UNIT_LABELS[baseUnit]} trong
              một đơn vị.
            </Typography>
            {units.map((u) => (
              <Stack key={u.key} direction="row" spacing={1} sx={{ alignItems: 'flex-start' }}>
                <TextField
                  label="Tên"
                  value={u.name}
                  onChange={(e) => setUnit(u.key, { name: e.target.value })}
                  slotProps={{ htmlInput: { maxLength: MAX_UNIT_NAME } }}
                  sx={{ width: 140 }}
                />
                <QuantityField
                  label="Hệ số"
                  value={u.factor}
                  onChange={(factor) => setUnit(u.key, { factor })}
                  unit={baseUnit}
                  min={2}
                  max={MAX_UNIT_FACTOR}
                  sx={{ flex: 1 }}
                />
                <IconButton
                  sx={TOUCH_SX}
                  aria-label={`Xoá đơn vị ${u.name}`}
                  onClick={() => setUnits((rows) => rows.filter((r) => r.key !== u.key))}
                >
                  <Iconify icon="solar:trash-bin-trash-bold" />
                </IconButton>
              </Stack>
            ))}
            <Box>
              <Button
                startIcon={<Iconify icon="mingcute:add-line" />}
                onClick={() =>
                  setUnits((rows) => [...rows, { key: newKey(), name: '', factor: null }])
                }
                sx={TOUCH_SX}
              >
                Thêm đơn vị nhập
              </Button>
            </Box>
            {units.length > 0 && unitError && <Alert severity="warning">{unitError}</Alert>}
          </Stack>

          {ingredient && (
            <FormControlLabel
              control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
              label={active ? 'Đang dùng' : 'Ngừng dùng (ẩn khỏi phiếu kho mới)'}
            />
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" size="large" onClick={onClose}>
          Huỷ
        </Button>
        <Button variant="contained" size="large" loading={saving} disabled={!valid} onClick={save}>
          {ingredient ? 'Lưu' : 'Tạo'}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
