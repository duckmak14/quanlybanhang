//! Bảng lương tháng (docs/plans/payroll.md mục 4, T2).
//! - Chỉ Chủ quán: `/payroll/{yyyy-mm}` (nháp tính khi đọc, đã chốt trả ảnh chụp), `/issues`, `/lock`, `/reopen`,
//!   `/payslips/{userId}/paid`.
//! - Mọi vai trò, chỉ của chính mình: `/me/payslips`, `/me/payslips/{yyyy-mm}` (chỉ tháng đang chốt), `/me/salary-advances`.
//!
//! Chốt / mở lại khoá dòng `tenants` trước mọi truy vấn khác (`payroll_lock::hold_exclusive`); đọc bảng lương và đánh dấu
//! đã trả khoá chia sẻ cùng dòng đó, nên không chen vào giữa lúc mở lại đang xoá phiếu. Số liệu công (chấm công, ca, đơn
//! nghỉ) đọc bằng **một câu lệnh**: các bảng này sửa được cả khi đang chốt, một câu lệnh thì thấy cùng một thời điểm.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::payroll::{self, Adjustment, Advance, Allowance, Input, Leave, PayKind, Payslip, Punch, Rate, Shift};
use crate::routes::attendance::ATTENDANCE_WORK_DATE;
use crate::routes::payroll_lock::{hold, hold_exclusive, is_month_locked};
use crate::routes::timesheets::absent_sql;
use crate::state::AppState;
use crate::timesheet::month_range;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json as Jsonb;
use sqlx::{AssertSqlSafe, FromRow};
use std::collections::HashMap;
use uuid::Uuid;

fn month_name(month: NaiveDate) -> String {
    month.format("%m/%Y").to_string()
}

fn next_month((_, last): payroll::Month) -> NaiveDate {
    last.succ_opt().unwrap_or(last)
}

// ----------------------------------------------------------------------
// Đọc số liệu của cả cửa hàng: số truy vấn cố định, không theo số người.

#[derive(FromRow)]
struct SettingsRow {
    standard_workdays: i16,
    overtime_percent: i32,
    late_penalty_amount: i64,
    absence_penalty_amount: i64,
}

