'use client';

import { createPortal } from 'react-dom';
import { useRef, useState, useEffect, useCallback } from 'react';

import GlobalStyles from '@mui/material/GlobalStyles';

import { useAuthContext } from 'src/auth/hooks';

import type { Shop, Order } from 'src/types/api';
import { ORDER_TYPE_LABELS, PAYMENT_METHOD_LABELS, DELIVERY_CHANNEL_LABELS } from 'src/types/api';

import { QrCode } from './components';
import { buildVietQr, isValidBankAccount } from './vietqr';
import { refundedSum, showsNumber, type PaperWidth } from './utils';

// ----------------------------------------------------------------------
// Mẫu in hoá đơn / phiếu tạm tính (Q29). In bằng hộp thoại in của trình duyệt (`window.print()`); in im lặng xem
// docs/plans/orders.md (Chrome `--kiosk-printing`).

/** `bill`: phiếu tạm tính (đơn đang mở, không ghi lượt in). `receipt`: hoá đơn đã trả. */
export type ReceiptKind = 'bill' | 'receipt';

export type ReceiptJob = {
  order: Order;
  shop: Shop | undefined;
  kind: ReceiptKind;
  /** Phiếu tạm tính chỉ gồm phần món trả riêng (`partialOrder`). */
  partial?: boolean;
  /** Server báo lần in thứ hai trở đi → ghi "IN LẠI". */
  reprint: boolean;
  width: PaperWidth;
};

const money = (v: number) => v.toLocaleString('vi-VN');

/** Dòng hai cột: nhãn trái, số phải. */
function Row({
  left,
  right,
  bold,
}: {
  left: React.ReactNode;
  right: React.ReactNode;
  bold?: boolean;
}) {
  return (
    <div
      style={{
        display: 'flex',
        justifyContent: 'space-between',
        gap: 8,
        fontWeight: bold ? 700 : 400,
      }}
    >
      <span style={{ minWidth: 0, wordBreak: 'break-word' }}>{left}</span>
      <span style={{ whiteSpace: 'nowrap' }}>{right}</span>
    </div>
  );
}

const rule = <div style={{ borderTop: '1px dashed #000', margin: '6px 0' }} />;

