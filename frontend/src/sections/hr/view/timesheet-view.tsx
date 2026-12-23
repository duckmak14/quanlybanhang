'use client';

import { useState } from 'react';

import Tab from '@mui/material/Tab';
import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import TableRow from '@mui/material/TableRow';
import Container from '@mui/material/Container';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';

import { paths } from 'src/routes/paths';

import { useResponsive } from 'src/hooks/use-responsive';

import { useAuthContext } from 'src/auth/hooks';
import { errorMessage, useMyTimesheet, useShopTimesheet } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { type Me, ROLE_LABELS, type TimesheetRow } from 'src/types/api';

import { todayIn, fullDate, formatDays } from '../utils';
import { PayrollLockedAlert } from '../../payroll/components';
import { ShopSelect, useSelectedShop } from '../../menu/components';
import {
  timeIn,
  monthOf,
  formatHM,
  addMonths,
  monthLabel,
  timeWithDay,
  formatDayCell,
  formatLateness,
  attendanceFlags,
  timesheetTotals,
} from '../work-utils';

// ----------------------------------------------------------------------

/**
 * Bảng công tháng (Q15, Q22, mục 3): "Của tôi" (mọi quán, kèm lượt chấm và ca vắng) và "Theo quán" (Quản lý+). Mỗi người:
 * Σ công (giờ:phút), muộn / sớm, ca vắng, phép đã dùng / còn lại, không lương, ốm. Chỉ ghi nhận — tiền ở Giai đoạn 5.
 */
export function TimesheetView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const canManage = user?.role === 'Owner' || user?.role === 'Manager';
  const [tab, setTab] = useState<'me' | 'shop'>('me');
  const [month, setMonth] = useState(() => monthOf(todayIn(user?.tenant.timezone)));

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Bảng công tháng"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Nhân sự' },
          { name: 'Bảng công' },
        ]}
        sx={{ mb: { xs: 2, md: 4 } }}
      />
      {canManage && (
        <Tabs value={tab} onChange={(_, v) => setTab(v)} sx={{ mb: 2 }}>
          <Tab value="me" label="Của tôi" />
          <Tab value="shop" label="Theo quán" />
        </Tabs>
      )}
      <Stack direction="row" spacing={0.5} sx={{ alignItems: 'center', mb: 2 }}>
        <IconButton
          aria-label="Tháng trước"
          onClick={() => setMonth((m) => addMonths(m, -1))}
          sx={{ minWidth: 44, minHeight: 44 }}
        >
          <Iconify icon="eva:arrow-ios-back-fill" />
        </IconButton>
        <Typography variant="subtitle1" sx={{ minWidth: 130, textAlign: 'center' }}>
          {monthLabel(month)}
        </Typography>
        <IconButton
          aria-label="Tháng sau"
          onClick={() => setMonth((m) => addMonths(m, 1))}
          sx={{ minWidth: 44, minHeight: 44 }}
        >
          <Iconify icon="eva:arrow-ios-forward-fill" />
        </IconButton>
      </Stack>
      {user &&
        (tab === 'me' ? (
          <MyTimesheetPanel user={user} month={month} />
        ) : (
          <ShopTimesheetPanel month={month} />
        ))}
    </Container>
  );
}

// ----------------------------------------------------------------------

function Stat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <Card sx={{ p: 2, flex: '1 1 140px' }}>
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        {label}
      </Typography>
      <Typography variant="h5">{value}</Typography>
      {hint && (
        <Typography variant="caption" sx={{ color: 'text.secondary' }}>
          {hint}
        </Typography>
      )}
    </Card>
  );
}

