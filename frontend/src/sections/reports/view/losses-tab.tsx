'use client';

import { useState } from 'react';

import Chip from '@mui/material/Chip';
import Stack from '@mui/material/Stack';
import { BarChart } from '@mui/x-charts/BarChart';

import { useReportLosses } from 'src/api/tenant';

import type {
  ReportShift,
  ReportReprint,
  ReportDiscount,
  ReportLossByUser,
  ReportVoidedLine,
  ReportReturnedLine,
  ReportCancelledOrder,
} from 'src/types/api';

import type { TabProps } from './sales-tabs';
import {
  formatMoney,
  csvDateTime,
  userLossAmount,
  formatDateTime,
  formatCompactMoney,
} from '../utils';
import {
  Section,
  StatCard,
  StatGrid,
  CsvButton,
  LoadState,
  ReportTable,
  type ReportColumn,
} from '../components';

// ----------------------------------------------------------------------

type ListKey =
  | 'byUser'
  | 'voidedLines'
  | 'returnedLines'
  | 'cancelledOrders'
  | 'discounts'
  | 'reprints'
  | 'shifts';

const LISTS: { value: ListKey; label: string }[] = [
  { value: 'byUser', label: 'Theo người' },
  { value: 'voidedLines', label: 'Món huỷ' },
  { value: 'returnedLines', label: 'Món trả lại' },
  { value: 'cancelledOrders', label: 'Đơn / hoá đơn huỷ' },
  { value: 'discounts', label: 'Giảm giá' },
  { value: 'reprints', label: 'In lại' },
  { value: 'shifts', label: 'Chênh lệch ca' },
];

const num = (v: number) => v.toLocaleString('vi-VN');
const who = (name: string | null) => name ?? 'Không rõ';
const signedMoney = (v: number) => (v > 0 ? `+${formatMoney(v)}` : formatMoney(v));

type Columns = {
  byUser: ReportColumn<ReportLossByUser>[];
  voidedLines: ReportColumn<ReportVoidedLine>[];
  returnedLines: ReportColumn<ReportReturnedLine>[];
  cancelledOrders: ReportColumn<ReportCancelledOrder>[];
  discounts: ReportColumn<ReportDiscount>[];
  reprints: ReportColumn<ReportReprint>[];
  shifts: ReportColumn<ReportShift>[];
};