#[derive(FromRow)]
struct PersonRow {
    id: Uuid,
    display_name: String,
    role: String,
    hired_on: Option<NaiveDate>,
    left_on: Option<NaiveDate>,
    /// Ngày kinh doanh bị khoá tài khoản.
    disabled_on: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct PunchRow {
    user_id: Uuid,
    shop_id: Uuid,
    date: NaiveDate,
    worked: i64,
    overtime: i64,
    late: bool,
    early: bool,
    open: bool,
    unapproved: bool,
}

#[derive(Deserialize)]
struct ShiftRow {
    user_id: Uuid,
    date: NaiveDate,
    minutes: i64,
    morning: bool,
    leave_id: Option<Uuid>,
    attended: bool,
    absent: bool,
}

#[derive(Deserialize)]
struct LeaveRow {
    id: Uuid,
    user_id: Uuid,
    kind: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
    half: Option<String>,
    annual_days: f64,
}

struct Person {
    id: Uuid,
    name: String,
    role: String,
    /// Nghỉ việc hoặc bị khoá trong chính tháng này.
    gone_this_month: bool,
    input: Input,
    slip: Payslip,
}

impl Person {
    fn has_payslip(&self, month: payroll::Month) -> bool {
        payroll::has_payslip(month, &self.input, &self.slip)
    }
}

/// Nháp của cả cửa hàng: mọi người (kể cả người không có phiếu), theo tên.
struct Draft {
    people: Vec<Person>,
    punches: Vec<PunchRow>,
    shops: HashMap<Uuid, String>,
}

async fn load_draft(tx: &mut Tx, month: payroll::Month) -> AppResult<Draft> {
    let (from, to) = month;
    let s: SettingsRow = sqlx::query_as(
        "SELECT standard_workdays, (overtime_multiplier * 100)::int4 AS overtime_percent, late_penalty_amount, \
           absence_penalty_amount FROM tenants WHERE id = app_tenant_id()",
    )
    .fetch_one(&mut **tx)
    .await?;
    let settings = payroll::Settings {
        standard_workdays: i64::from(s.standard_workdays),
        overtime_percent: i64::from(s.overtime_percent),
        late_penalty: s.late_penalty_amount,
        absence_penalty: s.absence_penalty_amount,
    };
    let people: Vec<PersonRow> = sqlx::query_as(
        "SELECT u.id, u.display_name, u.role, p.hired_on, p.left_on, business_date(u.disabled_at) AS disabled_on \
         FROM users u LEFT JOIN employee_profiles p ON p.user_id = u.id ORDER BY u.display_name, u.id",
    )
    .fetch_all(&mut **tx)
    .await?;

    type Work = (Jsonb<Vec<PunchRow>>, Jsonb<Vec<ShiftRow>>, Jsonb<Vec<LeaveRow>>);
    let (Jsonb(punches), Jsonb(shifts), Jsonb(leaves)): Work = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT \
           (SELECT COALESCE(jsonb_agg(x), '[]') FROM ( \
             SELECT a.user_id, a.shop_id, {ATTENDANCE_WORK_DATE} AS date, a.worked_minutes AS worked, \
               a.overtime_minutes AS overtime, a.late_minutes > 0 AS late, a.early_minutes > 0 AS early, \
               a.check_out_at IS NULL AS open, a.unscheduled AND a.approved_at IS NULL AS unapproved \
             FROM attendances a JOIN tenants t ON t.id = a.tenant_id LEFT JOIN shifts s ON s.id = a.shift_id \
             WHERE a.voided_at IS NULL AND {ATTENDANCE_WORK_DATE} BETWEEN $1 AND $2 ORDER BY a.check_in_at, a.id) x), \
           (SELECT COALESCE(jsonb_agg(x), '[]') FROM ( \
             SELECT s.user_id, s.work_date AS date, \
               floor(EXTRACT(EPOCH FROM s.ends_at - s.starts_at) / 60)::int8 - s.break_minutes AS minutes, \
               (s.starts_at AT TIME ZONE t.timezone)::time < time '12:00' AS morning, s.leave_request_id AS leave_id, \
               EXISTS (SELECT 1 FROM attendances a WHERE a.shift_id = s.id AND a.voided_at IS NULL) AS attended, \
               {absent} AS absent \
             FROM shifts s JOIN tenants t ON t.id = s.tenant_id WHERE s.work_date BETWEEN $1 AND $2) x), \
           (SELECT COALESCE(jsonb_agg(x), '[]') FROM ( \
             SELECT id, user_id, kind, start_date, end_date, half, annual_days FROM leave_requests \
             WHERE status = 'approved' AND start_date <= $2 AND end_date >= $1) x)",
        absent = absent_sql()
    )))
    .bind(from)
    .bind(to)
    .fetch_one(&mut **tx)
    .await?;

    let rates: Vec<(Uuid, String, i64, NaiveDate)> =
        sqlx::query_as("SELECT user_id, kind, amount, effective_from FROM pay_rates WHERE effective_from <= $1")
            .bind(to)
            .fetch_all(&mut **tx)
            .await?;
    let allowances: Vec<(Uuid, Uuid, String, bool, i64, NaiveDate)> = sqlx::query_as(
        "SELECT a.user_id, t.id, t.name, t.basis = 'per_workday', a.amount, a.effective_from \
         FROM employee_allowances a JOIN allowance_types t ON t.id = a.allowance_type_id \
         WHERE a.effective_from <= $1 ORDER BY t.sort_order, lower(t.name), t.id, a.effective_from",
    )
    .bind(to)
    .fetch_all(&mut **tx)
    .await?;
    let adjustments: Vec<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT user_id, amount, reason FROM pay_adjustments WHERE month = $1 AND voided_at IS NULL \
         ORDER BY created_at, id",
    )
    .bind(from)
    .fetch_all(&mut **tx)
    .await?;
    let advances: Vec<(Uuid, NaiveDate, i64)> = sqlx::query_as(
        "SELECT user_id, advanced_on, amount FROM salary_advances WHERE advanced_on BETWEEN $1 AND $2 \
           AND voided_at IS NULL ORDER BY advanced_on, created_at, id",
    )
    .bind(from)
    .bind(to)
    .fetch_all(&mut **tx)
    .await?;
    // Nợ ứng chỉ có khi tháng trước đang chốt (Q25).
    let debts: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT p.user_id, p.carried_debt FROM payslips p JOIN payroll_runs r ON r.id = p.run_id \
         WHERE r.month = ($1::date - interval '1 month')::date AND r.status = 'locked' AND p.carried_debt > 0",
    )
    .bind(from)
    .fetch_all(&mut **tx)
    .await?;
    let shops: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, name FROM shops")
        .fetch_all(&mut **tx)
        .await?;

    let mut inputs: HashMap<Uuid, Input> = HashMap::new();
    for p in &punches {
        inputs.entry(p.user_id).or_default().punches.push(Punch {
            date: p.date,
            shop_id: p.shop_id,
            worked: p.worked,
            overtime: p.overtime,
            late: p.late,
            early: p.early,
        });
    }
    for s in shifts {
        inputs.entry(s.user_id).or_default().shifts.push(Shift {
            date: s.date,
            minutes: s.minutes,
            morning: s.morning,
            leave_id: s.leave_id,
            attended: s.attended,
            absent: s.absent,
        });
    }
    for l in leaves {
        inputs.entry(l.user_id).or_default().leaves.push(Leave {
            id: l.id,
            kind: l.kind,
            start: l.start_date,
            end: l.end_date,
            half: l.half.map(|h| h == "am"),
            annual_days: l.annual_days,
        });
    }
    for (user_id, kind, amount, from) in rates {
        let kind = if kind == PayKind::Hourly.as_str() {
            PayKind::Hourly
        } else {
            PayKind::Monthly
        };
        inputs
            .entry(user_id)
            .or_default()
            .rates
            .push(Rate { from, kind, amount });
    }
    for (user_id, type_id, name, per_workday, amount, from) in allowances {
        inputs.entry(user_id).or_default().allowances.push(Allowance {
            type_id,
            name,
            per_workday,
            amount,
            from,
        });
    }
    for (user_id, amount, reason) in adjustments {
        let item = Adjustment { amount, reason };
        inputs.entry(user_id).or_default().adjustments.push(item);
    }
    for (user_id, on, amount) in advances {
        inputs.entry(user_id).or_default().advances.push(Advance { on, amount });
    }
    for (user_id, debt) in debts {
        inputs.entry(user_id).or_default().previous_debt = debt;
    }

    let people = people
        .into_iter()
        .map(|p| {
            let mut input = inputs.remove(&p.id).unwrap_or_default();
            input.hired_on = p.hired_on;
            input.left_on = p.left_on;
            input.disabled = p.disabled_on.is_some_and(|d| d <= to);
            Person {
                id: p.id,
                name: p.display_name,
                role: p.role,
                gone_this_month: [p.left_on, p.disabled_on]
                    .iter()
                    .flatten()
                    .any(|d| from <= *d && *d <= to),
                slip: payroll::compute(month, &settings, &input),
                input,
            }
        })
        .collect();
    Ok(Draft {
        people,
        punches,
        shops: shops.into_iter().collect(),
    })
}

