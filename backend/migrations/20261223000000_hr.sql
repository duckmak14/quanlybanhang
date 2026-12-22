-- Giai đoạn 4a, việc T1 (docs/plans/hr.md mục 2): hồ sơ nhân sự, phép năm, ca mẫu, lịch làm, chấm công, đơn nghỉ.
-- Chỉ T1 tạo migration; T2 dùng `attendances` / `leave_requests` mà không thêm migration.
-- Giờ lưu TIMESTAMPTZ (UTC); giờ ca mẫu là TIME địa phương của cửa hàng. Số ngày phép NUMERIC(4,1), bước 0,5.
-- Bảng mới, cột mới có mặc định: không cần bổ sung dữ liệu có sẵn (hồ sơ chưa có dòng = mọi trường trống).

-- ----------------------------------------------------------------------
-- Cài đặt cửa hàng (Q28) và IP công cộng của quán (Q8, Q32).

ALTER TABLE tenants
    -- Du di muộn / sớm (phút, Q10).
    ADD COLUMN late_grace_minutes    SMALLINT     NOT NULL DEFAULT 5 CHECK (late_grace_minutes BETWEEN 0 AND 60),
    -- Được chấm vào sớm tối đa trước giờ ca (phút, Q9).
    ADD COLUMN early_checkin_minutes SMALLINT     NOT NULL DEFAULT 60 CHECK (early_checkin_minutes BETWEEN 0 AND 240),
    -- Phép năm mặc định khi chưa có dòng `leave_allowances` (Q13).
    ADD COLUMN default_leave_days    NUMERIC(4,1) NOT NULL DEFAULT 12
        CHECK (default_leave_days BETWEEN 0 AND 60 AND default_leave_days * 2 = trunc(default_leave_days * 2));

ALTER TABLE shops
    -- Rỗng = không kiểm IP khi chấm công. Khác IP không chặn, chỉ đánh dấu "ngoài quán".
    ADD COLUMN allowed_ips TEXT[] NOT NULL DEFAULT '{}' CHECK (cardinality(allowed_ips) <= 5);

-- ----------------------------------------------------------------------
-- Hồ sơ nhân sự 1–1 với `users` (Q2, Q3, Q16). Chưa có dòng = hồ sơ trống; app ghi bằng upsert.
-- `id_number`, `bank_*`: dữ liệu nhạy cảm (Q4) — chỉ Chủ quán xem / sửa, nhật ký không ghi giá trị.

CREATE TABLE employee_profiles (
    tenant_id         UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    user_id           UUID        NOT NULL,
    birth_date        DATE,
    gender            TEXT        CHECK (gender IN ('male', 'female', 'other')),
    address           TEXT        CHECK (char_length(address) <= 300),
    hired_on          DATE,
    left_on           DATE,
    job_title         TEXT        CHECK (char_length(job_title) <= 100),
    -- CMND 9 số hoặc CCCD 12 số.
    id_number         TEXT        CHECK (id_number ~ '^([0-9]{9}|[0-9]{12})$'),
    bank_bin          TEXT        CHECK (bank_bin ~ '^[0-9]{6}$'),
    bank_account_no   TEXT        CHECK (bank_account_no ~ '^[A-Z0-9]{4,19}$'),
    bank_account_name TEXT        CHECK (char_length(bank_account_name) <= 100),
    emergency_name    TEXT        CHECK (char_length(emergency_name) <= 100),
    emergency_phone   TEXT        CHECK (emergency_phone ~ '^\+?[0-9]{8,15}$'),
    note              TEXT        CHECK (char_length(note) <= 500),
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, user_id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id) ON DELETE CASCADE,
    CHECK (left_on IS NULL OR hired_on IS NULL OR left_on >= hired_on)
);

-- Phép năm theo người theo năm dương lịch (Q13, Q25). Chưa có dòng = `tenants.default_leave_days`.
CREATE TABLE leave_allowances (
    tenant_id  UUID         NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    user_id    UUID         NOT NULL,
    year       SMALLINT     NOT NULL CHECK (year BETWEEN 2000 AND 2100),
    days       NUMERIC(4,1) NOT NULL CHECK (days BETWEEN 0 AND 366 AND days * 2 = trunc(days * 2)),
    created_at TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, user_id, year),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id) ON DELETE CASCADE
);

-- ----------------------------------------------------------------------
-- Ca mẫu theo quán (Q5, Q18): giờ địa phương; `end_time < start_time` = qua nửa đêm (tính vào ngày bắt đầu).
-- Không xoá: ngừng dùng bằng `active = false`. Ca đã xếp chụp lại tên / giờ nên sửa ca mẫu không đổi lịch cũ.

