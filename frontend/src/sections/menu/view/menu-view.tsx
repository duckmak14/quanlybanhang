'use client';

import { useMemo, useState } from 'react';

import Tab from '@mui/material/Tab';
import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import Tooltip from '@mui/material/Tooltip';
import Checkbox from '@mui/material/Checkbox';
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

import { fCurrency } from 'src/utils/format-number';

import { useAuthContext } from 'src/auth/hooks';
import {
  useMenu,
  saveItem,
  reorderMenu,
  useStations,
  errorMessage,
  saveCategory,
  saveOptionGroup,
  type MenuReorderKind,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import type { Menu, OptionGroup, MenuCategory, MenuItem as Item } from 'src/types/api';

import { PriceField, ReorderButtons } from '../components';
import { swapIds, neighbor, normalizeSearch } from '../utils';

// ----------------------------------------------------------------------

type TabKey = 'items' | 'groups' | 'categories';

export function MenuView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const { menu, isLoading, mutate } = useMenu(isOwner);
  const [tab, setTab] = useState<TabKey>('items');

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Thực đơn"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Thực đơn' }]}
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      {!isOwner ? (
        <Alert severity="info">
          Chỉ Chủ quán sửa thực đơn. Bật / tắt món ở quán: màn Món theo quán.
        </Alert>
      ) : (
        <>
          <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
            Thực đơn dùng chung cho mọi quán; từng quán tắt món hoặc báo hết món ở màn Món theo
            quán. Món, size, tuỳ chọn không xoá được, chỉ ngừng bán (hoá đơn cũ vẫn giữ đúng tên và
            giá lúc bán).
          </Typography>
          <Tabs value={tab} onChange={(_, v) => setTab(v)} sx={{ mb: 2 }}>
            <Tab value="items" label="Món" />
            <Tab value="groups" label="Tuỳ chọn" />
            <Tab value="categories" label="Danh mục" />
          </Tabs>
          {isLoading || !menu ? (
            <Typography variant="body2">Đang tải…</Typography>
          ) : (
            <>
              {tab === 'items' && <ItemsTab menu={menu} onChanged={mutate} />}
              {tab === 'groups' && <GroupsTab menu={menu} onChanged={mutate} />}
              {tab === 'categories' && <CategoriesTab menu={menu} onChanged={mutate} />}
            </>
          )}
        </>
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

type TabProps = { menu: Menu; onChanged: () => void };

function useReorder(kind: MenuReorderKind, all: { id: string }[], onChanged: () => void) {
  const { enqueueSnackbar } = useSnackbar();
  return (visible: string[], id: string, step: -1 | 1) => {
    const other = neighbor(visible, id, step);
    if (!other) return null;
    return async () => {
      try {
        await reorderMenu(
          kind,
          swapIds(
            all.map((x) => x.id),
            id,
            other
          )
        );
        onChanged();
      } catch (e) {
        enqueueSnackbar(errorMessage(e), { variant: 'error' });
      }
    };
  };
}

const statusLabel = (active: boolean) =>
  active ? <Label color="success">Đang bán</Label> : <Label color="default">Ngừng</Label>;

// ----------------------------------------------------------------------
// Món.

function ItemsTab({ menu, onChanged }: TabProps) {
  const [categoryId, setCategoryId] = useState('all');
  const [query, setQuery] = useState('');
  const [showInactive, setShowInactive] = useState(false);
  const [editing, setEditing] = useState<Item | 'new' | null>(null);
  const move = useReorder('item', menu.items, onChanged);

  const categoryName = (id: string) => menu.categories.find((c) => c.id === id)?.name ?? '?';
  const groupName = (id: string) => menu.optionGroups.find((g) => g.id === id)?.name ?? '?';
  const visible = useMemo(() => {
    const q = normalizeSearch(query);
    return menu.items.filter(
      (i) =>
        (categoryId === 'all' || i.categoryId === categoryId) &&
        (showInactive || i.active) &&
        (!q || normalizeSearch(i.name).includes(q))
    );
  }, [menu.items, categoryId, query, showInactive]);
  const visibleIds = visible.map((i) => i.id);

  if (!menu.categories.length) {
    return (
      <Alert severity="info">
        Tạo danh mục trước (tab Danh mục), ví dụ: Cà phê, Trà, Đồ ăn vặt.
      </Alert>
    );
  }

  return (
    <>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={2}
        sx={{ mb: 2, alignItems: { sm: 'center' } }}
      >
        <TextField
          select
          size="small"
          label="Danh mục"
          value={categoryId}
          onChange={(e) => setCategoryId(e.target.value)}
          sx={{ minWidth: 180 }}
        >
          <MenuItem value="all">Tất cả</MenuItem>
          {menu.categories.map((c) => (
            <MenuItem key={c.id} value={c.id}>
              {c.name}
            </MenuItem>
          ))}
        </TextField>
        <TextField
          size="small"
          label="Tìm món"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <FormControlLabel
          control={
            <Switch checked={showInactive} onChange={(e) => setShowInactive(e.target.checked)} />
          }
          label="Hiện món đã ngừng"
        />
        <Box sx={{ flex: 1 }} />
        <Button
          variant="contained"
          startIcon={<Iconify icon="mingcute:add-line" />}
          onClick={() => setEditing('new')}
        >
          Thêm món
        </Button>
      </Stack>

      <Card>
        <TableContainer>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell width={88} />
                <TableCell>Món</TableCell>
                <TableCell>Size · giá</TableCell>
                <TableCell>Tuỳ chọn</TableCell>
                <TableCell>Trạng thái</TableCell>
                <TableCell width={56} />
              </TableRow>
            </TableHead>
            <TableBody>
              {visible.map((item) => (
                <TableRow key={item.id} hover>
                  <TableCell>
                    <ReorderButtons
                      label={item.name}
                      onUp={move(visibleIds, item.id, -1)}
                      onDown={move(visibleIds, item.id, 1)}
                    />
                  </TableCell>
                  <TableCell>
                    <Typography variant="body2">{item.name}</Typography>
                    <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                      {categoryName(item.categoryId)}
                    </Typography>
                  </TableCell>
                  <TableCell>
                    {item.variants
                      .filter((v) => v.active)
                      .map((v) => `${v.name} ${fCurrency(v.price)}`)
                      .join(' · ')}
                  </TableCell>
                  <TableCell>{item.optionGroupIds.map(groupName).join(', ') || '—'}</TableCell>
                  <TableCell>{statusLabel(item.active)}</TableCell>
                  <TableCell>
                    <Tooltip title="Sửa">
                      <IconButton aria-label={`Sửa ${item.name}`} onClick={() => setEditing(item)}>
                        <Iconify icon="solar:pen-bold" />
                      </IconButton>
                    </Tooltip>
                  </TableCell>
                </TableRow>
              ))}
              {!visible.length && (
                <TableRow>
                  <TableCell colSpan={6}>
                    <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                      Chưa có món nào.
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
      </Card>

      {editing && (
        <ItemDialog
          menu={menu}
          item={editing === 'new' ? null : editing}
          defaultCategoryId={categoryId === 'all' ? menu.categories[0].id : categoryId}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            onChanged();
          }}
        />
      )}
    </>
  );
}

type VariantRow = { key: string; id?: string; name: string; price: number | null; active: boolean };

let rowSeq = 0;
const newKey = () => {
  rowSeq += 1;
  return `new-${rowSeq}`;
};

function ItemDialog({
  menu,
  item,
  defaultCategoryId,
  onClose,
  onSaved,
}: {
  menu: Menu;
  item: Item | null;
  defaultCategoryId: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [categoryId, setCategoryId] = useState(item?.categoryId ?? defaultCategoryId);
  const [name, setName] = useState(item?.name ?? '');
  const [description, setDescription] = useState(item?.description ?? '');
  const [active, setActive] = useState(item?.active ?? true);
  const [variants, setVariants] = useState<VariantRow[]>(
    item
      ? item.variants.map((v) => ({
          key: v.id,
          id: v.id,
          name: v.name,
          price: v.price,
          active: v.active,
        }))
      : [{ key: newKey(), name: 'Mặc định', price: null, active: true }]
  );
  const [groupIds, setGroupIds] = useState<string[]>(item?.optionGroupIds ?? []);
  const [saving, setSaving] = useState(false);

  const setVariant = (key: string, patch: Partial<VariantRow>) =>
    setVariants((rows) => rows.map((r) => (r.key === key ? { ...r, ...patch } : r)));
  const valid =
    !!name.trim() &&
    variants.some((v) => v.active) &&
    variants.every((v) => v.name.trim() && v.price !== null);

  const toggleGroup = (id: string) =>
    setGroupIds((ids) => (ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id]));
  const usableGroups = menu.optionGroups.filter((g) => g.active || groupIds.includes(g.id));

  const save = async () => {
    setSaving(true);
    try {
      await saveItem(item?.id ?? null, {
        categoryId,
        name: name.trim(),
        description: description.trim(),
        active,
        variants: variants.map((v) => ({
          id: v.id,
          name: v.name.trim(),
          price: v.price ?? 0,
          active: v.active,
        })),
        optionGroupIds: groupIds,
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
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>{item ? `Sửa ${item.name}` : 'Thêm món'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2}>
            <TextField
              fullWidth
              label="Tên món"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
            <TextField
              select
              fullWidth
              label="Danh mục"
              value={categoryId}
              onChange={(e) => setCategoryId(e.target.value)}
            >
              {menu.categories
                .filter((c) => c.active || c.id === categoryId)
                .map((c) => (
                  <MenuItem key={c.id} value={c.id}>
                    {c.name}
                  </MenuItem>
                ))}
            </TextField>
          </Stack>
          <TextField
            label="Mô tả (tuỳ chọn)"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            multiline
            minRows={2}
          />

          <Stack spacing={1}>
            <Typography variant="subtitle2">Size và giá</Typography>
            <Typography variant="caption" sx={{ color: 'text.secondary' }}>
              Món một giá: giữ một size tên &quot;Mặc định&quot;. Size đã bán rồi không xoá được,
              chỉ ngừng.
            </Typography>
            {variants.map((v) => (
              <Stack key={v.key} direction="row" spacing={1} sx={{ alignItems: 'center' }}>
                <TextField
                  size="small"
                  label="Size"
                  value={v.name}
                  onChange={(e) => setVariant(v.key, { name: e.target.value })}
                  sx={{ width: 140 }}
                />
                <PriceField
                  size="small"
                  value={v.price}
                  onChange={(price) => setVariant(v.key, { price })}
                />
                {v.id ? (
                  <Tooltip title={v.active ? 'Đang bán' : 'Đã ngừng'}>
                    <Switch
                      checked={v.active}
                      onChange={(e) => setVariant(v.key, { active: e.target.checked })}
                      slotProps={{ input: { 'aria-label': `Bán size ${v.name}` } }}
                    />
                  </Tooltip>
                ) : (
                  <IconButton
                    aria-label={`Bỏ size ${v.name}`}
                    onClick={() => setVariants((rows) => rows.filter((r) => r.key !== v.key))}
                  >
                    <Iconify icon="solar:trash-bin-trash-bold" />
                  </IconButton>
                )}
              </Stack>
            ))}
            <Button
              size="small"
              sx={{ alignSelf: 'flex-start' }}
              startIcon={<Iconify icon="mingcute:add-line" />}
              onClick={() =>
                setVariants((rows) => [
                  ...rows,
                  { key: newKey(), name: '', price: null, active: true },
                ])
              }
            >
              Thêm size
            </Button>
          </Stack>

          <Stack spacing={0.5}>
            <Typography variant="subtitle2">Nhóm tuỳ chọn</Typography>
            {usableGroups.length ? (
              usableGroups.map((g) => (
                <FormControlLabel
                  key={g.id}
                  control={
                    <Checkbox
                      checked={groupIds.includes(g.id)}
                      onChange={() => toggleGroup(g.id)}
                    />
                  }
                  label={`${g.name} (${g.options
                    .filter((o) => o.active)
                    .map((o) => o.name)
                    .join(', ')})`}
                />
              ))
            ) : (
              <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                Chưa có nhóm tuỳ chọn (tab Tuỳ chọn), ví dụ: Đường, Đá, Topping.
              </Typography>
            )}
          </Stack>

          <FormControlLabel
            control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
            label="Đang bán"
          />
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Huỷ
        </Button>
        <Button variant="contained" loading={saving} disabled={!valid} onClick={save}>
          Lưu
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------
// Nhóm tuỳ chọn.

const selectRule = (g: { minSelect: number; maxSelect: number }) => {
  if (g.minSelect === g.maxSelect) return `chọn đúng ${g.minSelect}`;
  if (g.minSelect === 0) return `chọn tối đa ${g.maxSelect}`;
  return `chọn ${g.minSelect}–${g.maxSelect}`;
};

function GroupsTab({ menu, onChanged }: TabProps) {
  const [editing, setEditing] = useState<OptionGroup | 'new' | null>(null);
  const move = useReorder('optionGroup', menu.optionGroups, onChanged);
  const ids = menu.optionGroups.map((g) => g.id);
  const usedBy = (id: string) =>
    menu.items.filter((i) => i.active && i.optionGroupIds.includes(id)).length;

  return (
    <>
      <Stack direction="row" sx={{ mb: 2, justifyContent: 'flex-end' }}>
        <Button
          variant="contained"
          startIcon={<Iconify icon="mingcute:add-line" />}
          onClick={() => setEditing('new')}
        >
          Thêm nhóm tuỳ chọn
        </Button>
      </Stack>
      <Card>
        <TableContainer>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell width={88} />
                <TableCell>Nhóm</TableCell>
                <TableCell>Tuỳ chọn</TableCell>
                <TableCell>Dùng cho</TableCell>
                <TableCell>Trạng thái</TableCell>
                <TableCell width={56} />
              </TableRow>
            </TableHead>
            <TableBody>
              {menu.optionGroups.map((g) => (
                <TableRow key={g.id} hover>
                  <TableCell>
                    <ReorderButtons
                      label={g.name}
                      onUp={move(ids, g.id, -1)}
                      onDown={move(ids, g.id, 1)}
                    />
                  </TableCell>
                  <TableCell>
                    <Typography variant="body2">{g.name}</Typography>
                    <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                      {selectRule(g)}
                    </Typography>
                  </TableCell>
                  <TableCell>
                    {g.options
                      .filter((o) => o.active)
                      .map((o) => (o.priceDelta ? `${o.name} +${fCurrency(o.priceDelta)}` : o.name))
                      .join(' · ')}
                  </TableCell>
                  <TableCell>{usedBy(g.id)} món</TableCell>
                  <TableCell>
                    {g.active ? <Label color="success">Đang dùng</Label> : <Label>Ngừng</Label>}
                  </TableCell>
                  <TableCell>
                    <Tooltip title="Sửa">
                      <IconButton aria-label={`Sửa ${g.name}`} onClick={() => setEditing(g)}>
                        <Iconify icon="solar:pen-bold" />
                      </IconButton>
                    </Tooltip>
                  </TableCell>
                </TableRow>
              ))}
              {!menu.optionGroups.length && (
                <TableRow>
                  <TableCell colSpan={6}>
                    <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                      Chưa có nhóm tuỳ chọn. Ví dụ: Đường (chọn đúng 1: 0%, 50%, 100%), Topping
                      (chọn tối đa 3).
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
      </Card>

      {editing && (
        <GroupDialog
          group={editing === 'new' ? null : editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            onChanged();
          }}
        />
      )}
    </>
  );
}

type OptionRow = {
  key: string;
  id?: string;
  name: string;
  priceDelta: number | null;
  isDefault: boolean;
  active: boolean;
};

function GroupDialog({
  group,
  onClose,
  onSaved,
}: {
  group: OptionGroup | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const [name, setName] = useState(group?.name ?? '');
  const [minSelect, setMinSelect] = useState(group?.minSelect ?? 0);
  const [maxSelect, setMaxSelect] = useState(group?.maxSelect ?? 1);
  const [active, setActive] = useState(group?.active ?? true);
  const [options, setOptions] = useState<OptionRow[]>(
    group
      ? group.options.map((o) => ({
          key: o.id,
          id: o.id,
          name: o.name,
          priceDelta: o.priceDelta,
          isDefault: o.isDefault,
          active: o.active,
        }))
      : [{ key: newKey(), name: '', priceDelta: 0, isDefault: false, active: true }]
  );
  const [saving, setSaving] = useState(false);

  const setOption = (key: string, patch: Partial<OptionRow>) =>
    setOptions((rows) => rows.map((r) => (r.key === key ? { ...r, ...patch } : r)));
  const activeCount = options.filter((o) => o.active).length;
  const rangeError =
    minSelect < 0 || maxSelect < 1 || maxSelect > 20 || minSelect > maxSelect
      ? 'Tối thiểu từ 0, tối đa từ 1 đến 20, tối thiểu không lớn hơn tối đa.'
      : activeCount < Math.max(minSelect, 1)
        ? `Cần ít nhất ${Math.max(minSelect, 1)} tuỳ chọn đang dùng.`
        : options.filter((o) => o.isDefault && o.active).length > maxSelect
          ? 'Số tuỳ chọn mặc định vượt quá số được chọn tối đa.'
          : '';
  const valid =
    !!name.trim() && !rangeError && options.every((o) => o.name.trim() && o.priceDelta !== null);

  const save = async () => {
    setSaving(true);
    try {
      await saveOptionGroup(group?.id ?? null, {
        name: name.trim(),
        minSelect,
        maxSelect,
        active,
        options: options.map((o) => ({
          id: o.id,
          name: o.name.trim(),
          priceDelta: o.priceDelta ?? 0,
          isDefault: o.isDefault,
          active: o.active,
        })),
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
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>{group ? `Sửa ${group.name}` : 'Thêm nhóm tuỳ chọn'}</DialogTitle>
      <DialogContent>
        <Stack spacing={2.5} sx={{ pt: 1 }}>
          <TextField label="Tên nhóm" value={name} onChange={(e) => setName(e.target.value)} />
          <Stack direction="row" spacing={2}>
            <TextField
              type="number"
              label="Chọn tối thiểu"
              value={minSelect}
              onChange={(e) => setMinSelect(Number(e.target.value))}
              helperText="0: không bắt buộc"
            />
            <TextField
              type="number"
              label="Chọn tối đa"
              value={maxSelect}
              onChange={(e) => setMaxSelect(Number(e.target.value))}
            />
          </Stack>
          <Stack spacing={1}>
            <Typography variant="subtitle2">Tuỳ chọn</Typography>
            {options.map((o) => (
              <Stack
                key={o.key}
                direction="row"
                spacing={1}
                sx={{ alignItems: 'center', flexWrap: 'wrap', rowGap: 1 }}
              >
                <TextField
                  size="small"
                  label="Tên"
                  value={o.name}
                  onChange={(e) => setOption(o.key, { name: e.target.value })}
                  sx={{ width: 140 }}
                />
                <PriceField
                  size="small"
                  label="Cộng thêm"
                  value={o.priceDelta}
                  onChange={(priceDelta) => setOption(o.key, { priceDelta })}
                />
                <FormControlLabel
                  control={
                    <Checkbox
                      checked={o.isDefault}
                      onChange={(e) => setOption(o.key, { isDefault: e.target.checked })}
                    />
                  }
                  label="Mặc định"
                />
                {o.id ? (
                  <Tooltip title={o.active ? 'Đang dùng' : 'Đã ngừng'}>
                    <Switch
                      checked={o.active}
                      onChange={(e) => setOption(o.key, { active: e.target.checked })}
                      slotProps={{ input: { 'aria-label': `Dùng tuỳ chọn ${o.name}` } }}
                    />
                  </Tooltip>
                ) : (
                  <IconButton
                    aria-label={`Bỏ tuỳ chọn ${o.name}`}
                    onClick={() => setOptions((rows) => rows.filter((r) => r.key !== o.key))}
                  >
                    <Iconify icon="solar:trash-bin-trash-bold" />
                  </IconButton>
                )}
              </Stack>
            ))}
            <Button
              size="small"
              sx={{ alignSelf: 'flex-start' }}
              startIcon={<Iconify icon="mingcute:add-line" />}
              onClick={() =>
                setOptions((rows) => [
                  ...rows,
                  { key: newKey(), name: '', priceDelta: 0, isDefault: false, active: true },
                ])
              }
            >
              Thêm tuỳ chọn
            </Button>
          </Stack>
          {rangeError && <Alert severity="warning">{rangeError}</Alert>}
          <FormControlLabel
            control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
            label="Đang dùng"
          />
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" onClick={onClose}>
          Huỷ
        </Button>
        <Button variant="contained" loading={saving} disabled={!valid} onClick={save}>
          Lưu
        </Button>
      </DialogActions>
    </Dialog>
  );
}

// ----------------------------------------------------------------------
// Danh mục.

function CategoriesTab({ menu, onChanged }: TabProps) {
  const { enqueueSnackbar } = useSnackbar();
  const [editing, setEditing] = useState<MenuCategory | 'new' | null>(null);
  const [name, setName] = useState('');
  const [active, setActive] = useState(true);
  const [stationId, setStationId] = useState('');
  const [saving, setSaving] = useState(false);
  const { stations } = useStations();
  const move = useReorder('category', menu.categories, onChanged);
  const stationName = (id: string) => stations.find((s) => s.id === id)?.name ?? '—';
  // Chọn được trạm đang dùng, và trạm hiện tại của danh mục (kể cả khi trạm đó đã ngừng).
  const stationOptions = stations.filter(
    (s) => s.active || (editing !== 'new' && editing?.stationId === s.id)
  );
  const ids = menu.categories.map((c) => c.id);
  const itemCount = (id: string) =>
    menu.items.filter((i) => i.active && i.categoryId === id).length;

  const open = (c: MenuCategory | 'new') => {
    setEditing(c);
    setName(c === 'new' ? '' : c.name);
    setActive(c === 'new' ? true : c.active);
    setStationId(c === 'new' ? (stations.find((s) => s.active)?.id ?? '') : c.stationId);
  };

  const save = async () => {
    if (!editing) return;
    setSaving(true);
    try {
      await saveCategory(editing === 'new' ? null : editing.id, {
        name: name.trim(),
        active,
        stationId: stationId || undefined,
      });
      enqueueSnackbar(`Đã lưu ${name.trim()}.`);
      setEditing(null);
      onChanged();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <>
      <Stack direction="row" sx={{ mb: 2, justifyContent: 'flex-end' }}>
        <Button
          variant="contained"
          startIcon={<Iconify icon="mingcute:add-line" />}
          onClick={() => open('new')}
        >
          Thêm danh mục
        </Button>
      </Stack>
      <Card>
        <TableContainer>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell width={88} />
                <TableCell>Danh mục</TableCell>
                <TableCell>Trạm</TableCell>
                <TableCell>Số món đang bán</TableCell>
                <TableCell>Trạng thái</TableCell>
                <TableCell width={56} />
              </TableRow>
            </TableHead>
            <TableBody>
              {menu.categories.map((c) => (
                <TableRow key={c.id} hover>
                  <TableCell>
                    <ReorderButtons
                      label={c.name}
                      onUp={move(ids, c.id, -1)}
                      onDown={move(ids, c.id, 1)}
                    />
                  </TableCell>
                  <TableCell>{c.name}</TableCell>
                  <TableCell>{stationName(c.stationId)}</TableCell>
                  <TableCell>{itemCount(c.id)}</TableCell>
                  <TableCell>
                    {c.active ? <Label color="success">Hiện</Label> : <Label>Ẩn</Label>}
                  </TableCell>
                  <TableCell>
                    <Tooltip title="Sửa">
                      <IconButton aria-label={`Sửa ${c.name}`} onClick={() => open(c)}>
                        <Iconify icon="solar:pen-bold" />
                      </IconButton>
                    </Tooltip>
                  </TableCell>
                </TableRow>
              ))}
              {!menu.categories.length && (
                <TableRow>
                  <TableCell colSpan={6}>
                    <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                      Chưa có danh mục.
                    </Typography>
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </TableContainer>
      </Card>

      <Dialog open={!!editing} onClose={() => setEditing(null)} fullWidth maxWidth="xs">
        <DialogTitle>{editing === 'new' ? 'Thêm danh mục' : 'Sửa danh mục'}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField
              label="Tên danh mục"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
            <TextField
              select
              label="Trạm nhận món"
              value={stationId}
              onChange={(e) => setStationId(e.target.value)}
              helperText="Món của danh mục được báo tới màn Bếp / Bar của trạm này."
            >
              {stationOptions.map((s) => (
                <MenuItem key={s.id} value={s.id}>
                  {s.name}
                  {!s.active && ' (đã ngừng)'}
                </MenuItem>
              ))}
            </TextField>
            <FormControlLabel
              control={<Switch checked={active} onChange={(e) => setActive(e.target.checked)} />}
              label="Hiện ở màn gọi món"
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button color="inherit" variant="outlined" onClick={() => setEditing(null)}>
            Huỷ
          </Button>
          <Button variant="contained" loading={saving} disabled={!name.trim()} onClick={save}>
            Lưu
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