// ----------------------------------------------------------------------
// Dạng trả về.

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineDto {
    kind: String,
    label: String,
    shop_id: Option<Uuid>,
    shop_name: Option<String>,
    quantity: Option<f64>,
    unit: Option<String>,
    rate: Option<i64>,
    amount: i64,
}

/// Phần chung của phiếu nháp và phiếu đã chốt.
#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SlipDto {
    #[serde(skip)]
    id: Uuid,
    /// `YYYY-MM`.
    month: String,
    user_id: Uuid,
    user_name: String,
    role: String,
    pay_kind: Option<String>,
    no_rate: bool,
    worked_minutes: i64,
    overtime_minutes: i64,
    gross: i64,
    deductions: i64,
    advances: i64,
    carried_debt: i64,
    net: i64,
    paid_at: Option<DateTime<Utc>>,
    paid_method: Option<String>,
    paid_by_name: Option<String>,
}

#[derive(Serialize)]
pub struct SlipDetailDto {
    #[serde(flatten)]
    slip: SlipDto,
    lines: Vec<LineDto>,
}

const SELECT_SLIP: &str = "SELECT p.id, to_char(r.month, 'YYYY-MM') AS month, p.user_id, u.display_name AS user_name, \
       u.role, p.pay_kind, p.no_rate, p.worked_minutes, p.overtime_minutes, p.gross, p.deductions, p.advances, \
       p.carried_debt, p.net, p.paid_at, p.paid_method, b.display_name AS paid_by_name \
     FROM payslips p JOIN payroll_runs r ON r.id = p.run_id AND r.status = 'locked' JOIN users u ON u.id = p.user_id \
     LEFT JOIN users b ON b.id = p.paid_by";

/// Gắn các dòng vào phiếu đã chốt.
async fn with_lines(tx: &mut Tx, slips: Vec<SlipDto>) -> AppResult<Vec<SlipDetailDto>> {
    #[derive(FromRow)]
    struct Row {
        payslip_id: Uuid,
        kind: String,
        label: String,
        shop_id: Option<Uuid>,
        shop_name: Option<String>,
        quantity: Option<f64>,
        unit: Option<String>,
        rate: Option<i64>,
        amount: i64,
    }
    let ids: Vec<Uuid> = slips.iter().map(|s| s.id).collect();
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT l.payslip_id, l.kind, l.label, l.shop_id, s.name AS shop_name, l.quantity::float8 AS quantity, l.unit, \
           l.rate, l.amount FROM payslip_lines l LEFT JOIN shops s ON s.id = l.shop_id \
         WHERE l.payslip_id = ANY($1) ORDER BY l.payslip_id, l.sort_order",
    )
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await?;
    let mut lines: HashMap<Uuid, Vec<LineDto>> = HashMap::new();
    for r in rows {
        lines.entry(r.payslip_id).or_default().push(LineDto {
            kind: r.kind,
            label: r.label,
            shop_id: r.shop_id,
            shop_name: r.shop_name,
            quantity: r.quantity,
            unit: r.unit,
            rate: r.rate,
            amount: r.amount,
        });
    }
    Ok(slips
        .into_iter()
        .map(|slip| SlipDetailDto {
            lines: lines.remove(&slip.id).unwrap_or_default(),
            slip,
        })
        .collect())
}

