'use client';

import { useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Divider from '@mui/material/Divider';
import Accordion from '@mui/material/Accordion';
import Container from '@mui/material/Container';
import Typography from '@mui/material/Typography';
import AccordionSummary from '@mui/material/AccordionSummary';
import AccordionDetails from '@mui/material/AccordionDetails';

import { paths } from 'src/routes/paths';

import { useAuthContext } from 'src/auth/hooks';
import { useMyPayslip, useMyPayslips, useMySalaryAdvances } from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import CustomBreadcrumbs from 'src/components/custom-breadcrumbs';

import { PAID_METHOD_LABELS, type PayslipSummary, type MySalaryAdvance } from 'src/types/api';

import { fullDate } from '../../hr/utils';
import { dateTimeIn } from '../run-utils';
import { formatMoney } from '../../reports/utils';
import { PayslipDetail } from '../payslip-detail';
import { LoadState } from '../../reports/components';
import { formatHM, monthLabel } from '../../hr/work-utils';

// ----------------------------------------------------------------------

/** Phiếu lương của tôi (Q13, Q28), mọi vai trò: phiếu các tháng đang chốt và khoản ứng của chính mình. */
export function MyPayslipsView() {
  const { user } = useAuthContext();
  const { payslips, error, isLoading } = useMyPayslips();
  const advances = useMySalaryAdvances();
  // `undefined`: chưa bấm gì, mở sẵn tháng mới nhất; `null`: đã đóng hết.
  const [picked, setPicked] = useState<string | null | undefined>(undefined);
  const open = picked === undefined ? payslips[0]?.month : picked;

  return (
    <Container maxWidth="md">
      <CustomBreadcrumbs
        heading="Phiếu lương của tôi"
        links={[
          { name: 'Tổng quan', href: paths.dashboard.root },
          { name: 'Nhân sự' },
          { name: 'Phiếu lương của tôi' },
        ]}
        sx={{ mb: { xs: 2, md: 4 } }}
      />

      <LoadState isLoading={isLoading} error={error} />
      {!isLoading && !error && !payslips.length && (
        <Alert severity="info">Chưa có phiếu lương. Phiếu hiện sau khi Chủ quán chốt lương.</Alert>
      )}
      {payslips.map((p) => (
        <MonthAccordion
          key={p.month}
          payslip={p}
          timezone={user?.tenant.timezone}
          open={open === p.month}
          onToggle={(next) => setPicked(next ? p.month : null)}
        />
      ))}

      <Typography variant="h6" sx={{ mt: 4, mb: 1.5 }}>
        Khoản ứng của tôi
      </Typography>
      <LoadState isLoading={advances.isLoading} error={advances.error} />
      {!advances.isLoading && !advances.error && (
        <Card>
          {advances.advances.length ? (
            <Stack divider={<Divider />}>
              {advances.advances.map((a) => (
                <AdvanceItem key={a.id} advance={a} />
              ))}
            </Stack>
          ) : (
            <Typography variant="body2" sx={{ color: 'text.secondary', p: 2 }}>
              Không có khoản ứng nào.
            </Typography>
          )}
        </Card>
      )}
    </Container>
  );
}

function MonthAccordion({
  payslip: p,
  timezone,
  open,
  onToggle,
}: {
  payslip: PayslipSummary;
  timezone: string | undefined;
  open: boolean;
  onToggle: (open: boolean) => void;
}) {
  return (
    <Accordion
      expanded={open}
      onChange={(_, next) => onToggle(next)}
      slotProps={{ transition: { unmountOnExit: true } }}
    >
      <AccordionSummary expandIcon={<Iconify icon="eva:arrow-ios-downward-fill" />}>
        <Stack direction="row" spacing={2} sx={{ flex: 1, alignItems: 'center', pr: 1 }}>
          <Box sx={{ flex: 1 }}>
            <Typography variant="subtitle1">{monthLabel(p.month)}</Typography>
            <Typography variant="caption" sx={{ color: 'text.secondary' }}>
              {formatHM(p.workedMinutes)} giờ công
            </Typography>
          </Box>
          <Box sx={{ textAlign: 'right' }}>
            <Typography variant="subtitle1">{formatMoney(p.net)}</Typography>
            <Label color={p.paidAt ? 'success' : 'default'} variant="soft">
              {p.paidAt ? 'Đã trả' : 'Chưa trả'}
            </Label>
          </Box>
        </Stack>
      </AccordionSummary>
      <AccordionDetails>
        <MyPayslipLines month={p.month} timezone={timezone} />
      </AccordionDetails>
    </Accordion>
  );
}

function MyPayslipLines({ month, timezone }: { month: string; timezone: string | undefined }) {
  const { payslip, error, isLoading } = useMyPayslip(month);
  if (!payslip) return <LoadState isLoading={isLoading} error={error} />;
  return (
    <Stack spacing={2}>
      <PayslipDetail payslip={payslip} />
      {payslip.paidAt && payslip.paidMethod && (
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          Đã trả {PAID_METHOD_LABELS[payslip.paidMethod].toLowerCase()} lúc{' '}
          {dateTimeIn(payslip.paidAt, timezone)}.
        </Typography>
      )}
    </Stack>
  );
}

function AdvanceItem({ advance: a }: { advance: MySalaryAdvance }) {
  const voided = !!a.voidedAt;
  return (
    <Stack direction="row" spacing={2} sx={{ px: 2, py: 1.5 }}>
      <Box sx={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
        <Typography variant="body2">{fullDate(a.advancedOn)}</Typography>
        {a.note && (
          <Typography variant="caption" component="div" sx={{ color: 'text.secondary' }}>
            {a.note}
          </Typography>
        )}
        {voided && (
          <Typography variant="caption" component="div">
            <Label color="error">Đã huỷ</Label> {a.voidReason}
          </Typography>
        )}
      </Box>
      <Typography
        variant="subtitle2"
        sx={{
          whiteSpace: 'nowrap',
          color: voided ? 'text.secondary' : undefined,
          textDecoration: voided ? 'line-through' : undefined,
        }}
      >
        {formatMoney(a.amount)}
      </Typography>
    </Stack>
  );
}
