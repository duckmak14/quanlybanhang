-- Giai đoạn 5a, việc T1 (docs/plans/payroll.md mục 2): cài đặt lương, mức lương, phụ cấp, thưởng / phạt tay, ứng lương,
-- kỳ lương đã chốt và phiếu lương. Chỉ T1 tạo migration; T2 dùng `payroll_runs` / `payslips` / `payslip_lines`.
-- Tiền BIGINT đồng; giờ TIMESTAMPTZ (UTC); tháng là DATE ngày 1 (tháng dương lịch theo ngày kinh doanh, Q11).
-- Bảng mới, cột mới có mặc định: không cần bổ sung dữ liệu có sẵn.

-- ----------------------------------------------------------------------
-- Cài đặt lương của cửa hàng (Q2, Q5, Q6). Chỉ Chủ quán xem / sửa (Q13): API không trả cho vai trò khác.

ALTER TABLE tenants
    -- Công chuẩn / tháng: chia lương tháng ra lương ngày.
    ADD COLUMN standard_workdays      SMALLINT     NOT NULL DEFAULT 26 CHECK (standard_workdays BETWEEN 1 AND 31),
    -- Hệ số tiền làm thêm đã duyệt.
    ADD COLUMN overtime_multiplier    NUMERIC(3,2) NOT NULL DEFAULT 1.00 CHECK (overtime_multiplier BETWEEN 1 AND 5),
    -- Phạt mỗi lần muộn / về sớm vượt du di, mỗi ca vắng không phép (đồng); 0 = tắt.
    ADD COLUMN late_penalty_amount    BIGINT       NOT NULL DEFAULT 0 CHECK (late_penalty_amount >= 0),
    ADD COLUMN absence_penalty_amount BIGINT       NOT NULL DEFAULT 0 CHECK (absence_penalty_amount >= 0);

-- ----------------------------------------------------------------------
-- Lịch sử mức lương (Q2–Q4). Mức của một ngày = dòng có `effective_from` lớn nhất không quá ngày đó.

CREATE TABLE pay_rates (
    id             UUID        PRIMARY KEY,
    tenant_id      UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    user_id        UUID        NOT NULL,
    kind           TEXT        NOT NULL CHECK (kind IN ('hourly', 'monthly')),
    -- đ / giờ hoặc đ / tháng.
    amount         BIGINT      NOT NULL CHECK (amount > 0),
    effective_from DATE        NOT NULL,
    note           TEXT        CHECK (char_length(note) <= 200),
    created_by     UUID        NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, user_id, effective_from),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id)
);

-- ----------------------------------------------------------------------
-- Danh mục phụ cấp (Q8). Không xoá: ngừng gán mới bằng `active = false`.

CREATE TABLE allowance_types (
    id         UUID        PRIMARY KEY,
    tenant_id  UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    name       TEXT        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 50),
    -- `monthly`: cố định tháng; `per_workday`: đ × ngày đi làm.
    basis      TEXT        NOT NULL CHECK (basis IN ('monthly', 'per_workday')),
    active     BOOLEAN     NOT NULL DEFAULT true,
    sort_order INT         NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id)
);
CREATE UNIQUE INDEX ux_allowance_types_name ON allowance_types (tenant_id, lower(name));

-- Phụ cấp của người, có lịch sử như mức lương; `amount = 0` = dừng từ ngày đó.
CREATE TABLE employee_allowances (
    id                UUID        PRIMARY KEY,
    tenant_id         UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    user_id           UUID        NOT NULL,
    allowance_type_id UUID        NOT NULL,
    amount            BIGINT      NOT NULL CHECK (amount >= 0),
    effective_from    DATE        NOT NULL,
    created_by        UUID        NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, user_id, allowance_type_id, effective_from),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, allowance_type_id) REFERENCES allowance_types (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id)
);
CREATE INDEX ix_employee_allowances_type ON employee_allowances (tenant_id, allowance_type_id);

