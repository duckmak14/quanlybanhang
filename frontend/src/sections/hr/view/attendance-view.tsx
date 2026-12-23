'use client';

import { useMemo, useState, useEffect } from 'react';

import Tab from '@mui/material/Tab';
import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Menu from '@mui/material/Menu';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Switch from '@mui/material/Switch';
import MenuItem from '@mui/material/MenuItem';
import TableRow from '@mui/material/TableRow';
import Container from '@mui/material/Container';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';
import FormControlLabel from '@mui/material/FormControlLabel';

import { paths } from 'src/routes/paths';
import { useSearchParams } from 'src/routes/hooks';

import { useResponsive } from 'src/hooks/use-responsive';

import { useAuthContext } from 'src/auth/hooks';
import {
  checkIn,
  checkOut,
  useEmployees,
  errorMessage,
  useMyAttendance,
  useShopAttendances,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';
import { useSettingsContext } from 'src/components/settings';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import type { Me, MyShift, Attendance } from 'src/types/api';

import { rangeError } from '../../reports/utils';
import { PayrollLockedAlert } from '../../payroll/components';
import { ShopSelect, useSelectedShop } from '../../menu/components';
import { todayIn, fullDate, formatDuration, assignableEmployees } from '../utils';
import {
  AddAttendanceDialog,
  type AttendanceAction,
  AttendanceActionDialog,
} from '../attendance-dialogs';
import {
  timeIn,
  monthOf,
  clockIn,
  formatHM,
  lastDays,
  matchShift,
  shiftState,
  timeWithDay,
  needsApproval,
  minutesBetween,
  attendanceFlags,
  MAX_OPEN_MINUTES,
  SHIFT_STATE_LABELS,
  canManageAttendance,
} from '../work-utils';

// ----------------------------------------------------------------------

/**
 * Chấm công (Q7–Q12, Q23). "Của tôi": nút Vào / Ra lớn (dùng trên điện thoại), ca quanh hiện tại, giờ server, cảnh báo
 * ngoài lịch / ngoài quán / lượt mở quá 16 giờ. "Quản lý công" (Quản lý+): lượt chấm theo quán + khoảng ngày, cờ,
 * thêm tay / sửa giờ / duyệt ngoài lịch / duyệt làm thêm / huỷ, bắt buộc lý do.
 */
export function AttendanceView() {
  const settings = useSettingsContext();
  const { user } = useAuthContext();
  const search = useSearchParams();
  const canManage = user?.role === 'Owner' || user?.role === 'Manager';
  const [tab, setTab] = useState<'me' | 'manage'>(
    canManage && search.get('tab') === 'manage' ? 'manage' : 'me'
  );

  return (
    <Container maxWidth={settings.themeStretch ? false : 'xl'}>
      <CustomBreadcrumbs
        heading="Chấm công"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Nhân sự' },
          { name: 'Chấm công' },
        ]}
        sx={{ mb: { xs: 2, md: 4 } }}
      />
      {canManage && (
        <Tabs value={tab} onChange={(_, v) => setTab(v)} sx={{ mb: 2 }}>
          <Tab value="me" label="Của tôi" />
          <Tab value="manage" label="Quản lý công" />
        </Tabs>
      )}
      {user && (tab === 'me' ? <MyAttendancePanel user={user} /> : <ManagePanel user={user} />)}
    </Container>
  );
}

// ----------------------------------------------------------------------
// Của tôi.

/** Đồng hồ chạy theo giờ server (lệch giờ máy được bù). */
function useServerClock(serverTime: string | undefined) {
  const [offset, setOffset] = useState(0);
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    if (serverTime) setOffset(Date.parse(serverTime) - Date.now());
  }, [serverTime]);
  useEffect(() => {
    const id = setInterval(() => setNow(new Date(Date.now() + offset)), 1000);
    setNow(new Date(Date.now() + offset));
    return () => clearInterval(id);
  }, [offset]);
  return now;
}

const STATE_COLORS = {
  leave: 'warning',
  done: 'success',
  now: 'primary',
  upcoming: 'info',
  past: 'error',
} as const;