function lossColumns(timezone: string | undefined, showShop: boolean): Columns {
  const at = <T extends { at: string }>(label = 'Lúc'): ReportColumn<T> => ({
    label,
    value: (r) => csvDateTime(r.at, timezone),
    render: (r) => formatDateTime(r.at, timezone),
  });
  const shop = <T extends { shopName: string }>(): ReportColumn<T>[] => [
    { label: 'Quán', value: (r: T) => r.shopName, csvOnly: !showShop },
  ];
  const order = <T extends { orderCode: string }>(): ReportColumn<T> => ({
    label: 'Mã đơn',
    value: (r) => r.orderCode,
  });

  return {
    byUser: [
      { label: 'Người', value: (r) => who(r.userName) },
      { label: 'Món huỷ', value: (r) => r.voidedLines, align: 'right' },
      {
        label: 'Tiền món huỷ',
        value: (r) => r.voidedLinesAmount,
        render: (r) => formatMoney(r.voidedLinesAmount),
        align: 'right',
      },
      { label: 'Món trả lại', value: (r) => r.returnedLines, align: 'right' },
      {
        label: 'Tiền hoàn món trả lại',
        value: (r) => r.returnedLinesAmount,
        render: (r) => formatMoney(r.returnedLinesAmount),
        align: 'right',
      },
      { label: 'Đơn huỷ', value: (r) => r.cancelledOrders, align: 'right' },
      {
        label: 'Tiền đơn huỷ',
        value: (r) => r.cancelledAmount,
        render: (r) => formatMoney(r.cancelledAmount),
        align: 'right',
      },
      { label: 'Lần giảm giá', value: (r) => r.discounts, align: 'right' },
      {
        label: 'Tiền giảm giá',
        value: (r) => r.discountAmount,
        render: (r) => formatMoney(r.discountAmount),
        align: 'right',
      },
      { label: 'In lại', value: (r) => r.reprints, align: 'right' },
      { label: 'Ca chốt', value: (r) => r.shifts, align: 'right' },
      {
        label: 'Chênh lệch ca',
        value: (r) => r.shiftDifference,
        render: (r) => signedMoney(r.shiftDifference),
        align: 'right',
      },
    ],
    voidedLines: [
      at(),
      ...shop<ReportVoidedLine>(),
      order(),
      {
        label: 'Món',
        value: (r) => (r.variantName ? `${r.itemName} (${r.variantName})` : r.itemName),
      },
      { label: 'SL', value: (r) => r.quantity, align: 'right' },
      {
        label: 'Tiền',
        value: (r) => r.amount,
        render: (r) => formatMoney(r.amount),
        align: 'right',
      },
      { label: 'Lý do', value: (r) => r.reason ?? '' },
      { label: 'Người huỷ', value: (r) => who(r.userName) },
    ],
    returnedLines: [
      at(),
      ...shop<ReportReturnedLine>(),
      order(),
      {
        label: 'Món',
        value: (r) => (r.variantName ? `${r.itemName} (${r.variantName})` : r.itemName),
      },
      { label: 'SL', value: (r) => r.quantity, align: 'right' },
      {
        label: 'Tiền hoàn',
        value: (r) => r.amount,
        render: (r) => formatMoney(r.amount),
        align: 'right',
      },
      {
        label: 'Kho',
        value: (r) => (r.restock ? 'Chưa làm, cộng lại kho' : 'Đã làm, không cộng lại kho'),
      },
      { label: 'Lý do', value: (r) => r.reason ?? '' },
      { label: 'Người nhận trả', value: (r) => who(r.userName) },
    ],
    cancelledOrders: [
      at(),
      ...shop<ReportCancelledOrder>(),
      order(),
      {
        label: 'Loại',
        value: (r) => (r.status === 'voided' ? 'Huỷ hoá đơn đã trả' : 'Huỷ đơn chưa trả'),
      },
      { label: 'Tiền', value: (r) => r.total, render: (r) => formatMoney(r.total), align: 'right' },
      { label: 'Lý do', value: (r) => r.reason ?? '' },
      { label: 'Người huỷ', value: (r) => who(r.userName) },
    ],
    discounts: [
      at('Lúc trả'),
      ...shop<ReportDiscount>(),
      order(),
      {
        label: 'Áp cho',
        value: (r) => (r.target === 'order' ? 'Cả đơn' : (r.itemName ?? 'Món')),
      },
      {
        label: 'Mức',
        value: (r) => (r.kind === 'percent' ? `${r.value} %` : formatMoney(r.value)),
      },
      {
        label: 'Tiền giảm',
        value: (r) => r.amount,
        render: (r) => formatMoney(r.amount),
        align: 'right',
      },
      { label: 'Lý do', value: (r) => r.reason ?? '' },
      { label: 'Người giảm', value: (r) => who(r.userName) },
    ],
    reprints: [
      at(),
      ...shop<ReportReprint>(),
      order(),
      { label: 'Người in', value: (r) => who(r.userName) },
    ],
    shifts: [
      {
        label: 'Chốt lúc',
        value: (r) => csvDateTime(r.closedAt, timezone),
        render: (r) => formatDateTime(r.closedAt, timezone),
      },
      ...shop<ReportShift>(),
      { label: 'Mở ca', value: (r) => r.openedByName },
      { label: 'Mở lúc', value: (r) => csvDateTime(r.openedAt, timezone), csvOnly: true },
      { label: 'Người chốt', value: (r) => who(r.userName) },
      {
        label: 'Tiền mặt phải có',
        value: (r) => r.expectedCash,
        render: (r) => formatMoney(r.expectedCash),
        align: 'right',
      },
      {
        label: 'Đếm được',
        value: (r) => r.countedCash,
        render: (r) => formatMoney(r.countedCash),
        align: 'right',
      },
      {
        label: 'Chênh lệch',
        value: (r) => r.difference,
        render: (r) => signedMoney(r.difference),
        align: 'right',
      },
      { label: 'Ghi chú', value: (r) => r.note ?? '' },
    ],
  };
}

