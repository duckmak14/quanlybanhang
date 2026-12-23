//! Cài đặt của cửa hàng đang đăng nhập: PATCH /api/tenant (Chủ quán). Cửa hàng chỉ lấy từ phiên, không từ đường dẫn.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db;
use crate::error::AppResult;
use crate::routes::auth::{fetch_tenant, TenantDto};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::State;
use axum::Json;
use serde::Deserialize;

/// Trường thiếu: giữ nguyên.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TenantSettingsInput {
    /// Mốc đổi ngày làm việc (giờ địa phương, 0–12).
    day_start_hour: Option<i16>,
    /// Du di muộn / về sớm (0–60 phút).
    late_grace_minutes: Option<i16>,
    /// Chấm vào sớm tối đa (0–240 phút).
    early_checkin_minutes: Option<i16>,
    /// Phép năm mặc định (0–60 ngày, bước 0,5).
    default_leave_days: Option<f64>,
    /// Công chuẩn / tháng (1–31).
    standard_workdays: Option<i16>,
    /// Hệ số làm thêm (1–5, tối đa 2 chữ số thập phân).
    overtime_multiplier: Option<f64>,
    /// Phạt mỗi lần muộn / về sớm, mỗi ca vắng không phép (đồng); 0 = tắt.
    late_penalty_amount: Option<i64>,
    absence_penalty_amount: Option<i64>,
}

pub async fn update_settings(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<TenantSettingsInput>,
) -> AppResult<Json<TenantDto>> {
    current.require_owner()?;
    let day_start_hour = body
        .day_start_hour
        .map(validate::check_day_start_hour)
        .transpose()
        .map_err(bad)?;
    let late_grace = body
        .late_grace_minutes
        .map(validate::check_late_grace)
        .transpose()
        .map_err(bad)?;
    let early_checkin = body
        .early_checkin_minutes
        .map(validate::check_early_checkin)
        .transpose()
        .map_err(bad)?;
    let leave_days = body
        .default_leave_days
        .map(|d| validate::check_leave_days(d, 60.0))
        .transpose()
        .map_err(bad)?;
    let workdays = body
        .standard_workdays
        .map(validate::check_standard_workdays)
        .transpose()
        .map_err(bad)?;
    let multiplier = body
        .overtime_multiplier
        .map(validate::check_overtime_multiplier)
        .transpose()
        .map_err(bad)?;
    let late_penalty = body
        .late_penalty_amount
        .map(validate::check_penalty)
        .transpose()
        .map_err(bad)?;
    let absence_penalty = body
        .absence_penalty_amount
        .map(validate::check_penalty)
        .transpose()
        .map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_tenant(&mut tx, current.tenant_id, true).await?;
    sqlx::query(
        "UPDATE tenants SET day_start_hour = COALESCE($2, day_start_hour), \
           late_grace_minutes = COALESCE($3, late_grace_minutes), \
           early_checkin_minutes = COALESCE($4, early_checkin_minutes), \
           default_leave_days = COALESCE($5::float8::numeric, default_leave_days), \
           standard_workdays = COALESCE($6, standard_workdays), \
           overtime_multiplier = COALESCE($7::float8::numeric, overtime_multiplier), \
           late_penalty_amount = COALESCE($8, late_penalty_amount), \
           absence_penalty_amount = COALESCE($9, absence_penalty_amount), updated_at = now() \
         WHERE id = $1",
    )
    .bind(current.tenant_id)
    .bind(day_start_hour)
    .bind(late_grace)
    .bind(early_checkin)
    .bind(leave_days)
    .bind(workdays)
    .bind(multiplier)
    .bind(late_penalty)
    .bind(absence_penalty)
    .execute(&mut *tx)
    .await?;
    let tenant = fetch_tenant(&mut tx, current.tenant_id, true).await?;
    let entry = Entry::user(&current, "tenant.update_settings", "tenant", tenant.id, &tenant.code).changes(
        audit::diff(Some(&audit::json_of(&before)), Some(&audit::json_of(&tenant)), &[]),
    );
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(tenant))
}
