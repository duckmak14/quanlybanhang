'use client';

import { useMemo, useState, useCallback } from 'react';

import Tab from '@mui/material/Tab';
import Card from '@mui/material/Card';
import Chip from '@mui/material/Chip';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';

import { paths } from 'src/routes/paths';
import { useRouter, usePathname, useSearchParams } from 'src/routes/hooks';

import { useAuthContext } from 'src/auth/hooks';

import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { businessToday } from 'src/sections/checkout/utils';

import { LossesTab } from './losses-tab';
import { StockTab, FoodCostTab } from './cost-tabs';
import {
  ItemsTab,
  SummaryTab,
  ChannelsTab,
  PaymentsTab,
  TimelineTab,
  type TabProps,
} from './sales-tabs';
import {
  ALL_SHOPS,
  rangeDays,
  quickRange,
  rangeError,
  REPORT_TABS,
  formatRange,
  QUICK_RANGES,
  toReportFilter,
  toReportSearch,
  type ReportTab,
  type DateRange,
  matchQuickRange,
  reportShopScope,
  type ReportState,
  parseReportSearch,
} from '../utils';

// ----------------------------------------------------------------------

const TAB_VIEWS: Record<ReportTab, (props: TabProps) => React.ReactNode> = {
  summary: SummaryTab,
  timeline: TimelineTab,
  channels: ChannelsTab,
  payments: PaymentsTab,
  items: ItemsTab,
  losses: LossesTab,
  'food-cost': FoodCostTab,
  stock: StockTab,
};

/**
 * Báo cáo (docs/plans/reports.md, Giai đoạn 6a): thanh lọc chung (kỳ theo ngày kinh doanh, quán) lưu trên URL
 * `?tab=&from=&to=&shop=` để chia sẻ / tải lại; mỗi tab: thẻ số + biểu đồ + bảng + xuất CSV.
 * Chủ quán xem từng quán hoặc "Mọi quán"; Quản lý chỉ quán được gán (từ 2 quán: thêm "Mọi quán của tôi");
 * Nhân viên không xem (backend cũng chặn).
 */