fn draft_slip(month: payroll::Month, p: Person, shops: &HashMap<Uuid, String>) -> SlipDetailDto {
    let s = p.slip;
    SlipDetailDto {
        lines: s
            .lines
            .into_iter()
            .map(|l| LineDto {
                kind: l.kind.to_owned(),
                label: l.label,
                shop_id: l.shop_id,
                shop_name: l.shop_id.and_then(|id| shops.get(&id).cloned()),
                quantity: l.quantity,
                unit: l.unit.map(str::to_owned),
                rate: l.rate,
                amount: l.amount,
            })
            .collect(),
        slip: SlipDto {
            id: Uuid::nil(),
            month: month.0.format("%Y-%m").to_string(),
            user_id: p.id,
            user_name: p.name,
            role: p.role,
            pay_kind: s.pay_kind.map(|k| k.as_str().to_owned()),
            no_rate: s.no_rate,
            worked_minutes: s.worked_minutes,
            overtime_minutes: s.overtime_minutes,
            gross: s.gross,
            deductions: s.deductions,
            advances: s.advances,
            carried_debt: s.carried_debt,
            net: s.net,
            paid_at: None,
            paid_method: None,
            paid_by_name: None,
        },
    }
}

#[derive(FromRow)]
struct RunRow {
    id: Uuid,
    status: String,
    locked_at: DateTime<Utc>,
    locked_by_name: String,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by_name: Option<String>,
    reopen_reason: Option<String>,
}

