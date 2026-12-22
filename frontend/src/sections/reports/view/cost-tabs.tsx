'use client';

import type { ReactNode } from 'react';
import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Chip from '@mui/material/Chip';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Switch from '@mui/material/Switch';
import Tooltip from '@mui/material/Tooltip';
import MenuItem from '@mui/material/MenuItem';
import { useTheme } from '@mui/material/styles';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import { BarChart } from '@mui/x-charts/BarChart';
import InputAdornment from '@mui/material/InputAdornment';
import FormControlLabel from '@mui/material/FormControlLabel';

import { useStockReport, useFoodCostReport } from 'src/api/tenant';

import Iconify from 'src/components/iconify';

import { BASE_UNIT_LABELS, WASTE_REASON_LABELS } from 'src/types/api';
import type { StockReport, FoodCostItem, StockReportRow } from 'src/types/api';

import type { TabProps } from './sales-tabs';
import { formatQuantity } from '../../inventory/utils';
import { formatMoney, formatCompactMoney } from '../utils';
import {
  Section,
  StatCard,
  StatGrid,
  CsvButton,
  LoadState,
  ReportTable,
  CHART_HEIGHT,
  type ReportColumn,
} from '../components';
import {
  csvRatio,
  costNote,
  signTone,
  costStatus,
  stockShops,
  formatRatio,
  sumStockValues,
  filterStockRows,
  countMissingCost,
  formatSignedMoney,
  type StockFlowKey,
  STOCK_FLOW_COLUMNS,
  unbalancedStockRows,
  formatSignedQuantity,
} from '../cost-utils';

// ----------------------------------------------------------------------

const num = (v: number) => v.toLocaleString('vi-VN');
const moneyFormatter = (v: number | null) => formatMoney(v ?? 0);

