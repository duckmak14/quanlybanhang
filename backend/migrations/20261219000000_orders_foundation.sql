-- Giai đoạn 2a, việc T1 (docs/plans/orders.md mục 2.1): ngày làm việc của cửa hàng, cấu hình quán, trạm (Bếp / Bar)
-- gán cho danh mục, khoá cho đơn trỏ bàn cùng quán.
-- Dữ liệu có sẵn được bổ sung theo từng cửa hàng, có đặt `app.tenant_id` (RLS + FORCE vẫn áp như lúc app chạy).

-- ----------------------------------------------------------------------
-- Ngày làm việc: trước `day_start_hour` giờ (giờ địa phương) vẫn tính là ngày hôm trước.

ALTER TABLE tenants
    ADD COLUMN day_start_hour SMALLINT NOT NULL DEFAULT 4 CHECK (day_start_hour BETWEEN 0 AND 12);

-- Ngày làm việc của thời điểm `ts` theo múi giờ và mốc đổi ngày của cửa hàng đang đặt trong transaction.
-- NULL khi chưa đặt cửa hàng.
CREATE FUNCTION business_date(ts TIMESTAMPTZ) RETURNS DATE
    LANGUAGE sql STABLE
    AS $$
        SELECT ((ts AT TIME ZONE t.timezone) - make_interval(hours => t.day_start_hour))::date
        FROM tenants t WHERE t.id = app_tenant_id()
    $$;

-- ----------------------------------------------------------------------
-- Cấu hình quán (Q30).

ALTER TABLE shops
    -- Mã quán ngắn, đứng đầu mã đơn (`Q1-20261218-0042`).
    ADD COLUMN code              TEXT CHECK (code ~ '^[A-Z0-9]{1,6}$'),
    ADD COLUMN phone             TEXT,
    -- Lời chào cuối hoá đơn.
    ADD COLUMN receipt_footer    TEXT,
    -- Tài khoản nhận chuyển khoản (VietQR): mã BIN ngân hàng, số tài khoản, tên chủ tài khoản.
    ADD COLUMN bank_bin          TEXT,
    ADD COLUMN bank_account_no   TEXT,
    ADD COLUMN bank_account_name TEXT,
    ADD COLUMN service_mode      TEXT NOT NULL DEFAULT 'both' CHECK (service_mode IN ('table', 'counter', 'both'));

-- ----------------------------------------------------------------------
-- Trạm chế biến (Q15): món của danh mục được báo tới trạm của danh mục đó.

CREATE TABLE stations (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name       TEXT        NOT NULL,
    sort_order INT         NOT NULL DEFAULT 0,
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id)
);
CREATE UNIQUE INDEX ux_stations_name ON stations (tenant_id, lower(name));

ALTER TABLE stations ENABLE ROW LEVEL SECURITY;
ALTER TABLE stations FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON stations
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE menu_categories ADD COLUMN station_id UUID;

-- ----------------------------------------------------------------------
-- Bổ sung dữ liệu có sẵn, từng cửa hàng một.

DO $$
DECLARE
    t RECORD;
    bar_id UUID;
BEGIN
    FOR t IN SELECT id FROM tenants LOOP
        PERFORM set_config('app.tenant_id', t.id::text, true);

        -- Quán có sẵn: Q1, Q2… theo thứ tự tạo.
        UPDATE shops s SET code = 'Q' || n.rn
        FROM (SELECT id, row_number() OVER (ORDER BY created_at, id) AS rn FROM shops) n
        WHERE s.id = n.id;

        INSERT INTO stations (id, tenant_id, name, sort_order) VALUES (gen_random_uuid(), t.id, 'Bếp', 0);
        bar_id := gen_random_uuid();
        INSERT INTO stations (id, tenant_id, name, sort_order) VALUES (bar_id, t.id, 'Bar', 1);
        UPDATE menu_categories SET station_id = bar_id;
    END LOOP;
    PERFORM set_config('app.tenant_id', '', true);
END
$$;

ALTER TABLE shops ALTER COLUMN code SET NOT NULL;
CREATE UNIQUE INDEX ux_shops_code ON shops (tenant_id, code);

ALTER TABLE menu_categories
    ALTER COLUMN station_id SET NOT NULL,
    ADD FOREIGN KEY (tenant_id, station_id) REFERENCES stations (tenant_id, id);
CREATE INDEX ix_menu_categories_station ON menu_categories (station_id);

-- ----------------------------------------------------------------------
-- Cho khoá ngoại từ đơn hàng (T2): bàn phải cùng quán với đơn.

ALTER TABLE dining_tables ADD UNIQUE (tenant_id, shop_id, id);
