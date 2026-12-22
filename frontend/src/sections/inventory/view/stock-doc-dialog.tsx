'use client';

import { useMemo, useState } from 'react';

import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import Stack from '@mui/material/Stack';
import Alert from '@mui/material/Alert';
import Table from '@mui/material/Table';
import Button from '@mui/material/Button';
import Dialog from '@mui/material/Dialog';
import Divider from '@mui/material/Divider';
import MenuItem from '@mui/material/MenuItem';
import TableRow from '@mui/material/TableRow';
import { useTheme } from '@mui/material/styles';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableHead from '@mui/material/TableHead';
import TextField from '@mui/material/TextField';
import IconButton from '@mui/material/IconButton';
import Typography from '@mui/material/Typography';
import DialogTitle from '@mui/material/DialogTitle';
import Autocomplete from '@mui/material/Autocomplete';
import useMediaQuery from '@mui/material/useMediaQuery';
import DialogActions from '@mui/material/DialogActions';
import DialogContent from '@mui/material/DialogContent';
import InputAdornment from '@mui/material/InputAdornment';
import TableContainer from '@mui/material/TableContainer';

import { useAuthContext } from 'src/auth/hooks';
import {
  useStockDoc,
  errorMessage,
  useSuppliers,
  cancelStockDoc,
  createStockDoc,
  deleteStockDoc,
  updateStockDoc,
  useIngredients,
  completeStockDoc,
} from 'src/api/tenant';

import Label from 'src/components/label';
import Iconify from 'src/components/iconify';
import { useSnackbar } from 'src/components/snackbar';

import {
  type Ingredient,
  type WasteReason,
  BASE_UNIT_LABELS,
  type StockDocKind,
  type StockDocLine,
  type StockDocDetail,
  WASTE_REASON_LABELS,
  STOCK_DOC_KIND_LABELS,
  STOCK_DOC_STATUS_LABELS,
} from 'src/types/api';

import { TOUCH_SX, QuantityField } from '../components';
import { formatQuantity, parseWholeNumber } from '../utils';
import {
  emptyLine,
  unitPrice,
  parseMoney,
  toDocInput,
  formatDelta,
  formatMoney,
  totalAmount,
  unitFactorOf,
  draftFromLine,
  docPermissions,
  type LineDraft,
  countDifference,
  validateDocLines,
  type HeaderDraft,
  validateDocHeader,
  MAX_BASE_QUANTITY,
  MAX_INPUT_QUANTITY,
} from '../stock-utils';

// ----------------------------------------------------------------------

/** Giá trị ô Đơn vị khi chọn đơn vị gốc (MUI Select không hiện mục có giá trị rỗng). */
const BASE_UNIT_VALUE = 'base';

export const STATUS_COLORS = { draft: 'warning', done: 'success', cancelled: 'default' } as const;

type Target = { id: string } | { kind: StockDocKind };

/**
 * Hộp thoại một phiếu kho: tạo / sửa nháp theo loại, hoàn tất, huỷ phiếu đã hoàn tất (bắt buộc lý do), xoá nháp.
 * `target`: phiếu có sẵn (`id`) hoặc phiếu mới (`kind`, tạo ở `shopId`). `onChanged` để tải lại danh sách.
 */
