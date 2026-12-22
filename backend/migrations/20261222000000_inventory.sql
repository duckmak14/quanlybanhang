-- Giai đoạn 3a, việc T1 (docs/plans/inventory.md mục 2): nguyên liệu, nhà cung cấp, công thức, tồn theo quán,
-- phiếu kho và sổ biến động kho. Chỉ T1 tạo migration; T2 dùng các bảng phiếu / biến động mà không thêm migration.
-- Số lượng: BIGINT theo đơn vị gốc (`g` / `ml` / `pcs`). Tiền: BIGINT đồng. Bảng mới, không đụng dữ liệu có sẵn.

-- ----------------------------------------------------------------------
-- Nguyên liệu (Q3, Q15, Q16): dùng chung cửa hàng. `base_unit` không đổi khi đã có biến động / dòng phiếu (app kiểm).
-- Ngừng dùng bằng `active = false` (Q23: app chặn khi còn trong công thức); không xoá cứng.

CREATE TABLE ingredients (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name       TEXT        NOT NULL,
    base_unit  TEXT        NOT NULL CHECK (base_unit IN ('g', 'ml', 'pcs')),
    sort_order INT         NOT NULL DEFAULT 0,
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id)
);
CREATE UNIQUE INDEX ux_ingredients_name ON ingredients (tenant_id, lower(name));

-- Đơn vị nhập của nguyên liệu: "bao" = 25.000 g. Dòng phiếu chụp lại tên + hệ số nên sửa / xoá đơn vị không đổi
-- phiếu cũ (PATCH nguyên liệu thay cả danh sách).
CREATE TABLE ingredient_units (
    id            UUID    PRIMARY KEY,
    tenant_id     UUID    NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    ingredient_id UUID    NOT NULL,
    name          TEXT    NOT NULL,
    factor        INT     NOT NULL CHECK (factor > 1),
    sort_order    INT     NOT NULL DEFAULT 0,
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, ingredient_id) REFERENCES ingredients (tenant_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX ux_ingredient_units_name ON ingredient_units (tenant_id, ingredient_id, lower(name));

-- ----------------------------------------------------------------------
-- Nhà cung cấp (Q11).

CREATE TABLE suppliers (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name       TEXT        NOT NULL,
    phone      TEXT,
    note       TEXT        CHECK (char_length(note) <= 200),
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id)
);
CREATE UNIQUE INDEX ux_suppliers_name ON suppliers (tenant_id, lower(name));

-- ----------------------------------------------------------------------
-- Công thức (Q6, Q7, Q24): dòng thuộc đúng một size (`variant_id`) hoặc một tuỳ chọn (`option_id`).
-- Không lưu phiên bản: PUT thay cả danh sách, nhật ký `recipe.update` giữ cũ → mới.

CREATE TABLE recipe_lines (
    id            UUID        PRIMARY KEY,
    tenant_id     UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    variant_id    UUID,
    option_id     UUID,
    ingredient_id UUID        NOT NULL,
    quantity      BIGINT      NOT NULL CHECK (quantity > 0),
    sort_order    INT         NOT NULL DEFAULT 0,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, variant_id) REFERENCES item_variants (tenant_id, id),
    FOREIGN KEY (tenant_id, option_id) REFERENCES options (tenant_id, id),
    FOREIGN KEY (tenant_id, ingredient_id) REFERENCES ingredients (tenant_id, id),
    CHECK (num_nonnulls(variant_id, option_id) = 1)
);
CREATE UNIQUE INDEX ux_recipe_lines_variant ON recipe_lines (tenant_id, variant_id, ingredient_id)
    WHERE variant_id IS NOT NULL;
CREATE UNIQUE INDEX ux_recipe_lines_option ON recipe_lines (tenant_id, option_id, ingredient_id)
    WHERE option_id IS NOT NULL;
CREATE INDEX ix_recipe_lines_ingredient ON recipe_lines (tenant_id, ingredient_id);