export function LossesTab({ filter, csv, allShops, timezone }: TabProps) {
  const [list, setList] = useState<ListKey>('byUser');
  const { losses, isLoading, error } = useReportLosses(filter);

  if (!losses) return <LoadState isLoading={isLoading} error={error} />;

  const columns = lossColumns(timezone, allShops);
  const sum = <T,>(rows: T[], f: (r: T) => number) => rows.reduce((s, r) => s + f(r), 0);
  const shiftDiff = sum(losses.shifts, (s) => s.difference);
  const shortShifts = losses.shifts.filter((s) => s.difference < 0).length;
  const users = losses.byUser.filter((u) => userLossAmount(u) > 0);
  const label = LISTS.find((l) => l.value === list)?.label ?? '';
  const report = `Chống thất thoát ${label}`;

  const table = (() => {
    switch (list) {
      case 'voidedLines':
        return {
          csvButton: (
            <CsvButton
              report={report}
              columns={columns.voidedLines}
              rows={losses.voidedLines}
              context={csv}
            />
          ),
          body: (
            <ReportTable
              columns={columns.voidedLines}
              rows={losses.voidedLines}
              rowKey={(r, i) => `${r.orderId}-${i}`}
              maxHeight={480}
            />
          ),
        };
      case 'returnedLines':
        return {
          csvButton: (
            <CsvButton
              report={report}
              columns={columns.returnedLines}
              rows={losses.returnedLines}
              context={csv}
            />
          ),
          body: (
            <ReportTable
              columns={columns.returnedLines}
              rows={losses.returnedLines}
              rowKey={(r, i) => `${r.orderId}-${i}`}
              maxHeight={480}
            />
          ),
        };
      case 'cancelledOrders':
        return {
          csvButton: (
            <CsvButton
              report={report}
              columns={columns.cancelledOrders}
              rows={losses.cancelledOrders}
              context={csv}
            />
          ),
          body: (
            <ReportTable
              columns={columns.cancelledOrders}
              rows={losses.cancelledOrders}
              rowKey={(r) => r.orderId}
              maxHeight={480}
            />
          ),
        };
      case 'discounts':
        return {
          csvButton: (
            <CsvButton
              report={report}
              columns={columns.discounts}
              rows={losses.discounts}
              context={csv}
            />
          ),
          body: (
            <ReportTable
              columns={columns.discounts}
              rows={losses.discounts}
              rowKey={(r, i) => `${r.orderId}-${i}`}
              maxHeight={480}
            />
          ),
        };
      case 'reprints':
        return {
          csvButton: (
            <CsvButton
              report={report}
              columns={columns.reprints}
              rows={losses.reprints}
              context={csv}
            />
          ),
          body: (
            <ReportTable
              columns={columns.reprints}
              rows={losses.reprints}
              rowKey={(r, i) => `${r.orderId}-${i}`}
              maxHeight={480}
            />
          ),
        };
      case 'shifts':
        return {
          csvButton: (
            <CsvButton
              report={report}
              columns={columns.shifts}
              rows={losses.shifts}
              context={csv}
            />
          ),
          body: (
            <ReportTable
              columns={columns.shifts}
              rows={losses.shifts}
              rowKey={(r) => r.shiftId}
              maxHeight={480}
            />
          ),
        };
      default:
        return {
          csvButton: (
            <CsvButton
              report={report}
              columns={columns.byUser}
              rows={losses.byUser}
              context={csv}
            />
          ),
          body: (
            <ReportTable
              columns={columns.byUser}
              rows={losses.byUser}
              rowKey={(r) => r.userId ?? 'unknown'}
              maxHeight={480}
            />
          ),
        };
    }
  })();

  return (
    <Stack spacing={2}>
      <StatGrid max={3}>
        <StatCard
          label="Món huỷ"
          value={formatMoney(sum(losses.voidedLines, (r) => r.amount))}
          hint={`${num(losses.voidedLines.length)} dòng`}
          tone={losses.voidedLines.length ? 'warning' : undefined}
        />
        <StatCard
          label="Món trả lại"
          value={formatMoney(sum(losses.returnedLines, (r) => r.amount))}
          hint={`${num(losses.returnedLines.length)} dòng · tiền đã hoàn`}
          tone={losses.returnedLines.length ? 'warning' : undefined}
        />
        <StatCard
          label="Đơn / hoá đơn huỷ"
          value={formatMoney(sum(losses.cancelledOrders, (r) => r.total))}
          hint={`${num(losses.cancelledOrders.filter((r) => r.status === 'cancelled').length)} đơn · ${num(
            losses.cancelledOrders.filter((r) => r.status === 'voided').length
          )} hoá đơn`}
          tone={losses.cancelledOrders.some((r) => r.status === 'voided') ? 'error' : undefined}
        />
        <StatCard
          label="Giảm giá"
          value={formatMoney(sum(losses.discounts, (r) => r.amount))}
          hint={`${num(losses.discounts.length)} lần`}
        />
        <StatCard label="In lại hoá đơn" value={num(losses.reprints.length)} hint="lần" />
        <StatCard
          label="Chênh lệch ca"
          value={signedMoney(shiftDiff)}
          hint={`${num(losses.shifts.length)} ca chốt · ${num(shortShifts)} ca thiếu`}
          tone={shiftDiff < 0 ? 'error' : undefined}
        />
      </StatGrid>

      {users.length > 0 && (
        <Section title="Tiền huỷ / trả lại / giảm giá theo người">
          <BarChart
            height={Math.max(180, users.length * 44 + 70)}
            layout="horizontal"
            yAxis={[{ scaleType: 'band', data: users.map((u) => who(u.userName)), width: 120 }]}
            xAxis={[{ valueFormatter: (v: number) => formatCompactMoney(v) }]}
            series={[
              {
                data: users.map((u) => u.voidedLinesAmount),
                label: 'Món huỷ',
                stack: 'loss',
                valueFormatter: (v) => formatMoney(v ?? 0),
              },
              {
                data: users.map((u) => u.returnedLinesAmount),
                label: 'Món trả lại',
                stack: 'loss',
                valueFormatter: (v) => formatMoney(v ?? 0),
              },
              {
                data: users.map((u) => u.cancelledAmount),
                label: 'Đơn huỷ',
                stack: 'loss',
                valueFormatter: (v) => formatMoney(v ?? 0),
              },
              {
                data: users.map((u) => u.discountAmount),
                label: 'Giảm giá',
                stack: 'loss',
                valueFormatter: (v) => formatMoney(v ?? 0),
              },
            ]}
          />
        </Section>
      )}

      <Section title="Chi tiết" action={table.csvButton}>
        <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap', mb: 1.5 }}>
          {LISTS.map((l) => (
            <Chip
              key={l.value}
              label={`${l.label} (${num(losses[l.value].length)})`}
              color={list === l.value ? 'primary' : 'default'}
              variant={list === l.value ? 'filled' : 'outlined'}
              onClick={() => setList(l.value)}
              sx={{ height: 36 }}
            />
          ))}
        </Stack>
        {table.body}
      </Section>
    </Stack>
  );
}
