'use client';

import { useMemo, useState } from 'react';

import Stack from '@mui/material/Stack';
import { BarChart } from '@mui/x-charts/BarChart';
import { PieChart } from '@mui/x-charts/PieChart';
import { LineChart } from '@mui/x-charts/LineChart';
import ToggleButton from '@mui/material/ToggleButton';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';

import {
  useReportItems,
  useReportSummary,
  useReportChannels,
  useReportPayments,
  useReportTimeline,
} from 'src/api/tenant';

import { ORDER_TYPE_LABELS, PAYMENT_METHOD_LABELS, DELIVERY_CHANNEL_LABELS } from 'src/types/api';
import type {
  ReportFilter,
  ReportGroupBy,
  ReportItemRow,
  ReportChannelRow,
  ReportPaymentRow,
  ReportGranularity,
  ReportShopSummary,
  ReportTimelinePoint,
} from 'src/types/api';

import {
  formatDay,
  formatHour,
  formatMoney,
  formatRange,
  formatShare,
  formatCompactMoney,
} from '../utils';
import {
  Section,
  StatCard,
  StatGrid,
  CsvButton,
  LoadState,
  ReportTable,
  CHART_HEIGHT,
  type CsvContext,
  type ReportColumn,
} from '../components';

// ----------------------------------------------------------------------

export type TabProps = {
  filter: ReportFilter;
  csv: CsvContext;
  /** Đang xem gộp mọi quán. */
  allShops: boolean;
  timezone: string | undefined;
};

const moneyFormatter = (v: number | null) => formatMoney(v ?? 0);
const moneyAxis = [{ valueFormatter: (v: number) => formatCompactMoney(v), width: 56 }];
const num = (v: number) => v.toLocaleString('vi-VN');

/** Nút chọn dạng chip (một lựa chọn), cỡ vừa ngón tay. */
function Choice<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <ToggleButtonGroup
      exclusive
      size="small"
      color="primary"
      value={value}
      onChange={(_, v: T | null) => v && onChange(v)}
    >
      {options.map((o) => (
        <ToggleButton key={o.value} value={o.value} sx={{ px: 1.5, minHeight: 40 }}>
          {o.label}
        </ToggleButton>
      ))}
    </ToggleButtonGroup>
  );
}

// ----------------------------------------------------------------------
// Tổng quan

type CompareRow = { label: string; current: number; previous: number | null; money: boolean };

const SHOP_COLUMNS: ReportColumn<ReportShopSummary>[] = [
  { label: 'Mã quán', value: (r) => r.shopCode, csvOnly: true },
  { label: 'Quán', value: (r) => r.shopName },
  {
    label: 'Doanh thu',
    value: (r) => r.revenue,
    render: (r) => formatMoney(r.revenue),
    align: 'right',
  },
  { label: 'Số đơn', value: (r) => r.orders, render: (r) => num(r.orders), align: 'right' },
  {
    label: 'TB / đơn',
    value: (r) => r.averageOrder,
    render: (r) => formatMoney(r.averageOrder),
    align: 'right',
  },
  {
    label: 'Tiền hàng',
    value: (r) => r.grossSales,
    render: (r) => formatMoney(r.grossSales),
    align: 'right',
  },
  {
    label: 'Giảm giá',
    value: (r) => r.lineDiscount + r.orderDiscount,
    render: (r) => formatMoney(r.lineDiscount + r.orderDiscount),
    align: 'right',
  },
  { label: 'Giảm giá món', value: (r) => r.lineDiscount, csvOnly: true },
  { label: 'Giảm giá đơn', value: (r) => r.orderDiscount, csvOnly: true },
  { label: 'Đơn huỷ', value: (r) => r.cancelledOrders, align: 'right' },
  { label: 'Tiền đơn huỷ', value: (r) => r.cancelledAmount, csvOnly: true },
  { label: 'Hoá đơn huỷ', value: (r) => r.voidedOrders, align: 'right' },
  { label: 'Tiền hoá đơn huỷ', value: (r) => r.voidedAmount, csvOnly: true },
];

const COMPARE_COLUMNS: ReportColumn<CompareRow>[] = [
  { label: 'Chỉ tiêu', value: (r) => r.label },
  {
    label: 'Kỳ này',
    value: (r) => r.current,
    render: (r) => (r.money ? formatMoney(r.current) : num(r.current)),
    align: 'right',
  },
  {
    label: 'Kỳ trước',
    value: (r) => r.previous,
    render: (r) =>
      r.previous === null ? '—' : r.money ? formatMoney(r.previous) : num(r.previous),
    align: 'right',
  },
];