export function StockDocDialog({
  target,
  shopId,
  onClose,
  onChanged,
}: {
  target: Target;
  shopId: string;
  onClose: () => void;
  onChanged: () => void;
}) {
  const theme = useTheme();
  const fullScreen = useMediaQuery(theme.breakpoints.down('md'));
  const [docId, setDocId] = useState<string | null>('id' in target ? target.id : null);
  const { doc: fetched, isLoading, mutate } = useStockDoc(docId);
  // Phiếu vừa tạo: hiện ngay bản backend trả trong lúc SWR tải theo id mới.
  const [created, setCreated] = useState<StockDocDetail | null>(null);
  const doc = fetched ?? (created && created.id === docId ? created : undefined);
  const { ingredients, isLoading: ingLoading } = useIngredients();

  const loaded = docId === null || !!doc;
  const ready = loaded && !ingLoading;

  return (
    // Không đóng khi chạm nền / Esc: tránh mất phiếu đang nhập trên máy tính bảng; nút Đóng hỏi trước khi bỏ thay đổi.
    <Dialog open fullWidth maxWidth="lg" fullScreen={fullScreen}>
      {!ready ? (
        <DialogContent>
          <Typography sx={{ py: 4, color: 'text.secondary' }}>
            {isLoading || ingLoading ? 'Đang tải…' : 'Không tìm thấy phiếu kho.'}
          </Typography>
          <Button variant="outlined" color="inherit" onClick={onClose}>
            Đóng
          </Button>
        </DialogContent>
      ) : (
        <DocEditor
          // Nạp lại form mỗi khi phiếu đổi phiên bản (lưu / hoàn tất / huỷ).
          key={doc ? `${doc.id}-${doc.updatedAt}-${doc.status}` : 'new'}
          doc={doc ?? null}
          kind={doc?.kind ?? ('kind' in target ? target.kind : 'count')}
          shopId={doc?.shopId ?? shopId}
          ingredients={ingredients}
          onClose={onClose}
          onSaved={(saved) => {
            onChanged();
            if (saved.id !== docId) {
              setCreated(saved);
              setDocId(saved.id);
            } else {
              mutate(saved, { revalidate: false });
            }
          }}
          onDeleted={() => {
            onChanged();
            onClose();
          }}
        />
      )}
    </Dialog>
  );
}

// ----------------------------------------------------------------------

function headerOf(doc: StockDocDetail | null): HeaderDraft {
  return {
    toShopId: doc?.toShopId ?? null,
    supplierId: doc?.supplierId ?? null,
    supplierInvoiceNo: doc?.supplierInvoiceNo ?? '',
    supplierInvoiceDate: doc?.supplierInvoiceDate ?? '',
    note: doc?.note ?? '',
  };
}

