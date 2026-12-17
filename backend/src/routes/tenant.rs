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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TenantSettingsInput {
    /// Mốc đổi ngày làm việc (giờ địa phương, 0–12).
    day_start_hour: Option<i16>,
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

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_tenant(&mut tx, current.tenant_id).await?;
    sqlx::query("UPDATE tenants SET day_start_hour = COALESCE($2, day_start_hour), updated_at = now() WHERE id = $1")
        .bind(current.tenant_id)
        .bind(day_start_hour)
        .execute(&mut *tx)
        .await?;
    let tenant = fetch_tenant(&mut tx, current.tenant_id).await?;
    let entry = Entry::user(&current, "tenant.update_settings", "tenant", tenant.id, &tenant.code).changes(
        audit::diff(Some(&audit::json_of(&before)), Some(&audit::json_of(&tenant)), &[]),
    );
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(tenant))
}