async fn fetch_run(tx: &mut Tx, month: NaiveDate) -> AppResult<Option<RunRow>> {
    Ok(sqlx::query_as(
        "SELECT r.id, r.status, r.locked_at, l.display_name AS locked_by_name, r.reopened_at, \
           o.display_name AS reopened_by_name, r.reopen_reason \
         FROM payroll_runs r JOIN users l ON l.id = r.locked_by LEFT JOIN users o ON o.id = r.reopened_by \
         WHERE r.month = $1",
    )
    .bind(month)
    .fetch_optional(&mut **tx)
    .await?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayrollDto {
    /// `YYYY-MM`.
    month: String,
    from: NaiveDate,
    to: NaiveDate,
    /// `draft` (tính lại mỗi lần đọc) | `locked` (ảnh chụp lúc chốt).
    status: &'static str,
    /// Lần chốt đang có hiệu lực; `null` khi nháp.
    locked_at: Option<DateTime<Utc>>,
    locked_by_name: Option<String>,
    /// Lần mở lại gần nhất, giữ nguyên khi chốt lại.
    reopened_at: Option<DateTime<Utc>>,
    reopened_by_name: Option<String>,
    reopen_reason: Option<String>,
    /// Tháng đã kết thúc theo ngày kinh doanh: mới chốt được.
    month_ended: bool,
    /// Tháng sau đang chốt: không chốt / mở lại được tháng này.
    next_month_locked: bool,
    /// Theo tên.
    payslips: Vec<SlipDetailDto>,
}

async fn month_ended(tx: &mut Tx, month: payroll::Month) -> AppResult<bool> {
    Ok(sqlx::query_scalar("SELECT business_date(now()) > $1")
        .bind(month.1)
        .fetch_one(&mut **tx)
        .await?)
}

async fn fetch_payroll(tx: &mut Tx, month: payroll::Month) -> AppResult<PayrollDto> {
    let run = fetch_run(tx, month.0).await?;
    let locked = run.as_ref().filter(|r| r.status == "locked");
    let payslips = if let Some(run) = locked {
        let slips = sqlx::query_as(AssertSqlSafe(format!(
            "{SELECT_SLIP} WHERE p.run_id = $1 ORDER BY u.display_name, u.id"
        )))
        .bind(run.id)
        .fetch_all(&mut **tx)
        .await?;
        with_lines(tx, slips).await?
    } else {
        let Draft { people, shops, .. } = load_draft(tx, month).await?;
        people
            .into_iter()
            .filter(|p| p.has_payslip(month))
            .map(|p| draft_slip(month, p, &shops))
            .collect()
    };
    Ok(PayrollDto {
        month: month.0.format("%Y-%m").to_string(),
        from: month.0,
        to: month.1,
        status: if locked.is_some() { "locked" } else { "draft" },
        locked_at: locked.map(|r| r.locked_at),
        locked_by_name: locked.map(|r| r.locked_by_name.clone()),
        reopened_at: run.as_ref().and_then(|r| r.reopened_at),
        reopened_by_name: run.as_ref().and_then(|r| r.reopened_by_name.clone()),
        reopen_reason: run.as_ref().and_then(|r| r.reopen_reason.clone()),
        month_ended: month_ended(tx, month).await?,
        next_month_locked: is_month_locked(tx, next_month(month)).await?,
        payslips,
    })
}

pub async fn get(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(month): Path<String>,
) -> AppResult<Json<PayrollDto>> {
    current.require_owner()?;
    let month = month_range(&month).map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    hold(&mut tx).await?;
    let out = fetch_payroll(&mut tx, month).await?;
    tx.commit().await?;
    Ok(Json(out))
}

// ----------------------------------------------------------------------
// Vấn đề trước khi chốt (Q26): chỉ cảnh báo, không chặn.

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IssueDto {
    /// `open_attendance` | `unapproved_attendance` | `pending_leave` | `no_rate` | `carried_debt` | `missing_left_on` |
    /// `payslip_skipped` | `previous_month_open`.
    kind: &'static str,
    /// `null` chỉ với `previous_month_open`.
    user_id: Option<Uuid>,
    user_name: Option<String>,
    shop_id: Option<Uuid>,
    shop_name: Option<String>,
    /// Ngày công / ngày bắt đầu đơn nghỉ.
    date: Option<NaiveDate>,
    /// Nợ ứng chuyển tháng sau / số tiền không được trả.
    amount: Option<i64>,
}

#[derive(Serialize)]
pub struct IssuesDto {
    month: String,
    /// Tháng đã chốt: luôn rỗng.
    issues: Vec<IssueDto>,
}

async fn find_issues(tx: &mut Tx, month: payroll::Month) -> AppResult<Vec<IssueDto>> {
    let Draft { people, punches, shops } = load_draft(tx, month).await?;
    let mut out = Vec::new();
    // Tháng trước chưa chốt mà có số liệu lương, hoặc có kỳ đã chốt trước đó: nợ ứng (nếu có) không được trừ, và chốt
    // tháng này rồi thì không chốt được tháng trước nữa.
    let previous_open: bool = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT NOT EXISTS (SELECT 1 FROM payroll_runs WHERE month = p.month AND status = 'locked') AND ( \
             EXISTS (SELECT 1 FROM payroll_runs WHERE month < p.month AND status = 'locked') \
             OR EXISTS (SELECT 1 FROM salary_advances WHERE advanced_on >= p.month AND advanced_on < $1 \
                  AND voided_at IS NULL) \
             OR EXISTS (SELECT 1 FROM pay_adjustments WHERE month = p.month AND voided_at IS NULL) \
             OR EXISTS (SELECT 1 FROM attendances a JOIN tenants t ON t.id = a.tenant_id \
                  LEFT JOIN shifts s ON s.id = a.shift_id \
                  WHERE a.voided_at IS NULL AND {ATTENDANCE_WORK_DATE} >= p.month AND {ATTENDANCE_WORK_DATE} < $1)) \
         FROM (SELECT ($1::date - interval '1 month')::date AS month) p"
    )))
    .bind(month.0)
    .fetch_one(&mut **tx)
    .await?;
    if previous_open {
        out.push(IssueDto {
            kind: "previous_month_open",
            ..IssueDto::default()
        });
    }

    let names: HashMap<Uuid, &str> = people.iter().map(|p| (p.id, p.name.as_str())).collect();
    for p in &punches {
        for (kind, found) in [
            ("open_attendance", p.open),
            ("unapproved_attendance", p.unapproved && !p.open),
        ] {
            if found {
                out.push(IssueDto {
                    kind,
                    user_id: Some(p.user_id),
                    user_name: names.get(&p.user_id).map(|n| (*n).to_owned()),
                    shop_id: Some(p.shop_id),
                    shop_name: shops.get(&p.shop_id).cloned(),
                    date: Some(p.date),
                    amount: None,
                });
            }
        }
    }
    let pending: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT user_id, start_date FROM leave_requests WHERE status = 'pending' AND start_date <= $2 AND end_date >= $1 \
         ORDER BY start_date, id",
    )
    .bind(month.0)
    .bind(month.1)
    .fetch_all(&mut **tx)
    .await?;
    for (user_id, date) in pending {
        out.push(IssueDto {
            kind: "pending_leave",
            user_id: Some(user_id),
            user_name: names.get(&user_id).map(|n| (*n).to_owned()),
            date: Some(date),
            ..IssueDto::default()
        });
    }
    for p in &people {
        let mut push = |kind, amount| {
            out.push(IssueDto {
                kind,
                user_id: Some(p.id),
                user_name: Some(p.name.clone()),
                amount,
                ..IssueDto::default()
            });
        };
        if p.has_payslip(month) {
            if p.slip.no_rate {
                push("no_rate", None);
            }
            if p.slip.carried_debt > 0 {
                push("carried_debt", Some(p.slip.carried_debt));
            }
            // Bị khoá mà chưa ghi ngày nghỉ việc: lương tháng / phụ cấp tháng đang tính tới hết tháng.
            if p.input.disabled && p.input.left_on.is_none() {
                push("missing_left_on", None);
            }
        } else if p.slip.gross > 0 && p.gone_this_month {
            // Nghỉ việc / bị khoá trong tháng, có lương tháng nhưng không có công nào: không có phiếu (Q18).
            push("payslip_skipped", Some(p.slip.gross));
        }
    }
    Ok(out)
}

pub async fn issues(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(month): Path<String>,
) -> AppResult<Json<IssuesDto>> {
    current.require_owner()?;
    let month = month_range(&month).map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let issues = if is_month_locked(&mut tx, month.0).await? {
        Vec::new()
    } else {
        find_issues(&mut tx, month).await?
    };
    tx.commit().await?;
    Ok(Json(IssuesDto {
        month: month.0.format("%Y-%m").to_string(),
        issues,
    }))
}

// ----------------------------------------------------------------------
// Chốt / mở lại.

