//! Test tích hợp với Postgres thật: cách ly giữa các cửa hàng (RLS), đăng nhập, quản lý tài khoản, trang nền tảng.
//! Cần `TEST_DATABASE_URL` trỏ tới DB riêng cho test, role thường (không superuser / BYPASSRLS), xem
//! `scripts/dev-db.sql`. Không đặt biến này thì các test bỏ qua (in cảnh báo).
//! Mỗi lần chạy tạo cửa hàng với mã ngẫu nhiên nên chạy lại nhiều lần trên cùng DB được.
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use qlbh_api::config::JwtConfig;
use qlbh_api::routes::{self, App};
use qlbh_api::{auth, db, state::AppState};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

struct Ctx {
    app: App,
    pool: PgPool,
    platform_token: String,
}

async fn setup() -> Option<Ctx> {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("bỏ qua test tích hợp: chưa đặt TEST_DATABASE_URL");
        return None;
    };
    let pool = db::connect(&url).await.unwrap();
    db::ensure_rls_enforced(&pool).await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    let state = AppState {
        pool: pool.clone(),
        jwt: Arc::new(auth::Jwt::new(&JwtConfig {
            secret: "integration-test-secret-0123456789abcdef".to_owned(),
            issuer: "quanlybanhang".to_owned(),
            expiration_minutes: 30,
        })),
    };
    let app = routes::app(state, None);

    // Tài khoản nền tảng riêng cho lần chạy này.
    let username = format!("root-{}", short());
    let hash = bcrypt::hash("platform-pass-1", 4).unwrap();
    sqlx::query("INSERT INTO platform_users (id, username, display_name, password_hash) VALUES ($1, $2, 'Test', $3)")
        .bind(Uuid::new_v4())
        .bind(&username)
        .bind(hash)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/platform/auth/login",
        None,
        Some(json!({ "username": username, "password": "platform-pass-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let platform_token = body["accessToken"].as_str().unwrap().to_owned();
    Some(Ctx {
        app,
        pool,
        platform_token,
    })
}

fn short() -> String {
    Uuid::new_v4().simple().to_string()[..10].to_owned()
}

async fn call(app: &App, method: Method, path: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap(),
        None => req.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

struct Tenant {
    id: Uuid,
    code: String,
    owner_token: String,
}

/// Nền tảng tạo cửa hàng; Chủ quán đăng nhập bằng mật khẩu tạm rồi đổi mật khẩu. Trả token sau khi đổi.
async fn new_tenant(ctx: &Ctx) -> Tenant {
    let code = format!("t-{}", short());
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        "/api/platform/tenants",
        Some(&ctx.platform_token),
        Some(json!({ "code": code, "name": "Quán thử", "ownerUsername": "chu", "ownerDisplayName": "Chủ quán" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let id: Uuid = body["tenant"]["id"].as_str().unwrap().parse().unwrap();
    let temp = body["temporaryPassword"].as_str().unwrap().to_owned();
    let owner_token = login_and_change(ctx, &code, "chu", &temp, "chu-pass-123").await;
    Tenant { id, code, owner_token }
}

async fn login(ctx: &Ctx, code: &str, username: &str, password: &str) -> (StatusCode, Value) {
    call(
        &ctx.app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "tenantCode": code, "username": username, "password": password })),
    )
    .await
}

async fn login_and_change(ctx: &Ctx, code: &str, username: &str, temp: &str, new_password: &str) -> String {
    let (status, body) = login(ctx, code, username, temp).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["mustChangePassword"], true);
    let token = body["accessToken"].as_str().unwrap().to_owned();

    // Còn mật khẩu tạm: API khác bị chặn, `me` vẫn được.
    let (status, body) = call(&ctx.app, Method::GET, "/api/shops", Some(&token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "must_change_password");
    let (status, _) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = call(
        &ctx.app,
        Method::POST,
        "/api/me/password",
        Some(&token),
        Some(json!({ "currentPassword": temp, "newPassword": new_password })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["mustChangePassword"], false);
    body["accessToken"].as_str().unwrap().to_owned()
}

/// Chủ quán tạo nhân viên; trả (id, mật khẩu tạm).
async fn create_staff(ctx: &Ctx, owner_token: &str, username: &str, shop_ids: Vec<String>) -> (String, String) {
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        "/api/users",
        Some(owner_token),
        Some(json!({ "username": username, "displayName": "Nhân viên", "role": "Staff", "shopIds": shop_ids })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (
        body["user"]["id"].as_str().unwrap().to_owned(),
        body["temporaryPassword"].as_str().unwrap().to_owned(),
    )
}

#[tokio::test]
async fn tenants_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let (a_staff, _) = create_staff(&ctx, &a.owner_token, "nv-a", vec![]).await;

    // B chỉ thấy tài khoản của B.
    let (status, body) = call(&ctx.app, Method::GET, "/api/users", Some(&b.owner_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 1);
    assert!(!ids.contains(&a_staff.as_str()));

    // B không sửa / đặt lại mật khẩu được người của A: 404 như không tồn tại.
    let path = format!("/api/users/{a_staff}");
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &path,
        Some(&b.owner_token),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let path = format!("/api/users/{a_staff}/reset-password");
    let (status, _) = call(&ctx.app, Method::POST, &path, Some(&b.owner_token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // B không gán được quán của A cho người của B.
    let (status, a_shops) = call(&ctx.app, Method::GET, "/api/shops", Some(&a.owner_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let a_shop = a_shops[0]["id"].as_str().unwrap().to_owned();
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        "/api/users",
        Some(&b.owner_token),
        Some(json!({ "username": "nv-b", "displayName": "B", "role": "Staff", "shopIds": [a_shop] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // Nhật ký của B không có dòng nào của A.
    let (status, body) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?pageSize=500",
        Some(&b.owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = body["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert!(items.iter().all(|e| e["targetId"] != json!(a_staff)));
    assert!(items.iter().all(|e| e["targetLabel"] != json!(a.code)));

    // Ở tầng DB: trong transaction của A không thấy dòng nào của B, kể cả khi lọc thẳng theo tenant_id của B.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE tenant_id = $1")
        .bind(b.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(n, 0);
    // Ghi dòng mang tenant_id của B trong transaction của A: RLS chặn.
    let insert = sqlx::query("INSERT INTO shops (id, tenant_id, name) VALUES ($1, $2, 'x')")
        .bind(Uuid::new_v4())
        .bind(b.id)
        .execute(&mut *tx)
        .await;
    assert!(insert.is_err());
    drop(tx);
    // Không đặt tenant: không thấy tài khoản / quán nào.
    let n: i64 = sqlx::query_scalar("SELECT (SELECT count(*) FROM users) + (SELECT count(*) FROM shops)")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn token_kinds_and_roles() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;

    // Token cửa hàng không dùng được cho API nền tảng và ngược lại.
    let (status, _) = call(
        &ctx.app,
        Method::GET,
        "/api/platform/tenants",
        Some(&a.owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&ctx.app, Method::GET, "/api/users", Some(&ctx.platform_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&ctx.app, Method::GET, "/api/users", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Sai mật khẩu / sai mã cửa hàng: cùng một thông báo.
    let (s1, b1) = login(&ctx, &a.code, "chu", "sai-mat-khau").await;
    let (s2, b2) = login(&ctx, "khong-ton-tai", "chu", "chu-pass-123").await;
    assert_eq!((s1, s2), (StatusCode::UNAUTHORIZED, StatusCode::UNAUTHORIZED));
    assert_eq!(b1["message"], b2["message"]);

    // Nhân viên gán vào quán: thấy quán đó, không quản lý được tài khoản.
    let (_, shops) = call(&ctx.app, Method::GET, "/api/shops", Some(&a.owner_token), None).await;
    let shop = shops[0]["id"].as_str().unwrap().to_owned();
    let (staff_id, temp) = create_staff(&ctx, &a.owner_token, "nv1", vec![shop.clone()]).await;
    let staff_token = login_and_change(&ctx, &a.code, "nv1", &temp, "nv1-pass-123").await;
    let (status, _) = call(&ctx.app, Method::GET, "/api/users", Some(&staff_token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&staff_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["shops"][0]["id"], json!(shop));

    // Chủ quán cuối cùng không tự khoá / tự hạ quyền được.
    let (_, me) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&a.owner_token), None).await;
    let path = format!("/api/users/{}", me["id"].as_str().unwrap());
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &path,
        Some(&a.owner_token),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &path,
        Some(&a.owner_token),
        Some(json!({ "role": "Staff" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Khoá nhân viên: token đang dùng hết hiệu lực ngay.
    let path = format!("/api/users/{staff_id}");
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &path,
        Some(&a.owner_token),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&ctx.app, Method::GET, "/api/shops", Some(&staff_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn platform_suspends_and_supports_tenant() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let (staff_id, _) = create_staff(&ctx, &a.owner_token, "nv1", vec![]).await;

    // Tạm khoá cửa hàng: phiên đang mở và đăng nhập mới đều bị chặn, dữ liệu vẫn còn.
    let path = format!("/api/platform/tenants/{}", a.id);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &path,
        Some(&ctx.platform_token),
        Some(json!({ "status": "suspended" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active"], false);
    let (status, body) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&a.owner_token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "tenant_inactive");
    let (status, body) = login(&ctx, &a.code, "chu", "chu-pass-123").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "tenant_inactive");

    // Hết hạn cũng bị chặn; bỏ hạn + mở lại thì dùng tiếp được.
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &path,
        Some(&ctx.platform_token),
        Some(json!({ "status": "active", "expiresAt": "2020-01-01T00:00:00Z" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&a.owner_token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &path,
        Some(&ctx.platform_token),
        Some(json!({ "expiresAt": null })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["active"], true);
    let (status, _) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&a.owner_token), None).await;
    assert_eq!(status, StatusCode::OK);

    // Hỗ trợ đặt lại mật khẩu: bắt buộc lý do; Chủ quán thấy trong nhật ký.
    let path = format!("/api/platform/tenants/{}/users/{staff_id}/reset-password", a.id);
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &path,
        Some(&ctx.platform_token),
        Some(json!({ "reason": " " })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        &path,
        Some(&ctx.platform_token),
        Some(json!({ "reason": "Nhân viên quên mật khẩu, chủ quán gọi điện" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["temporaryPassword"].as_str().is_some());
    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=user.reset_password",
        Some(&a.owner_token),
        None,
    )
    .await;
    let entry = &log["items"][0];
    assert_eq!(entry["source"], "platform");
    assert_eq!(entry["changes"]["reason"], "Nhân viên quên mật khẩu, chủ quán gọi điện");

    // Mã cửa hàng trùng.
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        "/api/platform/tenants",
        Some(&ctx.platform_token),
        Some(json!({ "code": a.code, "name": "x", "ownerUsername": "chu", "ownerDisplayName": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}