/** Tiêu đề có nút (i) giải thích, chạm được trên máy tính bảng. */
function Explained({ title, help }: { title: string; help: ReactNode }) {
  return (
    <Stack direction="row" spacing={0.5} sx={{ alignItems: 'center' }}>
      <span>{title}</span>
      <Tooltip title={help} enterTouchDelay={0} leaveTouchDelay={6000} arrow>
        <Iconify
          icon="solar:info-circle-linear"
          width={18}
          sx={{ color: 'text.secondary', cursor: 'help' }}
        />
      </Tooltip>
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Food cost (Q7): giá vốn theo công thức + thực tế (thêm huỷ hàng, chênh lệch kiểm kê).

export function FoodCostTab({ filter, csv }: TabProps) {
  const { report, isLoading, error } = useFoodCostReport(filter);

  if (!report) return <LoadState isLoading={isLoading} error={error} />;

  const { summary: s, items } = report;
  const gap = s.actualCost - s.theoreticalCost;
  const missing = countMissingCost(items);
  const top = items.filter((i) => i.revenue > 0).slice(0, 10);

  const columns: ReportColumn<FoodCostItem>[] = [
    { label: '#', value: (r) => items.indexOf(r) + 1, csvOnly: true },
    {
      label: 'Món',
      value: (r) => r.itemName,
      render: (r) => {
        const status = costStatus(r);
        return (
          <Stack spacing={0.5} sx={{ alignItems: 'flex-start' }}>
            <span>{r.itemName}</span>
            {status !== 'ok' && (
              <Chip
                size="small"
                variant="soft"
                color={status === 'missing' ? 'error' : 'warning'}
                label={costNote(r)}
              />
            )}
          </Stack>
        );
      },
      sticky: true,
    },
    { label: 'Số lượng', value: (r) => r.quantity, render: (r) => num(r.quantity), align: 'right' },
    {
      label: 'Doanh thu',
      value: (r) => r.revenue,
      render: (r) => formatMoney(r.revenue),
      align: 'right',
    },
    {
      label: 'Doanh thu có giá vốn',
      value: (r) => r.costedRevenue,
      render: (r) => formatMoney(r.costedRevenue),
      align: 'right',
    },
    {
      label: 'Giá vốn (công thức)',
      value: (r) => r.cost,
      render: (r) => (costStatus(r) === 'missing' ? '—' : formatMoney(r.cost)),
      align: 'right',
    },
    {
      label: 'Food cost %',
      value: (r) => csvRatio(r.costRatio),
      render: (r) => formatRatio(r.costRatio),
      align: 'right',
    },
    {
      label: 'Lãi gộp',
      value: (r) => r.grossProfit,
      render: (r) => formatMoney(r.grossProfit),
      align: 'right',
    },
    { label: 'Số lượng chưa có giá vốn', value: (r) => r.missingCostQuantity, csvOnly: true },
    {
      label: 'Trong đó thiếu giá nguyên liệu',
      value: (r) => r.partialCostQuantity,
      csvOnly: true,
    },
    { label: 'Ghi chú', value: (r) => costNote(r), csvOnly: true },
  ];

  const breakdown = [
    { label: 'Công thức', value: s.theoreticalCost },
    { label: 'Huỷ', value: s.wasteCost },
    { label: 'Kiểm kê', value: s.countCost },
    { label: 'Thực tế', value: s.actualCost },
  ];

  return (
    <Stack spacing={2}>
      <Alert severity="info" variant="outlined">
        <b>Theo công thức</b> = nguyên liệu trừ kho khi bán (theo công thức lúc bán) của các đơn đã thanh toán
        trong kỳ. <b>Thực tế</b> = theo công thức + hàng huỷ + thiếu khi kiểm kê (thừa thì trừ đi). <b>Food
        cost %</b> = giá vốn ÷ doanh thu của phần món đã có giá vốn (đủ giá mọi nguyên liệu). <b>Lãi gộp</b> =
        doanh thu − giá vốn, trong đó phần bán ra chưa có giá vốn (kể cả thiếu giá một số nguyên liệu) tính với
        giá vốn 0 đ — nên lãi gộp cao hơn thực khi còn phần này.
      </Alert>

      {s.missingCostRevenue > 0 && (
        <Alert severity="warning">
          {num(missing)} món có phần bán ra <b>chưa có giá vốn</b> (doanh thu {formatMoney(s.missingCostRevenue)})
          — chưa có công thức lúc bán hoặc nguyên liệu chưa có giá. Phần này không tính vào food cost %.
          {s.partialCostRevenue > 0 && (
            <>
              {' '}
              Trong đó {formatMoney(s.partialCostRevenue)} doanh thu là món đã có công thức nhưng{' '}
              <b>thiếu giá một số nguyên liệu</b> ở quán lúc bán (giá vốn đã ghi {formatMoney(s.partialCost)}
              , chưa đủ) — nhập kho nguyên liệu đó để có giá vốn.
            </>
          )}{' '}
          Thêm công thức ở Kho › Công thức.
        </Alert>
      )}

      <StatGrid max={3}>
        <StatCard
          label="Doanh thu"
          value={formatMoney(s.revenue)}
          hint={`Có giá vốn: ${formatMoney(s.costedRevenue)}`}
        />
        <StatCard
          label="Giá vốn công thức"
          value={formatMoney(s.theoreticalCost)}
          hint={`Food cost ${formatRatio(s.theoreticalRatio)}`}
        />
        <StatCard
          label="Giá vốn thực tế"
          value={formatMoney(s.actualCost)}
          hint={`Food cost ${formatRatio(s.actualRatio)}`}
        />
        <StatCard
          label="Food cost %"
          value={`${formatRatio(s.theoreticalRatio)} → ${formatRatio(s.actualRatio)}`}
          hint="Công thức → thực tế, trên doanh thu có giá vốn"
        />
        <StatCard
          label="Lãi gộp"
          value={formatMoney(s.grossProfit)}
          hint={
            s.missingCostRevenue > 0
              ? `Theo công thức · thực tế ${formatMoney(s.actualGrossProfit)} · phần chưa có giá vốn tính 0 đ`
              : `Theo công thức · thực tế ${formatMoney(s.actualGrossProfit)}`
          }
        />
        <StatCard
          label="Thực tế − công thức"
          value={formatSignedMoney(gap)}
          tone={gap > 0 ? 'warning' : undefined}
          hint={`Huỷ ${formatSignedMoney(s.wasteCost)} · Kiểm kê ${formatSignedMoney(s.countCost)}`}
        />
      </StatGrid>

      <Box
        sx={{
          display: 'grid',
          gap: 2,
          gridTemplateColumns: { xs: '1fr', md: 'minmax(0, 2fr) minmax(0, 1fr)' },
        }}
      >
        <Section title="Top món theo doanh thu: doanh thu và giá vốn">
          {top.length ? (
            <BarChart
              height={Math.max(180, top.length * 44 + 60)}
              layout="horizontal"
              yAxis={[
                {
                  scaleType: 'band',
                  data: top.map((r) => r.itemName),
                  width: 130,
                  valueFormatter: (v: string) => (v.length > 18 ? `${v.slice(0, 17)}…` : v),
                },
              ]}
              xAxis={[{ valueFormatter: (v: number) => formatCompactMoney(v) }]}
              series={[
                {
                  data: top.map((r) => r.revenue),
                  label: 'Doanh thu',
                  valueFormatter: moneyFormatter,
                },
                {
                  data: top.map((r) => (costStatus(r) === 'missing' ? null : r.cost)),
                  label: 'Giá vốn',
                  valueFormatter: (v: number | null) => (v === null ? 'Chưa có' : formatMoney(v)),
                },
              ]}
            />
          ) : (
            <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
              Không có món bán trong kỳ.
            </Typography>
          )}
        </Section>

        <Section
          title={
            <Explained
              title="Công thức → thực tế"
              help="Huỷ hàng: phiếu huỷ trong kỳ (đã trừ phiếu bị huỷ). Kiểm kê: dương = thiếu (mất), âm = thừa."
            />
          }
        >
          <BarChart
            height={220}
            layout="horizontal"
            yAxis={[{ scaleType: 'band', data: breakdown.map((b) => b.label), width: 72 }]}
            xAxis={[{ valueFormatter: (v: number) => formatCompactMoney(v) }]}
            series={[
              {
                data: breakdown.map((b) => b.value),
                label: 'Giá vốn',
                valueFormatter: (v: number | null) => formatSignedMoney(v ?? 0),
              },
            ]}
            hideLegend
          />
        </Section>
      </Box>

      <Section
        title="Theo món"
        action={<CsvButton report="Food cost" columns={columns} rows={items} context={csv} />}
      >
        <ReportTable
          columns={columns}
          rows={items}
          rowKey={(r) => r.itemId}
          maxHeight={520}
          footer={[
            'Tổng',
            num(items.reduce((t, r) => t + r.quantity, 0)),
            formatMoney(s.revenue),
            formatMoney(s.costedRevenue),
            formatMoney(s.theoreticalCost),
            formatRatio(s.theoreticalRatio),
            formatMoney(s.grossProfit),
          ]}
        />
      </Section>
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Kho nhập – xuất – tồn theo (quán, nguyên liệu); mọi cột là tổng có dấu, tồn cuối = tồn đầu + Σ cột.

/** Ô kho: số lượng (đơn vị gốc, đổi kg / l) trên, giá trị đồng dưới; biến động tô màu theo dấu. */
function FlowCell({ row, flow, movement }: { row: StockReportRow; flow: StockFlowKey; movement: boolean }) {
  const { quantity, value } = row[flow];
  if (movement && quantity === 0 && value === 0)
    return (
      <Box component="span" sx={{ color: 'text.disabled' }}>
        —
      </Box>
    );
  const color = movement ? signTone(quantity || value) : quantity < 0 ? 'error.main' : 'text.primary';
  return (
    <Stack spacing={0} sx={{ alignItems: 'flex-end' }}>
      <Box component="span" sx={{ color, fontWeight: flow === 'closing' ? 600 : 400 }}>
        {movement ? formatSignedQuantity(quantity, row.baseUnit) : formatQuantity(quantity, row.baseUnit)}
      </Box>
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        {movement ? formatSignedMoney(value) : formatMoney(value)}
      </Typography>
    </Stack>
  );
}

const STOCK_HELP =
  'Số dương là vào kho, số âm là ra kho. Xuất bán gồm cả phần trả lại khi huỷ hoá đơn; Kiểm kê: dương = thừa, âm = thiếu; Huỷ phiếu: đảo lại phiếu nhập / huỷ / kiểm / chuyển đã hoàn tất. Tồn cuối = tồn đầu + các cột.';

export function StockTab({ filter, csv, allShops }: TabProps) {
  const theme = useTheme();
  const { report, isLoading, error } = useStockReport(filter);
  const [query, setQuery] = useState('');
  const [shopId, setShopId] = useState('');
  const [negativeOnly, setNegativeOnly] = useState(false);

  const rows = useMemo(
    () => filterStockRows(report?.rows ?? [], { query, shopId, negativeOnly }),
    [report, query, shopId, negativeOnly]
  );
  const shops = useMemo(() => stockShops(report?.rows ?? []), [report]);
  const totals = useMemo(() => sumStockValues(rows), [rows]);

  if (!report) return <LoadState isLoading={isLoading} error={error} />;

  const t = report.totalValue;
  const showShop = allShops && shops.length > 1;
  const unbalanced = unbalancedStockRows(report.rows).length;
  const filtered = rows.length !== report.rows.length;

  const tableColumns: ReportColumn<StockReportRow>[] = [
    {
      label: 'Nguyên liệu',
      value: (r) => r.ingredientName,
      render: (r) => (
        <Box sx={{ minWidth: 110 }}>
          {r.ingredientName}
          {showShop && (
            <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }}>
              {r.shopName}
            </Typography>
          )}
        </Box>
      ),
      sticky: true,
    },
    ...STOCK_FLOW_COLUMNS.map(
      (c): ReportColumn<StockReportRow> => ({
        label: c.label,
        value: (r) => r[c.key].quantity,
        render: (r) => <FlowCell row={r} flow={c.key} movement={c.movement} />,
        align: 'right',
      })
    ),
  ];

  // CSV: số thô, mỗi cột tách số lượng (đơn vị gốc) và giá trị (đồng).
  const csvColumns: ReportColumn<StockReportRow>[] = [
    { label: 'Quán', value: (r) => r.shopName },
    { label: 'Nguyên liệu', value: (r) => r.ingredientName },
    { label: 'Đơn vị', value: (r) => BASE_UNIT_LABELS[r.baseUnit] },
    ...STOCK_FLOW_COLUMNS.flatMap((c): ReportColumn<StockReportRow>[] => [
      { label: `${c.label} (SL)`, value: (r) => r[c.key].quantity },
      { label: `${c.label} (đ)`, value: (r) => r[c.key].value },
    ]),
  ];

  const chart = STOCK_FLOW_COLUMNS.map((c) => ({ label: c.label, value: t[c.key], movement: c.movement }));
  const barColor = (b: (typeof chart)[number]) =>
    !b.movement
      ? theme.palette.info.main
      : b.value < 0
        ? theme.palette.error.main
        : theme.palette.success.main;

  return (
    <Stack spacing={2}>
      {unbalanced > 0 && (
        <Alert severity="error">
          {num(unbalanced)} dòng có tồn cuối khác tồn đầu + biến động. Báo lại cho bộ phận kỹ thuật.
        </Alert>
      )}

      <StatGrid max={3}>
        <StatCard label="Giá trị tồn đầu" value={formatMoney(t.opening)} />
        <StatCard
          label="Nhập + chuyển đến"
          value={formatSignedMoney(t.receipt + t.transferIn)}
          hint={`Nhập ${formatMoney(t.receipt)} · Chuyển đến ${formatMoney(t.transferIn)}`}
        />
        <StatCard label="Xuất bán" value={formatSignedMoney(t.sale)} />
        <StatCard
          label="Huỷ + kiểm kê"
          value={formatSignedMoney(t.waste + t.count)}
          tone={t.waste + t.count < 0 ? 'error' : undefined}
          hint={`Huỷ ${formatSignedMoney(t.waste)} · Kiểm ${formatSignedMoney(t.count)}`}
        />
        <StatCard
          label="Chuyển đi + huỷ phiếu"
          value={formatSignedMoney(t.transferOut + t.docReversal)}
          hint={`Chuyển đi ${formatSignedMoney(t.transferOut)} · Huỷ phiếu ${formatSignedMoney(t.docReversal)}`}
        />
        <StatCard
          label="Giá trị tồn cuối"
          value={formatMoney(t.closing)}
          tone={t.closing < 0 ? 'error' : undefined}
        />
      </StatGrid>

      <Section title={<Explained title="Giá trị nhập – xuất – tồn" help={STOCK_HELP} />}>
        <BarChart
          height={CHART_HEIGHT}
          xAxis={[
            {
              scaleType: 'band',
              data: chart.map((b) => b.label),
              colorMap: {
                type: 'ordinal',
                values: chart.map((b) => b.label),
                colors: chart.map(barColor),
              },
            },
          ]}
          yAxis={[{ valueFormatter: (v: number) => formatCompactMoney(v), width: 56 }]}
          series={[
            {
              data: chart.map((b) => b.value),
              label: 'Giá trị',
              valueFormatter: (v: number | null) => formatSignedMoney(v ?? 0),
            },
          ]}
          hideLegend
        />
      </Section>

      <Section
        title={<Explained title="Theo nguyên liệu" help={STOCK_HELP} />}
        action={<CsvButton report="Kho" columns={csvColumns} rows={rows} context={csv} />}
      >
        <Stack
          direction="row"
          spacing={1.5}
          useFlexGap
          sx={{ mb: 1.5, flexWrap: 'wrap', alignItems: 'center' }}
        >
          <TextField
            size="small"
            placeholder="Tìm nguyên liệu…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            sx={{ minWidth: 220, flex: { xs: '1 1 100%', sm: '0 1 auto' } }}
            slotProps={{
              input: {
                startAdornment: (
                  <InputAdornment position="start">
                    <Iconify icon="eva:search-fill" sx={{ color: 'text.disabled' }} />
                  </InputAdornment>
                ),
              },
            }}
          />
          {showShop && (
            <TextField
              select
              size="small"
              label="Quán"
              value={shopId}
              onChange={(e) => setShopId(e.target.value)}
              slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
              sx={{ minWidth: 180 }}
            >
              <MenuItem value="">Mọi quán</MenuItem>
              {shops.map((sh) => (
                <MenuItem key={sh.id} value={sh.id}>
                  {sh.name}
                </MenuItem>
              ))}
            </TextField>
          )}
          <FormControlLabel
            control={
              <Switch checked={negativeOnly} onChange={(e) => setNegativeOnly(e.target.checked)} />
            }
            label="Chỉ tồn cuối âm"
          />
          {filtered && (
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              {num(rows.length)} / {num(report.rows.length)} dòng
            </Typography>
          )}
        </Stack>
        <ReportTable
          columns={tableColumns}
          rows={rows}
          rowKey={(r) => `${r.shopId}-${r.ingredientId}`}
          maxHeight={560}
          empty={report.rows.length ? 'Không có nguyên liệu khớp bộ lọc.' : 'Không có biến động kho trong kỳ.'}
          footer={[
            filtered ? 'Tổng giá trị (đang lọc)' : 'Tổng giá trị',
            ...STOCK_FLOW_COLUMNS.map((c) =>
              c.movement ? formatSignedMoney(totals[c.key]) : formatMoney(totals[c.key])
            ),
          ]}
        />
      </Section>

      <WasteAndCount report={report} csv={csv} showShop={showShop} />
    </Stack>
  );
}

type CountRow = StockReport['countVariances'][number];
type WasteRow = StockReport['wasteByReason'][number];

function WasteAndCount({
  report,
  csv,
  showShop,
}: {
  report: StockReport;
  csv: TabProps['csv'];
  showShop: boolean;
}) {
  const wasteColumns: ReportColumn<WasteRow>[] = [
    { label: 'Lý do', value: (r) => WASTE_REASON_LABELS[r.reason] ?? r.reason },
    {
      label: 'Giá trị huỷ',
      value: (r) => r.value,
      render: (r) => formatMoney(r.value),
      align: 'right',
    },
  ];
  const countColumns: ReportColumn<CountRow>[] = [
    ...(showShop ? [{ label: 'Quán', value: (r: CountRow) => r.shopName }] : []),
    { label: 'Nguyên liệu', value: (r) => r.ingredientName },
    { label: 'Đơn vị', value: (r) => BASE_UNIT_LABELS[r.baseUnit], csvOnly: true },
    {
      label: 'Chênh lệch',
      value: (r) => r.quantity,
      render: (r) => (
        <Box component="span" sx={{ color: signTone(r.quantity) }}>
          {formatSignedQuantity(r.quantity, r.baseUnit)}
        </Box>
      ),
      align: 'right',
    },
    {
      label: 'Giá trị',
      value: (r) => r.value,
      render: (r) => (
        <Box component="span" sx={{ color: signTone(r.value) }}>
          {formatSignedMoney(r.value)}
        </Box>
      ),
      align: 'right',
    },
  ];
  const wasteTotal = report.wasteByReason.reduce((t, r) => t + r.value, 0);
  const countTotal = report.countVariances.reduce((t, r) => t + r.value, 0);

  return (
    <Box
      sx={{
        display: 'grid',
        gap: 2,
        gridTemplateColumns: { xs: '1fr', md: 'minmax(0, 1fr) minmax(0, 2fr)' },
      }}
    >
      <Section
        title="Huỷ hàng theo lý do"
        action={
          <CsvButton
            report="Kho huỷ theo lý do"
            columns={wasteColumns}
            rows={report.wasteByReason}
            context={csv}
          />
        }
      >
        <ReportTable
          columns={wasteColumns}
          rows={report.wasteByReason}
          rowKey={(r) => r.reason}
          empty="Không có hàng huỷ trong kỳ."
          footer={['Tổng', formatMoney(wasteTotal)]}
        />
      </Section>
      <Section
        title={
          <Explained title="Chênh lệch kiểm kê" help="Dương = thừa so với sổ, âm = thiếu (mất)." />
        }
        action={
          <CsvButton
            report="Kho chênh lệch kiểm kê"
            columns={countColumns}
            rows={report.countVariances}
            context={csv}
          />
        }
      >
        <ReportTable
          columns={countColumns}
          rows={report.countVariances}
          rowKey={(r) => `${r.shopId}-${r.ingredientId}`}
          maxHeight={360}
          empty="Không có chênh lệch kiểm kê trong kỳ."
          footer={[...(showShop ? [''] : []), 'Tổng', '', formatSignedMoney(countTotal)]}
        />
      </Section>
    </Box>
  );
}