/// Tháng sau đang chốt → 409: phiếu tháng sau đã dùng nợ ứng của tháng này (mục 8.4). Gọi sau `hold_exclusive`.
async fn ensure_next_month_open(tx: &mut Tx, month: payroll::Month) -> AppResult<()> {
    let next = next_month(month);
    if is_month_locked(tx, next).await? {
        return Err(AppError::PayrollLocked(next));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct LockInput {
    confirm: Option<bool>,
}

/// Các cột mảng để ghi hàng loạt (`UNNEST`).
async fn insert_slips(tx: &mut Tx, tenant_id: Uuid, run_id: Uuid, people: &[Person]) -> AppResult<()> {
    let ids: Vec<Uuid> = people.iter().map(|_| Uuid::new_v4()).collect();
    let column = |f: fn(&Person) -> i64| -> Vec<i64> { people.iter().map(f).collect() };
    sqlx::query(
        "INSERT INTO payslips (id, tenant_id, run_id, user_id, pay_kind, no_rate, worked_minutes, overtime_minutes, \
           gross, deductions, advances, carried_debt, net) \
         SELECT x.id, $1, $2, x.user_id, x.pay_kind, x.no_rate, x.worked, x.overtime, x.gross, x.deductions, \
           x.advances, x.debt, x.net \
         FROM UNNEST($3::uuid[], $4::uuid[], $5::text[], $6::bool[], $7::int8[], $8::int8[], $9::int8[], $10::int8[], \
           $11::int8[], $12::int8[], $13::int8[]) \
           AS x (id, user_id, pay_kind, no_rate, worked, overtime, gross, deductions, advances, debt, net)",
    )
    .bind(tenant_id)
    .bind(run_id)
    .bind(&ids)
    .bind(people.iter().map(|p| p.id).collect::<Vec<Uuid>>())
    .bind(
        people
            .iter()
            .map(|p| p.slip.pay_kind.map(PayKind::as_str))
            .collect::<Vec<Option<&str>>>(),
    )
    .bind(people.iter().map(|p| p.slip.no_rate).collect::<Vec<bool>>())
    .bind(column(|p| p.slip.worked_minutes))
    .bind(column(|p| p.slip.overtime_minutes))
    .bind(column(|p| p.slip.gross))
    .bind(column(|p| p.slip.deductions))
    .bind(column(|p| p.slip.advances))
    .bind(column(|p| p.slip.carried_debt))
    .bind(column(|p| p.slip.net))
    .execute(&mut **tx)
    .await?;

    let lines: Vec<(Uuid, i32, &payroll::Line)> = ids
        .iter()
        .zip(people)
        .flat_map(|(id, p)| (0..).zip(&p.slip.lines).map(|(order, line)| (*id, order, line)))
        .collect();
    sqlx::query(
        "INSERT INTO payslip_lines (id, tenant_id, payslip_id, sort_order, kind, label, shop_id, quantity, unit, rate, \
           amount) \
         SELECT x.id, $1, x.payslip_id, x.sort_order, x.kind, x.label, x.shop_id, x.quantity::numeric, x.unit, x.rate, \
           x.amount \
         FROM UNNEST($2::uuid[], $3::uuid[], $4::int4[], $5::text[], $6::text[], $7::uuid[], $8::float8[], $9::text[], \
           $10::int8[], $11::int8[]) \
           AS x (id, payslip_id, sort_order, kind, label, shop_id, quantity, unit, rate, amount)",
    )
    .bind(tenant_id)
    .bind(lines.iter().map(|_| Uuid::new_v4()).collect::<Vec<Uuid>>())
    .bind(lines.iter().map(|l| l.0).collect::<Vec<Uuid>>())
    .bind(lines.iter().map(|l| l.1).collect::<Vec<i32>>())
    .bind(lines.iter().map(|l| l.2.kind).collect::<Vec<&str>>())
    .bind(lines.iter().map(|l| l.2.label.as_str()).collect::<Vec<&str>>())
    .bind(lines.iter().map(|l| l.2.shop_id).collect::<Vec<Option<Uuid>>>())
    .bind(lines.iter().map(|l| l.2.quantity).collect::<Vec<Option<f64>>>())
    .bind(lines.iter().map(|l| l.2.unit).collect::<Vec<Option<&str>>>())
    .bind(lines.iter().map(|l| l.2.rate).collect::<Vec<Option<i64>>>())
    .bind(lines.iter().map(|l| l.2.amount).collect::<Vec<i64>>())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Chốt: tính lại từ dữ liệu hiện tại rồi lưu ảnh chụp. Các vấn đề ở `/issues` không chặn.
pub async fn lock(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(month): Path<String>,
    Json(body): Json<LockInput>,
) -> AppResult<Json<PayrollDto>> {
    current.require_owner()?;
    let month = month_range(&month).map_err(bad)?;
    if body.confirm != Some(true) {
        return Err(bad("Cần xác nhận chốt lương (confirm)."));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    hold_exclusive(&mut tx).await?;
    if !month_ended(&mut tx, month).await? {
        return Err(AppError::MonthNotEnded(month.0));
    }
    if is_month_locked(&mut tx, month.0).await? {
        return Err(AppError::PayrollLocked(month.0));
    }
    ensure_next_month_open(&mut tx, month).await?;

    let mut people = load_draft(&mut tx, month).await?.people;
    people.retain(|p| p.has_payslip(month));
    let run_id: Uuid = sqlx::query_scalar(
        "INSERT INTO payroll_runs (id, tenant_id, month, status, locked_at, locked_by) \
         VALUES ($1, $2, $3, 'locked', now(), $4) \
         ON CONFLICT (tenant_id, month) DO UPDATE SET status = 'locked', locked_at = now(), \
           locked_by = EXCLUDED.locked_by, updated_at = now() RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(current.tenant_id)
    .bind(month.0)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    insert_slips(&mut tx, current.tenant_id, run_id, &people).await?;

    let sum = |f: fn(&Payslip) -> i64| people.iter().map(|p| f(&p.slip)).sum::<i64>();
    let changes = json!({
        "payslipCount": { "to": people.len() },
        "gross": { "to": sum(|s| s.gross) },
        "deductions": { "to": sum(|s| s.deductions) },
        "advances": { "to": sum(|s| s.advances) },
        "carriedDebt": { "to": sum(|s| s.carried_debt) },
        "net": { "to": sum(|s| s.net) },
    });
    let entry = Entry::user(&current, "payroll.lock", "payroll_run", run_id, month_name(month.0)).changes(changes);
    audit::record(&mut tx, &entry).await?;
    let out = fetch_payroll(&mut tx, month).await?;
    tx.commit().await?;
    Ok(Json(out))
}

fn required_reason(value: Option<&str>) -> AppResult<String> {
    let reason = validate::optional(value).ok_or(AppError::ReasonRequired)?;
    validate::normalize_text(reason, 200, "Cần nhập lý do.", "Lý do tối đa 200 ký tự.").map_err(bad)
}

#[derive(Deserialize)]
pub struct ReasonInput {
    reason: Option<String>,
}

/// Mở lại: xoá ảnh chụp, tháng về nháp. Không được khi tháng sau đang chốt hoặc đã có người được trả (Q11).
pub async fn reopen(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(month): Path<String>,
    Json(body): Json<ReasonInput>,
) -> AppResult<Json<PayrollDto>> {
    current.require_owner()?;
    let month = month_range(&month).map_err(bad)?;
    let reason = required_reason(body.reason.as_deref())?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    hold_exclusive(&mut tx).await?;
    let run_id = locked_run(&mut tx, month.0).await?;
    ensure_next_month_open(&mut tx, month).await?;
    let (count, net, paid): (i64, i64, i64) =
        sqlx::query_as("SELECT count(*), COALESCE(sum(net), 0)::int8, count(paid_at) FROM payslips WHERE run_id = $1")
            .bind(run_id)
            .fetch_one(&mut *tx)
            .await?;
    if paid > 0 {
        return Err(AppError::AlreadyPaid(format!(
            "Đã trả lương cho {paid} người. Bỏ đánh dấu đã trả trước khi mở lại."
        )));
    }
    sqlx::query("DELETE FROM payslips WHERE run_id = $1")
        .bind(run_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE payroll_runs SET status = 'reopened', reopened_at = now(), reopened_by = $2, reopen_reason = $3, \
           updated_at = now() WHERE id = $1",
    )
    .bind(run_id)
    .bind(current.id)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    let changes = json!({
        "reason": { "to": reason },
        "payslipCount": { "from": count },
        "net": { "from": net },
    });
    let entry = Entry::user(&current, "payroll.reopen", "payroll_run", run_id, month_name(month.0)).changes(changes);
    audit::record(&mut tx, &entry).await?;
    let out = fetch_payroll(&mut tx, month).await?;
    tx.commit().await?;
    Ok(Json(out))
}

/// Kỳ đang chốt của tháng; chưa chốt → 409. Gọi sau khi khoá dòng `tenants`.
async fn locked_run(tx: &mut Tx, month: NaiveDate) -> AppResult<Uuid> {
    sqlx::query_scalar("SELECT id FROM payroll_runs WHERE month = $1 AND status = 'locked'")
        .bind(month)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(AppError::PayrollNotLocked(month))
}

// ----------------------------------------------------------------------
// Đã trả.

/// `paidAt` (ISO 8601) bỏ trống = bây giờ.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaidInput {
    method: String,
    paid_at: Option<String>,
}

async fn fetch_slip(tx: &mut Tx, month: NaiveDate, user_id: Uuid) -> AppResult<SlipDetailDto> {
    let slip: Option<SlipDto> = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_SLIP} WHERE r.month = $1 AND p.user_id = $2"
    )))
    .bind(month)
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    let slip = slip.ok_or_else(|| AppError::NotFound("Không tìm thấy phiếu lương.".to_owned()))?;
    let mut found = with_lines(tx, vec![slip]).await?;
    found
        .pop()
        .ok_or_else(|| AppError::NotFound("Không tìm thấy phiếu lương.".to_owned()))
}

