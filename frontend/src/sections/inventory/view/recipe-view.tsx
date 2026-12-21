'use client';

import { useMemo, useState } from 'react';

import Tab from '@mui/material/Tab';
import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Switch from '@mui/material/Switch';
import Divider from '@mui/material/Divider';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import CardHeader from '@mui/material/CardHeader';
import ButtonBase from '@mui/material/ButtonBase';
import DialogTitle from '@mui/material/DialogTitle';
import Autocomplete from '@mui/material/Autocomplete';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { saveRecipe, useRecipes, errorMessage, useIngredients } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import type { Ingredient, RecipeTarget } from 'src/types/api';

import { TOUCH_SX, QuantityField } from '../components';
import {
  filterRecipes,
  recipeSummary,
  MAX_RECIPE_LINES,
  countMissingRecipes,
  MAX_RECIPE_QUANTITY,
  validateRecipeLines,
  type RecipeLineDraft,
} from '../utils';

// ----------------------------------------------------------------------

type TabKey = 'items' | 'options';

/** Đích đang sửa: một size của món hoặc một tuỳ chọn. */
type Editing = { kind: 'variant' | 'option'; parentName: string; target: RecipeTarget };

export function RecipeView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const isOwner = user?.role === 'Owner';
  const canView = isOwner || user?.role === 'Manager';
  const { recipes, isLoading, mutate } = useRecipes(canView);

  const [tab, setTab] = useState<TabKey>('items');
  const [query, setQuery] = useState('');
  const [missingOnly, setMissingOnly] = useState(false);
  const [showInactive, setShowInactive] = useState(false);
  const [editing, setEditing] = useState<Editing | null>(null);

  const visible = useMemo(
    () => recipes && filterRecipes(recipes, { query, missingOnly, showInactive }),
    [recipes, query, missingOnly, showInactive]
  );
  const missing = recipes ? countMissingRecipes(recipes) : 0;

  const groups =
    visible &&
    (tab === 'items'
      ? visible.items.map((i) => ({
          id: i.id,
          name: i.name,
          active: i.active,
          kind: 'variant' as const,
          targets: i.variants,
        }))
      : visible.optionGroups.map((g) => ({
          id: g.id,
          name: g.name,
          active: g.active,
          kind: 'option' as const,
          targets: g.options,
        })));

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Công thức"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Kho' },
          { name: 'Công thức' },
        ]}
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      {!canView ? (
        <Alert severity="info">Chỉ Chủ quán và Quản lý xem công thức.</Alert>
      ) : (
        <>
          <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
            Thanh toán đơn sẽ trừ kho theo công thức của size đã bán, cộng công thức của từng tuỳ
            chọn (dùng chung mọi size). Món chưa có công thức vẫn bán được, chỉ không trừ kho.
            {!isOwner && ' Chỉ Chủ quán sửa công thức.'}
          </Typography>

          {missing > 0 && (
            <Alert severity="warning" sx={{ mb: 2 }}>
              {missing} size / tuỳ chọn đang bán chưa có công thức.
            </Alert>
          )}

          <Tabs value={tab} onChange={(_, v) => setTab(v)} sx={{ mb: 2 }}>
            <Tab value="items" label="Món" />
            <Tab value="options" label="Tuỳ chọn" />
          </Tabs>

          <Stack
            direction={{ xs: 'column', sm: 'row' }}
            spacing={2}
            sx={{ mb: 2, alignItems: { sm: 'center' }, flexWrap: 'wrap' }}
          >
            <TextField
              label={tab === 'items' ? 'Tìm món / size' : 'Tìm nhóm / tuỳ chọn'}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            <FormControlLabel
              control={
                <Switch checked={missingOnly} onChange={(e) => setMissingOnly(e.target.checked)} />
              }
              label="Chỉ chưa có công thức"
            />
            <FormControlLabel
              control={
                <Switch
                  checked={showInactive}
                  onChange={(e) => setShowInactive(e.target.checked)}
                />
              }
              label="Hiện đã ngừng bán"
            />
          </Stack>

          {isLoading || !groups ? (
            <Typography variant="body2">Đang tải…</Typography>
          ) : (
            <Stack spacing={2}>
              {groups.map((g) => (
                <Card key={g.id}>
                  <CardHeader
                    title={g.name}
                    action={!g.active && <Label color="default">Ngừng bán</Label>}
                    sx={{ pb: 1 }}
                  />
                  {g.targets.map((t, idx) => (
                    <Box key={t.id}>
                      {idx > 0 && <Divider />}
                      <ButtonBase
                        disabled={!isOwner}
                        onClick={() => setEditing({ kind: g.kind, parentName: g.name, target: t })}
                        aria-label={isOwner ? `Sửa công thức ${g.name} ${t.name}` : undefined}
                        sx={{
                          width: 1,
                          minHeight: 56,
                          px: 3,
                          py: 1.5,
                          justifyContent: 'flex-start',
                          textAlign: 'left',
                          '&:hover': { bgcolor: isOwner ? 'action.hover' : undefined },
                        }}
                      >
                        <Stack
                          direction={{ xs: 'column', sm: 'row' }}
                          spacing={{ xs: 0.5, sm: 2 }}
                          sx={{ flex: 1, alignItems: { sm: 'center' } }}
                        >
                          <Typography variant="subtitle2" sx={{ minWidth: 140 }}>
                            {t.name}
                            {!t.active && (
                              <Label color="default" sx={{ ml: 1 }}>
                                Ngừng
                              </Label>
                            )}
                          </Typography>
                          {t.hasRecipe ? (
                            <Typography variant="body2" sx={{ color: 'text.secondary', flex: 1 }}>
                              {recipeSummary(t.lines)}
                            </Typography>
                          ) : (
                            <Box sx={{ flex: 1 }}>
                              <Label color="warning">Chưa có công thức</Label>
                            </Box>
                          )}
                        </Stack>
                        {isOwner && (
                          <Iconify icon="solar:pen-bold" sx={{ ml: 1, color: 'text.disabled' }} />
                        )}
                      </ButtonBase>
                    </Box>
                  ))}
                </Card>
              ))}
              {!groups.length && (
                <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                  {missingOnly ? 'Mọi mục đều đã có công thức.' : 'Không có mục nào.'}
                </Typography>
              )}
            </Stack>
          )}
        </>
      )}

      {editing && (
        <RecipeDialog
          editing={editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            mutate();
          }}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

type LineRow = RecipeLineDraft & { key: string };

let rowSeq = 0;
const newKey = () => {
  rowSeq += 1;
  return `l-${rowSeq}`;
};

function RecipeDialog({
  editing,
  onClose,
  onSaved,
}: {
  editing: Editing;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const { ingredients } = useIngredients();
  const { kind, parentName, target } = editing;
  const [lines, setLines] = useState<LineRow[]>(
    target.lines.map((l) => ({
      key: l.ingredientId,
      ingredientId: l.ingredientId,
      quantity: l.quantity,
    }))
  );
  const [saving, setSaving] = useState(false);

  const error = validateRecipeLines(lines, ingredients);
  const byId = (id: string | null) => ingredients.find((i) => i.id === id) ?? null;
  const used = new Set(lines.map((l) => l.ingredientId));
  // Chỉ chọn được nguyên liệu đang dùng và chưa có trong công thức.
  const choices = (current: string | null) =>
    ingredients.filter((i) => i.id === current || (i.active && !used.has(i.id)));
  const setLine = (key: string, patch: Partial<LineRow>) =>
    setLines((rows) => rows.map((r) => (r.key === key ? { ...r, ...patch } : r)));

  const save = async () => {
    setSaving(true);
    try {
      await saveRecipe(
        kind,
        target.id,
        lines.map((l) => ({ ingredientId: l.ingredientId!, quantity: l.quantity! }))
      );
      enqueueSnackbar(`Đã lưu công thức ${parentName} · ${target.name}.`);
      onSaved();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>
        Công thức · {parentName} · {target.name}
      </DialogTitle>
      <DialogContent>
        <Stack spacing={1.5} sx={{ pt: 1 }}>
          <Typography variant="caption" sx={{ color: 'text.secondary' }}>
            Lượng cho <b>một</b> {kind === 'variant' ? 'ly / phần' : 'lần chọn'}, theo đơn vị gốc
            của nguyên liệu. Bỏ hết dòng = không trừ kho.
          </Typography>
          {lines.map((l) => {
            const ing = byId(l.ingredientId);
            return (
              <Stack
                key={l.key}
                direction="row"
                spacing={1}
                useFlexGap
                sx={{ alignItems: 'flex-start', flexWrap: { xs: 'wrap', sm: 'nowrap' } }}
              >
                <Autocomplete<Ingredient>
                  sx={{ flex: 1, minWidth: { xs: '100%', sm: 0 } }}
                  options={choices(l.ingredientId)}
                  value={ing}
                  getOptionLabel={(i) => (i.active ? i.name : `${i.name} (ngừng dùng)`)}
                  isOptionEqualToValue={(a, b) => a.id === b.id}
                  onChange={(_, v) => setLine(l.key, { ingredientId: v?.id ?? null })}
                  noOptionsText="Không còn nguyên liệu (thêm ở màn Nguyên liệu)"
                  renderInput={(params) => (
                    <TextField {...params} label="Nguyên liệu" helperText=" " />
                  )}
                />
                <QuantityField
                  key={`${l.key}-${ing?.baseUnit ?? 'g'}`}
                  value={l.quantity}
                  onChange={(quantity) => setLine(l.key, { quantity })}
                  unit={ing?.baseUnit ?? 'g'}
                  min={1}
                  max={MAX_RECIPE_QUANTITY}
                  sx={{ flex: { xs: 1, sm: 'none' }, width: { sm: 150 } }}
                />
                <IconButton
                  sx={TOUCH_SX}
                  aria-label={`Bỏ ${ing?.name ?? 'dòng'}`}
                  onClick={() => setLines((rows) => rows.filter((r) => r.key !== l.key))}
                >
                  <Iconify icon="solar:trash-bin-trash-bold" />
                </IconButton>
              </Stack>
            );
          })}
          <Box>
            <Button
              startIcon={<Iconify icon="mingcute:add-line" />}
              disabled={lines.length >= MAX_RECIPE_LINES}
              onClick={() =>
                setLines((rows) => [...rows, { key: newKey(), ingredientId: null, quantity: null }])
              }
              sx={TOUCH_SX}
            >
              Thêm nguyên liệu
            </Button>
          </Box>
          {lines.length > 0 && error && <Alert severity="warning">{error}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button color="inherit" variant="outlined" size="large" onClick={onClose}>
          Huỷ
        </Button>
        <Button variant="contained" size="large" loading={saving} disabled={!!error} onClick={save}>
          Lưu
        </Button>
      </DialogActions>
    </Dialog>
  );
}