CREATE TABLE shift_templates (
    id            UUID        PRIMARY KEY,
    tenant_id     UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id       UUID        NOT NULL,
    name          TEXT        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 50),
    start_time    TIME        NOT NULL,
    end_time      TIME        NOT NULL,
    break_minutes SMALLINT    NOT NULL DEFAULT 0 CHECK (break_minutes BETWEEN 0 AND 240),
    sort_order    INT         NOT NULL DEFAULT 0,
    active        BOOLEAN     NOT NULL DEFAULT true,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    UNIQUE (tenant_id, shop_id, id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id) ON DELETE CASCADE,
    CHECK (start_time <> end_time)
);
CREATE UNIQUE INDEX ux_shift_templates_name ON shift_templates (tenant_id, shop_id, lower(name));

-- ----------------------------------------------------------------------
-- Đơn nghỉ (Q13, Q24, Q26, Q27). `days` = `annual_days` + `unpaid_days` với phép năm (phần vượt phép thành không
-- lương); `unpaid`: toàn bộ là không lương; `sick`: không trừ phép, không tính không lương.
-- `decided_by/at`: người duyệt / từ chối / rút / huỷ gần nhất (khác `pending` thì bắt buộc); huỷ cần `decision_note`.

CREATE TABLE leave_requests (
    id            UUID         PRIMARY KEY,
    tenant_id     UUID         NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    user_id       UUID         NOT NULL,
    kind          TEXT         NOT NULL CHECK (kind IN ('annual', 'unpaid', 'sick')),
    start_date    DATE         NOT NULL,
    end_date      DATE         NOT NULL,
    half          TEXT         CHECK (half IN ('am', 'pm')),
    days          NUMERIC(4,1) NOT NULL CHECK (days > 0 AND days * 2 = trunc(days * 2)),
    annual_days   NUMERIC(4,1) NOT NULL DEFAULT 0 CHECK (annual_days >= 0),
    unpaid_days   NUMERIC(4,1) NOT NULL DEFAULT 0 CHECK (unpaid_days >= 0),
    reason        TEXT         CHECK (char_length(reason) <= 500),
    status        TEXT         NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'approved', 'rejected', 'withdrawn', 'cancelled')),
    decided_by    UUID,
    decided_at    TIMESTAMPTZ,
    decision_note TEXT         CHECK (char_length(decision_note) <= 200),
    created_by    UUID         NOT NULL,
    created_at    TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ  NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    -- Cho khoá ngoại từ `shifts`: ca chỉ đánh dấu bằng đơn nghỉ của chính người đó.
    UNIQUE (tenant_id, user_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, decided_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    CHECK (end_date >= start_date),
    CHECK (half IS NULL OR start_date = end_date),
    CHECK (
        (kind = 'annual' AND annual_days + unpaid_days = days)
        OR (kind = 'unpaid' AND annual_days = 0 AND unpaid_days = days)
        OR (kind = 'sick' AND annual_days = 0 AND unpaid_days = 0)
    ),
    CHECK ((status = 'pending') = (decided_at IS NULL) AND (decided_at IS NULL) = (decided_by IS NULL)),
    CHECK (status <> 'cancelled' OR decision_note IS NOT NULL)
);
CREATE INDEX ix_leave_requests_user ON leave_requests (tenant_id, user_id, start_date);
CREATE INDEX ix_leave_requests_status ON leave_requests (tenant_id, status, start_date);

-- ----------------------------------------------------------------------
-- Lịch làm (Q6, Q14, Q16, Q17). `work_date`: ngày bắt đầu ca (giờ địa phương). `name`, giờ, nghỉ giữa ca: bản chụp
-- lúc xếp (sửa riêng một ca không đổi ca mẫu). Không chồng giờ cùng người kể cả khác quán: app kiểm khi ghi, sau khi
-- khoá dòng `users` của người đó (`SELECT … FOR UPDATE`), không dùng EXCLUDE (cần btree_gist, Q30).
-- `leave_request_id`: ca nằm trong đơn nghỉ đã duyệt ("nghỉ có đơn", Q14), không xoá ca.

