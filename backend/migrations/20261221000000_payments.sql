-- Giai đoạn 2a, việc T3 (docs/plans/orders.md mục 2.2): ca thu ngân và các khoản thanh toán / hoàn tiền.
-- Tiền: BIGINT đồng. Không xoá: huỷ hoá đơn sinh khoản `refund`, ca đóng bằng `closed_at`.

-- Thanh toán / hoàn tiền trỏ đơn cùng quán; đếm lần in hoá đơn (Q29: lần thứ hai trở đi là "IN LẠI").
ALTER TABLE orders ADD CONSTRAINT orders_tenant_shop_id_key UNIQUE (tenant_id, shop_id, id);
ALTER TABLE orders ADD COLUMN receipt_prints INT NOT NULL DEFAULT 0 CHECK (receipt_prints >= 0);

-- ----------------------------------------------------------------------
-- Ca thu ngân (Q20): một ca mở mỗi quán; chốt ca ghi tiền đếm được, tiền hệ thống tính và chênh lệch (không chặn).

CREATE TABLE cash_shifts (
    id            UUID        PRIMARY KEY,
    tenant_id     UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id       UUID        NOT NULL,
    opened_by     UUID        NOT NULL,
    opened_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    opening_cash  BIGINT      NOT NULL CHECK (opening_cash >= 0),
    closed_by     UUID,
    closed_at     TIMESTAMPTZ,
    counted_cash  BIGINT      CHECK (counted_cash >= 0),
    -- Đầu ca + tiền mặt thu − tiền mặt hoàn trong ca, tính lúc chốt.
    expected_cash BIGINT,
    -- Đếm được − hệ thống tính (âm: thiếu, dương: thừa).
    difference    BIGINT,
    note          TEXT        CHECK (char_length(note) <= 200),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, shop_id, id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id),
    FOREIGN KEY (tenant_id, opened_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, closed_by) REFERENCES users (tenant_id, id),
    -- Đang mở: mọi trường chốt ca trống; đã chốt: đủ cả.
    CHECK (
        (closed_at IS NULL AND closed_by IS NULL AND counted_cash IS NULL AND expected_cash IS NULL
            AND difference IS NULL)
        OR (closed_at IS NOT NULL AND closed_by IS NOT NULL AND counted_cash IS NOT NULL
            AND expected_cash IS NOT NULL AND difference = counted_cash - expected_cash)
    )
);
-- Một ca mở mỗi quán.
CREATE UNIQUE INDEX ux_cash_shifts_open ON cash_shifts (tenant_id, shop_id) WHERE closed_at IS NULL;
CREATE INDEX ix_cash_shifts_shop_opened ON cash_shifts (shop_id, opened_at);

-- ----------------------------------------------------------------------
-- Khoản thanh toán / hoàn tiền của đơn (Q7, Q33, Q34). `shift_id`: ca đang mở lúc ghi (bắt buộc với tiền mặt,
-- phương thức khác ghi nếu có ca để báo cáo theo ca). Hoàn tiền mặt trừ vào ca đang mở lúc huỷ, không phải ca cũ.

CREATE TABLE payments (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id    UUID        NOT NULL,
    order_id   UUID        NOT NULL,
    shift_id   UUID,
    kind       TEXT        NOT NULL CHECK (kind IN ('payment', 'refund')),
    method     TEXT        NOT NULL CHECK (method IN ('cash', 'transfer', 'delivery_app')),
    amount     BIGINT      NOT NULL CHECK (amount > 0),
    -- Tiền mặt: tiền khách đưa và tiền thối (= đưa − khoản trả), chỉ ở khoản `payment`.
    received   BIGINT,
    change     BIGINT,
    -- Khoản hoàn trỏ khoản đã trả mà nó hoàn.
    refund_of  UUID,
    created_by UUID        NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, shop_id, order_id) REFERENCES orders (tenant_id, shop_id, id),
    FOREIGN KEY (tenant_id, shop_id, shift_id) REFERENCES cash_shifts (tenant_id, shop_id, id),
    FOREIGN KEY (tenant_id, refund_of) REFERENCES payments (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    CHECK (method <> 'cash' OR shift_id IS NOT NULL),
    CHECK ((received IS NULL) = (change IS NULL)),
    CHECK (received IS NULL OR (method = 'cash' AND kind = 'payment' AND change = received - amount AND change >= 0)),
    CHECK ((kind = 'refund') = (refund_of IS NOT NULL))
);
CREATE INDEX ix_payments_order ON payments (order_id, created_at);
CREATE INDEX ix_payments_shift ON payments (shift_id) WHERE shift_id IS NOT NULL;
-- Mỗi khoản trả hoàn tối đa một lần.
CREATE UNIQUE INDEX ux_payments_refund_of ON payments (tenant_id, refund_of) WHERE refund_of IS NOT NULL;

-- ----------------------------------------------------------------------
-- Row-Level Security: như các migration trước.

ALTER TABLE cash_shifts ENABLE ROW LEVEL SECURITY;
ALTER TABLE cash_shifts FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON cash_shifts
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE payments ENABLE ROW LEVEL SECURITY;
ALTER TABLE payments FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON payments
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());