async fn record_paid(
    tx: &mut Tx,
    current: &CurrentUser,
    action: &'static str,
    (before, after): (&SlipDto, &SlipDto),
    extra: (&str, serde_json::Value),
) -> AppResult<()> {
    let mut changes = audit::diff(
        Some(&audit::json_of(before)),
        Some(&audit::json_of(after)),
        &["paidByName"],
    );
    changes[extra.0] = extra.1;
    let label = format!("{} · {}/{}", after.user_name, &after.month[5..], &after.month[..4]);
    let entry = Entry::user(current, action, "payslip", after.id, label).changes(changes);
    Ok(audit::record(tx, &entry).await?)
}

/// Khoá chia sẻ dòng `tenants` trước: mở lại đang chạy thì chờ, xong thì tháng không còn chốt → 409.
pub async fn mark_paid(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((month, user_id)): Path<(String, Uuid)>,
    Json(body): Json<PaidInput>,
) -> AppResult<Json<SlipDetailDto>> {
    current.require_owner()?;
    let month = month_range(&month).map_err(bad)?;
    if !matches!(body.method.as_str(), "cash" | "transfer") {
        return Err(bad("Cách trả là cash (tiền mặt) hoặc transfer (chuyển khoản)."));
    }
    let paid_at = body
        .paid_at
        .map(|v| DateTime::parse_from_rfc3339(v.trim()).map(|t| t.with_timezone(&Utc)))
        .transpose()
        .map_err(|_| bad("Ngày trả phải có dạng ISO 8601 (vd. 2027-01-04T01:00:00Z)."))?;
    let now = Utc::now();
    // Dư 5 phút cho máy khách lệch giờ.
    if paid_at.is_some_and(|at| at > now + chrono::Duration::minutes(5)) {
        return Err(bad("Ngày trả không được ở tương lai."));
    }
    let paid_at = paid_at.unwrap_or(now);
    if paid_at.date_naive() < month.0 {
        return Err(bad("Ngày trả không được trước tháng lương."));
    }
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    hold(&mut tx).await?;
    locked_run(&mut tx, month.0).await?;
    let before = fetch_slip(&mut tx, month.0, user_id).await?;
    let updated = sqlx::query(
        "UPDATE payslips SET paid_at = $2, paid_method = $3, paid_by = $4, updated_at = now() \
         WHERE id = $1 AND paid_at IS NULL",
    )
    .bind(before.slip.id)
    .bind(paid_at)
    .bind(&body.method)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::AlreadyPaid("Phiếu này đã đánh dấu đã trả.".to_owned()));
    }
    let after = fetch_slip(&mut tx, month.0, user_id).await?;
    let net = ("net", json!({ "to": after.slip.net }));
    record_paid(&mut tx, &current, "payroll.pay", (&before.slip, &after.slip), net).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Bỏ đánh dấu đã trả (bấm nhầm): bắt buộc lý do.
