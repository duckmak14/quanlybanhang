'use client';

import type { ReactNode } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import TableRow from '@mui/material/TableRow';
import TableHead from '@mui/material/TableHead';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import Typography from '@mui/material/Typography';
import TableFooter from '@mui/material/TableFooter';
import TableContainer from '@mui/material/TableContainer';
import LinearProgress from '@mui/material/LinearProgress';

import { errorMessage } from 'src/api/tenant';

import Iconify from 'src/components/iconify';

import { buildCsv, csvFileName, formatChange, type CsvCell, type DateRange } from './utils';

// ----------------------------------------------------------------------

/** Cột bảng báo cáo: `value` là số / chữ thô (dùng cho CSV), `render` là cách hiện (mặc định = `value`). */
export type ReportColumn<T> = {
  label: string;
  value: (row: T) => CsvCell;
  render?: (row: T) => ReactNode;
  align?: 'left' | 'right';
  /** Chỉ xuất CSV, không hiện trên bảng. */
  csvOnly?: boolean;
  /** Cột đầu ghim bên trái khi bảng rộng cuộn ngang (máy tính bảng). */
  sticky?: boolean;
};

/** Ô ghim trái: nền đặc để cột khác cuộn qua bên dưới. */
const stickySx = {
  position: 'sticky',
  left: 0,
  zIndex: 1,
  bgcolor: 'background.paper',
  boxShadow: (t: { palette: { divider: string } }) => `inset -1px 0 0 ${t.palette.divider}`,
} as const;

/** Thông tin chung để đặt tên file CSV. */
export type CsvContext = { range: DateRange; shopLabel: string };