CREATE TABLE shifts (
    id               UUID        PRIMARY KEY,
    tenant_id        UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id          UUID        NOT NULL,
    user_id          UUID        NOT NULL,
    work_date        DATE        NOT NULL,
    starts_at        TIMESTAMPTZ NOT NULL,
    ends_at          TIMESTAMPTZ NOT NULL,
    break_minutes    SMALLINT    NOT NULL DEFAULT 0 CHECK (break_minutes BETWEEN 0 AND 240),
    template_id      UUID,
    name             TEXT        CHECK (char_length(name) <= 50),
    leave_request_id UUID,
    created_by       UUID        NOT NULL,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    -- Cho khoá ngoại từ `attendances`: lượt chấm chỉ gắn ca cùng quán, cùng người.
    UNIQUE (tenant_id, shop_id, user_id, id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, shop_id, template_id) REFERENCES shift_templates (tenant_id, shop_id, id),
    FOREIGN KEY (tenant_id, user_id, leave_request_id) REFERENCES leave_requests (tenant_id, user_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    CHECK (ends_at > starts_at AND ends_at - starts_at <= interval '24 hours'),
    CHECK (make_interval(mins => break_minutes) < ends_at - starts_at)
);
CREATE INDEX ix_shifts_shop_date ON shifts (tenant_id, shop_id, work_date);
CREATE INDEX ix_shifts_user_time ON shifts (tenant_id, user_id, starts_at);
CREATE INDEX ix_shifts_leave ON shifts (tenant_id, leave_request_id) WHERE leave_request_id IS NOT NULL;

-- ----------------------------------------------------------------------
-- Lượt chấm công (Q7–Q12, Q18–Q23). Một cặp vào / ra mỗi ca. `shift_id` NULL = ngoài lịch (`unscheduled`), chỉ tính
-- công khi Quản lý duyệt (`approved_by/at`). Huỷ lượt bằng `voided_*` (không xoá), sửa tay đặt `edited`.
-- `late/early/worked_minutes` do app tính (src/timesheet.rs) và tính lại mỗi lần sửa.

CREATE TABLE attendances (
    id               UUID        PRIMARY KEY,
    tenant_id        UUID        NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    shop_id          UUID        NOT NULL,
    user_id          UUID        NOT NULL,
    shift_id         UUID,
    check_in_at      TIMESTAMPTZ NOT NULL,
    check_out_at     TIMESTAMPTZ,
    check_in_ip      TEXT        CHECK (char_length(check_in_ip) <= 45),
    check_out_ip     TEXT        CHECK (char_length(check_out_ip) <= 45),
    -- IP khác danh sách IP của quán (Q8): không chặn, chỉ đánh dấu.
    off_site         BOOLEAN     NOT NULL DEFAULT false,
    unscheduled      BOOLEAN     NOT NULL DEFAULT false,
    approved_by      UUID,
    approved_at      TIMESTAMPTZ,
    overtime_minutes INT         NOT NULL DEFAULT 0 CHECK (overtime_minutes BETWEEN 0 AND 1440),
    late_minutes     INT         NOT NULL DEFAULT 0 CHECK (late_minutes >= 0),
    early_minutes    INT         NOT NULL DEFAULT 0 CHECK (early_minutes >= 0),
    worked_minutes   INT         NOT NULL DEFAULT 0 CHECK (worked_minutes >= 0),
    voided_by        UUID,
    voided_at        TIMESTAMPTZ,
    void_reason      TEXT        CHECK (char_length(void_reason) <= 200),
    edited           BOOLEAN     NOT NULL DEFAULT false,
    -- Người tạo lượt: chính người chấm, hoặc Quản lý thêm tay (Q12).
    created_by       UUID        NOT NULL,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, shop_id) REFERENCES shops (tenant_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, shop_id, user_id, shift_id) REFERENCES shifts (tenant_id, shop_id, user_id, id),
    FOREIGN KEY (tenant_id, approved_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, voided_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, created_by) REFERENCES users (tenant_id, id),
    CHECK (check_out_at IS NULL OR check_out_at > check_in_at),
    CHECK (unscheduled = (shift_id IS NULL)),
    CHECK ((approved_by IS NULL) = (approved_at IS NULL)),
    CHECK (approved_at IS NULL OR unscheduled),
    CHECK (
        (voided_at IS NULL AND voided_by IS NULL AND void_reason IS NULL)
        OR (voided_at IS NOT NULL AND voided_by IS NOT NULL AND void_reason IS NOT NULL)
    )
);
-- Một lượt đang mở mỗi người (Q23), kể cả hai request song song.
CREATE UNIQUE INDEX ux_attendances_open ON attendances (tenant_id, user_id)
    WHERE check_out_at IS NULL AND voided_at IS NULL;
-- Một lượt hợp lệ mỗi ca (Q18).
CREATE UNIQUE INDEX ux_attendances_shift ON attendances (tenant_id, shift_id)
    WHERE shift_id IS NOT NULL AND voided_at IS NULL;
CREATE INDEX ix_attendances_shop_time ON attendances (tenant_id, shop_id, check_in_at);
CREATE INDEX ix_attendances_user_time ON attendances (tenant_id, user_id, check_in_at);

-- ----------------------------------------------------------------------
-- Row-Level Security.

ALTER TABLE employee_profiles ENABLE ROW LEVEL SECURITY;
ALTER TABLE employee_profiles FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON employee_profiles
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE leave_allowances ENABLE ROW LEVEL SECURITY;
ALTER TABLE leave_allowances FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON leave_allowances
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE shift_templates ENABLE ROW LEVEL SECURITY;
ALTER TABLE shift_templates FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON shift_templates
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE leave_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE leave_requests FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON leave_requests
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE shifts ENABLE ROW LEVEL SECURITY;
ALTER TABLE shifts FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON shifts
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());

ALTER TABLE attendances ENABLE ROW LEVEL SECURITY;
ALTER TABLE attendances FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON attendances
    USING (tenant_id = app_tenant_id()) WITH CHECK (tenant_id = app_tenant_id());