function MyAttendancePanel({ user }: { user: Me }) {
  const { enqueueSnackbar } = useSnackbar();
  const tz = user.tenant.timezone;
  const { attendance, error, isLoading, mutate } = useMyAttendance();
  const { shops, shopId, select } = useSelectedShop();
  const now = useServerClock(attendance?.serverTime);
  const today = todayIn(tz, now);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  // Tải lại mỗi phút: cờ "thiếu giờ ra", trạng thái ca, giờ server.
  useEffect(() => {
    const id = setInterval(() => mutate(), 60_000);
    return () => clearInterval(id);
  }, [mutate]);

  const open = attendance?.open ?? null;
  const shifts = attendance?.shifts ?? [];
  const match = shopId ? matchShift(shifts, shopId, now, user.tenant.earlyCheckinMinutes) : null;
  const openMinutes = open ? minutesBetween(open.checkInAt, now) : 0;
  const locked = !!open && (open.checkOutLocked || openMinutes > MAX_OPEN_MINUTES);

  const run = async (fn: () => Promise<Attendance>, verb: string) => {
    setBusy(true);
    setActionError(null);
    try {
      const a = await fn();
      const notes = [
        a.lateMinutes > 0 && `muộn ${a.lateMinutes} phút`,
        a.earlyMinutes > 0 && `về sớm ${a.earlyMinutes} phút`,
        a.unscheduled && 'ngoài lịch, chờ Quản lý duyệt',
        a.offSite && 'ngoài quán (mạng khác mạng của quán)',
      ].filter(Boolean);
      enqueueSnackbar(
        `${verb} lúc ${timeIn(verb === 'Đã chấm ra' ? a.checkOutAt : a.checkInAt, tz)}${notes.length ? ` · ${notes.join(', ')}` : ''}`,
        { variant: notes.length ? 'warning' : 'success' }
      );
    } catch (e) {
      setActionError(errorMessage(e));
    } finally {
      setBusy(false);
      mutate();
    }
  };

  return (
    <Stack spacing={2.5} sx={{ maxWidth: 640, mx: 'auto' }}>
      {error && <Alert severity="error">{errorMessage(error)}</Alert>}

      <Card sx={{ p: { xs: 2, sm: 3 } }}>
        <Stack spacing={2} sx={{ alignItems: 'stretch' }}>
          <Box sx={{ textAlign: 'center' }}>
            <Typography variant="h2" component="div" sx={{ fontVariantNumeric: 'tabular-nums' }}>
              {clockIn(now, tz)}
            </Typography>
            <Typography variant="body2" sx={{ color: 'text.secondary' }}>
              Giờ máy chủ · {fullDate(today)}
            </Typography>
          </Box>

          {open ? (
            <Alert severity={open.missingCheckOut || locked ? 'error' : 'success'} icon={false}>
              <Typography variant="subtitle1">
                Đang trong ca từ {timeWithDay(open.checkInAt, tz, today)} · {open.shopName}
              </Typography>
              <Typography variant="body2">
                {open.shiftId
                  ? `${open.shiftName ?? 'Ca tự đặt'} ${timeIn(open.shiftStartsAt, tz)}–${timeIn(open.shiftEndsAt, tz)}`
                  : 'Ngoài lịch (chờ Quản lý duyệt mới tính công)'}{' '}
                · đã {formatDuration(openMinutes)}
              </Typography>
              <FlagList a={open} />
            </Alert>
          ) : (
            <>
              <ShopSelect shops={shops} value={shopId} onChange={select} />
              {!shops.length ? (
                <Alert severity="info">Bạn chưa được gán quán nào.</Alert>
              ) : match ? (
                <Alert severity="info" icon={false}>
                  Vào ca <strong>{match.name ?? 'tự đặt'}</strong> {match.startTime}–{match.endTime}{' '}
                  · {match.shopName}
                </Alert>
              ) : (
                !isLoading && (
                  <Alert severity="warning">
                    Không có ca khớp giờ này ở quán đã chọn: lượt sẽ là <strong>ngoài lịch</strong>,
                    Quản lý duyệt mới tính công.
                  </Alert>
                )
              )}
            </>
          )}

          {locked && (
            <Alert severity="error">
              Lượt đã mở quá 16 giờ: không tự chấm ra được. Nhờ Quản lý sửa giờ ra.
            </Alert>
          )}
          {open?.missingCheckOut && !locked && (
            <Alert severity="warning">
              Lượt đã sang ngày sau mà chưa chấm ra: chấm ra ngay hoặc báo Quản lý sửa.
            </Alert>
          )}
          {actionError && <Alert severity="error">{actionError}</Alert>}

          {open ? (
            <Button
              size="large"
              variant="contained"
              color="error"
              loading={busy}
              disabled={locked || isLoading}
              onClick={() => run(checkOut, 'Đã chấm ra')}
              startIcon={<Iconify icon="solar:logout-3-bold" width={28} />}
              sx={{ minHeight: 72, fontSize: 22 }}
            >
              Ra ca
            </Button>
          ) : (
            <Button
              size="large"
              variant="contained"
              color="success"
              loading={busy}
              disabled={!shopId || isLoading}
              onClick={() => shopId && run(() => checkIn(shopId), 'Đã chấm vào')}
              startIcon={<Iconify icon="solar:login-3-bold" width={28} />}
              sx={{ minHeight: 72, fontSize: 22 }}
            >
              Vào ca
            </Button>
          )}
          <Typography variant="caption" sx={{ color: 'text.secondary', textAlign: 'center' }}>
            Giờ chấm lấy theo máy chủ. Chấm ngoài mạng của quán vẫn được nhưng bị đánh dấu
            &quot;ngoài quán&quot;.
          </Typography>
        </Stack>
      </Card>

      <Card>
        <Typography variant="subtitle1" sx={{ p: 2, pb: 1 }}>
          Ca hôm nay và sắp tới
        </Typography>
        {!shifts.length && !isLoading && (
          <Typography variant="body2" sx={{ color: 'text.secondary', px: 2, pb: 2 }}>
            Không có ca trong 36 giờ tới.
          </Typography>
        )}
        <Stack divider={<Box sx={{ borderTop: 1, borderColor: 'divider' }} />}>
          {shifts.map((s) => (
            <MyShiftRow
              key={s.id}
              shift={s}
              now={now}
              today={today}
              tz={tz}
              early={user.tenant.earlyCheckinMinutes}
            />
          ))}
        </Stack>
      </Card>
    </Stack>
  );
}