function MyTimesheetPanel({ user, month }: { user: Me; month: string }) {
  const tz = user.tenant.timezone;
  const { timesheet, error, isLoading } = useMyTimesheet(month);
  if (error) return <Alert severity="error">{errorMessage(error)}</Alert>;
  if (!timesheet) return isLoading ? null : <Alert severity="info">Chưa có dữ liệu.</Alert>;
  const { row } = timesheet;
  const attendances = timesheet.attendances.filter((a) => !a.voidedAt);

  return (
    <Stack spacing={2.5}>
      {timesheet.payrollLocked && (
        <PayrollLockedAlert
          months={[month]}
          what="Công sửa sau lúc chốt không tự vào lương."
        />
      )}
      <Stack direction="row" useFlexGap spacing={1.5} sx={{ flexWrap: 'wrap' }}>
        <Stat
          label="Công"
          value={formatHM(row.workedMinutes)}
          hint={`${row.attendanceCount} lượt`}
        />
        <Stat label="Muộn" value={`${row.lateMinutes} phút`} hint={`${row.lateCount} lần`} />
        <Stat label="Về sớm" value={`${row.earlyMinutes} phút`} hint={`${row.earlyCount} lần`} />
        <Stat
          label="Ca vắng"
          value={String(row.absentShifts)}
          hint={`/${row.scheduledShifts} ca xếp`}
        />
        <Stat
          label={`Phép năm ${row.leave.year} (dùng / tổng)`}
          value={`${formatDays(row.leave.annualUsed)} / ${formatDays(row.leave.allowance)}`}
          hint={`còn ${formatDays(row.leave.annualRemaining)} ngày`}
        />
        <Stat
          label="Nghỉ trong tháng"
          value={`${formatDays(row.leave.annualDays)} ngày phép`}
          hint={`không lương ${formatDayCell(row.leave.unpaidDays)} · ốm ${formatDayCell(row.leave.sickDays)}`}
        />
      </Stack>
      {(row.unapprovedCount > 0 || row.openCount > 0) && (
        <Alert severity="warning">
          {[
            row.unapprovedCount &&
              `${row.unapprovedCount} lượt ngoài lịch chờ duyệt (chưa tính công)`,
            row.openCount && `${row.openCount} lượt chưa chấm ra`,
          ]
            .filter(Boolean)
            .join(' · ')}
        </Alert>
      )}

      {!!timesheet.absentShifts.length && (
        <Card>
          <Typography variant="subtitle1" sx={{ p: 2, pb: 1 }}>
            Ca vắng
          </Typography>
          <Stack divider={<Box sx={{ borderTop: 1, borderColor: 'divider' }} />}>
            {timesheet.absentShifts.map((s) => (
              <Typography key={s.shiftId} variant="body2" sx={{ px: 2, py: 1 }}>
                {fullDate(s.workDate)} · {timeIn(s.startsAt, tz)}–{timeIn(s.endsAt, tz)} ·{' '}
                {s.name ?? 'Ca tự đặt'} · {s.shopName}
              </Typography>
            ))}
          </Stack>
        </Card>
      )}

      <Card>
        <Typography variant="subtitle1" sx={{ p: 2, pb: 1 }}>
          Lượt chấm công
        </Typography>
        {!attendances.length && (
          <Typography variant="body2" sx={{ color: 'text.secondary', px: 2, pb: 2 }}>
            Chưa có lượt chấm công trong tháng.
          </Typography>
        )}
        <Stack divider={<Box sx={{ borderTop: 1, borderColor: 'divider' }} />}>
          {attendances.map((a) => (
            <Box key={a.id} sx={{ px: 2, py: 1.25 }}>
              <Stack direction="row" spacing={1} sx={{ alignItems: 'baseline' }}>
                <Typography variant="subtitle2" sx={{ flex: 1 }}>
                  {fullDate(a.workDate)} · {timeWithDay(a.checkInAt, tz, a.workDate)} →{' '}
                  {timeWithDay(a.checkOutAt, tz, a.workDate)}
                </Typography>
                <Typography variant="subtitle2">{formatHM(a.workedMinutes)}</Typography>
              </Stack>
              <Typography variant="caption" sx={{ color: 'text.secondary' }} component="div">
                {a.shopName} · {a.shiftId ? (a.shiftName ?? 'Ca tự đặt') : 'ngoài lịch'}
              </Typography>
              <Stack direction="row" spacing={0.5} useFlexGap sx={{ flexWrap: 'wrap', mt: 0.5 }}>
                {attendanceFlags(a).map((f) => (
                  <Label key={f.key} color={f.color} variant="soft">
                    {f.label}
                  </Label>
                ))}
              </Stack>
            </Box>
          ))}
        </Stack>
      </Card>
    </Stack>
  );
}

// ----------------------------------------------------------------------