/** Nội dung phiếu (dùng cho cả xem trước trên màn hình và bản in). */
export function Receipt({
  job,
  timezone,
}: {
  job: Omit<ReceiptJob, 'width'> & { width?: PaperWidth };
  timezone: string | undefined;
}) {
  const { order, shop, kind, reprint, partial } = job;
  const width = job.width ?? 80;
  const time = (iso: string) =>
    new Date(iso).toLocaleString('vi-VN', {
      timeZone: timezone,
      hour: '2-digit',
      minute: '2-digit',
      day: '2-digit',
      month: '2-digit',
      year: 'numeric',
    });

  const lines = order.lines.filter((l) => l.status !== 'void');
  // Khách trả lại sau khi thanh toán; món huỷ lúc phục vụ (`void`, không `returned`) không in.
  const returned = order.lines.filter((l) => l.returned);
  const paid = order.payments.filter((p) => p.kind === 'payment');
  const refunds = order.payments.filter((p) => p.kind === 'refund');
  const change = paid.reduce((sum, p) => sum + (p.change ?? 0), 0);
  const cashier = paid[0]?.createdByName ?? order.openedByName;
  // Còn nợ (phiếu tạm tính) và quán có tài khoản → kèm VietQR số tiền còn phải trả.
  const qr =
    order.amountDue > 0 && shop && isValidBankAccount(shop.bankBin, shop.bankAccountNo)
      ? buildVietQr({
          bankBin: shop.bankBin!,
          accountNo: shop.bankAccountNo!,
          amount: order.amountDue,
          purpose: order.code,
        })
      : null;

  let title = kind === 'bill' ? 'PHIẾU TẠM TÍNH' : 'HOÁ ĐƠN';
  if (order.status === 'voided') title = 'HOÁ ĐƠN ĐÃ HUỶ';

  return (
    <div
      style={{
        width: width === 58 ? '48mm' : '72mm',
        fontFamily: 'Arial, Helvetica, sans-serif',
        fontSize: width === 58 ? 11 : 12,
        lineHeight: 1.35,
        color: '#000',
        background: '#fff',
        padding: '2mm 0',
      }}
    >
      <div style={{ textAlign: 'center' }}>
        <div style={{ fontWeight: 700, fontSize: '1.25em' }}>{shop?.name ?? ''}</div>
        {shop?.address && <div>{shop.address}</div>}
        {shop?.phone && <div>ĐT: {shop.phone}</div>}
        {rule}
        <div style={{ fontWeight: 700, fontSize: '1.15em' }}>{title}</div>
        {partial && <div style={{ fontWeight: 700 }}>PHẦN TRẢ RIÊNG</div>}
        {reprint && <div style={{ fontWeight: 700 }}>*** IN LẠI ***</div>}
        {showsNumber(order) && (
          <div style={{ fontWeight: 700, fontSize: '2em', lineHeight: 1.1 }}>#{order.number}</div>
        )}
      </div>
      <div style={{ marginTop: 4 }}>
        <Row left="Mã đơn" right={order.code} />
        <Row
          left={order.tableName ? `Bàn ${order.tableName}` : ORDER_TYPE_LABELS[order.type]}
          right={time(order.paidAt ?? order.createdAt)}
        />
        {order.channel && (
          <Row left={DELIVERY_CHANNEL_LABELS[order.channel]} right={order.channelRef ?? ''} />
        )}
        {order.customerNote && <div>Khách: {order.customerNote}</div>}
        {kind === 'receipt' && <div>Thu ngân: {cashier}</div>}
      </div>
      {rule}
      {lines.map((l) => {
        const detail = [l.variantName, ...l.options.map((o) => o.optionName)]
          .filter(Boolean)
          .join(', ');
        return (
          <div key={l.id} style={{ marginBottom: 3 }}>
            <div style={{ fontWeight: 700, wordBreak: 'break-word' }}>{l.itemName}</div>
            {detail && <div style={{ fontSize: '0.9em' }}>{detail}</div>}
            {l.note && <div style={{ fontSize: '0.9em', fontStyle: 'italic' }}>“{l.note}”</div>}
            <Row
              left={`${l.quantity} × ${money(l.unitPrice)}`}
              right={money(l.unitPrice * l.quantity)}
            />
            {l.discountAmount > 0 && (
              <Row
                left={`Giảm${l.discountKind === 'percent' ? ` ${l.discountValue}%` : ''}`}
                right={`-${money(l.discountAmount)}`}
              />
            )}
          </div>
        );
      })}
      {rule}
      <Row left="Tạm tính" right={money(order.subtotal)} />
      {order.discountAmount > 0 && (
        <Row
          left={`Giảm cả đơn${order.discountKind === 'percent' ? ` ${order.discountValue}%` : ''}`}
          right={`-${money(order.discountAmount)}`}
        />
      )}
      <div style={{ fontSize: '1.2em' }}>
        <Row left={returned.length ? 'TỔNG CÒN LẠI' : 'TỔNG CỘNG'} right={`${money(order.total)} đ`} bold />
      </div>
      {paid.length > 0 && (
        <>
          {rule}
          {paid.map((p) => (
            <div key={p.id}>
              <Row left={PAYMENT_METHOD_LABELS[p.method]} right={money(p.amount)} />
              {p.method === 'cash' && p.received !== null && p.received > p.amount && (
                <Row left="  Khách đưa" right={money(p.received)} />
              )}
            </div>
          ))}
          {change > 0 && <Row left="Tiền thối" right={money(change)} bold />}
        </>
      )}
      {returned.length > 0 && (
        <>
          {rule}
          <div style={{ fontWeight: 700 }}>MÓN TRẢ LẠI</div>
          {returned.map((l) => (
            <div key={l.id} style={{ wordBreak: 'break-word' }}>
              {l.quantity} × {l.itemName}
              {[l.variantName, ...l.options.map((o) => o.optionName)]
                .filter(Boolean)
                .map((d) => `, ${d}`)
                .join('')}
            </div>
          ))}
        </>
      )}
      {(refunds.length > 0 || order.cancelReason) && (
        <>
          {rule}
          {order.cancelReason && <div>Lý do huỷ: {order.cancelReason}</div>}
          {refunds.map((p) => (
            <Row
              key={p.id}
              left={`Hoàn ${PAYMENT_METHOD_LABELS[p.method].toLowerCase()}`}
              right={`-${money(p.amount)}`}
            />
          ))}
          {refunds.length > 0 && (
            <Row
              left="Thực thu"
              right={`${money(paid.reduce((sum, p) => sum + p.amount, 0) - refundedSum(order.payments))} đ`}
              bold
            />
          )}
        </>
      )}
      {qr && (
        <div style={{ textAlign: 'center', marginTop: 6 }}>
          {rule}
          <div style={{ fontWeight: 700 }}>Quét để chuyển khoản {money(order.amountDue)} đ</div>
          <div style={{ display: 'flex', justifyContent: 'center', margin: '4px 0' }}>
            <QrCode text={qr} size={width === 58 ? '36mm' : '44mm'} />
          </div>
          {shop?.bankAccountName && <div>{shop.bankAccountName}</div>}
          <div>
            STK {shop?.bankAccountNo} · ND: {order.code}
          </div>
        </div>
      )}
      {(shop?.receiptFooter || kind === 'bill') && rule}
      {kind === 'bill' && <div style={{ textAlign: 'center' }}>Phiếu chưa thanh toán</div>}
      {shop?.receiptFooter && (
        <div style={{ textAlign: 'center', whiteSpace: 'pre-wrap' }}>{shop.receiptFooter}</div>
      )}
    </div>
  );
}

// ----------------------------------------------------------------------

/** Khung in: gắn phiếu vào cuối `<body>`, ẩn mọi thứ khác khi in, gọi `window.print()` rồi báo xong. */
function ReceiptPrinter({ job, onDone }: { job: ReceiptJob; onDone: () => void }) {
  const { user } = useAuthContext();
  const doneRef = useRef(onDone);
  useEffect(() => {
    doneRef.current = onDone;
  });
  useEffect(() => {
    const finish = () => doneRef.current();
    window.addEventListener('afterprint', finish);
    // Chờ một nhịp cho phiếu (kể cả QR) vẽ xong.
    const timer = window.setTimeout(() => window.print(), 100);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('afterprint', finish);
    };
  }, [job]);

  return createPortal(
    <div className="qlbh-print-root">
      <GlobalStyles
        styles={`
          @media screen { .qlbh-print-root { display: none; } }
          @media print {
            body > *:not(.qlbh-print-root) { display: none !important; }
            .qlbh-print-root { display: block; }
            html, body { background: #fff !important; }
            @page { size: ${job.width}mm auto; margin: 0 ${job.width === 58 ? 5 : 4}mm; }
          }
        `}
      />
      <Receipt job={job} timezone={user?.tenant.timezone} />
    </div>,
    document.body
  );
}

/** `print(job)` mở hộp thoại in; `printer` phải được render ở đâu đó trong màn. */
export function useReceiptPrint() {
  const [job, setJob] = useState<ReceiptJob | null>(null);
  const print = useCallback((next: ReceiptJob) => setJob({ ...next }), []);
  const printer = job ? <ReceiptPrinter job={job} onDone={() => setJob(null)} /> : null;
  return { print, printer };
}
