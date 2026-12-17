'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import CardActionArea from '@mui/material/CardActionArea';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { saveArea, saveTable, errorMessage, reorderTables, useShopTables } from 'src/api/tenant';

import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { swapIds, neighbor } from 'src/sections/menu/utils';
import { ShopSelect, ReorderButtons, useSelectedShop } from 'src/sections/menu/components';

import type { Area, DiningTable } from 'src/types/api';

// ----------------------------------------------------------------------

const NO_AREA = '';

/** Khu vực và bàn của từng quán. Mọi người ở quán xem; Chủ quán / Quản lý sửa. */
export function TablesView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const canManage = user?.role === 'Owner' || user?.role === 'Manager';
  const { enqueueSnackbar } = useSnackbar();
  const { shops, shopId, select } = useSelectedShop();
  const { areas, tables, isLoading, mutate } = useShopTables(shopId);
  const [showInactive, setShowInactive] = useState(false);
  const [editingArea, setEditingArea] = useState<Area | 'new' | null>(null);
  const [editingTable, setEditingTable] = useState<DiningTable | { areaId: string | null } | null>(
    null
  );

  const visibleAreas = areas.filter((a) => showInactive || a.active);
  const sections: { area: Area | null; tables: DiningTable[] }[] = [
    ...visibleAreas.map((area) => ({ area, tables: tables.filter((t) => t.areaId === area.id) })),
    {
      area: null,
      tables: tables.filter((t) => !t.areaId || !areas.some((a) => a.id === t.areaId)),
    },
  ]
    .map((s) => ({ ...s, tables: s.tables.filter((t) => showInactive || t.active) }))
    .filter((s) => s.area || s.tables.length);

  const move = (
    kind: 'area' | 'table',
    all: { id: string }[],
    visible: string[],
    id: string,
    step: -1 | 1
  ) => {
    const other = neighbor(visible, id, step);
    if (!other || !shopId || !canManage) return null;
    return async () => {
      try {
        await reorderTables(
          shopId,
          kind,
          swapIds(
            all.map((x) => x.id),
            id,
            other
          )
        );
        mutate();
      } catch (e) {
        enqueueSnackbar(errorMessage(e), { variant: 'error' });
      }
    };
  };
  const areaIds = visibleAreas.map((a) => a.id);

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Bàn"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Bàn' }]}
        action={
          canManage &&
          shopId && (
            <Stack direction="row" spacing={1}>
              <Button variant="outlined" onClick={() => setEditingArea('new')}>
                Thêm khu vực
              </Button>
              <Button
                variant="contained"
                startIcon={<Iconify icon="mingcute:add-line" />}
                onClick={() => setEditingTable({ areaId: visibleAreas[0]?.id ?? null })}
              >
                Thêm bàn
              </Button>
            </Stack>
          )
        }
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      {!shopId ? (
        <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
      ) : (
        <>
          <Stack
            direction={{ xs: 'column', sm: 'row' }}
            spacing={2}
            sx={{ mb: 2, alignItems: { sm: 'center' } }}
          >
            <ShopSelect shops={shops} value={shopId} onChange={select} />
            <FormControlLabel
              control={
                <Switch
                  checked={showInactive}
                  onChange={(e) => setShowInactive(e.target.checked)}
                />
              }
              label="Hiện bàn / khu vực đã ngừng"
            />
          </Stack>

          {isLoading ? (
            <Typography variant="body2">Đang tải…</Typography>
          ) : !sections.length ? (
            <Alert severity="info">
              Quán chưa có bàn. Quán chỉ bán mang đi thì không cần bàn.
              {canManage && ' Ví dụ khu vực: Tầng 1, Sân vườn; bàn: B1, B2…'}
            </Alert>
          ) : (
            <Stack spacing={3}>
              {sections.map(({ area, tables: list }) => {
                const ids = list.map((t) => t.id);
                return (
                  <Box key={area?.id ?? 'none'}>
                    <Stack direction="row" spacing={1} sx={{ mb: 1, alignItems: 'center' }}>
                      <Typography
                        variant="subtitle1"
                        sx={{ opacity: area && !area.active ? 0.6 : 1 }}
                      >
                        {area ? area.name : 'Không thuộc khu vực'}
                        {area && !area.active && ' (đã ngừng)'}
                      </Typography>
                      {area && canManage && (
                        <>
                          <ReorderButtons
                            label={area.name}
                            onUp={move('area', areas, areaIds, area.id, -1)}
                            onDown={move('area', areas, areaIds, area.id, 1)}
                          />
                          <Tooltip title="Sửa khu vực">
                            <IconButton
                              size="small"
                              aria-label={`Sửa ${area.name}`}
                              onClick={() => setEditingArea(area)}
                            >
                              <Iconify icon="solar:pen-bold" />
                            </IconButton>
                          </Tooltip>
                        </>
                      )}
                    </Stack>
                    <Box
                      sx={{
                        display: 'grid',
                        gap: 1.5,
                        gridTemplateColumns: 'repeat(auto-fill, minmax(120px, 1fr))',
                      }}
                    >
                      {list.map((t) => (
                        <Card key={t.id} sx={{ opacity: t.active ? 1 : 0.5 }}>
                          <CardActionArea
                            disabled={!canManage}
                            onClick={() => setEditingTable(t)}
                            sx={{ p: 2, textAlign: 'center' }}
                          >
                            <Typography variant="h6">{t.name}</Typography>
                            <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                              {t.seats ? `${t.seats} ghế` : ' '}
                            </Typography>
                          </CardActionArea>
                          {canManage && (
                            <Stack direction="row" sx={{ justifyContent: 'center', pb: 0.5 }}>
                              <IconButton
                                size="small"
                                aria-label={`Đưa ${t.name} lên trước`}
                                disabled={!neighbor(ids, t.id, -1)}
                                onClick={() => move('table', tables, ids, t.id, -1)?.()}
                              >
                                <Iconify icon="eva:arrow-ios-back-fill" />
                              </IconButton>
                              <IconButton
                                size="small"
                                aria-label={`Đưa ${t.name} ra sau`}
                                disabled={!neighbor(ids, t.id, 1)}
                                onClick={() => move('table', tables, ids, t.id, 1)?.()}
                              >
                                <Iconify icon="eva:arrow-ios-forward-fill" />
                              </IconButton>
                            </Stack>
                          )}
                        </Card>
                      ))}
                      {!list.length && (
                        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                          Chưa có bàn.
                        </Typography>
                      )}
                    </Box>
                  </Box>
                );
              })}
            </Stack>
          )}
        </>
      )}

      {shopId && editingArea && (
        <AreaDialog
          shopId={shopId}
          area={editingArea === 'new' ? null : editingArea}
          onClose={() => setEditingArea(null)}
          onSaved={() => {
            setEditingArea(null);
            mutate();
          }}
        />
      )}
      {shopId && editingTable && (
        <TableDialog
          shopId={shopId}
          areas={areas}
          table={'id' in editingTable ? editingTable : null}
          defaultAreaId={editingTable.areaId}
          onClose={() => setEditingTable(null)}
          onSaved={() => {
            setEditingTable(null);
            mutate();
          }}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

function AreaDialog({
  shopId,
  area,
  onClose,
  onSaved,
}: {
  shopId: string;
  area: Area | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [name, setName] = useState(area?.name ?? '');
  const [active, setActive] = useState(area?.active ?? true);
  const [saving, setSaving] = useState(false);

  const save = async () => {
    setSaving(true);
    try {
      await saveArea(shopId, area?.id ?? null, { name: name.trim(), active });
      enqueueSnackbar(`Đã lưu ${name.trim()}.`);
      onSaved();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>{area ? 'Sửa khu vực' : 'Thêm khu vực'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <TextField label="Tên khu vực" value={name} onChange={(e) => setName(e.target.value)} />
          {area && (
            <FormControlLabel
              control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
              label="Đang dùng"
            />
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Huỷ
        </Button>
        <Button variant="contained" loading={saving} disabled={!name.trim()} onClick={save}>
          Lưu
        </Button>
      </DialogActions>
    </Dialog>
  );
}

function TableDialog({
  shopId,
  areas,
  table,
  defaultAreaId,
  onClose,
  onSaved,
}: {
  shopId: string;
  areas: Area[];
  table: DiningTable | null;
  defaultAreaId: string | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [name, setName] = useState(table?.name ?? '');
  const [areaId, setAreaId] = useState(
    table ? (table.areaId ?? NO_AREA) : (defaultAreaId ?? NO_AREA)
  );
  const [seats, setSeats] = useState(table?.seats ? String(table.seats) : '');
  const [active, setActive] = useState(table?.active ?? true);
  const [saving, setSaving] = useState(false);

  const seatsNumber = seats.trim() ? Number(seats) : null;
  const seatsValid =
    seatsNumber === null ||
    (Number.isInteger(seatsNumber) && seatsNumber >= 1 && seatsNumber <= 100);

  const save = async () => {
    setSaving(true);
    try {
      await saveTable(shopId, table?.id ?? null, {
        name: name.trim(),
        areaId: areaId || null,
        seats: seatsNumber,
        active,
      });
      enqueueSnackbar(`Đã lưu ${name.trim()}.`);
      onSaved();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="xs">
      <DialogTitle>{table ? `Sửa ${table.name}` : 'Thêm bàn'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <TextField label="Tên bàn" value={name} onChange={(e) => setName(e.target.value)} />
          <TextField
            select
            label="Khu vực"
            value={areaId}
            onChange={(e) => setAreaId(e.target.value)}
          >
            <MenuItem value={NO_AREA}>Không thuộc khu vực</MenuItem>
            {areas
              .filter((a) => a.active || a.id === areaId)
              .map((a) => (
                <MenuItem key={a.id} value={a.id}>
                  {a.name}
                </MenuItem>
              ))}
          </TextField>
          <TextField
            label="Số ghế (tuỳ chọn)"
            value={seats}
            onChange={(e) => setSeats(e.target.value)}
            error={!seatsValid}
            helperText={seatsValid ? ' ' : 'Từ 1 đến 100.'}
            slotProps={{ htmlInput: { inputMode: 'numeric' } }}
          />
          {table && (
            <FormControlLabel
              control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
              label="Đang dùng"
            />
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Huỷ
        </Button>
        <Button
          variant="contained"
          loading={saving}
          disabled={!name.trim() || !seatsValid}
          onClick={save}
        >
          Lưu
        </Button>
      </DialogActions>
    </Dialog>
  );
}