function DocEditor({
  doc,
  kind,
  shopId,
  ingredients,
  onClose,
  onSaved,
  onDeleted,
}: {
  doc: StockDocDetail | null;
  kind: StockDocKind;
  shopId: string;
  ingredients: Ingredient[];
  onClose: () => void;
  onSaved: (doc: StockDocDetail) => void;
  onDeleted: () => void;
}) {
  const { enqueueSnackbar } = useSnackbar();
  const { user } = useAuthContext();
  const myShops = useMemo(() => user?.shops ?? [], [user]);
  const isManagerRole = user?.role === 'Owner' || user?.role === 'Manager';
  const perms = doc
    ? docPermissions(
        doc,
        user ? { id: user.id, role: user.role } : null,
        myShops.map((s) => s.id)
      )
    : { canEdit: true, canComplete: isManagerRole, canCancel: false };
  const editable = perms.canEdit;
  const { suppliers } = useSuppliers(isManagerRole && kind === 'receipt');

  const initialDrafts = useMemo(
    () => (doc ? doc.lines.map((l) => draftFromLine(l, ingredients)) : []),
    [doc, ingredients]
  );
  const [header, setHeader] = useState<HeaderDraft>(() => headerOf(doc));
  const [lines, setLines] = useState<LineDraft[]>(() =>
    initialDrafts.length || !editable ? initialDrafts : [emptyLine(kind)]
  );
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<'complete' | 'delete' | 'cancel' | 'close' | null>(null);
  const [cancelReason, setCancelReason] = useState('');
  const missingUnits = initialDrafts.filter((d) => d.missingUnit).length;

  const shopName = doc?.shopName ?? myShops.find((s) => s.id === shopId)?.name ?? '';
  const ingById = useMemo(() => new Map(ingredients.map((i) => [i.id, i])), [ingredients]);

  const patchHeader = (patch: Partial<HeaderDraft>) => {
    setHeader((h) => ({ ...h, ...patch }));
    setDirty(true);
  };
  const patchLine = (key: string, patch: Partial<LineDraft>) => {
    setLines((ls) => ls.map((l) => (l.key === key ? { ...l, ...patch } : l)));
    setDirty(true);
  };

  const formError = (forComplete: boolean) =>
    validateDocHeader(kind, header, shopId) ??
    validateDocLines(kind, lines, ingredients, { forComplete });

  /** Lưu nháp (tạo hoặc thay toàn bộ nội dung); trả phiếu đã lưu, lỗi → null (đã báo). */
  const save = async (): Promise<StockDocDetail | null> => {
    const error = formError(false);
    if (error) {
      enqueueSnackbar(error, { variant: 'error' });
      return null;
    }
    const input = toDocInput(kind, header, lines);
    const saved = doc
      ? await updateStockDoc(doc.id, input)
      : await createStockDoc(shopId, kind, input);
    setDirty(false);
    return saved;
  };

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (e) {
      enqueueSnackbar(errorMessage(e), { variant: 'error' });
    } finally {
      setBusy(false);
    }
  };

  const onSaveDraft = () =>
    run(async () => {
      const saved = await save();
      if (saved) {
        enqueueSnackbar(`Đã lưu nháp ${saved.code}.`);
        onSaved(saved);
      }
    });

  const onComplete = () =>
    run(async () => {
      setConfirm(null);
      const saved = dirty || !doc ? await save() : doc;
      if (!saved) return;
      const done = await completeStockDoc(saved.id);
      enqueueSnackbar(`Đã hoàn tất ${done.code}: đã tính vào kho.`);
      onSaved(done);
    });

  const onDelete = () =>
    run(async () => {
      if (!doc) return;
      await deleteStockDoc(doc.id);
      enqueueSnackbar(`Đã xoá nháp ${doc.code}.`);
      onDeleted();
    });

  const onCancelDoc = () =>
    run(async () => {
      if (!doc) return;
      const cancelled = await cancelStockDoc(doc.id, cancelReason.trim());
      setConfirm(null);
      enqueueSnackbar(`Đã huỷ ${cancelled.code}: kho đã đảo lại.`);
      onSaved(cancelled);
    });

  const askComplete = () => {
    const error = formError(true);
    if (error) enqueueSnackbar(error, { variant: 'error' });
    else setConfirm('complete');
  };

  const showMoney = isManagerRole;
  const transferIncoming = doc?.kind === 'transfer' && !myShops.some((s) => s.id === doc.shopId);
  const otherShops = myShops.filter((s) => s.id !== shopId);

  return (
    <>
      <DialogTitle>
        <Stack
          direction="row"
          spacing={1}
          useFlexGap
          sx={{ alignItems: 'center', flexWrap: 'wrap' }}
        >
          <span>
            {STOCK_DOC_KIND_LABELS[kind]} · {doc?.code ?? 'Phiếu mới'}
          </span>
          {doc && (
            <Label color={STATUS_COLORS[doc.status]}>{STOCK_DOC_STATUS_LABELS[doc.status]}</Label>
          )}
        </Stack>
        <Typography variant="body2" sx={{ color: 'text.secondary' }}>
          {kind === 'transfer' ? `${shopName} → ${doc?.toShopName ?? 'quán nhận'}` : shopName}
          {doc && ` · Tạo bởi ${doc.createdByName}`}
          {doc?.completedByName && ` · Hoàn tất: ${doc.completedByName}`}
        </Typography>
      </DialogTitle>

      <DialogContent sx={{ px: { xs: 2, md: 3 } }}>
        <Stack spacing={2.5}>
          {doc?.status === 'cancelled' && (
            <Alert severity="warning">
              Đã huỷ bởi {doc.cancelledByName}: {doc.cancelReason}. Kho đã đảo lại đúng số đã ghi.
            </Alert>
          )}
          {transferIncoming && (
            <Alert severity="info">Phiếu chuyển đến từ {doc?.shopName}: chỉ xem.</Alert>
          )}
          {editable && missingUnits > 0 && (
            <Alert severity="warning">
              {missingUnits} dòng có đơn vị nhập đã đổi / xoá ở màn Nguyên liệu: chọn lại đơn vị và
              số lượng.
            </Alert>
          )}
          {editable && kind === 'count' && (
            <Alert severity="info">
              Nhập số đếm được theo đơn vị gốc. Số máy lấy lúc hoàn tất; chỉ nguyên liệu có trong
              phiếu được điều chỉnh.
            </Alert>
          )}

          <DocHeader
            kind={kind}
            header={header}
            editable={editable}
            doc={doc}
            suppliers={suppliers.filter((s) => s.active || s.id === header.supplierId)}
            shops={otherShops}
            onChange={patchHeader}
          />

          <Divider />

          {editable ? (
            <Stack spacing={1.5}>
              {lines.map((l) => (
                <LineEditor
                  key={l.key}
                  kind={kind}
                  line={l}
                  ingredient={l.ingredientId ? ingById.get(l.ingredientId) : undefined}
                  choices={ingredients.filter(
                    (i) =>
                      (i.active &&
                        !lines.some((o) => o.key !== l.key && o.ingredientId === i.id)) ||
                      i.id === l.ingredientId
                  )}
                  showMoney={showMoney}
                  onChange={(patch) => patchLine(l.key, patch)}
                  onRemove={() => {
                    setLines((ls) => ls.filter((o) => o.key !== l.key));
                    setDirty(true);
                  }}
                />
              ))}
              <Stack direction="row" spacing={2} sx={{ alignItems: 'center' }}>
                <Button
                  size="large"
                  startIcon={<Iconify icon="mingcute:add-line" />}
                  onClick={() => {
                    setLines((ls) => [...ls, emptyLine(kind)]);
                    setDirty(true);
                  }}
                >
                  Thêm dòng
                </Button>
                {kind === 'receipt' && showMoney && (
                  <Typography variant="subtitle1" sx={{ ml: 'auto' }}>
                    Tổng: {formatMoney(totalAmount(lines))}
                  </Typography>
                )}
              </Stack>
            </Stack>
          ) : (
            doc && <LinesTable doc={doc} showMoney={showMoney} />
          )}
        </Stack>
      </DialogContent>

      <DialogActions sx={{ flexWrap: 'wrap', gap: 1 }}>
        {editable && doc && (
          <Button
            color="error"
            size="large"
            disabled={busy}
            onClick={() => setConfirm('delete')}
            sx={{ mr: 'auto' }}
          >
            Xoá nháp
          </Button>
        )}
        {perms.canCancel && (
          <Button
            color="error"
            size="large"
            variant="outlined"
            disabled={busy}
            onClick={() => setConfirm('cancel')}
            sx={{ mr: 'auto' }}
          >
            Huỷ phiếu
          </Button>
        )}
        <Button
          variant="outlined"
          color="inherit"
          size="large"
          onClick={() => (editable && dirty ? setConfirm('close') : onClose())}
        >
          Đóng
        </Button>
        {editable && (
          <Button variant="outlined" size="large" loading={busy} onClick={onSaveDraft}>
            Lưu nháp
          </Button>
        )}
        {editable && perms.canComplete && (
          <Button variant="contained" size="large" loading={busy} onClick={askComplete}>
            Hoàn tất
          </Button>
        )}
      </DialogActions>

      <Dialog open={confirm !== null} onClose={() => setConfirm(null)} fullWidth maxWidth="xs">
        <DialogTitle>
          {confirm === 'complete' && 'Hoàn tất phiếu?'}
          {confirm === 'delete' && 'Xoá phiếu nháp?'}
          {confirm === 'cancel' && 'Huỷ phiếu đã hoàn tất?'}
          {confirm === 'close' && 'Bỏ thay đổi chưa lưu?'}
        </DialogTitle>
        <DialogContent>
          <Typography variant="body2">
            {confirm === 'complete' &&
              (kind === 'count'
                ? 'Kho sẽ điều chỉnh theo số đếm (lấy số máy lúc này). Sau khi hoàn tất không sửa được, chỉ huỷ được.'
                : 'Phiếu sẽ tính vào kho và khoá lại. Sau khi hoàn tất không sửa được, chỉ huỷ được.')}
            {confirm === 'delete' && 'Phiếu nháp chưa tính vào kho; xoá hẳn và ghi nhật ký.'}
            {confirm === 'cancel' &&
              'Kho sẽ đảo lại đúng số lượng và giá trị phiếu đã ghi. Không hoàn tác được.'}
            {confirm === 'close' && 'Những gì vừa sửa sẽ mất.'}
          </Typography>
          {confirm === 'cancel' && (
            <TextField
              autoFocus
              fullWidth
              label="Lý do huỷ (bắt buộc)"
              value={cancelReason}
              onChange={(e) => setCancelReason(e.target.value)}
              error={cancelReason.trim().length > 200}
              helperText={cancelReason.trim().length > 200 ? 'Tối đa 200 ký tự.' : ' '}
              sx={{ mt: 2 }}
            />
          )}
        </DialogContent>
        <DialogActions>
          <Button variant="outlined" color="inherit" size="large" onClick={() => setConfirm(null)}>
            Quay lại
          </Button>
          {confirm === 'complete' && (
            <Button variant="contained" size="large" loading={busy} onClick={onComplete}>
              Hoàn tất
            </Button>
          )}
          {confirm === 'delete' && (
            <Button
              variant="contained"
              color="error"
              size="large"
              loading={busy}
              onClick={onDelete}
            >
              Xoá
            </Button>
          )}
          {confirm === 'cancel' && (
            <Button
              variant="contained"
              color="error"
              size="large"
              loading={busy}
              disabled={!cancelReason.trim() || cancelReason.trim().length > 200}
              onClick={onCancelDoc}
            >
              Huỷ phiếu
            </Button>
          )}
          {confirm === 'close' && (
            <Button variant="contained" color="error" size="large" onClick={onClose}>
              Bỏ thay đổi
            </Button>
          )}
        </DialogActions>
      </Dialog>
    </>
  );
}

