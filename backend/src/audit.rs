//! Nhật ký thay đổi tài khoản / cấu hình.
//!
//! - Ghi bằng `record` trong **cùng transaction** với thay đổi: rollback thì không có dòng nhật ký, và ngược lại.
//! - `tenant_id` của dòng phải khớp tenant của transaction (RLS `WITH CHECK`); việc riêng của nền tảng ghi `None`
//!   trong transaction chưa đặt tenant.
//! - `changes` tính bằng `diff` từ JSON của DTO (tên trường camelCase như API). Không bao giờ chứa bí mật (`SECRET_KEYS`).
use crate::auth::{CurrentUser, PlatformUser};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use uuid::Uuid;

/// Trường không bao giờ được ghi giá trị (kể cả khi DTO lỡ có).
const SECRET_KEYS: [&str; 6] = [
    "token",
    "accessToken",
    "password",
    "passwordHash",
    "temporaryPassword",
    "secret",
];
/// Trường luôn bỏ qua: định danh và mốc thời gian tự đổi theo mỗi lần ghi.
const ALWAYS_IGNORED: [&str; 3] = ["id", "createdAt", "updatedAt"];

pub struct Entry {
    pub tenant_id: Option<Uuid>,
    pub actor_id: Option<Uuid>,
    pub actor_label: String,
    /// `web` (người dùng cửa hàng) hoặc `platform` (tài khoản nền tảng).
    pub source: &'static str,
    pub action: &'static str,
    pub target_type: &'static str,
    pub target_id: Option<String>,
    pub target_label: Option<String>,
    pub changes: Value,
}

impl Entry {
    /// Thao tác của người dùng cửa hàng đang gọi API, trong tenant của họ.
    pub fn user(
        user: &CurrentUser,
        action: &'static str,
        target_type: &'static str,
        target_id: impl ToString,
        target_label: impl Into<String>,
    ) -> Self {
        Self {
            tenant_id: Some(user.tenant_id),
            actor_id: Some(user.id),
            actor_label: user.username.clone(),
            source: "web",
            action,
            target_type,
            target_id: Some(target_id.to_string()),
            target_label: Some(target_label.into()),
            changes: json!({}),
        }
    }

    /// Thao tác của tài khoản nền tảng. `tenant_id`: tenant bị tác động (`None`: việc riêng của nền tảng).
    pub fn platform(
        admin: &PlatformUser,
        tenant_id: Option<Uuid>,
        action: &'static str,
        target_type: &'static str,
        target_id: impl ToString,
        target_label: impl Into<String>,
    ) -> Self {
        Self {
            tenant_id,
            actor_id: Some(admin.id),
            actor_label: admin.username.clone(),
            source: "platform",
            action,
            target_type,
            target_id: Some(target_id.to_string()),
            target_label: Some(target_label.into()),
            changes: json!({}),
        }
    }

    pub fn changes(mut self, changes: Value) -> Self {
        self.changes = changes;
        self
    }
}

pub async fn record(conn: &mut PgConnection, entry: &Entry) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (tenant_id, actor_id, actor_label, source, action, target_type, target_id, \
           target_label, changes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(entry.tenant_id)
    .bind(entry.actor_id)
    .bind(&entry.actor_label)
    .bind(entry.source)
    .bind(entry.action)
    .bind(entry.target_type)
    .bind(&entry.target_id)
    .bind(&entry.target_label)
    .bind(&entry.changes)
    .execute(conn)
    .await?;
    Ok(())
}

/// JSON của một DTO để đưa vào `diff`.
pub fn json_of<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Trường nào đổi: `{ "<trường>": { "from": …, "to": … } }`.
/// Tạo (`before = None`): chỉ `to`, bỏ trường `null`. Xoá (`after = None`): chỉ `from`, bỏ trường `null`.
/// Bỏ qua `ignore`, `ALWAYS_IGNORED` và mọi trường bí mật.
pub fn diff(before: Option<&Value>, after: Option<&Value>, ignore: &[&str]) -> Value {
    let empty = Map::new();
    let as_map = |v: Option<&Value>| v.and_then(Value::as_object).unwrap_or(&empty).clone();
    let (old, new) = (as_map(before), as_map(after));
    let skip = |key: &str| ignore.contains(&key) || ALWAYS_IGNORED.contains(&key) || SECRET_KEYS.contains(&key);

    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();

    let mut out = Map::new();
    for key in keys.into_iter().filter(|k| !skip(k)) {
        let (from, to) = (old.get(key), new.get(key));
        let change = match (before.is_some(), after.is_some()) {
            (false, _) => to.filter(|v| !v.is_null()).map(|v| json!({ "to": v })),
            (_, false) => from.filter(|v| !v.is_null()).map(|v| json!({ "from": v })),
            _ if from == to => None,
            _ => Some(json!({ "from": from.unwrap_or(&Value::Null), "to": to.unwrap_or(&Value::Null) })),
        };
        if let Some(change) = change {
            out.insert(key.clone(), change);
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_update_only_changed_fields() {
        let before = json!({ "id": 1, "displayName": "a", "shopIds": ["x"], "role": "Staff", "updatedAt": "t1", "lastLoginAt": "l1" });
        let after = json!({ "id": 1, "displayName": "b", "shopIds": ["x", "y"], "role": "Staff", "updatedAt": "t2", "lastLoginAt": "l2" });
        assert_eq!(
            diff(Some(&before), Some(&after), &["lastLoginAt"]),
            json!({
                "displayName": { "from": "a", "to": "b" },
                "shopIds": { "from": ["x"], "to": ["x", "y"] },
            })
        );
        // Không đổi gì: rỗng.
        assert_eq!(diff(Some(&before), Some(&before), &[]), json!({}));
        // Trường null ↔ có giá trị vẫn là thay đổi.
        let locked = json!({ "disabledAt": "2026-12-15T00:00:00Z" });
        assert_eq!(
            diff(Some(&json!({ "disabledAt": null })), Some(&locked), &[]),
            json!({ "disabledAt": { "from": null, "to": "2026-12-15T00:00:00Z" } })
        );
    }

    #[test]
    fn diff_create_and_delete() {
        let value = json!({ "id": 7, "name": "r", "address": null, "createdAt": "t" });
        assert_eq!(diff(None, Some(&value), &[]), json!({ "name": { "to": "r" } }));
        assert_eq!(diff(Some(&value), None, &[]), json!({ "name": { "from": "r" } }));
    }

    #[test]
    fn diff_never_contains_secrets() {
        let before = json!({ "name": "i", "token": "old", "passwordHash": "p1" });
        let after = json!({ "name": "i", "token": "new", "passwordHash": "p2", "temporaryPassword": "x",
                            "password": "pw", "secret": "s", "accessToken": "a" });
        assert_eq!(diff(Some(&before), Some(&after), &[]), json!({}));
        assert_eq!(diff(None, Some(&after), &[]), json!({ "name": { "to": "i" } }));
    }
}