export function ReportsView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const router = useRouter();
  const pathname = usePathname();
  const search = useSearchParams().toString();

  const isOwner = user?.role === 'Owner';
  const canView = isOwner || user?.role === 'Manager';
  const timezone = user?.tenant.timezone;
  const today = businessToday(new Date(), timezone, user?.tenant.dayStartHour ?? 4);
  const shops = useMemo(() => user?.shops ?? [], [user]);

  const scope = useMemo(() => reportShopScope(user?.role, shops), [user?.role, shops]);

  const state = useMemo(() => parseReportSearch(search, today, scope), [search, today, scope]);

  const update = useCallback(
    (patch: Partial<ReportState>) => {
      router.replace(`${pathname}?${toReportSearch({ ...state, ...patch })}`);
    },
    [router, pathname, state]
  );

  const filter = canView ? toReportFilter(state) : null;
  const shopLabel =
    state.shop === ALL_SHOPS
      ? scope.allLabel
      : (shops.find((s) => s.id === state.shop)?.name ?? '');
  const TabView = TAB_VIEWS[state.tab];

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Báo cáo"
        links={[{ name: 'Tổng quan', href: paths.dashboard.root }, { name: 'Báo cáo' }]}
        sx={{ mb: { xs: 2, md: 3 } }}
      />

      {!canView ? (
        <Alert severity="warning">Báo cáo chỉ dành cho Chủ quán và Quản lý.</Alert>
      ) : !shops.length ? (
        <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
      ) : (
        <Stack spacing={2}>
          <FilterBar
            today={today}
            range={state.range}
            onRange={(range) => update({ range })}
            shop={state.shop}
            shops={shops}
            allowAll={scope.allowAll}
            allLabel={scope.allLabel}
            onShop={(shop) => update({ shop })}
          />

          <Tabs
            value={state.tab}
            onChange={(_, tab: ReportTab) => update({ tab })}
            variant="scrollable"
            allowScrollButtonsMobile
            sx={{ borderBottom: (t) => `solid 1px ${t.palette.divider}` }}
          >
            {REPORT_TABS.map((t) => (
              <Tab key={t.value} value={t.value} label={t.label} sx={{ minHeight: 48 }} />
            ))}
          </Tabs>

          {filter && (
            <TabView
              key={`${state.tab}-${state.shop}`}
              filter={filter}
              csv={{ range: state.range, shopLabel }}
              allShops={state.shop === ALL_SHOPS}
              timezone={timezone}
            />
          )}
        </Stack>
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

function FilterBar({
  today,
  range,
  onRange,
  shop,
  shops,
  allowAll,
  allLabel,
  onShop,
}: {
  today: string;
  range: DateRange;
  onRange: (range: DateRange) => void;
  shop: string;
  shops: { id: string; name: string }[];
  allowAll: boolean;
  allLabel: string;
  onShop: (shop: string) => void;
}) {
  const quick = matchQuickRange(range, today);
  // Ô tự chọn giữ bản nháp: chỉ đổi URL khi kỳ hợp lệ (tránh gọi API với kỳ sai khi đang gõ).
  const [draft, setDraft] = useState<DateRange | null>(null);
  const [custom, setCustom] = useState(false);
  const shown = draft ?? range;
  const error = draft ? rangeError(draft) : null;
  const showCustom = custom || !quick;

  const changeDraft = (next: DateRange) => {
    if (rangeError(next)) {
      setDraft(next);
    } else {
      setDraft(null);
      onRange(next);
    }
  };

  return (
    <Card sx={{ p: { xs: 1.5, md: 2 } }}>
      <Stack spacing={1.5}>
        <Stack
          direction={{ xs: 'column', md: 'row' }}
          spacing={1.5}
          sx={{ alignItems: { md: 'center' }, justifyContent: 'space-between' }}
        >
          <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
            {QUICK_RANGES.map((q) => (
              <Chip
                key={q.value}
                label={q.label}
                color={quick === q.value && !custom ? 'primary' : 'default'}
                variant={quick === q.value && !custom ? 'filled' : 'outlined'}
                onClick={() => {
                  setCustom(false);
                  setDraft(null);
                  onRange(quickRange(q.value, today));
                }}
                sx={{ height: 40, px: 0.5 }}
              />
            ))}
            <Chip
              label="Tự chọn"
              color={showCustom ? 'primary' : 'default'}
              variant={showCustom ? 'filled' : 'outlined'}
              onClick={() => setCustom(true)}
              sx={{ height: 40, px: 0.5 }}
            />
          </Stack>

          {(shops.length > 1 || allowAll) && (
            <TextField
              select
              size="small"
              label="Quán"
              value={shop}
              onChange={(e) => onShop(e.target.value)}
              sx={{ minWidth: 220 }}
            >
              {allowAll && <MenuItem value={ALL_SHOPS}>{allLabel}</MenuItem>}
              {shops.map((s) => (
                <MenuItem key={s.id} value={s.id}>
                  {s.name}
                </MenuItem>
              ))}
            </TextField>
          )}
        </Stack>

        {showCustom && (
          <Stack
            direction="row"
            spacing={1}
            useFlexGap
            sx={{ flexWrap: 'wrap', alignItems: 'center' }}
          >
            <TextField
              size="small"
              type="date"
              label="Từ ngày"
              value={shown.from}
              onChange={(e) => changeDraft({ ...shown, from: e.target.value })}
              slotProps={{ inputLabel: { shrink: true }, htmlInput: { max: today } }}
              error={!!error}
            />
            <TextField
              size="small"
              type="date"
              label="Đến ngày"
              value={shown.to}
              onChange={(e) => changeDraft({ ...shown, to: e.target.value })}
              slotProps={{ inputLabel: { shrink: true }, htmlInput: { max: today } }}
              error={!!error}
            />
            {error && (
              <Typography variant="caption" sx={{ color: 'error.main' }}>
                {error}
              </Typography>
            )}
          </Stack>
        )}

        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          Kỳ {formatRange(range)} ({rangeDays(range)} ngày), tính theo ngày kinh doanh của cửa hàng.
        </Typography>
      </Stack>
    </Card>
  );
}
