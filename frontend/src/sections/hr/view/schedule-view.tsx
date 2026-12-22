'use client';

import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Chip from '@mui/material/Chip';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Tooltip from '@mui/material/Tooltip';
import { alpha } from '@mui/material/styles';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import Container from '@mui/material/Container';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import ButtonBase from '@mui/material/ButtonBase';
import TableContainer from '@mui/material/TableContainer';

import { paths } from 'src/routes/paths';

import { useResponsive } from 'src/hooks/use-responsive';

import { useAuthContext } from 'src/auth/hooks';
import { useEmployees, errorMessage, useWorkShifts } from 'src/api/tenant';

import Iconify from 'src/components/iconify';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import type { WorkShift } from 'src/types/api';

import { ShopSelect, useSelectedShop } from '../../menu/components';
import {
  DayHeader,
  ShiftDialog,
  CopyWeekDialog,
  TemplatesDialog,
  type ShiftTarget,
} from '../schedule-dialogs';
import {
  addDays,
  todayIn,
  mondayOf,
  weekDays,
  dayMonth,
  weekLabel,
  weekdayShort,
  type WeekRow,
  buildWeekGrid,
  formatDuration,
  formatShiftTime,
  rowPlannedMinutes,
  assignableEmployees,
} from '../utils';

// ----------------------------------------------------------------------

const TOUCH_SX = { minWidth: 44, minHeight: 44 };

/**
 * Lịch làm tuần theo quán (Q5, Q6, Q14–Q16): hàng = nhân viên, cột = ngày. Quản lý trở lên xếp / sửa / xoá ca, chép
 * tuần trước, quản lý ca mẫu; Nhân viên chỉ xem lịch cả quán. Điện thoại: xem theo từng ngày.
 */
export function ScheduleView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const canEdit = user?.role === 'Owner' || user?.role === 'Manager';
  const wide = useResponsive('up', 'md');
  const { shops, shopId, select } = useSelectedShop();
  const shop = shops.find((s) => s.id === shopId);

  const today = todayIn(user?.tenant.timezone);
  const [monday, setMonday] = useState(() => mondayOf(today));
  const days = useMemo(() => weekDays(monday), [monday]);
  const [day, setDay] = useState(today);
  const dayIndex = Math.max(0, days.indexOf(day));

  const range = useMemo(() => ({ from: days[0], to: days[6] }), [days]);
  const { shifts, error, isLoading, mutate } = useWorkShifts(shopId, range);
  const { employees } = useEmployees();

  const people = useMemo(
    () =>
      shopId
        ? assignableEmployees(employees, shopId).map((e) => ({
            userId: e.userId,
            displayName: e.displayName,
          }))
        : [],
    [employees, shopId]
  );
  const rows = useMemo(() => buildWeekGrid(shifts, people, days), [shifts, people, days]);

  const [target, setTarget] = useState<ShiftTarget | null>(null);
  const [copyOpen, setCopyOpen] = useState(false);
  const [templatesOpen, setTemplatesOpen] = useState(false);

  const goWeek = (delta: number) => {
    const next = addDays(monday, delta * 7);
    setMonday(next);
    setDay(next <= today && today <= addDays(next, 6) ? today : next);
  };

  const onShift = (s: WorkShift) => canEdit && setTarget({ mode: 'edit', shift: s });
  const onAdd = (row: WeekRow, date: string) =>
    setTarget({ mode: 'new', userId: row.userId, workDate: date });

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Lịch làm"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Nhân sự' },
          { name: 'Lịch làm' },
        ]}
        action={
          shopId && (
            <Stack direction="row" spacing={1} sx={{ flexWrap: 'wrap', justifyContent: 'flex-end' }}>
              <Button
                variant="outlined"
                startIcon={<Iconify icon="solar:clock-circle-bold" />}
                onClick={() => setTemplatesOpen(true)}
              >
                Ca mẫu
              </Button>
              {canEdit && (
                <Button
                  variant="contained"
                  startIcon={<Iconify icon="solar:copy-bold" />}
                  onClick={() => setCopyOpen(true)}
                >
                  Chép tuần trước
                </Button>
              )}
            </Stack>
          )
        }
        sx={{ mb: { xs: 3, md: 5 } }}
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
            <Stack direction="row" spacing={0.5} sx={{ alignItems: 'center' }}>
              <IconButton aria-label="Tuần trước" onClick={() => goWeek(-1)} sx={TOUCH_SX}>
                <Iconify icon="eva:arrow-ios-back-fill" />
              </IconButton>
              <Typography variant="subtitle1" sx={{ minWidth: 170, textAlign: 'center' }}>
                {weekLabel(monday)}
              </Typography>
              <IconButton aria-label="Tuần sau" onClick={() => goWeek(1)} sx={TOUCH_SX}>
                <Iconify icon="eva:arrow-ios-forward-fill" />
              </IconButton>
              {monday !== mondayOf(today) && (
                <Button
                  size="small"
                  onClick={() => {
                    setMonday(mondayOf(today));
                    setDay(today);
                  }}
                >
                  Tuần này
                </Button>
              )}
            </Stack>
            <Legend />
          </Stack>

          {error && (
            <Alert severity="error" sx={{ mb: 2 }}>
              {errorMessage(error)}
            </Alert>
          )}

          {wide ? (
            <WeekTable
              rows={rows}
              days={days}
              today={today}
              canEdit={canEdit}
              onShift={onShift}
              onAdd={onAdd}
            />
          ) : (
            <DayList
              rows={rows}
              days={days}
              dayIndex={dayIndex}
              loading={isLoading}
              today={today}
              canEdit={canEdit}
              onDay={(i) => setDay(days[i])}
              onShift={onShift}
              onAdd={onAdd}
            />
          )}
          {!isLoading && !rows.length && (
            <Typography variant="body2" sx={{ color: 'text.secondary', mt: 2 }}>
              Chưa có ai được gán quán này và tuần này chưa có ca.
            </Typography>
          )}
        </>
      )}

      {target && shopId && (
        <ShiftDialog
          shopId={shopId}
          target={target}
          people={people}
          onClose={() => setTarget(null)}
          onSaved={() => mutate()}
        />
      )}
      {copyOpen && shopId && (
        <CopyWeekDialog
          shopId={shopId}
          shopName={shop?.name ?? ''}
          monday={monday}
          onClose={() => setCopyOpen(false)}
          onSaved={() => mutate()}
        />
      )}
      {templatesOpen && shopId && (
        <TemplatesDialog
          shopId={shopId}
          shopName={shop?.name ?? ''}
          canEdit={canEdit}
          onClose={() => setTemplatesOpen(false)}
        />
      )}
    </Container>
  );
}

