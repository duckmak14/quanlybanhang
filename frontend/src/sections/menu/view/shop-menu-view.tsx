'use client';

import { useMemo, useState } from 'react';

import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Switch from '@mui/material/Switch';
import Divider from '@mui/material/Divider';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { errorMessage, useShopItems, updateShopItem } from 'src/api/tenant';

import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import type { ShopItem } from 'src/types/api';

import { normalizeSearch } from '../utils';
import { ShopSelect, useSelectedShop } from '../components';

// ----------------------------------------------------------------------

/** Món ở từng quán: Quản lý trở lên tắt / bật món; mọi người báo "hết hôm nay". Dùng tốt trên điện thoại. */
export function ShopMenuView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const canManage = user?.role === 'Owner' || user?.role === 'Manager';
  const { enqueueSnackbar } = useSnackbar();
  const { shops, shopId, select } = useSelectedShop();
  const { items, isLoading, mutate } = useShopItems(shopId);
  const [query, setQuery] = useState('');
  const [busy, setBusy] = useState<string | null>(null);

  const groups = useMemo(() => {
    const q = normalizeSearch(query);
    const out: { id: string; name: string; items: ShopItem[] }[] = [];
    items
      .filter((i) => !q || normalizeSearch(i.name).includes(q))
      .forEach((i) => {
        const last = out[out.length - 1];
        if (last?.id === i.categoryId) last.items.push(i);
        else out.push({ id: i.categoryId, name: i.categoryName, items: [i] });
      });
    return out;
  }, [items, query]);

  const change = async (item: ShopItem, input: { disabled?: boolean; soldOut?: boolean }) => {
    if (!shopId) return;
    setBusy(item.id);
    try {
      const saved = await updateShopItem(shopId, item.id, input);
      mutate((list) => list?.map((i) => (i.id === saved.id ? saved : i)), { revalidate: false });
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setBusy(null);
    }
  };

  const shopName = shops.find((s) => s.id === shopId)?.name;

  return (
    <Container maxWidth={settings.themeStretch ? false : 'lg'}>
      <CustomBreadcrumbs
        heading="Món theo quán"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Món theo quán' }]}
        sx={{ mb: { xs: 3, md: 4 } }}
      />

      {!shopId ? (
        <Alert severity="info">
          Bạn chưa được gán quán nào. Nhờ Chủ quán gán quán ở màn Người dùng.
        </Alert>
      ) : (
        <>
          <Stack direction={{ xs: 'column', sm: 'row' }} spacing={2} sx={{ mb: 2 }}>
            <ShopSelect shops={shops} value={shopId} onChange={select} />
            <TextField
              size="small"
              label="Tìm món"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </Stack>
          <Typography variant="body2" sx={{ color: 'text.secondary', mb: 2 }}>
            {canManage ? `"Bán ở quán": tắt nếu ${shopName ?? 'quán'} không bán món này. ` : ''}
            &quot;Hết hôm nay&quot;: món hiện là hết ở màn gọi món, tự bán lại từ ngày mai.
          </Typography>

          {isLoading ? (
            <Typography variant="body2">Đang tải…</Typography>
          ) : !groups.length ? (
            <Alert severity="info">Chưa có món nào. Chủ quán thêm món ở màn Thực đơn.</Alert>
          ) : (
            <Stack spacing={2}>
              {groups.map((g) => (
                <Card key={g.id}>
                  <Typography variant="subtitle1" sx={{ px: 2, py: 1.5 }}>
                    {g.name}
                  </Typography>
                  <Divider />
                  {g.items.map((item, index) => (
                    <Stack
                      key={item.id}
                      direction={{ xs: 'column', sm: 'row' }}
                      sx={{
                        px: 2,
                        py: 1,
                        alignItems: { sm: 'center' },
                        borderTop: index
                          ? (theme) => `dashed 1px ${theme.palette.divider}`
                          : 'none',
                        opacity: item.disabled ? 0.6 : 1,
                      }}
                    >
                      <Typography variant="body2" sx={{ flex: 1, py: { xs: 0.5, sm: 0 } }}>
                        {item.name}
                      </Typography>
                      <Stack direction="row" spacing={1}>
                        <FormControlLabel
                          control={
                            <Switch
                              checked={!item.disabled}
                              disabled={!canManage || busy === item.id}
                              onChange={(e) => change(item, { disabled: !e.target.checked })}
                            />
                          }
                          label="Bán ở quán"
                        />
                        <FormControlLabel
                          control={
                            <Switch
                              color="warning"
                              checked={item.soldOut}
                              disabled={item.disabled || busy === item.id}
                              onChange={(e) => change(item, { soldOut: e.target.checked })}
                            />
                          }
                          label="Hết hôm nay"
                        />
                      </Stack>
                    </Stack>
                  ))}
                </Card>
              ))}
            </Stack>
          )}
        </>
      )}
    </Container>
  );
}
