-- Giai đoạn 1 (docs/plans/menu.md): thực đơn (danh mục, món, size, nhóm tuỳ chọn), món theo quán, khu vực + bàn.
-- Không xoá cứng: ngừng bán / ẩn bằng `active = false` (công thức, báo cáo sau này cần id cũ).
-- Tiền: số nguyên (đồng). Tên duy nhất so không phân biệt hoa thường.

CREATE TABLE menu_categories (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name       TEXT        NOT NULL,
    sort_order INT         NOT NULL DEFAULT 0,
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id)
);
CREATE UNIQUE INDEX ux_menu_categories_name ON menu_categories (tenant_id, lower(name));

CREATE TABLE menu_items (
    id          UUID        PRIMARY KEY,
    tenant_id   UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    category_id UUID        NOT NULL,
    name        TEXT        NOT NULL,
    description TEXT,
    sort_order  INT         NOT NULL DEFAULT 0,
    active      BOOLEAN     NOT NULL DEFAULT true,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, category_id) REFERENCES menu_categories (tenant_id, id)
);
CREATE UNIQUE INDEX ux_menu_items_name ON menu_items (tenant_id, lower(name));
CREATE INDEX ix_menu_items_category ON menu_items (category_id);

-- Size của món ("Mặc định", "M", "L"); giá đặt theo size. Mỗi món có ít nhất một size đang bán (app kiểm).
CREATE TABLE item_variants (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    item_id    UUID        NOT NULL,
    name       TEXT        NOT NULL,
    price      BIGINT      NOT NULL CHECK (price BETWEEN 0 AND 100000000),
    sort_order INT         NOT NULL DEFAULT 0,
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, item_id) REFERENCES menu_items (tenant_id, id)
);
CREATE UNIQUE INDEX ux_item_variants_name ON item_variants (item_id, lower(name));

-- Nhóm tuỳ chọn dùng chung giữa nhiều món: "Topping" (0–3), "Đường" (đúng 1).
CREATE TABLE option_groups (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name       TEXT        NOT NULL,
    min_select INT         NOT NULL DEFAULT 0,
    max_select INT         NOT NULL DEFAULT 1,
    sort_order INT         NOT NULL DEFAULT 0,
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    CHECK (min_select >= 0 AND max_select >= 1 AND min_select <= max_select AND max_select <= 20)
);
CREATE UNIQUE INDEX ux_option_groups_name ON option_groups (tenant_id, lower(name));

CREATE TABLE options (
    id          UUID        PRIMARY KEY,
    tenant_id   UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    group_id    UUID        NOT NULL,
    name        TEXT        NOT NULL,
    -- Cộng vào giá món, như nhau cho mọi size.
    price_delta BIGINT      NOT NULL DEFAULT 0 CHECK (price_delta BETWEEN 0 AND 100000000),
    is_default  BOOLEAN     NOT NULL DEFAULT false,
    sort_order  INT         NOT NULL DEFAULT 0,
    active      BOOLEAN     NOT NULL DEFAULT true,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, group_id) REFERENCES option_groups (tenant_id, id)
);
CREATE UNIQUE INDEX ux_options_name ON options (group_id, lower(name));

CREATE TABLE item_option_groups (
    tenant_id  UUID NOT NULL,
    item_id    UUID NOT NULL,
    group_id   UUID NOT NULL,
    sort_order INT  NOT NULL DEFAULT 0,
    PRIMARY KEY (item_id, group_id),
    FOREIGN KEY (tenant_id, item_id) REFERENCES menu_items (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, group_id) REFERENCES option_groups (tenant_id, id) ON DELETE CASCADE
);
CREATE INDEX ix_item_option_groups_group ON item_option_groups (group_id);

-- Trạng thái món ở từng quán. Không có dòng = quán đang bán món đó.
CREATE TABLE shop_items (
    tenant_id   UUID        NOT NULL,
    shop_id     UUID        NOT NULL,
    item_id     UUID        NOT NULL,
    -- Quán không bán món này.
    disabled    BOOLEAN     NOT NULL DEFAULT false,
    -- Hết món trong ngày này (theo múi giờ cửa hàng); sang ngày khác tự bán lại.
    sold_out_on DATE,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (shop_id, item_id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, item_id) REFERENCES menu_items (tenant_id, id) ON DELETE CASCADE
);

CREATE TABLE areas (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL,
    shop_id    UUID        NOT NULL,
    name       TEXT        NOT NULL,
    sort_order INT         NOT NULL DEFAULT 0,
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    -- Cho khoá ngoại từ bàn: khu vực phải cùng quán với bàn.
    UNIQUE (tenant_id, shop_id, id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX ux_areas_name ON areas (shop_id, lower(name));

CREATE TABLE dining_tables (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL,
    shop_id    UUID        NOT NULL,
    -- NULL: không thuộc khu vực nào.
    area_id    UUID,
    name       TEXT        NOT NULL,
    seats      INT         CHECK (seats BETWEEN 1 AND 100),
    sort_order INT         NOT NULL DEFAULT 0,
    active     BOOLEAN     NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, shop_id, area_id) REFERENCES areas (tenant_id, shop_id, id)
);
CREATE UNIQUE INDEX ux_dining_tables_name ON dining_tables (shop_id, lower(name));

-- ----------------------------------------------------------------------
-- Row-Level Security: như migration khởi tạo.

ALTER TABLE menu_categories ENABLE ROW LEVEL SECURITY;
ALTER TABLE menu_categories FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON menu_categories
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE menu_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE menu_items FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON menu_items
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE item_variants ENABLE ROW LEVEL SECURITY;
ALTER TABLE item_variants FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON item_variants
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE option_groups ENABLE ROW LEVEL SECURITY;
ALTER TABLE option_groups FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON option_groups
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE options ENABLE ROW LEVEL SECURITY;
ALTER TABLE options FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON options
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE item_option_groups ENABLE ROW LEVEL SECURITY;
ALTER TABLE item_option_groups FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON item_option_groups
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE shop_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE shop_items FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON shop_items
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE areas ENABLE ROW LEVEL SECURITY;
ALTER TABLE areas FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON areas
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE dining_tables ENABLE ROW LEVEL SECURITY;
ALTER TABLE dining_tables FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON dining_tables
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());
