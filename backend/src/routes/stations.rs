//! Trạm chế biến (docs/plans/orders.md Q15): GET /api/stations (mọi người), POST /api/stations,
//! PUT /api/stations/{id} (Chủ quán). Món được báo tới trạm của danh mục. Không xoá: ngừng bằng `active = false`.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{unique_as, AppError, AppResult};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

/// Trạm tạo sẵn cho mọi cửa hàng, theo thứ tự hiển thị.
pub const DEFAULT_STATIONS: [&str; 2] = ["Bếp", "Bar"];

const NAME_TAKEN: &str = "Đã có trạm cùng tên.";

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StationDto {
    pub id: Uuid,
    pub name: String,
    pub sort_order: i32,
    pub active: bool,
}

const SELECT_STATION: &str = "SELECT id, name, sort_order, active FROM stations";

async fn fetch_one(tx: &mut Tx, id: Uuid) -> AppResult<StationDto> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT_STATION} WHERE id = $1")))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Không tìm thấy trạm.".to_owned()))
}

/// Tạo các trạm mặc định cho cửa hàng mới (trong transaction đã đặt tenant).
pub async fn insert_default_stations(tx: &mut Tx, tenant_id: Uuid) -> AppResult<()> {
    for (i, name) in DEFAULT_STATIONS.iter().enumerate() {
        sqlx::query("INSERT INTO stations (id, tenant_id, name, sort_order) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::new_v4())
            .bind(tenant_id)
            .bind(name)
            .bind(i as i32)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn list(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<Vec<StationDto>>> {
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let items = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_STATION} ORDER BY sort_order, lower(name)"
    )))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StationInput {
    name: String,
    active: Option<bool>,
}

fn normalize_station_name(name: &str) -> Result<String, &'static str> {
    validate::normalize_text(name, 50, "Tên không được để trống.", "Tên tối đa 50 ký tự.")
}

pub async fn create(
    current: CurrentUser,
    State(state): State<AppState>,
    Json(body): Json<StationInput>,
) -> AppResult<Json<StationDto>> {
    current.require_owner()?;
    let name = normalize_station_name(&body.name).map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO stations (id, tenant_id, name, sort_order, active) \
         VALUES ($1, $2, $3, (SELECT COALESCE(MAX(sort_order) + 1, 0) FROM stations), $4)",
    )
    .bind(id)
    .bind(current.tenant_id)
    .bind(&name)
    .bind(body.active.unwrap_or(true))
    .execute(&mut *tx)
    .await
    .map_err(unique_as(NAME_TAKEN))?;
    let station = fetch_one(&mut tx, id).await?;
    let entry = Entry::user(&current, "station.create", "station", id, &station.name).changes(audit::diff(
        None,
        Some(&audit::json_of(&station)),
        &["sortOrder"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(station))
}

pub async fn update(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<StationInput>,
) -> AppResult<Json<StationDto>> {
    current.require_owner()?;
    let name = normalize_station_name(&body.name).map_err(bad)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let before = fetch_one(&mut tx, id).await?;
    // Ngừng trạm khi còn danh mục đang dùng trỏ tới: món của danh mục đó sẽ không tới màn Bếp / Bar nào.
    if body.active == Some(false) && before.active {
        let in_use: i64 = sqlx::query_scalar("SELECT count(*) FROM menu_categories WHERE station_id = $1 AND active")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if in_use > 0 {
            return Err(bad(
                "Còn danh mục đang dùng trạm này: chuyển các danh mục sang trạm khác trước khi ngừng.",
            ));
        }
    }
    sqlx::query("UPDATE stations SET name = $2, active = COALESCE($3, active), updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&name)
        .bind(body.active)
        .execute(&mut *tx)
        .await
        .map_err(unique_as(NAME_TAKEN))?;
    let station = fetch_one(&mut tx, id).await?;
    let entry = Entry::user(&current, "station.update", "station", id, &station.name).changes(audit::diff(
        Some(&audit::json_of(&before)),
        Some(&audit::json_of(&station)),
        &["sortOrder"],
    ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(station))
}
