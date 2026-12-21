//! Công thức (docs/plans/inventory.md Q6, Q7, Q24): theo size của món và theo tuỳ chọn (cộng thêm, dùng chung mọi size).
//! Xem: Quản lý trở lên; sửa (PUT thay cả danh sách): Chủ quán, ghi `recipe.update` cũ → mới. Không lưu phiên bản.
use crate::audit::{self, Entry};
use crate::auth::CurrentUser;
use crate::db::{self, Tx};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::validate::{self, bad};
use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Serialize, FromRow, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RecipeLineDto {
    #[serde(skip)]
    pub target_id: Uuid,
    pub ingredient_id: Uuid,
    pub ingredient_name: String,
    pub base_unit: String,
    /// Đơn vị gốc của nguyên liệu.
    pub quantity: i64,
}

/// Một size hoặc một tuỳ chọn cùng công thức của nó.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeTargetDto {
    pub id: Uuid,
    pub name: String,
    pub active: bool,
    /// Có ít nhất một dòng công thức (Q7: món chưa có vẫn bán, chỉ không trừ kho).
    pub has_recipe: bool,
    pub lines: Vec<RecipeLineDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeItemDto {
    pub id: Uuid,
    pub category_id: Uuid,
    pub name: String,
    pub active: bool,
    pub variants: Vec<RecipeTargetDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeGroupDto {
    pub id: Uuid,
    pub name: String,
    pub active: bool,
    pub options: Vec<RecipeTargetDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipesDto {
    pub items: Vec<RecipeItemDto>,
    pub option_groups: Vec<RecipeGroupDto>,
}

const SELECT_LINE: &str = "SELECT COALESCE(r.variant_id, r.option_id) AS target_id, r.ingredient_id, \
    i.name AS ingredient_name, i.base_unit, r.quantity \
    FROM recipe_lines r JOIN ingredients i ON i.id = r.ingredient_id";

/// Dòng công thức theo đích (size hoặc tuỳ chọn).
async fn lines_by_target(tx: &mut Tx, target: Option<Uuid>) -> AppResult<HashMap<Uuid, Vec<RecipeLineDto>>> {
    let lines: Vec<RecipeLineDto> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_LINE} WHERE $1::uuid IS NULL OR r.variant_id = $1 OR r.option_id = $1 \
         ORDER BY r.sort_order, lower(i.name)"
    )))
    .bind(target)
    .fetch_all(&mut **tx)
    .await?;
    let mut map: HashMap<Uuid, Vec<RecipeLineDto>> = HashMap::new();
    for l in lines {
        map.entry(l.target_id).or_default().push(l);
    }
    Ok(map)
}

fn target(id: Uuid, name: String, active: bool, lines: &mut HashMap<Uuid, Vec<RecipeLineDto>>) -> RecipeTargetDto {
    let lines = lines.remove(&id).unwrap_or_default();
    RecipeTargetDto {
        id,
        name,
        active,
        has_recipe: !lines.is_empty(),
        lines,
    }
}