// ----------------------------------------------------------------------

function Legend() {
  return (
    <Stack direction="row" spacing={1} sx={{ flexWrap: 'wrap', ml: { sm: 'auto' } }}>
      <Chip size="small" label="Ca làm" color="primary" variant="soft" />
      <Chip size="small" label="Nghỉ có đơn" color="warning" variant="soft" />
      <Chip
        size="small"
        label="Đã chấm công"
        variant="outlined"
        icon={<Iconify icon="solar:check-circle-bold" width={16} />}
      />
    </Stack>
  );
}

/** Một ca: nền xanh, nghỉ có đơn nền cam + gạch giờ; dấu tích khi đã có lượt chấm. */
function ShiftChip({
  shift,
  canEdit,
  onClick,
}: {
  shift: WorkShift;
  canEdit: boolean;
  onClick: () => void;
}) {
  const leave = !!shift.leaveRequestId;
  const content = (
    <Box
      sx={(theme) => {
        const color = leave ? theme.palette.warning : theme.palette.primary;
        return {
          width: 1,
          px: 1,
          py: 0.5,
          borderRadius: 1,
          textAlign: 'left',
          bgcolor: alpha(color.main, 0.12),
          color: color.dark,
          borderLeft: `3px solid ${color.main}`,
        };
      }}
    >
      <Stack direction="row" spacing={0.5} sx={{ alignItems: 'center' }}>
        <Typography variant="caption" sx={{ fontWeight: 600, textDecoration: leave ? 'line-through' : 'none' }}>
          {formatShiftTime(shift.startTime, shift.endTime)}
        </Typography>
        {shift.hasAttendance && <Iconify icon="solar:check-circle-bold" width={14} />}
      </Stack>
      <Typography variant="caption" component="div" noWrap>
        {leave ? 'Nghỉ có đơn' : (shift.name ?? 'Ca tự đặt')}
      </Typography>
    </Box>
  );
  if (!canEdit) return content;
  return (
    <ButtonBase
      onClick={onClick}
      aria-label={`Sửa ca ${shift.userName} ${shift.workDate} ${shift.startTime}`}
      sx={{ width: 1, borderRadius: 1, minHeight: 44 }}
    >
      {content}
    </ButtonBase>
  );
}

function AddButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <Tooltip title="Xếp ca">
      <IconButton size="small" aria-label={label} onClick={onClick} sx={{ ...TOUCH_SX, opacity: 0.6 }}>
        <Iconify icon="mingcute:add-line" />
      </IconButton>
    </Tooltip>
  );
}

function PersonCell({ row }: { row: WeekRow }) {
  const minutes = rowPlannedMinutes(row);
  return (
    <>
      <Typography variant="subtitle2" noWrap>
        {row.name}
      </Typography>
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        {minutes ? formatDuration(minutes) : 'Chưa có ca'}
        {!row.assignable && ' · không còn gán quán'}
      </Typography>
    </>
  );
}

