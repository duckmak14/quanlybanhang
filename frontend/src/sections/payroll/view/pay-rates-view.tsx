'use client';

import { useState } from 'react';

import Tab from '@mui/material/Tab';
import Card from '@mui/material/Card';
import Tabs from '@mui/material/Tabs';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Table from '@mui/material/Table';
import Switch from '@mui/material/Switch';
import TableRow from '@mui/material/TableRow';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import TableContainer from '@mui/material/TableContainer';
import InputAdornment from '@mui/material/InputAdornment';
import FormControlLabel from '@mui/material/FormControlLabel';

import { useCurrentPayRates } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';

import { type Me, ROLE_LABELS, type PayRateBrief } from 'src/types/api';

import { fullDate } from '../../hr/utils';
import { PayrollOwnerPage } from '../components';
import { businessToday } from '../../checkout/utils';
import { LoadState } from '../../reports/components';
import { TOUCH_SX } from '../../inventory/components';
import { AllowanceTypesTab } from '../allowance-types-tab';
import { EmployeePayDialog } from '../employee-pay-dialog';
import { filterPeople, missingRates, formatPayRate, type PeopleFilter } from '../utils';

// ----------------------------------------------------------------------

const HIDE_XS = { display: { xs: 'none', md: 'table-cell' } };
const ONLY_XS = { display: { md: 'none' } };

/** Mức lương & phụ cấp (Q2–Q4, Q8, Q28), chỉ Chủ quán: mức của từng người, phụ cấp từng người, danh mục phụ cấp. */
export function PayRatesView() {
  const [tab, setTab] = useState<'people' | 'types'>('people');
  return (
    <PayrollOwnerPage heading="Mức lương & phụ cấp">
      {(user) => (
        <>
          <Tabs value={tab} onChange={(_, v) => setTab(v)} sx={{ mb: 2 }}>
            <Tab value="people" label="Nhân viên" />
            <Tab value="types" label="Danh mục phụ cấp" />
          </Tabs>
          {tab === 'people' ? <PeopleTab user={user} /> : <AllowanceTypesTab />}
        </>
      )}
    </PayrollOwnerPage>
  );
}

const nextText = (next: PayRateBrief) =>
  `${formatPayRate(next)} từ ${fullDate(next.effectiveFrom)}`;

function PeopleTab({ user }: { user: Me }) {
  const { currentRates, error, isLoading } = useCurrentPayRates(true);
  const [filter, setFilter] = useState<PeopleFilter>({
    query: '',
    missingOnly: false,
    showDisabled: false,
  });
  const [openId, setOpenId] = useState<string | null>(null);

  const today = businessToday(new Date(), user.tenant.timezone, user.tenant.dayStartHour);
  const missing = missingRates(currentRates);
  const visible = filterPeople(currentRates, filter);
  const open = currentRates.find((p) => p.userId === openId);

  return (
    <>
      {!!missing.length && (
        <Alert severity="warning" sx={{ mb: 2 }}>
          {missing.length} người chưa có mức lương đang áp dụng:{' '}
          {missing.map((p) => p.userName).join(', ')}.
        </Alert>
      )}
      <Stack
        direction={{ xs: 'column', sm: 'row' }}
        spacing={{ xs: 1, sm: 2 }}
        sx={{ mb: 2, alignItems: { sm: 'center' } }}
      >
        <TextField
          size="small"
          placeholder="Tìm tên…"
          value={filter.query}
          onChange={(e) => setFilter({ ...filter, query: e.target.value })}
          slotProps={{
            htmlInput: { 'aria-label': 'Tìm nhân viên' },
            input: {
              startAdornment: (
                <InputAdornment position="start">
                  <Iconify icon="eva:search-fill" />
                </InputAdornment>
              ),
            },
          }}
          sx={{ minWidth: { sm: 260 } }}
        />
        <FormControlLabel
          control={
            <Switch
              checked={filter.missingOnly}
              onChange={(e) => setFilter({ ...filter, missingOnly: e.target.checked })}
            />
          }
          label="Chỉ người chưa có mức"
        />
        <FormControlLabel
          control={
            <Switch
              checked={filter.showDisabled}
              onChange={(e) => setFilter({ ...filter, showDisabled: e.target.checked })}
            />
          }
          label="Hiện người đã khoá"
        />
      </Stack>

      <LoadState isLoading={isLoading} error={error} />
      {!isLoading && !error && (
        <Card>
          <TableContainer>
            <Table>
              <TableHead>
                <TableRow>
                  <TableCell>Nhân viên</TableCell>
                  <TableCell>Mức hiện tại</TableCell>
                  <TableCell sx={HIDE_XS}>Áp dụng từ</TableCell>
                  <TableCell sx={HIDE_XS}>Mức sắp tới</TableCell>
                  <TableCell width={64} />
                </TableRow>
              </TableHead>
              <TableBody>
                {visible.map((p) => (
                  <TableRow
                    key={p.userId}
                    hover
                    onClick={() => setOpenId(p.userId)}
                    sx={{ cursor: 'pointer', '& td': { py: 1.5 } }}
                  >
                    <TableCell>
                      <Typography variant="subtitle2">{p.userName}</Typography>
                      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                        {ROLE_LABELS[p.role]}
                        {p.disabledAt && ' · đã khoá'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      {p.current ? (
                        formatPayRate(p.current)
                      ) : (
                        <Label color={p.role === 'Owner' ? 'default' : 'warning'}>
                          Chưa có mức
                        </Label>
                      )}
                      {p.next && (
                        <Typography
                          variant="caption"
                          component="div"
                          sx={{ ...ONLY_XS, color: 'info.main' }}
                        >
                          Sắp tới: {nextText(p.next)}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell sx={HIDE_XS}>{fullDate(p.current?.effectiveFrom)}</TableCell>
                    <TableCell sx={HIDE_XS}>{p.next ? nextText(p.next) : '—'}</TableCell>
                    <TableCell>
                      <IconButton aria-label={`Mở lương của ${p.userName}`} sx={TOUCH_SX}>
                        <Iconify icon="eva:arrow-ios-forward-fill" />
                      </IconButton>
                    </TableCell>
                  </TableRow>
                ))}
                {!visible.length && (
                  <TableRow>
                    <TableCell colSpan={5}>
                      <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                        Không có ai khớp bộ lọc.
                      </Typography>
                    </TableCell>
                  </TableRow>
                )}
              </TableBody>
            </Table>
          </TableContainer>
        </Card>
      )}

      {open && <EmployeePayDialog person={open} today={today} onClose={() => setOpenId(null)} />}
    </>
  );
}