function MyShiftRow({
  shift: s,
  now,
  today,
  tz,
  early,
}: {
  shift: MyShift;
  now: Date;
  today: string;
  tz: string;
  early: number;
}) {
  const state = shiftState(s, now);
  return (
    <Stack direction="row" spacing={1.5} sx={{ px: 2, py: 1.5, alignItems: 'center' }}>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography
          variant="subtitle2"
          sx={{ textDecoration: state === 'leave' ? 'line-through' : 'none' }}
        >
          {s.workDate === today ? 'Hôm nay' : fullDate(s.workDate)} · {s.startTime}–{s.endTime}
        </Typography>
        <Typography variant="caption" sx={{ color: 'text.secondary' }} noWrap component="div">
          {s.name ?? 'Ca tự đặt'} · {s.shopName}
          {s.breakMinutes ? ` · nghỉ ${s.breakMinutes} phút` : ''}
          {state === 'upcoming'
            ? ` · chấm vào từ ${timeIn(new Date(Date.parse(s.startsAt) - early * 60_000).toISOString(), tz)}`
            : ''}
        </Typography>
      </Box>
      <Label color={STATE_COLORS[state]} variant="soft">
        {SHIFT_STATE_LABELS[state]}
      </Label>
    </Stack>
  );
}

function FlagList({ a }: { a: Attendance }) {
  const flags = attendanceFlags(a);
  if (!flags.length) return null;
  return (
    <Stack direction="row" spacing={0.5} useFlexGap sx={{ flexWrap: 'wrap', mt: 0.5 }}>
      {flags.map((f) => (
        <Label key={f.key} color={f.color} variant="soft">
          {f.label}
        </Label>
      ))}
    </Stack>
  );
}

// ----------------------------------------------------------------------
// Quản lý công.

type Target = { attendance: Attendance; action: AttendanceAction };