function WeekTable({
  rows,
  days,
  today,
  canEdit,
  onShift,
  onAdd,
}: {
  rows: WeekRow[];
  days: string[];
  today: string;
  canEdit: boolean;
  onShift: (s: WorkShift) => void;
  onAdd: (row: WeekRow, date: string) => void;
}) {
  return (
    <Card>
      <TableContainer>
        <Table size="small" sx={{ tableLayout: 'fixed', minWidth: 960 }}>
          <TableHead>
            <TableRow>
              <TableCell
                sx={{ width: 180, position: 'sticky', left: 0, zIndex: 3, bgcolor: 'background.paper' }}
              >
                Nhân viên
              </TableCell>
              {days.map((d) => (
                <TableCell
                  key={d}
                  sx={{ bgcolor: d === today ? 'action.selected' : undefined }}
                >
                  <DayHeader date={d} today={d === today} />
                </TableCell>
              ))}
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map((row) => (
              <TableRow key={row.userId}>
                <TableCell
                  sx={{
                    position: 'sticky',
                    left: 0,
                    zIndex: 1,
                    bgcolor: 'background.paper',
                    verticalAlign: 'top',
                  }}
                >
                  <PersonCell row={row} />
                </TableCell>
                {row.cells.map((cell, i) => (
                  <TableCell
                    key={days[i]}
                    sx={{
                      verticalAlign: 'top',
                      px: 0.5,
                      bgcolor: days[i] === today ? 'action.hover' : undefined,
                    }}
                  >
                    <Stack spacing={0.5} sx={{ alignItems: 'center' }}>
                      {cell.map((s) => (
                        <ShiftChip key={s.id} shift={s} canEdit={canEdit} onClick={() => onShift(s)} />
                      ))}
                      {canEdit && row.assignable && (
                        <AddButton
                          label={`Xếp ca ${row.name} ngày ${dayMonth(days[i])}`}
                          onClick={() => onAdd(row, days[i])}
                        />
                      )}
                    </Stack>
                  </TableCell>
                ))}
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </TableContainer>
    </Card>
  );
}

/** Điện thoại: chọn ngày trong tuần, danh sách người của ngày đó. */
function DayList({
  rows,
  days,
  dayIndex,
  today,
  canEdit,
  onDay,
  loading,
  onShift,
  onAdd,
}: {
  rows: WeekRow[];
  days: string[];
  dayIndex: number;
  today: string;
  canEdit: boolean;
  onDay: (i: number) => void;
  loading: boolean;
  onShift: (s: WorkShift) => void;
  onAdd: (row: WeekRow, date: string) => void;
}) {
  const date = days[dayIndex];
  // Nhân viên: chỉ người có ca hôm đó; Quản lý: mọi người để xếp thêm.
  const visible = rows.filter((r) => r.cells[dayIndex].length || (canEdit && r.assignable));
  return (
    <>
      <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(7, 1fr)', gap: 0.5, mb: 2 }}>
        {days.map((d, i) => {
          const count = rows.reduce((n, r) => n + r.cells[i].length, 0);
          return (
            <ButtonBase
              key={d}
              onClick={() => onDay(i)}
              sx={{
                py: 1,
                borderRadius: 1,
                flexDirection: 'column',
                border: 1,
                borderColor: i === dayIndex ? 'primary.main' : 'divider',
                bgcolor: i === dayIndex ? 'primary.lighter' : undefined,
                color: d === today ? 'primary.main' : undefined,
              }}
            >
              <Typography variant="subtitle2">{weekdayShort(d)}</Typography>
              <Typography variant="caption">{dayMonth(d)}</Typography>
              <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                {count ? `${count} ca` : '·'}
              </Typography>
            </ButtonBase>
          );
        })}
      </Box>
      <Card>
        <Stack divider={<Box sx={{ borderTop: 1, borderColor: 'divider' }} />}>
          {visible.map((row) => (
            <Stack key={row.userId} direction="row" spacing={1.5} sx={{ p: 1.5, alignItems: 'flex-start' }}>
              <Box sx={{ width: 120, flexShrink: 0, pt: 0.5 }}>
                <PersonCell row={row} />
              </Box>
              <Stack spacing={0.5} sx={{ flex: 1, minWidth: 0 }}>
                {row.cells[dayIndex].map((s) => (
                  <ShiftChip key={s.id} shift={s} canEdit={canEdit} onClick={() => onShift(s)} />
                ))}
              </Stack>
              {canEdit && row.assignable && (
                <AddButton label={`Xếp ca ${row.name} ngày ${dayMonth(date)}`} onClick={() => onAdd(row, date)} />
              )}
            </Stack>
          ))}
          {!loading && !visible.length && (
            <Typography variant="body2" sx={{ color: 'text.secondary', p: 2 }}>
              Không có ca ngày này.
            </Typography>
          )}
        </Stack>
      </Card>
    </>
  );
}