export function downloadCsv(fileName: string, content: string) {
  const blob = new Blob([content], { type: 'text/csv;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

export function CsvButton<T>({
  report,
  columns,
  rows,
  context,
  label = 'Xuất CSV',
}: {
  /** Tên báo cáo trong tên file, ví dụ "Món bán chạy". */
  report: string;
  columns: ReportColumn<T>[];
  rows: T[];
  context: CsvContext;
  label?: string;
}) {
  return (
    <Button
      size="medium"
      variant="outlined"
      disabled={!rows.length}
      startIcon={<Iconify icon="solar:download-minimalistic-bold" />}
      onClick={() =>
        downloadCsv(csvFileName(report, context.range, context.shopLabel), buildCsv(columns, rows))
      }
      sx={{ flexShrink: 0 }}
    >
      {label}
    </Button>
  );
}

// ----------------------------------------------------------------------

export function StatCard({
  label,
  value,
  change,
  hint,
  tone,
}: {
  label: string;
  value: string;
  /** % so kỳ trước; `undefined` = không có ô so sánh, `null` = kỳ trước rỗng. */
  change?: number | null;
  hint?: string;
  tone?: 'error' | 'warning';
}) {
  const text = change === undefined ? null : formatChange(change);
  return (
    <Card sx={{ p: 2, height: 1 }}>
      <Typography variant="body2" sx={{ color: 'text.secondary' }} noWrap>
        {label}
      </Typography>
      <Typography
        variant="h5"
        sx={{ mt: 0.5, color: tone ? `${tone}.main` : 'text.primary', wordBreak: 'break-word' }}
      >
        {value}
      </Typography>
      {(text || hint || change === null) && (
        <Typography variant="caption" component="div" sx={{ mt: 0.5, color: 'text.secondary' }}>
          {text && (
            <Box
              component="span"
              sx={{
                fontWeight: 600,
                color:
                  (change ?? 0) > 0 ? 'success.main' : (change ?? 0) < 0 ? 'error.main' : 'inherit',
              }}
            >
              {text}
            </Box>
          )}
          {change === null && 'Kỳ trước chưa có số liệu'}
          {(text || change === null) && hint ? ' · ' : ''}
          {hint}
        </Typography>
      )}
    </Card>
  );
}

/** Lưới thẻ số: 2 cột trên điện thoại, 3 trên máy tính bảng, tối đa `max` trên máy tính. */
export function StatGrid({ children, max = 4 }: { children: ReactNode; max?: 3 | 4 }) {
  return (
    <Box
      sx={{
        display: 'grid',
        gap: 2,
        gridTemplateColumns: {
          xs: 'repeat(2, minmax(0, 1fr))',
          sm: 'repeat(3, minmax(0, 1fr))',
          lg: `repeat(${max}, minmax(0, 1fr))`,
        },
      }}
    >
      {children}
    </Box>
  );
}

/** Khung có tiêu đề + nút bên phải (CSV, lựa chọn) cho biểu đồ / bảng. */
export function Section({
  title,
  action,
  children,
}: {
  title: ReactNode;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <Card sx={{ p: { xs: 1.5, md: 2 } }}>
      <Stack
        direction="row"
        spacing={1}
        useFlexGap
        sx={{ mb: 1.5, alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap' }}
      >
        <Typography variant="subtitle1">{title}</Typography>
        {action && (
          <Stack direction="row" spacing={1} useFlexGap sx={{ flexWrap: 'wrap' }}>
            {action}
          </Stack>
        )}
      </Stack>
      {children}
    </Card>
  );
}

export function ReportTable<T>({
  columns,
  rows,
  rowKey,
  footer,
  empty = 'Không có số liệu trong kỳ.',
  maxHeight,
}: {
  columns: ReportColumn<T>[];
  rows: T[];
  rowKey: (row: T, index: number) => string;
  /** Dòng tổng: ô theo đúng thứ tự cột hiện. */
  footer?: ReactNode[];
  empty?: string;
  maxHeight?: number;
}) {
  const visible = columns.filter((c) => !c.csvOnly);
  if (!rows.length)
    return (
      <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
        {empty}
      </Typography>
    );
  return (
    <TableContainer sx={{ maxHeight, overflowX: 'auto' }}>
      <Table size="small" stickyHeader={!!maxHeight}>
        <TableHead>
          <TableRow>
            {visible.map((c) => (
              <TableCell
                key={c.label}
                align={c.align}
                sx={{ whiteSpace: 'nowrap', ...(c.sticky && { ...stickySx, zIndex: 3 }) }}
              >
                {c.label}
              </TableCell>
            ))}
          </TableRow>
        </TableHead>
        <TableBody>
          {rows.map((row, i) => (
            <TableRow key={rowKey(row, i)} hover>
              {visible.map((c) => (
                <TableCell
                  key={c.label}
                  align={c.align}
                  sx={{
                    whiteSpace: c.align === 'right' ? 'nowrap' : 'normal',
                    py: 1,
                    ...(c.sticky && stickySx),
                  }}
                >
                  {c.render ? c.render(row) : c.value(row)}
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
        {footer && (
          <TableFooter>
            <TableRow>
              {footer.map((cell, i) => (
                <TableCell
                  key={visible[i]?.label ?? i}
                  align={visible[i]?.align}
                  sx={{
                    fontWeight: 600,
                    color: 'text.primary',
                    whiteSpace: 'nowrap',
                    fontSize: 14,
                    ...(visible[i]?.sticky && stickySx),
                  }}
                >
                  {cell}
                </TableCell>
              ))}
            </TableRow>
          </TableFooter>
        )}
      </Table>
    </TableContainer>
  );
}

/** Trạng thái tải / lỗi chung của một tab. */
export function LoadState({ isLoading, error }: { isLoading: boolean; error: unknown }) {
  if (error) return <Alert severity="error">{errorMessage(error)}</Alert>;
  if (isLoading) return <LinearProgress sx={{ my: 2 }} />;
  return null;
}

/** Chiều cao biểu đồ vừa máy tính bảng dọc. */
export const CHART_HEIGHT = 300;