pub async fn unmark_paid(
    current: CurrentUser,
    State(state): State<AppState>,
    Path((month, user_id)): Path<(String, Uuid)>,
    Json(body): Json<ReasonInput>,
) -> AppResult<Json<SlipDetailDto>> {
    current.require_owner()?;
    let month = month_range(&month).map_err(bad)?;
    let reason = required_reason(body.reason.as_deref())?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    hold(&mut tx).await?;
    locked_run(&mut tx, month.0).await?;
    let before = fetch_slip(&mut tx, month.0, user_id).await?;
    let updated = sqlx::query(
        "UPDATE payslips SET paid_at = NULL, paid_method = NULL, paid_by = NULL, updated_at = now() \
         WHERE id = $1 AND paid_at IS NOT NULL",
    )
    .bind(before.slip.id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(AppError::Conflict("Phiếu này chưa đánh dấu đã trả.".to_owned()));
    }
    let after = fetch_slip(&mut tx, month.0, user_id).await?;
    let reason = ("reason", json!({ "to": reason }));
    record_paid(&mut tx, &current, "payroll.unpay", (&before.slip, &after.slip), reason).await?;
    tx.commit().await?;
    Ok(Json(after))
}

// ----------------------------------------------------------------------
// Của tôi (mọi vai trò).

/// Phiếu các tháng đang chốt, mới nhất trước, không kèm dòng.
pub async fn my_payslips(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<SlipDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let slips = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT_SLIP} WHERE p.user_id = $1 ORDER BY r.month DESC"
    )))
    .bind(current.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(slips))
}

/// Tháng chưa chốt / không có phiếu: 404.
pub async fn my_payslip(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(month): Path<String>,
) -> AppResult<Json<SlipDetailDto>> {
    let month = month_range(&month).map_err(bad)?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let slip = fetch_slip(&mut tx, month.0, current.id).await?;
    tx.commit().await?;
    Ok(Json(slip))
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MyAdvanceDto {
    id: Uuid,
    advanced_on: NaiveDate,
    amount: i64,
    note: Option<String>,
    voided_at: Option<DateTime<Utc>>,
    void_reason: Option<String>,
}

/// Khoản ứng của tôi, kể cả tháng chưa chốt (Q13) và khoản đã huỷ; mới nhất trước, tối đa 500.
pub async fn my_advances(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<MyAdvanceDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = sqlx::query_as(
        "SELECT id, advanced_on, amount, note, voided_at, void_reason FROM salary_advances WHERE user_id = $1 \
         ORDER BY advanced_on DESC, created_at DESC, id LIMIT 500",
    )
    .bind(current.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}