-- ----------------------------------------------------------------------
-- Tồn theo quán (Q4, Q12, Q17): tổng số lượng + tổng giá trị (giá vốn bình quân = value / quantity).
-- `quantity` âm được (bán khi hết, Q17); `last_cost_per_k`: đồng / 1.000 đơn vị gốc, dùng khi tồn ≤ 0.
-- Chỉ cập nhật cùng transaction với `stock_movements` (T2); mức tối thiểu đặt riêng (PATCH .../stock/{ingredientId}).

CREATE TABLE shop_stock (
    tenant_id       UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id         UUID        NOT NULL,
    ingredient_id   UUID        NOT NULL,
    quantity        BIGINT      NOT NULL DEFAULT 0,
    value           BIGINT      NOT NULL DEFAULT 0,
    last_cost_per_k BIGINT      NOT NULL DEFAULT 0 CHECK (last_cost_per_k >= 0),
    min_quantity    BIGINT      CHECK (min_quantity >= 0),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, shop_id, ingredient_id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id),
    FOREIGN KEY (tenant_id, ingredient_id) REFERENCES ingredients (tenant_id, id)
);
CREATE INDEX ix_shop_stock_ingredient ON shop_stock (tenant_id, ingredient_id);

-- ----------------------------------------------------------------------
-- Phiếu kho (Q8, Q20–Q22, Q27): mã `NK|HH|KK|CK-<mã quán>-yyyymmdd-001`, cấp lúc tạo nháp theo ngày làm việc.
-- Bộ đếm như `order_counters`: `INSERT … ON CONFLICT DO UPDATE SET last_no = last_no + 1 RETURNING last_no`.

CREATE TABLE stock_doc_counters (
    tenant_id     UUID NOT NULL,
    shop_id       UUID NOT NULL,
    kind          TEXT NOT NULL CHECK (kind IN ('receipt', 'waste', 'count', 'transfer')),
    business_date DATE NOT NULL,
    last_no       INT  NOT NULL CHECK (last_no >= 1),
    PRIMARY KEY (tenant_id, shop_id, kind, business_date),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id) ON DELETE CASCADE
);

-- Nháp xoá được (Q28, chưa đụng kho); hoàn tất thì khoá; huỷ phiếu đã hoàn tất = biến động đảo ngược (`doc_reversal`).
-- Phiếu nháp không có trạng thái "huỷ": `cancelled` chỉ đến từ `done`.
CREATE TABLE stock_docs (
    id                    UUID        PRIMARY KEY,
    tenant_id             UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id               UUID        NOT NULL,
    kind                  TEXT        NOT NULL CHECK (kind IN ('receipt', 'waste', 'count', 'transfer')),
    business_date         DATE        NOT NULL,
    code                  TEXT        NOT NULL,
    status                TEXT        NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'done', 'cancelled')),
    -- Phiếu chuyển: quán nhận (Q10, Q29).
    to_shop_id            UUID,
    -- Phiếu nhập: nhà cung cấp (không bắt buộc), số / ngày hoá đơn NCC chỉ để tra cứu (Q21).
    supplier_id           UUID,
    supplier_invoice_no   TEXT        CHECK (char_length(supplier_invoice_no) <= 50),
    supplier_invoice_date DATE,
    note                  TEXT        CHECK (char_length(note) <= 500),
    created_by            UUID        NOT NULL,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_by          UUID,
    completed_at          TIMESTAMPTZ,
    cancelled_by          UUID,
    cancelled_at          TIMESTAMPTZ,
    cancel_reason         TEXT        CHECK (char_length(cancel_reason) <= 200),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, code),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id),
    FOREIGN KEY (tenant_id, to_shop_id) REFERENCES shops (tenant_id, id),
    FOREIGN KEY (tenant_id, supplier_id) REFERENCES suppliers (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, completed_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, cancelled_by) REFERENCES users (tenant_id, id),
    CHECK (to_shop_id IS NULL OR (kind = 'transfer' AND to_shop_id <> shop_id)),
    CHECK (kind = 'receipt' OR (supplier_id IS NULL AND supplier_invoice_no IS NULL AND supplier_invoice_date IS NULL)),
    CHECK (
        (status = 'draft' AND completed_at IS NULL AND completed_by IS NULL
            AND cancelled_at IS NULL AND cancelled_by IS NULL AND cancel_reason IS NULL)
        OR (status = 'done' AND completed_at IS NOT NULL AND completed_by IS NOT NULL
            AND cancelled_at IS NULL AND cancelled_by IS NULL AND cancel_reason IS NULL)
        OR (status = 'cancelled' AND completed_at IS NOT NULL AND completed_by IS NOT NULL
            AND cancelled_at IS NOT NULL AND cancelled_by IS NOT NULL AND cancel_reason IS NOT NULL)
    )
);
CREATE INDEX ix_stock_docs_shop ON stock_docs (tenant_id, shop_id, kind, status, created_at);
CREATE INDEX ix_stock_docs_to_shop ON stock_docs (tenant_id, to_shop_id, created_at) WHERE to_shop_id IS NOT NULL;