/// Toàn bộ món → size, nhóm → tuỳ chọn (kể cả mục đã ngừng, để còn thấy công thức cũ) cùng công thức.
pub async fn list(current: CurrentUser, State(state): State<AppState>) -> AppResult<Json<RecipesDto>> {
    current.require_manager()?;
    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let mut lines = lines_by_target(&mut tx, None).await?;
    let items: Vec<(Uuid, Uuid, String, bool)> =
        sqlx::query_as("SELECT id, category_id, name, active FROM menu_items ORDER BY sort_order, lower(name), id")
            .fetch_all(&mut *tx)
            .await?;
    let variants: Vec<(Uuid, Uuid, String, bool)> =
        sqlx::query_as("SELECT id, item_id, name, active FROM item_variants ORDER BY sort_order, created_at, id")
            .fetch_all(&mut *tx)
            .await?;
    let groups: Vec<(Uuid, String, bool)> =
        sqlx::query_as("SELECT id, name, active FROM option_groups ORDER BY sort_order, lower(name), id")
            .fetch_all(&mut *tx)
            .await?;
    let options: Vec<(Uuid, Uuid, String, bool)> =
        sqlx::query_as("SELECT id, group_id, name, active FROM options ORDER BY sort_order, created_at, id")
            .fetch_all(&mut *tx)
            .await?;
    tx.commit().await?;

    let mut variants_by_item: HashMap<Uuid, Vec<RecipeTargetDto>> = HashMap::new();
    for (id, item_id, name, active) in variants {
        let t = target(id, name, active, &mut lines);
        variants_by_item.entry(item_id).or_default().push(t);
    }
    let mut options_by_group: HashMap<Uuid, Vec<RecipeTargetDto>> = HashMap::new();
    for (id, group_id, name, active) in options {
        let t = target(id, name, active, &mut lines);
        options_by_group.entry(group_id).or_default().push(t);
    }
    Ok(Json(RecipesDto {
        items: items
            .into_iter()
            .map(|(id, category_id, name, active)| RecipeItemDto {
                id,
                category_id,
                name,
                active,
                variants: variants_by_item.remove(&id).unwrap_or_default(),
            })
            .collect(),
        option_groups: groups
            .into_iter()
            .map(|(id, name, active)| RecipeGroupDto {
                id,
                name,
                active,
                options: options_by_group.remove(&id).unwrap_or_default(),
            })
            .collect(),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeLineInput {
    ingredient_id: Uuid,
    quantity: i64,
}

/// Thay cả công thức; danh sách rỗng = bỏ công thức.
#[derive(Deserialize)]
pub struct RecipeInput {
    lines: Vec<RecipeLineInput>,
}

fn validate_lines(body: RecipeInput) -> AppResult<Vec<(Uuid, i64)>> {
    if body.lines.len() > 50 {
        return Err(bad("Một công thức tối đa 50 nguyên liệu."));
    }
    let mut seen = HashSet::new();
    body.lines
        .into_iter()
        .map(|l| {
            if !seen.insert(l.ingredient_id) {
                return Err(bad("Một nguyên liệu chỉ ghi một dòng trong công thức."));
            }
            Ok((
                l.ingredient_id,
                validate::check_recipe_quantity(l.quantity).map_err(bad)?,
            ))
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Target {
    Variant,
    Option,
}

impl Target {
    fn column(self) -> &'static str {
        match self {
            Target::Variant => "variant_id",
            Target::Option => "option_id",
        }
    }
}

/// Tên đích để ghi nhật ký / trả về: "Món / Size" hoặc "Nhóm / Tuỳ chọn". Khoá dòng đích (PUT song song lần lượt).
async fn lock_target(tx: &mut Tx, kind: Target, id: Uuid) -> AppResult<(String, String, bool)> {
    let (sql, missing) = match kind {
        Target::Variant => (
            "SELECT i.name, v.name, v.active FROM item_variants v JOIN menu_items i ON i.id = v.item_id \
             WHERE v.id = $1 FOR UPDATE OF v",
            "Không tìm thấy size.",
        ),
        Target::Option => (
            "SELECT g.name, o.name, o.active FROM options o JOIN option_groups g ON g.id = o.group_id \
             WHERE o.id = $1 FOR UPDATE OF o",
            "Không tìm thấy tuỳ chọn.",
        ),
    };
    sqlx::query_as(sql)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound(missing.to_owned()))
}

async fn put_recipe(
    current: CurrentUser,
    state: AppState,
    kind: Target,
    id: Uuid,
    body: RecipeInput,
) -> AppResult<Json<RecipeTargetDto>> {
    current.require_owner()?;
    let lines = validate_lines(body)?;

    let mut tx = db::tenant_tx(&state.pool, current.tenant_id).await?;
    let (parent, name, active) = lock_target(&mut tx, kind, id).await?;

    // Nguyên liệu phải thuộc cửa hàng (RLS) và đang dùng. FOR SHARE: không bị ngừng dùng song song (Q23).
    let ids: Vec<Uuid> = lines.iter().map(|l| l.0).collect();
    let found: Vec<(Uuid, bool)> =
        sqlx::query_as("SELECT id, active FROM ingredients WHERE id = ANY($1) ORDER BY id FOR SHARE")
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await?;
    if found.len() != ids.len() {
        return Err(bad("Có nguyên liệu không tồn tại."));
    }
    if found.iter().any(|(_, active)| !active) {
        return Err(bad("Có nguyên liệu đã ngừng dùng."));
    }

    let before = lines_by_target(&mut tx, Some(id))
        .await?
        .remove(&id)
        .unwrap_or_default();
    let column = kind.column();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DELETE FROM recipe_lines WHERE {column} = $1"
    )))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    for (order, (ingredient_id, quantity)) in lines.iter().enumerate() {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO recipe_lines (id, tenant_id, {column}, ingredient_id, quantity, sort_order) \
             VALUES ($1, $2, $3, $4, $5, $6)"
        )))
        .bind(Uuid::new_v4())
        .bind(current.tenant_id)
        .bind(id)
        .bind(ingredient_id)
        .bind(quantity)
        .bind(order as i32)
        .execute(&mut *tx)
        .await?;
    }
    let after = lines_by_target(&mut tx, Some(id))
        .await?
        .remove(&id)
        .unwrap_or_default();

    let target_type = match kind {
        Target::Variant => "item_variant",
        Target::Option => "option",
    };
    let entry =
        Entry::user(&current, "recipe.update", target_type, id, format!("{parent} / {name}")).changes(audit::diff(
            Some(&json!({ "lines": audit::json_of(&before) })),
            Some(&json!({ "lines": audit::json_of(&after) })),
            &[],
        ));
    audit::record(&mut tx, &entry).await?;
    tx.commit().await?;
    Ok(Json(RecipeTargetDto {
        id,
        name,
        active,
        has_recipe: !after.is_empty(),
        lines: after,
    }))
}

pub async fn put_variant_recipe(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<RecipeInput>,
) -> AppResult<Json<RecipeTargetDto>> {
    put_recipe(current, state, Target::Variant, id, body).await
}

pub async fn put_option_recipe(
    current: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<RecipeInput>,
) -> AppResult<Json<RecipeTargetDto>> {
    put_recipe(current, state, Target::Option, id, body).await
}