function ManagePanel({ user }: { user: Me }) {
  const tz = user.tenant.timezone;
  const wide = useResponsive('up', 'md');
  const today = todayIn(tz);
  // `?tab=manage&from=&to=&shop=`: mở từ danh sách vấn đề trước khi chốt lương.
  const search = useSearchParams();
  const { shops, shopId, select } = useSelectedShop(search.get('shop'));
  const [range, setRange] = useState(() => {
    const linked = { from: search.get('from') ?? '', to: search.get('to') ?? '' };
    return rangeError(linked) ? lastDays(today, 7) : linked;
  });
  const [onlyIssues, setOnlyIssues] = useState(false);
  const [showVoided, setShowVoided] = useState(false);
  const { attendances, error, isLoading, mutate } = useShopAttendances(shopId, range);
  const { employees } = useEmployees();
  const [target, setTarget] = useState<Target | null>(null);
  const [adding, setAdding] = useState(false);

  const people = useMemo(
    () =>
      shopId
        ? assignableEmployees(employees, shopId)
            .filter((e) => user.role === 'Owner' || e.userId !== user.id)
            .map((e) => ({ userId: e.userId, displayName: e.displayName }))
        : [],
    [employees, shopId, user]
  );

  const rows = attendances.filter((a) => {
    if (a.voidedAt && !showVoided) return false;
    if (!onlyIssues) return true;
    return (
      !a.voidedAt &&
      (needsApproval(a) ||
        a.missingCheckOut ||
        a.lateMinutes > 0 ||
        a.earlyMinutes > 0 ||
        a.offSite)
    );
  });
  const pending = attendances.filter(needsApproval).length;
  const missing = attendances.filter((a) => !a.voidedAt && a.missingCheckOut).length;
  const lockedMonths = [
    ...new Set(attendances.filter((a) => a.payrollLocked).map((a) => monthOf(a.workDate))),
  ].sort();

  const setDate = (key: 'from' | 'to') => (e: React.ChangeEvent<HTMLInputElement>) =>
    e.target.value && setRange((r) => ({ ...r, [key]: e.target.value }));

  if (!shopId) return <Alert severity="info">Bạn chưa được gán quán nào.</Alert>;

  return (
    <>
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={2}
        useFlexGap
        sx={{ mb: 2, alignItems: { sm: 'center' }, flexWrap: 'wrap' }}
      >
        <ShopSelect shops={shops} value={shopId} onChange={select} />
        <Stack direction="row" spacing={1}>
          <TextField
            type="date"
            size="small"
            label="Từ ngày"
            value={range.from}
            onChange={setDate('from')}
            slotProps={{ inputLabel: { shrink: true } }}
            sx={{ flex: 1 }}
          />
          <TextField
            type="date"
            size="small"
            label="Đến ngày"
            value={range.to}
            onChange={setDate('to')}
            slotProps={{ inputLabel: { shrink: true } }}
            sx={{ flex: 1 }}
          />
        </Stack>
        <FormControlLabel
          control={
            <Switch checked={onlyIssues} onChange={(e) => setOnlyIssues(e.target.checked)} />
          }
          label="Chỉ lượt cần xem"
        />
        <FormControlLabel
          control={
            <Switch checked={showVoided} onChange={(e) => setShowVoided(e.target.checked)} />
          }
          label="Hiện lượt đã huỷ"
        />
        <Button
          variant="contained"
          startIcon={<Iconify icon="mingcute:add-line" />}
          onClick={() => setAdding(true)}
          sx={{ ml: { sm: 'auto' } }}
        >
          Thêm tay
        </Button>
      </Stack>

      {!!lockedMonths.length && (
        <Box sx={{ mb: 2 }}>
          <PayrollLockedAlert months={lockedMonths} />
        </Box>
      )}
      {(pending > 0 || missing > 0) && (
        <Alert severity="warning" sx={{ mb: 2 }}>
          {[
            pending && `${pending} lượt ngoài lịch chờ duyệt`,
            missing && `${missing} lượt thiếu giờ ra`,
          ]
            .filter(Boolean)
            .join(' · ')}
        </Alert>
      )}
      {error && (
        <Alert severity="error" sx={{ mb: 2 }}>
          {errorMessage(error)}
        </Alert>
      )}

      {wide ? (
        <Card>
          <TableContainer>
            <Table size="small" sx={{ minWidth: 860 }}>
              <TableHead>
                <TableRow>
                  <TableCell>Nhân viên</TableCell>
                  <TableCell>Ngày</TableCell>
                  <TableCell>Ca</TableCell>
                  <TableCell>Vào</TableCell>
                  <TableCell>Ra</TableCell>
                  <TableCell align="right">Công</TableCell>
                  <TableCell>Cờ</TableCell>
                  <TableCell width={56} />
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((a) => (
                  <TableRow key={a.id} sx={{ opacity: a.voidedAt ? 0.55 : 1 }}>
                    <TableCell>{a.userName}</TableCell>
                    <TableCell>{fullDate(a.workDate)}</TableCell>
                    <TableCell>
                      {a.shiftId
                        ? `${a.shiftName ?? 'Tự đặt'} ${timeIn(a.shiftStartsAt, tz)}–${timeIn(a.shiftEndsAt, tz)}`
                        : '—'}
                    </TableCell>
                    <TableCell>{timeWithDay(a.checkInAt, tz, a.workDate)}</TableCell>
                    <TableCell>{timeWithDay(a.checkOutAt, tz, a.workDate)}</TableCell>
                    <TableCell align="right">{formatHM(a.workedMinutes)}</TableCell>
                    <TableCell>
                      <FlagList a={a} />
                      {a.voidReason && (
                        <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                          Lý do huỷ: {a.voidReason}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell>
                      <RowActions a={a} user={user} onPick={setTarget} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        </Card>
      ) : (
        <Stack spacing={1.5}>
          {rows.map((a) => (
            <Card key={a.id} sx={{ p: 1.5, opacity: a.voidedAt ? 0.55 : 1 }}>
              <Stack direction="row" spacing={1} sx={{ alignItems: 'flex-start' }}>
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Typography variant="subtitle2">
                    {a.userName} · {fullDate(a.workDate)}
                  </Typography>
                  <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                    {a.shiftId
                      ? `${a.shiftName ?? 'Tự đặt'} ${timeIn(a.shiftStartsAt, tz)}–${timeIn(a.shiftEndsAt, tz)}`
                      : 'Ngoài lịch'}
                  </Typography>
                  <Typography variant="body2">
                    Vào {timeWithDay(a.checkInAt, tz, a.workDate)} · Ra{' '}
                    {timeWithDay(a.checkOutAt, tz, a.workDate)} · Công {formatHM(a.workedMinutes)}
                  </Typography>
                  <FlagList a={a} />
                </Box>
                <RowActions a={a} user={user} onPick={setTarget} />
              </Stack>
            </Card>
          ))}
        </Stack>
      )}
      {!isLoading && !rows.length && (
        <Typography variant="body2" sx={{ color: 'text.secondary', mt: 2 }}>
          Không có lượt chấm công trong khoảng ngày này.
        </Typography>
      )}

      {target && (
        <AttendanceActionDialog
          attendance={target.attendance}
          action={target.action}
          timezone={tz}
          onClose={() => setTarget(null)}
          onSaved={() => mutate()}
        />
      )}
      {adding && (
        <AddAttendanceDialog
          shopId={shopId}
          people={people}
          today={today}
          timezone={tz}
          onClose={() => setAdding(false)}
          onSaved={() => mutate()}
        />
      )}
    </>
  );
}

/** Menu thao tác; ẩn với công của chính Quản lý (Q12) và lượt đã huỷ. */
function RowActions({ a, user, onPick }: { a: Attendance; user: Me; onPick: (t: Target) => void }) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  if (!canManageAttendance(a, user)) return null;
  const pick = (action: AttendanceAction) => {
    setAnchor(null);
    onPick({ attendance: a, action });
  };
  return (
    <>
      <IconButton
        aria-label={`Thao tác lượt ${a.userName} ${a.workDate}`}
        onClick={(e) => setAnchor(e.currentTarget)}
        sx={{ minWidth: 44, minHeight: 44 }}
      >
        <Iconify icon="eva:more-vertical-fill" />
      </IconButton>
      <Menu anchorEl={anchor} open={!!anchor} onClose={() => setAnchor(null)}>
        {needsApproval(a) && <MenuItem onClick={() => pick('approve')}>Duyệt ngoài lịch</MenuItem>}
        <MenuItem onClick={() => pick('edit')}>Sửa giờ</MenuItem>
        {!a.unscheduled && a.checkOutAt && (
          <MenuItem onClick={() => pick('overtime')}>Duyệt làm thêm</MenuItem>
        )}
        <MenuItem onClick={() => pick('void')} sx={{ color: 'error.main' }}>
          Huỷ lượt
        </MenuItem>
      </Menu>
    </>
  );
}
