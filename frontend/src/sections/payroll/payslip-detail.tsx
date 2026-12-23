'use client';

import Box from '@mui/material/Box';
import Alert from '@mui/material/Alert';
import Stack from '@mui/material/Stack';
import Divider from '@mui/material/Divider';
import Typography from '@mui/material/Typography';

import type { Payslip, PayslipLine } from 'src/types/api';

import { formatMoney } from '../reports/utils';
import { netNote, groupLines, isHoursOnly, lineFormula } from './run-utils';

// ----------------------------------------------------------------------

/** Các dòng của một phiếu, dùng chung cho Chủ quán và "Phiếu lương của tôi". `netLabel`: "Thực lĩnh (dự tính)" khi nháp. */
export function PayslipDetail({
  payslip: p,
  netLabel = 'Thực lĩnh',
}: {
  payslip: Payslip;
  netLabel?: string;
}) {
  const { earnings, deductions, advances } = groupLines(p.lines);
  const note = netNote(p);
  return (
    <Stack spacing={2}>
      <LineGroup title="Thu nhập" lines={earnings} total={p.gross} />
      {!!deductions.length && (
        <LineGroup title="Khấu trừ" lines={deductions} total={-p.deductions} />
      )}
      {!!advances.length && <LineGroup title="Ứng lương" lines={advances} total={-p.advances} />}
      <Divider />
      <Stack direction="row" spacing={2} sx={{ alignItems: 'baseline' }}>
        <Typography variant="subtitle1" sx={{ flex: 1 }}>
          {netLabel}
        </Typography>
        <Typography variant="h5">{formatMoney(p.net)}</Typography>
      </Stack>
      {note && <Alert severity="info">{note}</Alert>}
    </Stack>
  );
}

function LineGroup({
  title,
  lines,
  total,
}: {
  title: string;
  lines: PayslipLine[];
  total: number;
}) {
  return (
    <Box>
      <Stack direction="row" spacing={2} sx={{ mb: 0.5 }}>
        <Typography variant="subtitle2" sx={{ flex: 1 }}>
          {title}
        </Typography>
        <Typography variant="subtitle2">{formatMoney(total)}</Typography>
      </Stack>
      {!lines.length && (
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          Không có khoản nào.
        </Typography>
      )}
      {lines.map((line, i) => {
        const detail = [line.shopName, lineFormula(line)].filter(Boolean).join(' · ');
        return (
          // Dòng phiếu không có id; thứ tự do backend cố định.
          <Stack key={i} direction="row" spacing={2} sx={{ py: 0.75 }}>
            <Box sx={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
              <Typography variant="body2">{line.label}</Typography>
              {detail && (
                <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                  {detail}
                </Typography>
              )}
            </Box>
            {!isHoursOnly(line) && (
              <Typography variant="body2" sx={{ whiteSpace: 'nowrap' }}>
                {formatMoney(line.amount)}
              </Typography>
            )}
          </Stack>
        );
      })}
    </Box>
  );
}