export function SummaryTab({ filter, csv, allShops }: TabProps) {
  const { summary, isLoading, error } = useReportSummary(filter);

  if (!summary) return <LoadState isLoading={isLoading} error={error} />;

  const previousLabel = `so với ${formatRange(summary.previous)}`;
  const compare: CompareRow[] = [
    {
      label: 'Doanh thu',
      current: summary.revenue,
      previous: summary.previous.revenue,
      money: true,
    },
    { label: 'Số đơn', current: summary.orders, previous: summary.previous.orders, money: false },
    {
      label: 'Trung bình / đơn',
      current: summary.averageOrder,
      previous: summary.previous.averageOrder,
      money: true,
    },
    {
      label: 'Tiền hàng (trước giảm giá)',
      current: summary.grossSales,
      previous: null,
      money: true,
    },
    { label: 'Giảm giá món', current: summary.lineDiscount, previous: null, money: true },
    { label: 'Giảm giá đơn', current: summary.orderDiscount, previous: null, money: true },
    { label: 'Đơn huỷ (chưa trả)', current: summary.cancelledOrders, previous: null, money: false },
    { label: 'Tiền đơn huỷ', current: summary.cancelledAmount, previous: null, money: true },
    { label: 'Hoá đơn huỷ', current: summary.voidedOrders, previous: null, money: false },
    { label: 'Tiền hoá đơn huỷ', current: summary.voidedAmount, previous: null, money: true },
  ];

  return (
    <Stack spacing={2}>
      <StatGrid>
        <StatCard
          label="Doanh thu"
          value={formatMoney(summary.revenue)}
          change={summary.revenueChange}
          hint={previousLabel}
        />
        <StatCard
          label="Số đơn"
          value={num(summary.orders)}
          change={summary.ordersChange}
          hint={previousLabel}
        />
        <StatCard
          label="Trung bình / đơn"
          value={formatMoney(summary.averageOrder)}
          change={summary.averageOrderChange}
          hint={previousLabel}
        />
        <StatCard
          label="Giảm giá"
          value={formatMoney(summary.discount)}
          hint={`Món ${formatMoney(summary.lineDiscount)} · đơn ${formatMoney(summary.orderDiscount)}`}
        />
        <StatCard label="Tiền hàng" value={formatMoney(summary.grossSales)} hint="Trước giảm giá" />
        <StatCard
          label="Đơn huỷ"
          value={num(summary.cancelledOrders)}
          hint={formatMoney(summary.cancelledAmount)}
          tone={summary.cancelledOrders ? 'warning' : undefined}
        />
        <StatCard
          label="Hoá đơn huỷ"
          value={num(summary.voidedOrders)}
          hint={formatMoney(summary.voidedAmount)}
          tone={summary.voidedOrders ? 'error' : undefined}
        />
      </StatGrid>

      {allShops && (
        <Section
          title="Theo quán"
          action={
            <CsvButton
              report="Tổng quan theo quán"
              columns={SHOP_COLUMNS}
              rows={summary.byShop}
              context={csv}
            />
          }
        >
          {summary.byShop.length > 1 && (
            <BarChart
              height={CHART_HEIGHT}
              xAxis={[{ scaleType: 'band', data: summary.byShop.map((s) => s.shopName) }]}
              yAxis={moneyAxis}
              series={[
                {
                  data: summary.byShop.map((s) => s.revenue),
                  label: 'Doanh thu',
                  valueFormatter: moneyFormatter,
                },
              ]}
              hideLegend
            />
          )}
          <ReportTable
            columns={SHOP_COLUMNS}
            rows={summary.byShop}
            rowKey={(r) => r.shopId}
            footer={[
              'Tổng',
              formatMoney(summary.revenue),
              num(summary.orders),
              formatMoney(summary.averageOrder),
              formatMoney(summary.grossSales),
              formatMoney(summary.discount),
              num(summary.cancelledOrders),
              num(summary.voidedOrders),
            ]}
          />
        </Section>
      )}

      <Section
        title={`Kỳ này (${formatRange(summary)}) và kỳ trước (${formatRange(summary.previous)})`}
        action={
          <CsvButton report="Tổng quan" columns={COMPARE_COLUMNS} rows={compare} context={csv} />
        }
      >
        <BarChart
          height={170}
          layout="horizontal"
          yAxis={[{ scaleType: 'band', data: ['Doanh thu'], width: 72 }]}
          xAxis={[{ valueFormatter: (v: number) => formatCompactMoney(v) }]}
          series={[
            { data: [summary.revenue], label: 'Kỳ này', valueFormatter: moneyFormatter },
            {
              data: [summary.previous.revenue],
              label: 'Kỳ trước',
              valueFormatter: moneyFormatter,
            },
          ]}
        />
        <ReportTable columns={COMPARE_COLUMNS} rows={compare} rowKey={(r) => r.label} />
      </Section>
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Theo thời gian

export function TimelineTab({ filter, csv }: TabProps) {
  const [granularity, setGranularity] = useState<ReportGranularity>('day');
  const [chart, setChart] = useState<'bar' | 'line'>('bar');
  const { timeline, isLoading, error } = useReportTimeline(filter, granularity);
  const points = useMemo(() => timeline?.points ?? [], [timeline]);
  const byHour = timeline?.granularity === 'hour';

  const columns: ReportColumn<ReportTimelinePoint>[] = useMemo(
    () => [
      byHour
        ? { label: 'Giờ', value: (p) => p.hour, render: (p) => formatHour(p.hour ?? 0) }
        : { label: 'Ngày', value: (p) => p.date, render: (p) => formatDay(p.date ?? '', true) },
      { label: 'Số đơn', value: (p) => p.orders, render: (p) => num(p.orders), align: 'right' },
      {
        label: 'Doanh thu',
        value: (p) => p.revenue,
        render: (p) => formatMoney(p.revenue),
        align: 'right',
      },
      {
        label: 'TB / đơn',
        value: (p) => (p.orders ? Math.round(p.revenue / p.orders) : 0),
        render: (p) => (p.orders ? formatMoney(Math.round(p.revenue / p.orders)) : '—'),
        align: 'right',
      },
    ],
    [byHour]
  );

  const totalRevenue = points.reduce((s, p) => s + p.revenue, 0);
  const totalOrders = points.reduce((s, p) => s + p.orders, 0);
  const peak = points.reduce<ReportTimelinePoint | null>(
    (best, p) => (p.revenue > 0 && (!best || p.revenue > best.revenue) ? p : best),
    null
  );
  const label = (p: ReportTimelinePoint) =>
    byHour ? formatHour(p.hour ?? 0) : formatDay(p.date ?? '');
  const labels = points.map(label);
  const activeSlots = points.filter((p) => p.orders > 0).length;

  return (
    <Stack spacing={2}>
      <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
        <Choice
          value={granularity}
          onChange={setGranularity}
          options={[
            { value: 'day', label: 'Theo ngày' },
            { value: 'hour', label: 'Theo giờ' },
          ]}
        />
        <Choice
          value={chart}
          onChange={setChart}
          options={[
            { value: 'bar', label: 'Cột' },
            { value: 'line', label: 'Đường' },
          ]}
        />
      </Stack>

      {!timeline || timeline.granularity !== granularity ? (
        <LoadState isLoading={isLoading || !timeline} error={error} />
      ) : (
        <>
          <StatGrid>
            <StatCard label="Doanh thu" value={formatMoney(totalRevenue)} />
            <StatCard label="Số đơn" value={num(totalOrders)} />
            <StatCard
              label={byHour ? 'Giờ cao điểm' : 'Ngày cao nhất'}
              value={peak ? label(peak) : '—'}
              hint={peak ? formatMoney(peak.revenue) : undefined}
            />
            <StatCard
              label={byHour ? 'TB / giờ có đơn' : 'TB / ngày có đơn'}
              value={activeSlots ? formatMoney(Math.round(totalRevenue / activeSlots)) : '—'}
            />
          </StatGrid>

          <Section
            title={
              byHour
                ? `Doanh thu theo giờ thanh toán (cộng dồn cả kỳ, bắt đầu ${formatHour(points[0]?.hour ?? 0)} — đầu ngày kinh doanh)`
                : 'Doanh thu theo ngày'
            }
            action={
              <CsvButton
                report={byHour ? 'Doanh thu theo giờ' : 'Doanh thu theo ngày'}
                columns={columns}
                rows={points}
                context={csv}
              />
            }
          >
            {chart === 'bar' ? (
              <BarChart
                height={CHART_HEIGHT}
                xAxis={[{ scaleType: 'band', data: labels }]}
                yAxis={moneyAxis}
                series={[
                  {
                    data: points.map((p) => p.revenue),
                    label: 'Doanh thu',
                    valueFormatter: moneyFormatter,
                  },
                ]}
                hideLegend
              />
            ) : (
              <LineChart
                height={CHART_HEIGHT}
                xAxis={[{ scaleType: 'point', data: labels }]}
                yAxis={moneyAxis}
                series={[
                  {
                    data: points.map((p) => p.revenue),
                    label: 'Doanh thu',
                    valueFormatter: moneyFormatter,
                    area: true,
                  },
                ]}
                hideLegend
              />
            )}
            <ReportTable
              columns={columns}
              rows={points}
              rowKey={(p, i) => `${p.date ?? p.hour ?? i}`}
              maxHeight={420}
              footer={['Tổng', num(totalOrders), formatMoney(totalRevenue), '']}
            />
          </Section>
        </>
      )}
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Loại đơn + kênh

const channelLabel = (r: ReportChannelRow) =>
  r.channel
    ? `${ORDER_TYPE_LABELS[r.type]} · ${DELIVERY_CHANNEL_LABELS[r.channel]}`
    : ORDER_TYPE_LABELS[r.type];

export function ChannelsTab({ filter, csv }: TabProps) {
  const { rows, isLoading, error } = useReportChannels(filter);
  const revenue = rows.reduce((s, r) => s + r.revenue, 0);
  const orders = rows.reduce((s, r) => s + r.orders, 0);
  const discount = rows.reduce((s, r) => s + r.discount, 0);

  const columns: ReportColumn<ReportChannelRow>[] = [
    { label: 'Loại đơn', value: (r) => ORDER_TYPE_LABELS[r.type] },
    { label: 'Kênh', value: (r) => (r.channel ? DELIVERY_CHANNEL_LABELS[r.channel] : '') },
    { label: 'Số đơn', value: (r) => r.orders, render: (r) => num(r.orders), align: 'right' },
    {
      label: 'Doanh thu',
      value: (r) => r.revenue,
      render: (r) => formatMoney(r.revenue),
      align: 'right',
    },
    {
      label: 'Giảm giá',
      value: (r) => r.discount,
      render: (r) => formatMoney(r.discount),
      align: 'right',
    },
    {
      label: 'TB / đơn',
      value: (r) => (r.orders ? Math.round(r.revenue / r.orders) : 0),
      render: (r) => (r.orders ? formatMoney(Math.round(r.revenue / r.orders)) : '—'),
      align: 'right',
    },
    { label: 'Tỷ trọng', value: (r) => formatShare(r.revenue, revenue), align: 'right' },
  ];

  if (isLoading || error) return <LoadState isLoading={isLoading} error={error} />;

  const byType = (['dine_in', 'takeaway', 'delivery'] as const).map((type) => {
    const of = rows.filter((r) => r.type === type);
    return {
      type,
      revenue: of.reduce((s, r) => s + r.revenue, 0),
      orders: of.reduce((s, r) => s + r.orders, 0),
    };
  });

  return (
    <Stack spacing={2}>
      <StatGrid max={3}>
        {byType.map((t) => (
          <StatCard
            key={t.type}
            label={ORDER_TYPE_LABELS[t.type]}
            value={formatMoney(t.revenue)}
            hint={`${num(t.orders)} đơn · ${formatShare(t.revenue, revenue)}`}
          />
        ))}
      </StatGrid>
      <Section
        title="Doanh thu theo loại đơn và kênh giao hàng"
        action={<CsvButton report="Loại đơn và kênh" columns={columns} rows={rows} context={csv} />}
      >
        {revenue > 0 && (
          <PieChart
            height={CHART_HEIGHT}
            series={[
              {
                innerRadius: 60,
                paddingAngle: 1,
                cornerRadius: 4,
                data: rows.map((r, i) => ({ id: i, value: r.revenue, label: channelLabel(r) })),
                valueFormatter: (item) => formatMoney(item.value),
              },
            ]}
          />
        )}
        <ReportTable
          columns={columns}
          rows={rows}
          rowKey={(r) => `${r.type}-${r.channel ?? ''}`}
          footer={['Tổng', '', num(orders), formatMoney(revenue), formatMoney(discount), '', '']}
        />
      </Section>
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Phương thức thanh toán

export function PaymentsTab({ filter, csv }: TabProps) {
  const { rows, isLoading, error } = useReportPayments(filter);
  const net = rows.reduce((s, r) => s + r.net, 0);
  const paid = rows.reduce((s, r) => s + r.paid, 0);
  const refunded = rows.reduce((s, r) => s + r.refunded, 0);
  const count = rows.reduce((s, r) => s + r.payments, 0);

  const columns: ReportColumn<ReportPaymentRow>[] = [
    { label: 'Phương thức', value: (r) => PAYMENT_METHOD_LABELS[r.method] },
    { label: 'Lượt trả', value: (r) => r.payments, render: (r) => num(r.payments), align: 'right' },
    { label: 'Đã thu', value: (r) => r.paid, render: (r) => formatMoney(r.paid), align: 'right' },
    {
      label: 'Đã hoàn',
      value: (r) => r.refunded,
      render: (r) => formatMoney(r.refunded),
      align: 'right',
    },
    { label: 'Thực thu', value: (r) => r.net, render: (r) => formatMoney(r.net), align: 'right' },
    { label: 'Tỷ trọng', value: (r) => formatShare(r.net, net), align: 'right' },
  ];

  if (isLoading || error) return <LoadState isLoading={isLoading} error={error} />;

  return (
    <Stack spacing={2}>
      <StatGrid>
        <StatCard
          label="Thực thu"
          value={formatMoney(net)}
          hint={`Hoàn ${formatMoney(refunded)}`}
        />
        {rows.map((r) => (
          <StatCard
            key={r.method}
            label={PAYMENT_METHOD_LABELS[r.method]}
            value={formatMoney(r.net)}
            hint={`${num(r.payments)} lượt · ${formatShare(r.net, net)}`}
          />
        ))}
      </StatGrid>
      <Section
        title="Theo phương thức thanh toán"
        action={<CsvButton report="Thanh toán" columns={columns} rows={rows} context={csv} />}
      >
        {net > 0 && (
          <PieChart
            height={CHART_HEIGHT}
            series={[
              {
                innerRadius: 60,
                paddingAngle: 1,
                cornerRadius: 4,
                data: rows
                  .filter((r) => r.net > 0)
                  .map((r) => ({
                    id: r.method,
                    value: r.net,
                    label: PAYMENT_METHOD_LABELS[r.method],
                  })),
                valueFormatter: (item) => formatMoney(item.value),
              },
            ]}
          />
        )}
        <ReportTable
          columns={columns}
          rows={rows}
          rowKey={(r) => r.method}
          footer={[
            'Tổng',
            num(count),
            formatMoney(paid),
            formatMoney(refunded),
            formatMoney(net),
            '',
          ]}
        />
      </Section>
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Món bán chạy

const GROUP_OPTIONS: { value: ReportGroupBy; label: string }[] = [
  { value: 'item', label: 'Theo món' },
  { value: 'variant', label: 'Theo size' },
  { value: 'category', label: 'Theo danh mục' },
];

const itemName = (r: ReportItemRow, groupBy: ReportGroupBy) =>
  groupBy === 'category'
    ? r.categoryName
    : groupBy === 'variant' && r.variantName
      ? `${r.itemName ?? ''} (${r.variantName})`
      : (r.itemName ?? '');

export function ItemsTab({ filter, csv }: TabProps) {
  const [groupBy, setGroupBy] = useState<ReportGroupBy>('item');
  const [sortBy, setSortBy] = useState<'revenue' | 'quantity'>('revenue');
  const { rows: raw, isLoading, error } = useReportItems(filter, groupBy);

  const rows = useMemo(
    () => (sortBy === 'revenue' ? raw : [...raw].sort((a, b) => b.quantity - a.quantity)),
    [raw, sortBy]
  );
  const revenue = rows.reduce((s, r) => s + r.revenue, 0);
  const quantity = rows.reduce((s, r) => s + r.quantity, 0);
  const gross = rows.reduce((s, r) => s + r.grossSales, 0);
  const lineDiscount = rows.reduce((s, r) => s + r.lineDiscount, 0);
  const orderDiscount = rows.reduce((s, r) => s + r.orderDiscount, 0);
  const top = rows.slice(0, 10);
  const nameLabel =
    groupBy === 'category' ? 'Danh mục' : groupBy === 'variant' ? 'Món (size)' : 'Món';

  const columns: ReportColumn<ReportItemRow>[] = [
    { label: '#', value: (r) => rows.indexOf(r) + 1 },
    { label: nameLabel, value: (r) => itemName(r, groupBy) },
    ...(groupBy === 'category'
      ? []
      : [{ label: 'Danh mục', value: (r: ReportItemRow) => r.categoryName }]),
    { label: 'Số lượng', value: (r) => r.quantity, render: (r) => num(r.quantity), align: 'right' },
    {
      label: 'Tiền hàng',
      value: (r) => r.grossSales,
      render: (r) => formatMoney(r.grossSales),
      align: 'right',
    },
    {
      label: 'Giảm món',
      value: (r) => r.lineDiscount,
      render: (r) => formatMoney(r.lineDiscount),
      align: 'right',
    },
    {
      label: 'Giảm đơn (chia)',
      value: (r) => r.orderDiscount,
      render: (r) => formatMoney(r.orderDiscount),
      align: 'right',
    },
    {
      label: 'Doanh thu',
      value: (r) => r.revenue,
      render: (r) => formatMoney(r.revenue),
      align: 'right',
    },
    { label: 'Tỷ trọng', value: (r) => formatShare(r.revenue, revenue), align: 'right' },
  ];

  return (
    <Stack spacing={2}>
      <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
        <Choice value={groupBy} onChange={setGroupBy} options={GROUP_OPTIONS} />
        <Choice
          value={sortBy}
          onChange={setSortBy}
          options={[
            { value: 'revenue', label: 'Xếp theo doanh thu' },
            { value: 'quantity', label: 'Xếp theo số lượng' },
          ]}
        />
      </Stack>

      {isLoading || error ? (
        <LoadState isLoading={isLoading} error={error} />
      ) : (
        <>
          <StatGrid>
            <StatCard label="Doanh thu món" value={formatMoney(revenue)} />
            <StatCard label="Số lượng bán" value={num(quantity)} />
            <StatCard label={`Số ${nameLabel.toLowerCase()}`} value={num(rows.length)} />
            <StatCard
              label="Đứng đầu"
              value={top[0] ? itemName(top[0], groupBy) : '—'}
              hint={
                top[0]
                  ? sortBy === 'revenue'
                    ? formatMoney(top[0].revenue)
                    : `${num(top[0].quantity)} phần`
                  : undefined
              }
            />
          </StatGrid>
          <Section
            title={`Top ${top.length || ''} ${sortBy === 'revenue' ? 'theo doanh thu' : 'theo số lượng'}`}
            action={
              <CsvButton
                report={`Món bán chạy ${GROUP_OPTIONS.find((g) => g.value === groupBy)?.label ?? ''}`}
                columns={columns}
                rows={rows}
                context={csv}
              />
            }
          >
            {top.length > 0 && (
              <BarChart
                height={Math.max(160, top.length * 36 + 40)}
                layout="horizontal"
                yAxis={[
                  {
                    scaleType: 'band',
                    data: top.map((r) => itemName(r, groupBy)),
                    width: 150,
                    valueFormatter: (v: string) => (v.length > 22 ? `${v.slice(0, 21)}…` : v),
                  },
                ]}
                xAxis={
                  sortBy === 'revenue'
                    ? [{ valueFormatter: (v: number) => formatCompactMoney(v) }]
                    : [{}]
                }
                series={[
                  sortBy === 'revenue'
                    ? {
                        data: top.map((r) => r.revenue),
                        label: 'Doanh thu',
                        valueFormatter: moneyFormatter,
                      }
                    : {
                        data: top.map((r) => r.quantity),
                        label: 'Số lượng',
                        valueFormatter: (v: number | null) => num(v ?? 0),
                      },
                ]}
                hideLegend
              />
            )}
            <ReportTable
              columns={columns}
              rows={rows}
              rowKey={(r) => r.key}
              maxHeight={480}
              footer={[
                '',
                'Tổng',
                ...(groupBy === 'category' ? [] : ['']),
                num(quantity),
                formatMoney(gross),
                formatMoney(lineDiscount),
                formatMoney(orderDiscount),
                formatMoney(revenue),
                '',
              ]}
            />
          </Section>
        </>
      )}
    </Stack>
  );
}
