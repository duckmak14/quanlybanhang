-- Giai đoạn 2a, việc T2 (docs/plans/orders.md mục 2.2): đơn hàng và dòng món. Thanh toán / ca là T3.
-- Tiền: BIGINT đồng, do server tính (Q18) và lưu bản chụp giá / tên lúc gọi. Không xoá đơn: huỷ bằng trạng thái.

-- ----------------------------------------------------------------------
-- Bộ đếm số đơn theo quán và ngày làm việc (Q10, Q24): cấp bằng
-- `INSERT … ON CONFLICT DO UPDATE SET last_no = last_no + 1 RETURNING last_no` (khoá dòng, không trùng khi song song).

CREATE TABLE order_counters (
    tenant_id     UUID NOT NULL,
    shop_id       UUID NOT NULL,
    business_date DATE NOT NULL,
    last_no       INT  NOT NULL CHECK (last_no >= 1),
    PRIMARY KEY (tenant_id, shop_id, business_date),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id) ON DELETE CASCADE
);

-- ----------------------------------------------------------------------
-- Đơn hàng. `version` tăng mỗi lần sửa: client gửi kèm, lệch → 409 (Q4).

CREATE TABLE orders (
    id              UUID        PRIMARY KEY,
    tenant_id       UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id         UUID        NOT NULL,
    business_date   DATE        NOT NULL,
    number          INT         NOT NULL CHECK (number >= 1),
    -- `<mã quán>-<yyyymmdd>-<0042>`, chụp lúc tạo (đổi mã quán sau không đổi mã đơn cũ).
    code            TEXT        NOT NULL,
    type            TEXT        NOT NULL CHECK (type IN ('dine_in', 'takeaway', 'delivery')),
    -- Chỉ đơn tại chỗ có bàn; tại chỗ ở quầy (không bàn) để NULL.
    table_id        UUID,
    -- Đơn giao hàng (Q21): kênh bắt buộc, mã đơn của kênh tuỳ chọn.
    channel         TEXT        CHECK (channel IN ('grab', 'shopeefood', 'be', 'other')),
    channel_ref     TEXT,
    -- Tên / SĐT khách tự do (Q31).
    customer_note   TEXT,
    status          TEXT        NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'paid', 'cancelled', 'voided')),
    version         INT         NOT NULL DEFAULT 1,
    -- Tổng các dòng chưa huỷ.
    subtotal        BIGINT      NOT NULL DEFAULT 0 CHECK (subtotal >= 0),
    -- Giảm cả đơn (Q26): `percent` (1–100) hoặc `amount` (đồng); `discount_amount` là số tiền đã tính.
    discount_kind   TEXT        CHECK (discount_kind IN ('percent', 'amount')),
    discount_value  BIGINT,
    discount_amount BIGINT      NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    discount_reason TEXT,
    total           BIGINT      NOT NULL DEFAULT 0 CHECK (total >= 0),
    cancel_reason   TEXT,
    opened_by       UUID        NOT NULL,
    closed_by       UUID,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    closed_at       TIMESTAMPTZ,
    paid_at         TIMESTAMPTZ,
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, shop_id, business_date, number),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id),
    -- Bàn phải cùng quán với đơn.
    FOREIGN KEY (tenant_id, shop_id, table_id) REFERENCES dining_tables (tenant_id, shop_id, id),
    FOREIGN KEY (tenant_id, opened_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, closed_by) REFERENCES users (tenant_id, id),
    CHECK (table_id IS NULL OR type = 'dine_in'),
    CHECK ((type = 'delivery') = (channel IS NOT NULL)),
    CHECK (channel_ref IS NULL OR type = 'delivery'),
    CHECK ((discount_kind IS NULL) = (discount_value IS NULL)),
    CHECK (total = subtotal - discount_amount)
);
-- Một đơn mở mỗi bàn (Q22).
CREATE UNIQUE INDEX ux_orders_open_table ON orders (tenant_id, table_id) WHERE status = 'open' AND table_id IS NOT NULL;
CREATE INDEX ix_orders_shop_status ON orders (shop_id, status, created_at);

-- ----------------------------------------------------------------------
-- Dòng món: bản chụp tên / giá / tuỳ chọn lúc gọi; trạm lấy theo danh mục lúc gọi (Q15).
-- Trạng thái (Q16): `new` → `sent` → `done`; `void` đã huỷ (có lý do khi món đã gửi).

CREATE TABLE order_lines (
    id              UUID        PRIMARY KEY,
    tenant_id       UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    order_id        UUID        NOT NULL,
    item_id         UUID        NOT NULL,
    variant_id      UUID        NOT NULL,
    station_id      UUID        NOT NULL,
    item_name       TEXT        NOT NULL,
    variant_name    TEXT        NOT NULL,
    -- [{ groupId, groupName, optionId, optionName, priceDelta }]
    options         JSONB       NOT NULL DEFAULT '[]',
    -- Giá size + Σ tiền cộng của tuỳ chọn.
    unit_price      BIGINT      NOT NULL CHECK (unit_price >= 0),
    quantity        INT         NOT NULL CHECK (quantity BETWEEN 1 AND 99),
    note            TEXT        CHECK (char_length(note) <= 100),
    discount_kind   TEXT        CHECK (discount_kind IN ('percent', 'amount')),
    discount_value  BIGINT,
    discount_amount BIGINT      NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    discount_reason TEXT,
    line_total      BIGINT      NOT NULL CHECK (line_total >= 0),
    status          TEXT        NOT NULL DEFAULT 'new' CHECK (status IN ('new', 'sent', 'done', 'void')),
    sent_at         TIMESTAMPTZ,
    done_at         TIMESTAMPTZ,
    void_reason     TEXT,
    voided_by       UUID,
    voided_at       TIMESTAMPTZ,
    created_by      UUID        NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, order_id) REFERENCES orders (tenant_id, id),
    FOREIGN KEY (tenant_id, item_id) REFERENCES menu_items (tenant_id, id),
    FOREIGN KEY (tenant_id, variant_id) REFERENCES item_variants (tenant_id, id),
    FOREIGN KEY (tenant_id, station_id) REFERENCES stations (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, voided_by) REFERENCES users (tenant_id, id),
    CHECK ((discount_kind IS NULL) = (discount_value IS NULL)),
    CHECK (line_total = unit_price * quantity - discount_amount)
);
CREATE INDEX ix_order_lines_order ON order_lines (order_id, created_at);
-- Màn Bếp / Bar (T4): món đã gửi theo trạm.
CREATE INDEX ix_order_lines_station_sent ON order_lines (station_id, sent_at) WHERE status = 'sent';

-- ----------------------------------------------------------------------
-- Row-Level Security: như các migration trước.

ALTER TABLE order_counters ENABLE ROW LEVEL SECURITY;
ALTER TABLE order_counters FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON order_counters
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE orders FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON orders
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE order_lines ENABLE ROW LEVEL SECURITY;
ALTER TABLE order_lines FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON order_lines
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());