-- ----------------------------------------------------------------------
-- Thưởng (dương) / phạt, khấu trừ (âm) nhập tay (Q9). Huỷ bằng `voided_*`, không xoá.

CREATE TABLE pay_adjustments (
    id          UUID        PRIMARY KEY,
    tenant_id   UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    user_id     UUID        NOT NULL,
    month       DATE        NOT NULL CHECK (EXTRACT(DAY FROM month) = 1),
    amount      BIGINT      NOT NULL CHECK (amount <> 0),
    reason      TEXT        NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 200),
    created_by  UUID        NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    voided_by   UUID,
    voided_at   TIMESTAMPTZ,
    void_reason TEXT        CHECK (char_length(void_reason) BETWEEN 1 AND 200),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, voided_by) REFERENCES users (tenant_id, id),
    CHECK (
        (voided_at IS NULL AND voided_by IS NULL AND void_reason IS NULL)
        OR (voided_at IS NOT NULL AND voided_by IS NOT NULL AND void_reason IS NOT NULL)
    )
);
CREATE INDEX ix_pay_adjustments_month ON pay_adjustments (tenant_id, month, user_id);

-- Ứng lương (Q10): trừ vào tháng của `advanced_on` (ngày kinh doanh). Huỷ bằng `voided_*`, không xoá.
CREATE TABLE salary_advances (
    id          UUID        PRIMARY KEY,
    tenant_id   UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    user_id     UUID        NOT NULL,
    advanced_on DATE        NOT NULL,
    amount      BIGINT      NOT NULL CHECK (amount > 0),
    note        TEXT        CHECK (char_length(note) <= 200),
    created_by  UUID        NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    voided_by   UUID,
    voided_at   TIMESTAMPTZ,
    void_reason TEXT        CHECK (char_length(void_reason) BETWEEN 1 AND 200),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, voided_by) REFERENCES users (tenant_id, id),
    CHECK (
        (voided_at IS NULL AND voided_by IS NULL AND void_reason IS NULL)
        OR (voided_at IS NOT NULL AND voided_by IS NOT NULL AND void_reason IS NOT NULL)
    )
);
CREATE INDEX ix_salary_advances_date ON salary_advances (tenant_id, advanced_on, user_id);

-- ----------------------------------------------------------------------
-- Kỳ lương (Q11). Không có dòng = tháng đang nháp. `locked`: mức lương / phụ cấp / điều chỉnh / ứng của tháng không
-- thêm, huỷ được. Ghi bảng này phải khoá dòng `tenants` trước (xem src/routes/payroll_lock.rs).
-- `reopened_*`: lần mở lại gần nhất, giữ nguyên khi chốt lại.

CREATE TABLE payroll_runs (
    id            UUID        PRIMARY KEY,
    tenant_id     UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    month         DATE        NOT NULL CHECK (EXTRACT(DAY FROM month) = 1),
    status        TEXT        NOT NULL CHECK (status IN ('locked', 'reopened')),
    locked_at     TIMESTAMPTZ NOT NULL,
    locked_by     UUID        NOT NULL,
    reopened_at   TIMESTAMPTZ,
    reopened_by   UUID,
    reopen_reason TEXT        CHECK (char_length(reopen_reason) BETWEEN 1 AND 200),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, month),
    FOREIGN KEY (tenant_id, locked_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, reopened_by) REFERENCES users (tenant_id, id),
    CHECK (
        (reopened_at IS NULL AND reopened_by IS NULL AND reopen_reason IS NULL)
        OR (reopened_at IS NOT NULL AND reopened_by IS NOT NULL AND reopen_reason IS NOT NULL)
    ),
    CHECK (status = 'locked' OR reopened_at IS NOT NULL)
);