function ShopTimesheetPanel({ month }: { month: string }) {
  const wide = useResponsive('up', 'md');
  const { shops, shopId, select } = useSelectedShop();
  const { timesheet, error, isLoading } = useShopTimesheet(shopId, month);
  const rows = timesheet?.rows ?? [];
  const total = timesheetTotals(rows);

  if (!shopId) return <Alert severity="info">Bạn chưa được gán quán nào.</Alert>;

  return (
    <>
      <Stack direction="row" sx={{ mb: 2 }}>
        <ShopSelect shops={shops} value={shopId} onChange={select} />
      </Stack>
      {error && (
        <Alert severity="error" sx={{ mb: 2 }}>
          {errorMessage(error)}
        </Alert>
      )}
      {timesheet?.payrollLocked && (
        <Box sx={{ mb: 2 }}>
          <PayrollLockedAlert
            months={[month]}
            what="Công sửa sau lúc chốt không tự vào lương."
          />
        </Box>
      )}
      <Typography variant="caption" component="div" sx={{ color: 'text.secondary', mb: 1 }}>
        Công và ca tính ở quán này; ngày nghỉ tính mọi quán. Vắng = ca đã kết thúc, không chấm công,
        không có đơn nghỉ.
      </Typography>
      {wide ? (
        <Card>
          <TableContainer>
            <Table size="small" sx={{ minWidth: 1000, '& th, & td': { whiteSpace: 'nowrap' } }}>
              <TableHead>
                <TableRow>
                  <TableCell>Nhân viên</TableCell>
                  <TableCell align="right">Công (giờ:phút)</TableCell>
                  <TableCell>Muộn</TableCell>
                  <TableCell>Về sớm</TableCell>
                  <TableCell align="right">Ca xếp</TableCell>
                  <TableCell align="right">Vắng</TableCell>
                  <TableCell align="right">Nghỉ có đơn</TableCell>
                  <TableCell align="right">Phép (tháng)</TableCell>
                  <TableCell align="right">Phép năm dùng / còn</TableCell>
                  <TableCell align="right">Không lương</TableCell>
                  <TableCell align="right">Ốm</TableCell>
                  <TableCell>Cần xử lý</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((r) => (
                  <TableRow key={r.userId}>
                    <TableCell>
                      <Typography variant="subtitle2">{r.userName}</Typography>
                      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                        {ROLE_LABELS[r.role]}
                      </Typography>
                    </TableCell>
                    <TableCell align="right">{formatHM(r.workedMinutes)}</TableCell>
                    <TableCell>{formatLateness(r.lateMinutes, r.lateCount)}</TableCell>
                    <TableCell>{formatLateness(r.earlyMinutes, r.earlyCount)}</TableCell>
                    <TableCell align="right">{r.scheduledShifts}</TableCell>
                    <TableCell
                      align="right"
                      sx={{ color: r.absentShifts ? 'error.main' : undefined }}
                    >
                      {r.absentShifts || '—'}
                    </TableCell>
                    <TableCell align="right">{r.leaveShifts || '—'}</TableCell>
                    <TableCell align="right">{formatDayCell(r.leave.annualDays)}</TableCell>
                    <TableCell align="right">
                      {formatDays(r.leave.annualUsed)} / {formatDays(r.leave.annualRemaining)}
                    </TableCell>
                    <TableCell align="right">{formatDayCell(r.leave.unpaidDays)}</TableCell>
                    <TableCell align="right">{formatDayCell(r.leave.sickDays)}</TableCell>
                    <TableCell>
                      <Pending row={r} />
                    </TableCell>
                  </TableRow>
                ))}
                {rows.length > 1 && (
                  <TableRow sx={{ '& td': { fontWeight: 600 } }}>
                    <TableCell>Tổng</TableCell>
                    <TableCell align="right">{formatHM(total.workedMinutes)}</TableCell>
                    <TableCell>{formatLateness(total.lateMinutes, total.lateCount)}</TableCell>
                    <TableCell>{formatLateness(total.earlyMinutes, total.earlyCount)}</TableCell>
                    <TableCell align="right">{total.scheduledShifts}</TableCell>
                    <TableCell align="right">{total.absentShifts || '—'}</TableCell>
                    <TableCell align="right">{total.leaveShifts || '—'}</TableCell>
                    <TableCell align="right">{formatDayCell(total.annualDays)}</TableCell>
                    <TableCell />
                    <TableCell align="right">{formatDayCell(total.unpaidDays)}</TableCell>
                    <TableCell align="right">{formatDayCell(total.sickDays)}</TableCell>
                    <TableCell />
                  </TableRow>
                )}
              </TableBody>
            </Table>
          </TableContainer>
        </Card>
      ) : (
        <Stack spacing={1.5}>
          {rows.map((r) => (
            <Card key={r.userId} sx={{ p: 1.5 }}>
              <Stack direction="row" sx={{ alignItems: 'baseline' }}>
                <Typography variant="subtitle2" sx={{ flex: 1 }}>
                  {r.userName}
                </Typography>
                <Typography variant="h6">{formatHM(r.workedMinutes)}</Typography>
              </Stack>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Muộn {formatLateness(r.lateMinutes, r.lateCount)} · Sớm{' '}
                {formatLateness(r.earlyMinutes, r.earlyCount)}
              </Typography>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                {r.scheduledShifts} ca · vắng {r.absentShifts} · nghỉ có đơn {r.leaveShifts}
              </Typography>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Phép năm dùng {formatDays(r.leave.annualUsed)} / còn{' '}
                {formatDays(r.leave.annualRemaining)} · không lương{' '}
                {formatDayCell(r.leave.unpaidDays)} · ốm {formatDayCell(r.leave.sickDays)}
              </Typography>
              <Pending row={r} />
            </Card>
          ))}
        </Stack>
      )}
      {!isLoading && !rows.length && (
        <Typography variant="body2" sx={{ color: 'text.secondary', mt: 2 }}>
          Chưa có ai trong bảng công tháng này.
        </Typography>
      )}
    </>
  );
}

function Pending({ row }: { row: TimesheetRow }) {
  if (!row.unapprovedCount && !row.openCount) return null;
  return (
    <Stack direction="row" spacing={0.5} useFlexGap sx={{ flexWrap: 'wrap', mt: 0.5 }}>
      {!!row.unapprovedCount && (
        <Label color="error" variant="soft">
          {row.unapprovedCount} chờ duyệt
        </Label>
      )}
      {!!row.openCount && (
        <Label color="warning" variant="soft">
          {row.openCount} chưa ra
        </Label>
      )}
    </Stack>
  );
}