// ----------------------------------------------------------------------

function DocHeader({
  kind,
  header,
  editable,
  doc,
  suppliers,
  shops,
  onChange,
}: {
  kind: StockDocKind;
  header: HeaderDraft;
  editable: boolean;
  doc: StockDocDetail | null;
  suppliers: { id: string; name: string }[];
  shops: { id: string; name: string }[];
  onChange: (patch: Partial<HeaderDraft>) => void;
}) {
  if (!editable) {
    const facts: [string, string][] = [];
    if (kind === 'receipt') {
      facts.push(['Nhà cung cấp', doc?.supplierName ?? '—']);
      facts.push(['Hoá đơn NCC', doc?.supplierInvoiceNo ?? '—']);
      facts.push(['Ngày hoá đơn', doc?.supplierInvoiceDate ?? '—']);
    }
    if (kind === 'transfer') facts.push(['Quán nhận', doc?.toShopName ?? '—']);
    if (doc?.note) facts.push(['Ghi chú', doc.note]);
    if (!facts.length) return null;
    return (
      <Stack direction="row" spacing={3} useFlexGap sx={{ flexWrap: 'wrap' }}>
        {facts.map(([label, value]) => (
          <Box key={label}>
            <Typography variant="caption" sx={{ color: 'text.secondary' }}>
              {label}
            </Typography>
            <Typography variant="body2" sx={{ whiteSpace: 'pre-line' }}>
              {value}
            </Typography>
          </Box>
        ))}
      </Stack>
    );
  }

  return (
    <Stack direction={{ xs: 'column', md: 'row' }} spacing={2} useFlexGap sx={{ flexWrap: 'wrap' }}>
      {kind === 'receipt' && (
        <>
          <TextField
            select
            label="Nhà cung cấp (tuỳ chọn)"
            value={header.supplierId ?? ''}
            onChange={(e) => onChange({ supplierId: e.target.value || null })}
            sx={{ minWidth: 240 }}
          >
            <MenuItem value="">
              <em>Không chọn</em>
            </MenuItem>
            {suppliers.map((s) => (
              <MenuItem key={s.id} value={s.id}>
                {s.name}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            label="Số hoá đơn NCC"
            value={header.supplierInvoiceNo}
            onChange={(e) => onChange({ supplierInvoiceNo: e.target.value })}
          />
          <TextField
            type="date"
            label="Ngày hoá đơn NCC"
            value={header.supplierInvoiceDate}
            onChange={(e) => onChange({ supplierInvoiceDate: e.target.value })}
            slotProps={{ inputLabel: { shrink: true } }}
          />
        </>
      )}
      {kind === 'transfer' && (
        <TextField
          select
          label="Quán nhận"
          value={header.toShopId ?? ''}
          onChange={(e) => onChange({ toShopId: e.target.value || null })}
          helperText={!shops.length ? 'Bạn chỉ được gán một quán: chưa có quán nhận để chọn.' : ' '}
          sx={{ minWidth: 240 }}
        >
          {shops.map((s) => (
            <MenuItem key={s.id} value={s.id}>
              {s.name}
            </MenuItem>
          ))}
        </TextField>
      )}
      <TextField
        label="Ghi chú phiếu"
        value={header.note}
        onChange={(e) => onChange({ note: e.target.value })}
        sx={{ flexGrow: 1, minWidth: 240 }}
      />
    </Stack>
  );
}

// ----------------------------------------------------------------------

/** Ô số nguyên tự giữ chữ đang gõ; `onChange(null)` khi không hợp lệ. Giá trị đầu đọc một lần (đổi: `key` mới). */
function NumberField({
  value,
  onChange,
  parse,
  label,
  unit,
  helper,
  format = String,
  sx,
}: {
  value: number | null;
  onChange: (value: number | null) => void;
  parse: (text: string) => number | null;
  label: string;
  unit: string;
  helper?: string;
  format?: (value: number) => string;
  sx?: object;
}) {
  const [text, setText] = useState(value === null ? '' : format(value));
  const parsed = parse(text);
  return (
    <TextField
      label={label}
      value={text}
      error={!!text && parsed === null}
      helperText={helper || ' '}
      onChange={(e) => {
        setText(e.target.value);
        onChange(parse(e.target.value));
      }}
      onBlur={() => {
        if (parsed !== null) setText(format(parsed));
      }}
      slotProps={{
        htmlInput: { inputMode: 'numeric' },
        input: { endAdornment: <InputAdornment position="end">{unit}</InputAdornment> },
      }}
      sx={sx}
    />
  );
}

function LineEditor({
  kind,
  line,
  ingredient,
  choices,
  showMoney,
  onChange,
  onRemove,
}: {
  kind: StockDocKind;
  line: LineDraft;
  ingredient: Ingredient | undefined;
  choices: Ingredient[];
  showMoney: boolean;
  onChange: (patch: Partial<LineDraft>) => void;
  onRemove: () => void;
}) {
  const baseUnit = ingredient?.baseUnit ?? 'g';
  const factor = unitFactorOf(line, ingredient);
  const unitName =
    ingredient?.units.find((u) => u.id === line.unitId)?.name ?? BASE_UNIT_LABELS[baseUnit];
  const base = line.inputQuantity === null ? null : line.inputQuantity * factor;
  const price = unitPrice(line.amount, line.inputQuantity);

  return (
    <Card variant="outlined" sx={{ p: 1.5 }}>
      <Stack
        direction={{ xs: 'column', md: 'row' }}
        spacing={1.5}
        useFlexGap
        sx={{ alignItems: { md: 'flex-start' }, flexWrap: 'wrap' }}
      >
        <Autocomplete
          options={choices}
          value={ingredient ?? null}
          getOptionLabel={(o) => (o.active ? o.name : `${o.name} (ngừng dùng)`)}
          isOptionEqualToValue={(a, b) => a.id === b.id}
          onChange={(_, v) => onChange({ ingredientId: v?.id ?? null, unitId: null })}
          renderInput={(params) => <TextField {...params} label="Nguyên liệu" helperText=" " />}
          sx={{ minWidth: { md: 220 }, flex: { md: '2 1 220px' } }}
        />

        {kind === 'count' ? (
          <QuantityField
            key={`${line.key}-${baseUnit}`}
            label="Đếm được"
            value={line.counted}
            onChange={(v) => onChange({ counted: v })}
            unit={baseUnit}
            min={0}
            max={MAX_BASE_QUANTITY}
            sx={{ flex: { md: '1 1 160px' } }}
          />
        ) : (
          <>
            {!!ingredient?.units.length && (
              <TextField
                select
                label="Đơn vị"
                value={line.unitId ?? BASE_UNIT_VALUE}
                onChange={(e) =>
                  onChange({ unitId: e.target.value === BASE_UNIT_VALUE ? null : e.target.value })
                }
                helperText=" "
                sx={{ flex: { md: '0 1 140px' }, minWidth: 120 }}
              >
                <MenuItem value={BASE_UNIT_VALUE}>{BASE_UNIT_LABELS[baseUnit]}</MenuItem>
                {ingredient.units.map((u) => (
                  <MenuItem key={u.id} value={u.id}>
                    {u.name} ({formatQuantity(u.factor, baseUnit)})
                  </MenuItem>
                ))}
              </TextField>
            )}
            <NumberField
              label="Số lượng"
              value={line.inputQuantity}
              onChange={(v) => onChange({ inputQuantity: v })}
              parse={(t) => parseWholeNumber(t, 1, MAX_INPUT_QUANTITY)}
              unit={unitName}
              helper={
                base !== null && (factor > 1 || base >= 1000) && baseUnit !== 'pcs'
                  ? `= ${formatQuantity(base, baseUnit)}`
                  : undefined
              }
              sx={{ flex: { md: '1 1 140px' } }}
            />
          </>
        )}

        {kind === 'receipt' && showMoney && (
          <NumberField
            label="Thành tiền"
            value={line.amount}
            onChange={(v) => onChange({ amount: v })}
            parse={(t) => parseMoney(t)}
            format={(v) => v.toLocaleString('vi-VN')}
            unit="đ"
            helper={price !== null ? `Đơn giá ${formatMoney(price)}/${unitName}` : undefined}
            sx={{ flex: { md: '1 1 180px' } }}
          />
        )}

        {kind === 'waste' && (
          <TextField
            select
            label="Lý do"
            value={line.reason ?? ''}
            onChange={(e) => onChange({ reason: (e.target.value || null) as WasteReason | null })}
            helperText=" "
            sx={{ flex: { md: '0 1 150px' }, minWidth: 130 }}
          >
            {(Object.keys(WASTE_REASON_LABELS) as WasteReason[]).map((r) => (
              <MenuItem key={r} value={r}>
                {WASTE_REASON_LABELS[r]}
              </MenuItem>
            ))}
          </TextField>
        )}

        {(kind === 'waste' || kind === 'count') && (
          <TextField
            label={kind === 'waste' && line.reason === 'other' ? 'Ghi chú (bắt buộc)' : 'Ghi chú'}
            value={line.note}
            onChange={(e) => onChange({ note: e.target.value })}
            error={kind === 'waste' && line.reason === 'other' && !line.note.trim()}
            helperText=" "
            sx={{ flex: { md: '2 1 180px' } }}
          />
        )}

        <IconButton
          aria-label="Bỏ dòng"
          color="error"
          onClick={onRemove}
          sx={{ ...TOUCH_SX, alignSelf: { xs: 'flex-end', md: 'center' } }}
        >
          <Iconify icon="solar:trash-bin-trash-bold" />
        </IconButton>
      </Stack>
    </Card>
  );
}

// ----------------------------------------------------------------------

function inputText(l: StockDocLine) {
  if (l.inputQuantity === null) return '—';
  if (!l.unitName) return formatQuantity(l.inputQuantity, l.baseUnit);
  return `${l.inputQuantity.toLocaleString('vi-VN')} ${l.unitName} (${formatQuantity(
    l.quantity ?? l.inputQuantity * l.unitFactor,
    l.baseUnit
  )})`;
}

/** Dòng phiếu chỉ xem (đã hoàn tất / huỷ, hoặc không có quyền sửa). */
function LinesTable({ doc, showMoney }: { doc: StockDocDetail; showMoney: boolean }) {
  const { kind } = doc;
  const finished = doc.status !== 'draft';
  const showValue = showMoney && finished;
  // Phiếu chuyển: giá trị ghi theo quán gửi (âm = xuất khỏi quán gửi).
  const valueLabel = kind === 'transfer' ? 'Giá trị ghi kho (quán gửi)' : 'Giá trị ghi kho';
  return (
    <TableContainer>
      <Table>
        <TableHead>
          <TableRow>
            <TableCell>Nguyên liệu</TableCell>
            {kind === 'count' ? (
              <>
                <TableCell align="right">Đếm được</TableCell>
                {finished && <TableCell align="right">Số máy</TableCell>}
                {finished && <TableCell align="right">Chênh lệch</TableCell>}
              </>
            ) : (
              <TableCell align="right">Số lượng</TableCell>
            )}
            {kind === 'receipt' && showMoney && <TableCell align="right">Thành tiền</TableCell>}
            {kind === 'receipt' && showMoney && <TableCell align="right">Đơn giá</TableCell>}
            {kind === 'waste' && <TableCell>Lý do</TableCell>}
            {(kind === 'waste' || kind === 'count') && <TableCell>Ghi chú</TableCell>}
            {showValue && <TableCell align="right">{valueLabel}</TableCell>}
          </TableRow>
        </TableHead>
        <TableBody>
          {doc.lines.map((l) => {
            const diff = countDifference(l);
            const price = unitPrice(l.amount, l.inputQuantity);
            return (
              <TableRow key={l.id} sx={{ height: 52 }}>
                <TableCell>{l.ingredientName}</TableCell>
                {kind === 'count' ? (
                  <>
                    <TableCell align="right">
                      {l.counted === null ? '—' : formatQuantity(l.counted, l.baseUnit)}
                    </TableCell>
                    {finished && (
                      <TableCell align="right">
                        {l.expected === null ? '—' : formatQuantity(l.expected, l.baseUnit)}
                      </TableCell>
                    )}
                    {finished && (
                      <TableCell
                        align="right"
                        sx={{
                          fontWeight: 600,
                          color: !diff
                            ? 'text.secondary'
                            : diff < 0
                              ? 'error.main'
                              : 'success.dark',
                        }}
                      >
                        {diff === null ? '—' : formatDelta(diff, l.baseUnit)}
                      </TableCell>
                    )}
                  </>
                ) : (
                  <TableCell align="right">{inputText(l)}</TableCell>
                )}
                {kind === 'receipt' && showMoney && (
                  <TableCell align="right">
                    {l.amount === null ? '—' : formatMoney(l.amount)}
                  </TableCell>
                )}
                {kind === 'receipt' && showMoney && (
                  <TableCell align="right">
                    {price === null
                      ? '—'
                      : `${formatMoney(price)}/${l.unitName ?? BASE_UNIT_LABELS[l.baseUnit]}`}
                  </TableCell>
                )}
                {kind === 'waste' && (
                  <TableCell>{l.reason ? WASTE_REASON_LABELS[l.reason] : '—'}</TableCell>
                )}
                {(kind === 'waste' || kind === 'count') && <TableCell>{l.note ?? ''}</TableCell>}
                {showValue && (
                  <TableCell align="right">
                    {l.value === null ? '—' : formatMoney(l.value)}
                  </TableCell>
                )}
              </TableRow>
            );
          })}
          {!doc.lines.length && (
            <TableRow>
              <TableCell colSpan={7}>
                <Typography variant="body2" sx={{ color: 'text.secondary', py: 2 }}>
                  Phiếu chưa có dòng nào.
                </Typography>
              </TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
      {showMoney && (doc.totalAmount !== null || doc.totalValue !== null) && (
        <Stack direction="row" spacing={3} sx={{ justifyContent: 'flex-end', p: 2 }}>
          {kind === 'receipt' && doc.totalAmount !== null && (
            <Typography variant="subtitle1">Tổng tiền: {formatMoney(doc.totalAmount)}</Typography>
          )}
          {finished && doc.totalValue !== null && (
            <Typography variant="subtitle1">
              {valueLabel}: {formatMoney(doc.totalValue)}
            </Typography>
          )}
        </Stack>
      )}
    </TableContainer>
  );
}