-- Phiếu lương chụp lúc chốt (Q15, Q19); mở lại kỳ thì xoá phiếu, chốt lại tạo mới.
CREATE TABLE payslips (
    id               UUID        PRIMARY KEY,
    tenant_id        UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    run_id           UUID        NOT NULL,
    user_id          UUID        NOT NULL,
    -- NULL chỉ khi chưa có mức lương (`no_rate`, Q26).
    pay_kind         TEXT        CHECK (pay_kind IN ('hourly', 'monthly')),
    worked_minutes   BIGINT      NOT NULL DEFAULT 0 CHECK (worked_minutes >= 0),
    overtime_minutes BIGINT      NOT NULL DEFAULT 0 CHECK (overtime_minutes >= 0),
    gross            BIGINT      NOT NULL CHECK (gross >= 0),
    deductions       BIGINT      NOT NULL CHECK (deductions >= 0),
    -- Ứng trong tháng + nợ ứng tháng trước.
    advances         BIGINT      NOT NULL CHECK (advances >= 0),
    -- Ứng còn nợ chuyển sang tháng sau (Q25).
    carried_debt     BIGINT      NOT NULL CHECK (carried_debt >= 0),
    net              BIGINT      NOT NULL CHECK (net >= 0),
    no_rate          BOOLEAN     NOT NULL DEFAULT false,
    paid_at          TIMESTAMPTZ,
    paid_method      TEXT        CHECK (paid_method IN ('cash', 'transfer')),
    paid_by          UUID,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, run_id, user_id),
    FOREIGN KEY (tenant_id, run_id) REFERENCES payroll_runs (tenant_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, paid_by) REFERENCES users (tenant_id, id),
    CHECK (pay_kind IS NOT NULL OR no_rate),
    CHECK (
        (paid_at IS NULL AND paid_method IS NULL AND paid_by IS NULL)
        OR (paid_at IS NOT NULL AND paid_method IS NOT NULL AND paid_by IS NOT NULL)
    )
);
CREATE INDEX ix_payslips_user ON payslips (tenant_id, user_id);

-- Các dòng của phiếu (mục 3 của plan); `amount` có dấu.
CREATE TABLE payslip_lines (
    id         UUID          PRIMARY KEY,
    tenant_id  UUID          NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    payslip_id UUID          NOT NULL,
    sort_order INT           NOT NULL,
    kind       TEXT          NOT NULL CHECK (kind IN (
        'regular', 'overtime', 'paid_leave', 'base', 'day_deduction', 'allowance', 'late_penalty', 'absence_penalty',
        'adjustment', 'advance', 'advance_debt'
    )),
    label      TEXT          NOT NULL CHECK (char_length(label) BETWEEN 1 AND 300),
    shop_id    UUID,
    quantity   NUMERIC(12,2),
    unit       TEXT          CHECK (unit IN ('minute', 'day', 'time', 'month')),
    rate       BIGINT,
    amount     BIGINT        NOT NULL,
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, payslip_id, sort_order),
    FOREIGN KEY (tenant_id, payslip_id) REFERENCES payslips (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id)
);

-- ----------------------------------------------------------------------
-- Row-Level Security.

ALTER TABLE pay_rates ENABLE ROW LEVEL SECURITY;
ALTER TABLE pay_rates FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON pay_rates
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE allowance_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE allowance_types FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON allowance_types
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE employee_allowances ENABLE ROW LEVEL SECURITY;
ALTER TABLE employee_allowances FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON employee_allowances
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE pay_adjustments ENABLE ROW LEVEL SECURITY;
ALTER TABLE pay_adjustments FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON pay_adjustments
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE salary_advances ENABLE ROW LEVEL SECURITY;
ALTER TABLE salary_advances FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON salary_advances
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE payroll_runs ENABLE ROW LEVEL SECURITY;
ALTER TABLE payroll_runs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON payroll_runs
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE payslips ENABLE ROW LEVEL SECURITY;
ALTER TABLE payslips FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON payslips
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE payslip_lines ENABLE ROW LEVEL SECURITY;
ALTER TABLE payslip_lines FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON payslip_lines
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());