-- Dòng phiếu. Nhập: `input_quantity` theo đơn vị nhập (`unit_name` / `unit_factor` chụp lúc nhập; đơn vị gốc thì
-- NULL / 1), `quantity` = input × factor (gốc), `amount` thành tiền dòng. Kiểm: `counted` (đếm được), `expected`
-- (số máy, điền lúc hoàn tất, Q9). Huỷ: `reason` + `note` (Q22). `value`: giá trị đã ghi vào kho lúc hoàn tất.
CREATE TABLE stock_doc_lines (
    id             UUID   PRIMARY KEY,
    tenant_id      UUID   NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    doc_id         UUID   NOT NULL,
    ingredient_id  UUID   NOT NULL,
    unit_name      TEXT,
    unit_factor    INT    NOT NULL DEFAULT 1 CHECK (unit_factor >= 1),
    input_quantity BIGINT CHECK (input_quantity > 0),
    quantity       BIGINT CHECK (quantity >= 0),
    amount         BIGINT CHECK (amount >= 0),
    counted        BIGINT CHECK (counted >= 0),
    expected       BIGINT,
    reason         TEXT   CHECK (reason IN ('spoiled', 'expired', 'spilled', 'remade', 'other')),
    note           TEXT   CHECK (char_length(note) <= 200),
    value          BIGINT,
    sort_order     INT    NOT NULL DEFAULT 0,
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, doc_id, ingredient_id),
    -- Xoá phiếu nháp xoá luôn dòng; phiếu đã hoàn tất không xoá được (app chặn, biến động trỏ phiếu).
    FOREIGN KEY (tenant_id, doc_id) REFERENCES stock_docs (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, ingredient_id) REFERENCES ingredients (tenant_id, id),
    CHECK (reason IS DISTINCT FROM 'other' OR note IS NOT NULL)
);
CREATE INDEX ix_stock_doc_lines_ingredient ON stock_doc_lines (tenant_id, ingredient_id);

-- ----------------------------------------------------------------------
-- Sổ biến động kho (Q18, Q19): chỉ INSERT. Đảo ngược = dòng mới ngược dấu, không sửa / xoá dòng cũ.
-- `shop_stock` cập nhật cùng transaction. Thẻ kho đọc theo (quán, nguyên liệu, thời gian).

