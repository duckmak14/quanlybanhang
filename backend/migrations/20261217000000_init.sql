-- Khởi tạo SaaS multi-tenant (docs/plans/saas.md): khách thuê (tenant), quán (shop), tài khoản, tài khoản nền tảng,
-- nhật ký. Mọi bảng có `tenant_id` bật RLS + FORCE: kể cả chủ sở hữu bảng (role của app) cũng bị lọc theo
-- `app.tenant_id`, đặt bằng `set_config(..., true)` trong từng transaction (`db::tenant_tx`).

-- Tenant đang làm việc của transaction hiện tại; NULL khi chưa đặt (ngữ cảnh nền tảng / chưa đăng nhập).
CREATE FUNCTION app_tenant_id() RETURNS UUID
    LANGUAGE sql STABLE
    AS $$ SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid $$;

-- Khách thuê. Không có RLS: chỉ đọc theo `id` của phiên hoặc từ trang nền tảng.
CREATE TABLE tenants (
    id         UUID        PRIMARY KEY,
    -- Mã cửa hàng gõ khi đăng nhập; sau này dùng làm subdomain.
    code       TEXT        NOT NULL UNIQUE,
    name       TEXT        NOT NULL,
    status     TEXT        NOT NULL DEFAULT 'trial' CHECK (status IN ('trial', 'active', 'suspended')),
    plan       TEXT        NOT NULL DEFAULT 'basic',
    -- NULL: không hết hạn.
    expires_at TIMESTAMPTZ,
    timezone   TEXT        NOT NULL DEFAULT 'Asia/Ho_Chi_Minh',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Tài khoản nền tảng (SuperAdmin), tách hẳn khỏi tài khoản của tenant.
CREATE TABLE platform_users (
    id                   UUID        PRIMARY KEY,
    username             TEXT        NOT NULL UNIQUE,
    display_name         TEXT        NOT NULL,
    password_hash        TEXT        NOT NULL,
    disabled_at          TIMESTAMPTZ,
    must_change_password BOOLEAN     NOT NULL DEFAULT false,
    tokens_valid_after   TIMESTAMPTZ,
    last_login_at        TIMESTAMPTZ,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE shops (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name       TEXT        NOT NULL,
    address    TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Cho khoá ngoại ghép (tenant_id, id): bảng con không trỏ được sang quán của tenant khác.
    UNIQUE (tenant_id, id)
);

CREATE TABLE users (
    id                   UUID        PRIMARY KEY,
    tenant_id            UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    -- Tên đăng nhập, duy nhất trong tenant.
    username             TEXT        NOT NULL,
    display_name         TEXT        NOT NULL,
    email                TEXT,
    phone                TEXT,
    password_hash        TEXT        NOT NULL,
    role                 TEXT        NOT NULL CHECK (role IN ('Owner', 'Manager', 'Staff')),
    disabled_at          TIMESTAMPTZ,
    must_change_password BOOLEAN     NOT NULL DEFAULT false,
    -- JWT cấp trước thời điểm này hết hiệu lực: đặt lại mật khẩu, khoá, tự đổi mật khẩu.
    tokens_valid_after   TIMESTAMPTZ,
    last_login_at        TIMESTAMPTZ,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, username),
    UNIQUE (tenant_id, id)
);

-- Nhân viên / Quản lý làm ở quán nào. Chủ quán (Owner) thấy mọi quán, không cần dòng ở đây.
CREATE TABLE user_shops (
    tenant_id UUID NOT NULL,
    user_id   UUID NOT NULL,
    shop_id   UUID NOT NULL,
    PRIMARY KEY (user_id, shop_id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id) ON DELETE CASCADE
);

CREATE INDEX ix_user_shops_shop ON user_shops (shop_id);

-- Nhật ký thay đổi tài khoản / cấu hình, ghi cùng transaction với thay đổi.
-- `tenant_id` NULL: việc của riêng nền tảng (đăng nhập trang nền tảng).
CREATE TABLE audit_log (
    id           BIGSERIAL   PRIMARY KEY,
    tenant_id    UUID        REFERENCES tenants (id) ON DELETE CASCADE,
    at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- `users.id` (source = web) hoặc `platform_users.id` (source = platform); không khoá ngoại vì trỏ hai bảng.
    actor_id     UUID,
    actor_label  TEXT        NOT NULL,
    source       TEXT        NOT NULL CHECK (source IN ('web', 'platform')),
    action       TEXT        NOT NULL,
    target_type  TEXT        NOT NULL,
    target_id    TEXT,
    target_label TEXT,
    -- { "<trường>": { "from": ..., "to": ... } }; không bao giờ chứa bí mật.
    changes      JSONB       NOT NULL DEFAULT '{}'
);

CREATE INDEX ix_audit_log_tenant_at ON audit_log (tenant_id, at DESC);
CREATE INDEX ix_audit_log_tenant_target ON audit_log (tenant_id, target_type, target_id, at DESC);

-- ----------------------------------------------------------------------
-- Row-Level Security.

ALTER TABLE shops ENABLE ROW LEVEL SECURITY;
ALTER TABLE shops FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON shops
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE users FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON users
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE user_shops ENABLE ROW LEVEL SECURITY;
ALTER TABLE user_shops FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON user_shops
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

-- Chưa đặt tenant: chỉ thấy / ghi dòng của nền tảng (tenant_id NULL).
ALTER TABLE audit_log ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_log FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON audit_log
    USING (tenant_id IS NOT DISTINCT FROM app_tenant_id())
    WITH CHECK (tenant_id IS NOT DISTINCT FROM app_tenant_id());