CREATE TABLE stock_movements (
    id             UUID        PRIMARY KEY,
    -- Không ON DELETE CASCADE: sổ không xoá được (trigger dưới chặn cả xoá dây chuyền).
    tenant_id      UUID        NOT NULL REFERENCES tenants (id),
    shop_id        UUID        NOT NULL,
    ingredient_id  UUID        NOT NULL,
    kind           TEXT        NOT NULL CHECK (kind IN ('receipt', 'sale', 'sale_reversal', 'waste', 'count',
                                                        'transfer_out', 'transfer_in', 'doc_reversal')),
    quantity_delta BIGINT      NOT NULL,
    value_delta    BIGINT      NOT NULL,
    doc_id         UUID,
    order_id       UUID,
    order_line_id  UUID,
    created_by     UUID        NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    -- Dòng tồn phải có trước (khoá dòng `shop_stock` trước khi ghi, mục 3 của plan).
    FOREIGN KEY (tenant_id, shop_id, ingredient_id) REFERENCES shop_stock (tenant_id, shop_id, ingredient_id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id),
    FOREIGN KEY (tenant_id, ingredient_id) REFERENCES ingredients (tenant_id, id),
    FOREIGN KEY (tenant_id, doc_id) REFERENCES stock_docs (tenant_id, id),
    FOREIGN KEY (tenant_id, order_id) REFERENCES orders (tenant_id, id),
    FOREIGN KEY (tenant_id, order_line_id) REFERENCES order_lines (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    -- Bán / đảo bán gắn đơn + dòng món; các loại khác gắn phiếu.
    CHECK (
        (kind IN ('sale', 'sale_reversal') AND order_id IS NOT NULL AND order_line_id IS NOT NULL AND doc_id IS NULL)
        OR (kind NOT IN ('sale', 'sale_reversal') AND doc_id IS NOT NULL AND order_id IS NULL AND order_line_id IS NULL)
    )
);
CREATE INDEX ix_stock_movements_card ON stock_movements (tenant_id, shop_id, ingredient_id, created_at, id);
CREATE INDEX ix_stock_movements_ingredient ON stock_movements (tenant_id, ingredient_id);
CREATE INDEX ix_stock_movements_order ON stock_movements (tenant_id, order_id) WHERE order_id IS NOT NULL;
CREATE INDEX ix_stock_movements_doc ON stock_movements (tenant_id, doc_id) WHERE doc_id IS NOT NULL;

-- Chặn UPDATE / DELETE / TRUNCATE bằng trigger. Không dùng REVOKE: role của app là chủ bảng (chạy migration),
-- chủ bảng tự cấp lại quyền được; trigger thì áp cho mọi role kể cả chủ bảng (trừ khi cố ý gỡ trigger).
CREATE FUNCTION stock_movements_append_only() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
        BEGIN
            RAISE EXCEPTION 'stock_movements chỉ được INSERT (% bị chặn)', TG_OP
                USING ERRCODE = 'restrict_violation';
        END
    $$;

CREATE TRIGGER stock_movements_no_update_delete
    BEFORE UPDATE OR DELETE ON stock_movements
    FOR EACH ROW EXECUTE FUNCTION stock_movements_append_only();
CREATE TRIGGER stock_movements_no_truncate
    BEFORE TRUNCATE ON stock_movements
    FOR EACH STATEMENT EXECUTE FUNCTION stock_movements_append_only();

-- ----------------------------------------------------------------------
-- Row-Level Security: như các migration trước.

ALTER TABLE ingredients ENABLE ROW LEVEL SECURITY;
ALTER TABLE ingredients FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON ingredients
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE ingredient_units ENABLE ROW LEVEL SECURITY;
ALTER TABLE ingredient_units FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON ingredient_units
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE suppliers ENABLE ROW LEVEL SECURITY;
ALTER TABLE suppliers FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON suppliers
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE recipe_lines ENABLE ROW LEVEL SECURITY;
ALTER TABLE recipe_lines FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON recipe_lines
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE shop_stock ENABLE ROW LEVEL SECURITY;
ALTER TABLE shop_stock FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON shop_stock
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE stock_doc_counters ENABLE ROW LEVEL SECURITY;
ALTER TABLE stock_doc_counters FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON stock_doc_counters
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE stock_docs ENABLE ROW LEVEL SECURITY;
ALTER TABLE stock_docs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON stock_docs
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE stock_doc_lines ENABLE ROW LEVEL SECURITY;
ALTER TABLE stock_doc_lines FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON stock_doc_lines
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE stock_movements ENABLE ROW LEVEL SECURITY;
ALTER TABLE stock_movements FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON stock_movements
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());
