//! Test tích hợp với Postgres thật: cách ly giữa các cửa hàng (RLS), đăng nhập, quản lý tài khoản, trang nền tảng.
//! Cần `TEST_DATABASE_URL` trỏ tới DB riêng cho test, role thường (không superuser / BYPASSRLS), xem
//! `scripts/dev-db.sql`. Không đặt biến này thì các test bỏ qua (in cảnh báo).
//! Mỗi lần chạy tạo cửa hàng với mã ngẫu nhiên nên chạy lại nhiều lần trên cùng DB được.
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use qlbh_api::config::JwtConfig;
use qlbh_api::routes::{self, App};
use qlbh_api::throttle::Throttle;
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
        throttle: Arc::new(Throttle::default()),
        trust_forwarded_for: false,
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

// ----------------------------------------------------------------------
// Thực đơn + bàn (docs/plans/menu.md).

/// Chủ quán tạo tài khoản với vai trò bất kỳ rồi đăng nhập, đổi mật khẩu; trả token.
async fn user_token(ctx: &Ctx, t: &Tenant, username: &str, role: &str, shop_ids: Vec<&str>) -> String {
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        "/api/users",
        Some(&t.owner_token),
        Some(json!({ "username": username, "displayName": username, "role": role, "shopIds": shop_ids })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let temp = body["temporaryPassword"].as_str().unwrap().to_owned();
    login_and_change(ctx, &t.code, username, &temp, "user-pass-123").await
}

async fn first_shop(ctx: &Ctx, t: &Tenant) -> String {
    let (_, shops) = call(&ctx.app, Method::GET, "/api/shops", Some(&t.owner_token), None).await;
    shops[0]["id"].as_str().unwrap().to_owned()
}

/// Thực đơn mẫu: danh mục "Trà", nhóm "Đường" (chọn đúng 1), món "Trà đào" size M / L. Trả (danh mục, nhóm, món).
async fn seed_menu(ctx: &Ctx, t: &Tenant) -> (String, String, Value) {
    let token = Some(t.owner_token.as_str());
    let (status, cat) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/categories",
        token,
        Some(json!({ "name": "Trà" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cat}");
    let (status, group) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/option-groups",
        token,
        Some(json!({
            "name": "Đường", "minSelect": 1, "maxSelect": 1,
            "options": [{ "name": "50%" }, { "name": "100%", "isDefault": true }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{group}");
    let (status, item) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/items",
        token,
        Some(json!({
            "categoryId": cat["id"], "name": "Trà đào",
            "variants": [{ "name": "M", "price": 35000 }, { "name": "L", "price": 45000 }],
            "optionGroupIds": [group["id"]]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{item}");
    (
        cat["id"].as_str().unwrap().to_owned(),
        group["id"].as_str().unwrap().to_owned(),
        item,
    )
}

#[tokio::test]
async fn menu_per_shop_and_permissions() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let (cat, _group, item) = seed_menu(&ctx, &a).await;
    let item_id = item["id"].as_str().unwrap().to_owned();
    let menu_path = format!("/api/shops/{shop}/menu");

    // Thực đơn của quán: một danh mục, món có 2 size và nhóm "Đường" 2 tuỳ chọn.
    let (status, menu) = call(&ctx.app, Method::GET, &menu_path, Some(&a.owner_token), None).await;
    assert_eq!(status, StatusCode::OK, "{menu}");
    let m = &menu["categories"][0]["items"][0];
    assert_eq!(m["name"], "Trà đào");
    assert_eq!(m["variants"].as_array().unwrap().len(), 2);
    assert_eq!(m["optionGroups"][0]["options"].as_array().unwrap().len(), 2);
    assert_eq!(m["soldOut"], false);

    // ETag: không đổi thì 304.
    let req = |etag: &str| {
        Request::builder()
            .uri(&menu_path)
            .header("authorization", format!("Bearer {}", a.owner_token))
            .header("if-none-match", etag)
            .body(Body::empty())
            .unwrap()
    };
    let res = ctx.app.clone().oneshot(req("\"x\"")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let etag = res.headers()["etag"].to_str().unwrap().to_owned();
    let res = ctx.app.clone().oneshot(req(&etag)).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_MODIFIED);

    // Bỏ size L: size bị ngừng, quán chỉ còn bán size M.
    let m_id = item["variants"][0]["id"].clone();
    let (status, body) = call(
        &ctx.app,
        Method::PUT,
        &format!("/api/menu/items/{item_id}"),
        Some(&a.owner_token),
        Some(
            json!({ "categoryId": cat, "name": "Trà đào", "variants": [{ "id": m_id, "name": "M", "price": 36000 }] }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["variants"].as_array().unwrap().len(),
        2,
        "size L còn nhưng đã ngừng"
    );
    assert_eq!(body["variants"][1]["active"], false);
    let (_, menu) = call(&ctx.app, Method::GET, &menu_path, Some(&a.owner_token), None).await;
    let variants = menu["categories"][0]["items"][0]["variants"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(variants.len(), 1);
    assert_eq!(variants[0]["price"], 36000);

    // Kiểm tra đầu vào: món không có size, trùng tên món.
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/items",
        Some(&a.owner_token),
        Some(json!({ "categoryId": cat, "name": "Rỗng", "variants": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/items",
        Some(&a.owner_token),
        Some(json!({ "categoryId": cat, "name": "TRÀ ĐÀO", "variants": [{ "name": "M", "price": 1 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // Quyền: Quản lý quán 1 tắt món ở quán 1, không sửa thực đơn, không đụng được quán 2.
    let (status, shop2) = call(
        &ctx.app,
        Method::POST,
        "/api/shops",
        Some(&a.owner_token),
        Some(json!({ "name": "Quán 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let shop2 = shop2["id"].as_str().unwrap().to_owned();
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let (status, _) = call(&ctx.app, Method::GET, "/api/menu", Some(&manager), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/categories",
        Some(&manager),
        Some(json!({ "name": "Cà phê" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &format!("/api/shops/{shop2}/items/{item_id}"),
        Some(&manager),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop2}/menu"),
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Nhân viên: đánh dấu hết món được, tắt món thì không.
    let item_path = format!("/api/shops/{shop}/items/{item_id}");
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&staff),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&staff),
        Some(json!({ "soldOut": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["soldOut"], true);
    let (_, menu) = call(&ctx.app, Method::GET, &menu_path, Some(&staff), None).await;
    assert_eq!(menu["categories"][0]["items"][0]["soldOut"], true);

    // "Hết món" của hôm qua không còn hiệu lực.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    sqlx::query("UPDATE shop_items SET sold_out_on = sold_out_on - 1")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (_, menu) = call(&ctx.app, Method::GET, &menu_path, Some(&staff), None).await;
    assert_eq!(menu["categories"][0]["items"][0]["soldOut"], false);

    // Quản lý tắt món: quán 1 không còn bán, quán 2 vẫn bán.
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&manager),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, menu) = call(&ctx.app, Method::GET, &menu_path, Some(&staff), None).await;
    assert_eq!(menu["categories"], json!([]));
    let (_, menu) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop2}/menu"),
        Some(&a.owner_token),
        None,
    )
    .await;
    assert_eq!(menu["categories"][0]["items"][0]["id"], json!(item_id));

    // Nhật ký có thao tác của nhân viên.
    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=shop_item.update",
        Some(&a.owner_token),
        None,
    )
    .await;
    assert!(log["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["actorLabel"] == "nv1"));
}

#[tokio::test]
async fn tables_per_shop() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;

    let (status, area) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/areas"),
        Some(&manager),
        Some(json!({ "name": "Tầng 1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{area}");
    let (status, table) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/tables"),
        Some(&manager),
        Some(json!({ "name": "Bàn 1", "areaId": area["id"], "seats": 4 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{table}");
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/tables"),
        Some(&manager),
        Some(json!({ "name": "bàn 1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/tables"),
        Some(&staff),
        Some(json!({ "name": "Bàn 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Khu vực của quán khác không gắn được vào bàn của quán này.
    let (_, shop2) = call(
        &ctx.app,
        Method::POST,
        "/api/shops",
        Some(&a.owner_token),
        Some(json!({ "name": "Quán 2" })),
    )
    .await;
    let shop2 = shop2["id"].as_str().unwrap().to_owned();
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop2}/tables"),
        Some(&a.owner_token),
        Some(json!({ "name": "Bàn 1", "areaId": area["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Nhân viên xem được bàn của quán mình.
    let (status, body) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop}/tables"),
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["tables"][0]["name"], "Bàn 1");
    assert_eq!(body["tables"][0]["seats"], 4);
    assert_eq!(body["areas"][0]["name"], "Tầng 1");
}

#[tokio::test]
async fn menu_and_tables_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let a_shop = first_shop(&ctx, &a).await;
    let (a_cat, a_group, a_item) = seed_menu(&ctx, &a).await;
    let a_item = a_item["id"].as_str().unwrap().to_owned();
    let (_, area) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{a_shop}/areas"),
        Some(&a.owner_token),
        Some(json!({ "name": "Sân" })),
    )
    .await;
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{a_shop}/tables"),
        Some(&a.owner_token),
        Some(json!({ "name": "Bàn 1", "areaId": area["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // B không thấy thực đơn của A, không sửa được, không trỏ tới được.
    let (status, menu) = call(&ctx.app, Method::GET, "/api/menu", Some(&b.owner_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(menu["items"], json!([]));
    assert_eq!(menu["categories"], json!([]));
    assert_eq!(menu["optionGroups"], json!([]));
    let (status, _) = call(
        &ctx.app,
        Method::PUT,
        &format!("/api/menu/items/{a_item}"),
        Some(&b.owner_token),
        Some(json!({ "categoryId": a_cat, "name": "x", "variants": [{ "name": "M", "price": 1 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &ctx.app,
        Method::PUT,
        &format!("/api/menu/categories/{a_cat}"),
        Some(&b.owner_token),
        Some(json!({ "name": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/items",
        Some(&b.owner_token),
        Some(json!({ "categoryId": a_cat, "name": "x", "variants": [{ "name": "M", "price": 1 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, b_cat) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/categories",
        Some(&b.owner_token),
        Some(json!({ "name": "Trà" })),
    )
    .await;
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/items",
        Some(&b.owner_token),
        Some(json!({
            "categoryId": b_cat["id"], "name": "x",
            "variants": [{ "name": "M", "price": 1 }], "optionGroupIds": [a_group]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for path in [
        format!("/api/shops/{a_shop}/menu"),
        format!("/api/shops/{a_shop}/items"),
        format!("/api/shops/{a_shop}/tables"),
    ] {
        let (status, _) = call(&ctx.app, Method::GET, &path, Some(&b.owner_token), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &format!("/api/shops/{a_shop}/items/{a_item}"),
        Some(&b.owner_token),
        Some(json!({ "soldOut": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Tầng DB: trong transaction của B không thấy dòng nào của A ở mọi bảng mới.
    let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
    for table in [
        "menu_categories",
        "menu_items",
        "item_variants",
        "option_groups",
        "options",
        "item_option_groups",
        "areas",
        "dining_tables",
    ] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE tenant_id = $1"
        )))
        .bind(a.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    // Ghi dòng mang tenant_id của A trong transaction của B: RLS chặn.
    let insert = sqlx::query("INSERT INTO menu_categories (id, tenant_id, name) VALUES ($1, $2, 'x')")
        .bind(Uuid::new_v4())
        .bind(a.id)
        .execute(&mut *tx)
        .await;
    assert!(insert.is_err());
}

// ----------------------------------------------------------------------
// Nền gọi món (docs/plans/orders.md, T1): cấu hình quán, trạm, ngày làm việc.

#[tokio::test]
async fn shop_settings_and_codes() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let owner = Some(a.owner_token.as_str());

    // Quán đầu tiên của cửa hàng mới: Q1, phục vụ cả hai kiểu.
    let (_, shops) = call(&ctx.app, Method::GET, "/api/shops", owner, None).await;
    assert_eq!(shops[0]["code"], "Q1");
    assert_eq!(shops[0]["serviceMode"], "both");

    // Quán mới tự cấp mã kế tiếp; mã nhập tay được viết hoa; trùng mã (không phân biệt hoa thường) → 409.
    let (status, s2) = call(
        &ctx.app,
        Method::POST,
        "/api/shops",
        owner,
        Some(json!({ "name": "Quán 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{s2}");
    assert_eq!(s2["code"], "Q2");
    let (status, s3) = call(
        &ctx.app,
        Method::POST,
        "/api/shops",
        owner,
        Some(json!({ "name": "Quán 3", "code": "q9", "serviceMode": "counter" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{s3}");
    assert_eq!(s3["code"], "Q9");
    assert_eq!(s3["serviceMode"], "counter");
    let (_, s4) = call(
        &ctx.app,
        Method::POST,
        "/api/shops",
        owner,
        Some(json!({ "name": "Quán 4" })),
    )
    .await;
    assert_eq!(s4["code"], "Q3");
    let s2_path = format!("/api/shops/{}", s2["id"].as_str().unwrap());
    let (status, _) = call(&ctx.app, Method::PATCH, &s2_path, owner, Some(json!({ "code": "q1" }))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(&ctx.app, Method::PATCH, &s2_path, owner, Some(json!({ "code": "Q-1" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Mã quán chỉ duy nhất trong một cửa hàng.
    let (status, bs) = call(
        &ctx.app,
        Method::POST,
        "/api/shops",
        Some(&b.owner_token),
        Some(json!({ "name": "Quán B", "code": "Q9" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{bs}");

    // Cấu hình quán.
    let shop_path = format!("/api/shops/{shop}");
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &shop_path,
        owner,
        Some(json!({
            "phone": "0912 345 678", "receiptFooter": "Cảm ơn quý khách!", "bankBin": "970436",
            "bankAccountNo": "0011 001 234567", "bankAccountName": "NGUYEN VAN A", "serviceMode": "table"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["phone"], "0912345678");
    assert_eq!(body["bankAccountNo"], "0011001234567");
    assert_eq!(body["serviceMode"], "table");
    assert_eq!(body["code"], "Q1", "trường không gửi giữ nguyên");
    // Bỏ số tài khoản mà còn mã ngân hàng → 400, không đổi gì.
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &shop_path,
        owner,
        Some(json!({ "bankAccountNo": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &shop_path,
        owner,
        Some(json!({ "bankAccountNo": "", "bankBin": "", "bankAccountName": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["bankBin"], Value::Null);
    for bad in [
        json!({ "serviceMode": "x" }),
        json!({ "bankBin": "123" }),
        json!({ "phone": "12" }),
    ] {
        let (status, _) = call(&ctx.app, Method::PATCH, &shop_path, owner, Some(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Chỉ Chủ quán sửa cấu hình; Nhân viên / Quản lý vẫn đọc được quán của mình.
    for token in [&staff, &manager] {
        let (status, _) = call(
            &ctx.app,
            Method::PATCH,
            &shop_path,
            Some(token),
            Some(json!({ "receiptFooter": "x" })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (_, shops) = call(&ctx.app, Method::GET, "/api/shops", Some(token), None).await;
        assert_eq!(shops[0]["code"], "Q1");
    }
    // Cửa hàng khác: 404.
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &shop_path,
        Some(&b.owner_token),
        Some(json!({ "code": "X" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, log) = call(&ctx.app, Method::GET, "/api/audit-log?action=shop.update", owner, None).await;
    assert!(log["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["changes"]["serviceMode"]["to"] == "table"));
}

#[tokio::test]
async fn stations_and_categories() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let owner = Some(a.owner_token.as_str());

    // Cửa hàng mới có sẵn Bếp, Bar; mọi người xem được.
    let (status, stations) = call(&ctx.app, Method::GET, "/api/stations", Some(&staff), None).await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = stations
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Bếp", "Bar"]);
    let kitchen = stations[0]["id"].as_str().unwrap().to_owned();
    let bar = stations[1]["id"].as_str().unwrap().to_owned();

    // Chỉ Chủ quán thêm / sửa trạm; tên trùng (không phân biệt hoa thường) → 409.
    for token in [&staff, &manager] {
        let (status, _) = call(
            &ctx.app,
            Method::POST,
            "/api/stations",
            Some(token),
            Some(json!({ "name": "Nướng" })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, grill) = call(
        &ctx.app,
        Method::POST,
        "/api/stations",
        owner,
        Some(json!({ "name": "Nướng" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{grill}");
    assert_eq!(grill["sortOrder"], 2);
    let grill = grill["id"].as_str().unwrap().to_owned();
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        "/api/stations",
        owner,
        Some(json!({ "name": "bar" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Danh mục: không gửi trạm → trạm đứng đầu (Bếp); gửi trạm → trạm đó; đổi trạm khi sửa.
    let (status, cat) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/categories",
        owner,
        Some(json!({ "name": "Cơm" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cat}");
    assert_eq!(cat["stationId"], json!(kitchen));
    let (status, drinks) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/categories",
        owner,
        Some(json!({ "name": "Trà", "stationId": bar })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{drinks}");
    assert_eq!(drinks["stationId"], json!(bar));
    let cat_path = format!("/api/menu/categories/{}", cat["id"].as_str().unwrap());
    let (status, body) = call(
        &ctx.app,
        Method::PUT,
        &cat_path,
        owner,
        Some(json!({ "name": "Cơm", "stationId": grill })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["stationId"], json!(grill));
    let (_, menu) = call(&ctx.app, Method::GET, "/api/menu", owner, None).await;
    assert!(menu["categories"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["name"] == "Cơm" && c["stationId"] == json!(grill)));
    // Sửa không gửi trạm: giữ nguyên.
    let (_, body) = call(
        &ctx.app,
        Method::PUT,
        &cat_path,
        owner,
        Some(json!({ "name": "Cơm tấm" })),
    )
    .await;
    assert_eq!(body["stationId"], json!(grill));

    // Ngừng trạm còn danh mục đang dùng → 400; chuyển danh mục đi rồi ngừng được; trạm đã ngừng không gán được.
    let grill_path = format!("/api/stations/{grill}");
    let (status, _) = call(
        &ctx.app,
        Method::PUT,
        &grill_path,
        owner,
        Some(json!({ "name": "Nướng", "active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    call(
        &ctx.app,
        Method::PUT,
        &cat_path,
        owner,
        Some(json!({ "name": "Cơm tấm", "stationId": kitchen })),
    )
    .await;
    let (status, body) = call(
        &ctx.app,
        Method::PUT,
        &grill_path,
        owner,
        Some(json!({ "name": "Bếp nướng", "active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["active"], false);
    let (status, _) = call(
        &ctx.app,
        Method::PUT,
        &cat_path,
        owner,
        Some(json!({ "name": "Cơm tấm", "stationId": grill })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Cách ly: B không thấy / sửa / gán được trạm của A.
    let (_, b_stations) = call(&ctx.app, Method::GET, "/api/stations", Some(&b.owner_token), None).await;
    assert_eq!(b_stations.as_array().unwrap().len(), 2);
    assert!(b_stations.as_array().unwrap().iter().all(|s| s["id"] != json!(bar)));
    let (status, _) = call(
        &ctx.app,
        Method::PUT,
        &format!("/api/stations/{bar}"),
        Some(&b.owner_token),
        Some(json!({ "name": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/categories",
        Some(&b.owner_token),
        Some(json!({ "name": "Trà", "stationId": bar })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM stations WHERE tenant_id = $1")
        .bind(a.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(n, 0);
    let insert = sqlx::query("INSERT INTO stations (id, tenant_id, name) VALUES ($1, $2, 'x')")
        .bind(Uuid::new_v4())
        .bind(a.id)
        .execute(&mut *tx)
        .await;
    assert!(insert.is_err());
    drop(tx);

    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=station.update",
        owner,
        None,
    )
    .await;
    assert_eq!(log["items"][0]["changes"]["active"]["to"], false);
}

#[tokio::test]
async fn business_day_and_tenant_settings() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let owner = Some(a.owner_token.as_str());

    // Mốc đổi ngày: mặc định 4; chỉ Chủ quán đổi; 0–12.
    let (_, me) = call(&ctx.app, Method::GET, "/api/auth/me", owner, None).await;
    assert_eq!(me["tenant"]["dayStartHour"], 4);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        "/api/tenant",
        Some(&staff),
        Some(json!({ "dayStartHour": 5 })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        "/api/tenant",
        owner,
        Some(json!({ "dayStartHour": 13 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        "/api/tenant",
        owner,
        Some(json!({ "dayStartHour": 5 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["dayStartHour"], 5);
    let (_, me) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&staff), None).await;
    assert_eq!(me["tenant"]["dayStartHour"], 5);
    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=tenant.update_settings",
        owner,
        None,
    )
    .await;
    assert_eq!(
        log["items"][0]["changes"]["dayStartHour"],
        json!({ "from": 4, "to": 5 })
    );

    // `business_date` theo múi giờ (Asia/Ho_Chi_Minh, UTC+7) và mốc đổi ngày.
    let business_date = |hour: i16, ts: &'static str| {
        let pool = ctx.pool.clone();
        let id = a.id;
        async move {
            let mut tx = db::tenant_tx(&pool, id).await.unwrap();
            sqlx::query("UPDATE tenants SET day_start_hour = $2 WHERE id = $1")
                .bind(id)
                .bind(hour)
                .execute(&mut *tx)
                .await
                .unwrap();
            let d: String = sqlx::query_scalar("SELECT business_date($1::timestamptz)::text")
                .bind(ts)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
            tx.rollback().await.unwrap();
            d
        }
    };
    // 20:30 UTC ngày 18 = 03:30 sáng ngày 19 giờ Việt Nam.
    assert_eq!(business_date(4, "2026-12-18T20:30:00Z").await, "2026-12-18");
    assert_eq!(business_date(3, "2026-12-18T20:30:00Z").await, "2026-12-19");
    assert_eq!(business_date(0, "2026-12-18T16:59:59Z").await, "2026-12-18");
    assert_eq!(business_date(0, "2026-12-18T17:00:00Z").await, "2026-12-19");
    // Ngoài transaction của cửa hàng: NULL.
    let none: Option<chrono::NaiveDate> = sqlx::query_scalar("SELECT business_date(now())")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    assert_eq!(none, None);

    // "Hết hôm nay" theo ngày làm việc: đặt múi giờ để giờ địa phương lúc này là 6:xx sáng.
    let utc_hour: f64 = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE 'UTC')::float8")
        .fetch_one(&ctx.pool)
        .await
        .unwrap();
    let mut east = 6 - utc_hour as i32;
    if east < -12 {
        east += 24;
    }
    // POSIX: `UTC-7` là UTC+7.
    let tz = format!("UTC{:+}", -east);
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    sqlx::query("UPDATE tenants SET timezone = $2 WHERE id = $1")
        .bind(a.id)
        .bind(&tz)
        .execute(&mut *tx)
        .await
        .unwrap();
    let local_hour: f64 = sqlx::query_scalar("SELECT extract(hour FROM now() AT TIME ZONE $1)::float8")
        .bind(&tz)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(local_hour, 6.0, "{tz}");
    tx.commit().await.unwrap();

    let (_, cat, item) = seed_menu(&ctx, &a).await;
    let _ = cat;
    let item_path = format!("/api/shops/{shop}/items/{}", item["id"].as_str().unwrap());
    let set_hour = |hour: i16| {
        call(
            &ctx.app,
            Method::PATCH,
            "/api/tenant",
            owner,
            Some(json!({ "dayStartHour": hour })),
        )
    };
    // Mốc 12 giờ: 6 giờ sáng vẫn thuộc ngày làm việc hôm qua; báo hết món ghi ngày hôm qua.
    let (status, _) = set_hour(12).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&staff),
        Some(json!({ "soldOut": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["soldOut"], true);
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let yesterday: bool =
        sqlx::query_scalar("SELECT sold_out_on = (now() AT TIME ZONE $1)::date - 1 FROM shop_items WHERE item_id = $2")
            .bind(&tz)
            .bind(item["id"].as_str().unwrap().parse::<Uuid>().unwrap())
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    tx.rollback().await.unwrap();
    assert!(yesterday);
    // Mốc 4 giờ: đã sang ngày làm việc mới → món bán lại.
    set_hour(4).await;
    let (_, items) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop}/items"),
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(items[0]["soldOut"], false);
}

// ----------------------------------------------------------------------
// Đơn hàng (docs/plans/orders.md, việc T2).

/// Thực đơn cho đơn hàng: món "Trà sữa" size M 30.000 / L 40.000, nhóm "Đường" (đúng 1), "Topping" (0–2, trân châu
/// +5.000, thạch +7.000).
struct OrderMenu {
    item: String,
    m: String,
    l: String,
    sugar: String,
    sugar_less: String,
    pearl: String,
    jelly: String,
    station: String,
}

async fn seed_order_menu(ctx: &Ctx, t: &Tenant) -> OrderMenu {
    let token = Some(t.owner_token.as_str());
    let post = |path: &'static str, body: Value| call(&ctx.app, Method::POST, path, token, Some(body));
    let (status, cat) = post("/api/menu/categories", json!({ "name": "Trà sữa" })).await;
    assert_eq!(status, StatusCode::OK, "{cat}");
    let (_, sugar) = post(
        "/api/menu/option-groups",
        json!({ "name": "Đường", "minSelect": 1, "maxSelect": 1,
                "options": [{ "name": "100%", "isDefault": true }, { "name": "50%" }] }),
    )
    .await;
    let (_, topping) = post(
        "/api/menu/option-groups",
        json!({ "name": "Topping", "minSelect": 0, "maxSelect": 2,
                "options": [{ "name": "Trân châu", "priceDelta": 5000 }, { "name": "Thạch", "priceDelta": 7000 }] }),
    )
    .await;
    let (status, item) = post(
        "/api/menu/items",
        json!({ "categoryId": cat["id"], "name": "Trà sữa",
                "variants": [{ "name": "M", "price": 30000 }, { "name": "L", "price": 40000 }],
                "optionGroupIds": [sugar["id"], topping["id"]] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{item}");
    let s = |v: &Value| v.as_str().unwrap().to_owned();
    OrderMenu {
        item: s(&item["id"]),
        m: s(&item["variants"][0]["id"]),
        l: s(&item["variants"][1]["id"]),
        sugar: s(&sugar["options"][0]["id"]),
        sugar_less: s(&sugar["options"][1]["id"]),
        pearl: s(&topping["options"][0]["id"]),
        jelly: s(&topping["options"][1]["id"]),
        station: s(&cat["stationId"]),
    }
}

async fn new_table(ctx: &Ctx, t: &Tenant, shop: &str, name: &str) -> String {
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/tables"),
        Some(&t.owner_token),
        Some(json!({ "name": name })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

async fn open_order(ctx: &Ctx, token: &str, shop: &str, body: Value) -> (StatusCode, Value) {
    call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/orders"),
        Some(token),
        Some(body),
    )
    .await
}

/// POST `/api/orders/{id}/<action>`.
async fn order_action(ctx: &Ctx, token: &str, order: &Value, action: &str, body: Value) -> (StatusCode, Value) {
    let path = format!("/api/orders/{}/{action}", order["id"].as_str().unwrap());
    call(&ctx.app, Method::POST, &path, Some(token), Some(body)).await
}

#[tokio::test]
async fn orders_price_on_server() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let table = new_table(&ctx, &a, &shop, "Bàn 1").await;

    // Giá client gửi bị bỏ qua: L 40.000 + trân châu 5.000 + thạch 7.000 = 52.000 × 2.
    let (status, order) = open_order(
        &ctx,
        &staff,
        &shop,
        json!({ "type": "dine_in", "tableId": table, "customerNote": "Anh Nam 0909",
                "lines": [{ "itemId": menu.item, "variantId": menu.l,
                            "optionIds": [menu.jelly, menu.sugar, menu.pearl], "quantity": 2, "note": "ít đá",
                            "unitPrice": 1, "lineTotal": 1, "total": 1 }],
                "total": 1, "subtotal": 1 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    let code = order["code"].as_str().unwrap();
    assert!(
        code.starts_with("Q1-") && code.ends_with("-0001") && code.len() == "Q1-20261218-0001".len(),
        "{code}"
    );
    assert_eq!(order["number"], 1);
    assert_eq!(order["status"], "open");
    assert_eq!(order["version"], 1);
    assert_eq!(order["tableName"], "Bàn 1");
    let line = &order["lines"][0];
    assert_eq!(line["unitPrice"], 52000);
    assert_eq!(line["lineTotal"], 104000);
    assert_eq!(line["status"], "new");
    assert_eq!(line["stationId"], menu.station.as_str());
    assert_eq!(line["itemName"], "Trà sữa");
    assert_eq!(line["variantName"], "L");
    // Bản chụp tuỳ chọn theo thứ tự thực đơn.
    let names: Vec<&str> = line["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["optionName"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["100%", "Trân châu", "Thạch"]);
    assert_eq!(
        (order["subtotal"].clone(), order["total"].clone()),
        (json!(104000), json!(104000))
    );

    // Đổi giá thực đơn sau khi gọi: dòng cũ giữ bản chụp.
    let (_, full) = call(&ctx.app, Method::GET, "/api/menu", Some(&a.owner_token), None).await;
    let mut item = full["items"].as_array().unwrap()[0].clone();
    item["variants"][1]["price"] = json!(99000);
    let (status, body) = call(
        &ctx.app,
        Method::PUT,
        &format!("/api/menu/items/{}", menu.item),
        Some(&a.owner_token),
        Some(item),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let order_path = format!("/api/orders/{}", order["id"].as_str().unwrap());
    let (_, order) = call(&ctx.app, Method::GET, &order_path, Some(&staff), None).await;
    assert_eq!(order["lines"][0]["unitPrice"], 52000);

    // Thêm món: thiếu nhóm bắt buộc / vượt tối đa / size của món khác / số lượng sai / ghi chú dài → 400.
    let add = |lines: Value, version: Value| {
        let order = order.clone();
        let staff = staff.clone();
        let ctx = &ctx;
        async move {
            order_action(
                ctx,
                &staff,
                &order,
                "lines",
                json!({ "version": version, "lines": lines }),
            )
            .await
        }
    };
    let v = order["version"].clone();
    for bad_line in [
        json!({ "itemId": menu.item, "variantId": menu.m }),
        json!({ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar, menu.sugar_less] }),
        json!({ "itemId": menu.item, "variantId": Uuid::new_v4(), "optionIds": [menu.sugar] }),
        json!({ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar], "quantity": 100 }),
        json!({ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar], "note": "x".repeat(101) }),
        json!({ "itemId": Uuid::new_v4(), "variantId": menu.m, "optionIds": [menu.sugar] }),
    ] {
        let (status, body) = add(json!([bad_line]), v.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad_line} → {body}");
    }

    // Món hết hôm nay / bị tắt ở quán → chặn (Q17).
    let item_path = format!("/api/shops/{shop}/items/{}", menu.item);
    let ok_line = json!([{ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar_less] }]);
    call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&staff),
        Some(json!({ "soldOut": true })),
    )
    .await;
    let (status, body) = add(ok_line.clone(), v.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["message"].as_str().unwrap().contains("hết hôm nay"), "{body}");
    let (status, _) = open_order(&ctx, &staff, &shop, json!({ "type": "takeaway", "lines": ok_line })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&staff),
        Some(json!({ "soldOut": false })),
    )
    .await;
    call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&a.owner_token),
        Some(json!({ "disabled": true })),
    )
    .await;
    let (status, _) = add(ok_line.clone(), v.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    call(
        &ctx.app,
        Method::PATCH,
        &item_path,
        Some(&a.owner_token),
        Some(json!({ "disabled": false })),
    )
    .await;

    // Bán lại: M 30.000 + đường 50% = 30.000.
    let (status, order) = add(ok_line.clone(), v.clone()).await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["lines"][1]["unitPrice"], 30000);
    assert_eq!(order["total"], 134000);
    assert_eq!(order["version"], 2);

    // Sửa món chưa gửi: số lượng + đổi size (giá theo thực đơn hiện tại).
    let line_path = |line: &Value, q: &str| format!("{order_path}/lines/{}{q}", line["id"].as_str().unwrap());
    let (status, order) = call(
        &ctx.app,
        Method::PATCH,
        &line_path(&order["lines"][1], ""),
        Some(&staff),
        Some(json!({ "version": 2, "quantity": 3, "note": "nóng", "unitPrice": 5 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["lines"][1]["lineTotal"], 90000);
    assert_eq!(order["lines"][1]["note"], "nóng");
    assert_eq!(order["total"], 194000);

    // Gửi bếp: món mới → `sent`; món đã gửi không xoá / sửa được.
    let (status, order) = order_action(&ctx, &staff, &order, "send", json!({ "version": 3 })).await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert!(order["lines"]
        .as_array()
        .unwrap()
        .iter()
        .all(|l| l["status"] == "sent" && !l["sentAt"].is_null()));
    let (status, _) = order_action(&ctx, &staff, &order, "send", json!({ "version": 4 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &ctx.app,
        Method::DELETE,
        &line_path(&order["lines"][0], "?version=4"),
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Món mới thêm sau rồi xoá được.
    let (_, order) = order_action(&ctx, &staff, &order, "lines", json!({ "version": 4, "lines": ok_line })).await;
    assert_eq!(order["total"], 224000);
    let (status, order) = call(
        &ctx.app,
        Method::DELETE,
        &line_path(&order["lines"][2], "?version=5"),
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["lines"].as_array().unwrap().len(), 2);
    assert_eq!(order["total"], 194000);

    // Giao hàng: cần kênh; mang đi không có bàn / kênh. Số đơn tăng dần.
    let (status, _) = open_order(&ctx, &staff, &shop, json!({ "type": "delivery" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = open_order(&ctx, &staff, &shop, json!({ "type": "takeaway", "tableId": table })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, d) = open_order(
        &ctx,
        &staff,
        &shop,
        json!({ "type": "delivery", "channel": "grab", "channelRef": "GF-123" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{d}");
    assert_eq!(
        (d["channel"].clone(), d["channelRef"].clone(), d["number"].clone()),
        (json!("grab"), json!("GF-123"), json!(2))
    );
    let (_, list) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop}/orders?status=open"),
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(list[0]["lines"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn order_permissions_versions_and_tables() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let outsider = user_token(&ctx, &a, "nv2", "Staff", vec![]).await;
    let t1 = new_table(&ctx, &a, &shop, "Bàn 1").await;
    let t2 = new_table(&ctx, &a, &shop, "Bàn 2").await;
    let t3 = new_table(&ctx, &a, &shop, "Bàn 3").await;
    let line = json!({ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar], "quantity": 4 });

    let (status, order) = open_order(
        &ctx,
        &staff,
        &shop,
        json!({ "type": "dine_in", "tableId": t1, "lines": [line] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    // Nhân viên không được gán quán: 404.
    let order_path = format!("/api/orders/{}", order["id"].as_str().unwrap());
    let (status, _) = call(&ctx.app, Method::GET, &order_path, Some(&outsider), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = open_order(&ctx, &outsider, &shop, json!({ "type": "takeaway" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Hai đơn mở trên một bàn → 409.
    let (status, body) = open_order(&ctx, &manager, &shop, json!({ "type": "dine_in", "tableId": t1 })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // Version cũ → 409.
    let (status, body) = order_action(&ctx, &staff, &order, "send", json!({ "version": 0 })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, order) = order_action(&ctx, &staff, &order, "send", json!({ "version": 1 })).await;
    assert_eq!(status, StatusCode::OK, "{order}");
    let (status, _) = order_action(&ctx, &staff, &order, "lines", json!({ "version": 1, "lines": [line] })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let v = order["version"].as_i64().unwrap();
    let line_id = order["lines"][0]["id"].as_str().unwrap().to_owned();
    let void_action = format!("lines/{line_id}/void");

    // Huỷ món đã gửi: Nhân viên 403; Quản lý cần lý do; huỷ 1 trong 4 tách dòng `void`.
    let (status, _) = order_action(
        &ctx,
        &staff,
        &order,
        &void_action,
        json!({ "version": v, "reason": "khách đổi ý" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = order_action(&ctx, &manager, &order, &void_action, json!({ "version": v })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, order) = order_action(
        &ctx,
        &manager,
        &order,
        &void_action,
        json!({ "version": v, "reason": "khách đổi ý", "quantity": 1 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    let lines = order["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        (lines[0]["quantity"].clone(), lines[0]["status"].clone()),
        (json!(3), json!("sent"))
    );
    assert_eq!(
        (lines[1]["quantity"].clone(), lines[1]["status"].clone()),
        (json!(1), json!("void"))
    );
    assert_eq!(lines[1]["voidReason"], "khách đổi ý");
    // Tổng chỉ tính dòng chưa huỷ.
    assert_eq!(order["total"], 90000);

    // Giảm giá: Nhân viên 403; Quản lý cần lý do; 10% dòng rồi 5.000 cả đơn.
    let v = order["version"].as_i64().unwrap();
    let discount = |line: Option<&str>, kind: &str, value: i64, reason: Option<&str>| json!({ "version": v, "lineId": line, "kind": kind, "value": value, "reason": reason });
    let (status, _) = order_action(
        &ctx,
        &staff,
        &order,
        "discount",
        discount(None, "amount", 5000, Some("quen")),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = order_action(&ctx, &manager, &order, "discount", discount(None, "amount", 5000, None)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = order_action(
        &ctx,
        &manager,
        &order,
        "discount",
        discount(None, "percent", 101, Some("x")),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, order) = order_action(
        &ctx,
        &manager,
        &order,
        "discount",
        discount(Some(&line_id), "percent", 10, Some("khách quen")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["lines"][0]["discountAmount"], 9000);
    assert_eq!(order["total"], 81000);
    let v = order["version"].as_i64().unwrap();
    let (status, order) = order_action(
        &ctx,
        &manager,
        &order,
        "discount",
        json!({ "version": v, "kind": "amount", "value": 500000, "reason": "mời" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    // Giảm không vượt tổng, không âm.
    assert_eq!(
        (order["discountAmount"].clone(), order["total"].clone()),
        (json!(81000), json!(0))
    );

    // Chuyển bàn: chỉ sang bàn trống.
    let (status, other) = open_order(&ctx, &staff, &shop, json!({ "type": "dine_in", "tableId": t2 })).await;
    assert_eq!(status, StatusCode::OK, "{other}");
    let v = order["version"].as_i64().unwrap();
    let (status, body) = order_action(&ctx, &staff, &order, "move", json!({ "version": v, "tableId": t2 })).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, order) = order_action(&ctx, &staff, &order, "move", json!({ "version": v, "tableId": t3 })).await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["tableName"], "Bàn 3");
    // Bàn 1 trống lại: mở đơn mới được.
    let (status, _) = open_order(&ctx, &staff, &shop, json!({ "type": "dine_in", "tableId": t1 })).await;
    assert_eq!(status, StatusCode::OK);

    // Huỷ đơn: chưa có món đã gửi → Nhân viên huỷ được, không cần lý do.
    let (status, other) = order_action(&ctx, &staff, &other, "cancel", json!({ "version": other["version"] })).await;
    assert_eq!(status, StatusCode::OK, "{other}");
    assert_eq!(other["status"], "cancelled");
    // Có món đã gửi → Nhân viên 403; Quản lý cần lý do.
    let v = order["version"].as_i64().unwrap();
    let (status, _) = order_action(
        &ctx,
        &staff,
        &order,
        "cancel",
        json!({ "version": v, "reason": "khách về" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = order_action(&ctx, &manager, &order, "cancel", json!({ "version": v })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, order) = order_action(
        &ctx,
        &manager,
        &order,
        "cancel",
        json!({ "version": v, "reason": "khách về" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["cancelReason"], "khách về");
    // Đơn đã đóng: không sửa được; Nhân viên không xem lại được.
    let v = order["version"].as_i64().unwrap();
    let (status, _) = order_action(
        &ctx,
        &manager,
        &order,
        "lines",
        json!({ "version": v, "lines": [line] }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(&ctx.app, Method::GET, &order_path, Some(&staff), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&ctx.app, Method::GET, &order_path, Some(&manager), None).await;
    assert_eq!(status, StatusCode::OK);

    // Nhật ký: huỷ món, giảm giá (2), chuyển bàn, huỷ đơn (2).
    for (action, count) in [
        ("order.line_void", 1),
        ("order.discount", 2),
        ("order.move", 1),
        ("order.cancel", 2),
    ] {
        let (_, log) = call(
            &ctx.app,
            Method::GET,
            &format!("/api/audit-log?action={action}"),
            Some(&a.owner_token),
            None,
        )
        .await;
        assert_eq!(log["items"].as_array().unwrap().len(), count, "{action}: {log}");
    }
    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=order.line_void",
        Some(&a.owner_token),
        None,
    )
    .await;
    assert_eq!(log["items"][0]["changes"]["reason"], "khách đổi ý");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn order_numbers_are_unique_under_concurrency() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..12 {
        let app = ctx.app.clone();
        let token = a.owner_token.clone();
        let path = format!("/api/shops/{shop}/orders");
        set.spawn(async move {
            call(
                &app,
                Method::POST,
                &path,
                Some(&token),
                Some(json!({ "type": "takeaway" })),
            )
            .await
        });
    }
    let mut numbers = Vec::new();
    let mut codes = std::collections::HashSet::new();
    while let Some(res) = set.join_next().await {
        let (status, body) = res.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        numbers.push(body["number"].as_i64().unwrap());
        codes.insert(body["code"].as_str().unwrap().to_owned());
    }
    numbers.sort();
    assert_eq!(numbers, (1..=12).collect::<Vec<_>>());
    assert_eq!(codes.len(), 12);
    // Đơn tạo sau đó tiếp tục dãy số.
    let (_, next) = open_order(&ctx, &a.owner_token, &shop, json!({ "type": "takeaway" })).await;
    assert_eq!(next["number"], 13);
}

#[tokio::test]
async fn orders_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let shop_a = first_shop(&ctx, &a).await;
    let shop_b = first_shop(&ctx, &b).await;
    let menu_a = seed_order_menu(&ctx, &a).await;
    let menu_b = seed_order_menu(&ctx, &b).await;
    let table_a = new_table(&ctx, &a, &shop_a, "Bàn 1").await;
    let line_a = json!({ "itemId": menu_a.item, "variantId": menu_a.m, "optionIds": [menu_a.sugar] });
    let (status, order) = open_order(
        &ctx,
        &a.owner_token,
        &shop_a,
        json!({ "type": "dine_in", "tableId": table_a, "lines": [line_a] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    let order_path = format!("/api/orders/{}", order["id"].as_str().unwrap());

    // B không thấy / sửa được đơn, quán, bàn, món của A: 404 / 400 như không tồn tại.
    let bt = b.owner_token.as_str();
    let (status, _) = call(&ctx.app, Method::GET, &order_path, Some(bt), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop_a}/orders"),
        Some(bt),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for action in ["send", "cancel"] {
        let (status, _) = order_action(&ctx, bt, &order, action, json!({ "version": 1, "reason": "x" })).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{action}");
    }
    // Bàn / món của A dùng trong quán của B: bị chặn.
    let (status, _) = open_order(&ctx, bt, &shop_b, json!({ "type": "dine_in", "tableId": table_a })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = open_order(&ctx, bt, &shop_b, json!({ "type": "takeaway", "lines": [line_a] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let line_b = json!({ "itemId": menu_b.item, "variantId": menu_b.m, "optionIds": [menu_b.sugar] });
    let (status, own) = open_order(&ctx, bt, &shop_b, json!({ "type": "takeaway", "lines": [line_b] })).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    // Số đơn đếm riêng từng cửa hàng.
    assert_eq!(own["number"], 1);
    let (_, list) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop_b}/orders"),
        Some(bt),
        None,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    // Ở mức DB: transaction của B chỉ thấy dòng của B ở cả 3 bảng, không ghi được dòng mang tenant A.
    let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
    for table in ["order_counters", "orders", "order_lines"] {
        let other: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE tenant_id <> $1"
        )))
        .bind(b.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(other, 0, "{table}");
        let own: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(own, 1, "{table}");
    }
    let order_a: Uuid = order["id"].as_str().unwrap().parse().unwrap();
    let updated = sqlx::query("UPDATE orders SET total = 0 WHERE id = $1")
        .bind(order_a)
        .execute(&mut *tx)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(updated, 0);
    let denied = sqlx::query(
        "INSERT INTO order_counters (tenant_id, shop_id, business_date, last_no) VALUES ($1, $2, '2026-01-01', 1)",
    )
    .bind(a.id)
    .bind(shop_a.parse::<Uuid>().unwrap())
    .execute(&mut *tx)
    .await;
    assert!(denied.is_err());
    tx.rollback().await.unwrap();
}

// ----------------------------------------------------------------------
// Thanh toán + ca thu ngân (docs/plans/orders.md, việc T3).

/// Đơn mang đi một ly Trà sữa M (30.000 đ), món còn `new`.
async fn takeaway_order(ctx: &Ctx, token: &str, shop: &str, menu: &OrderMenu) -> Value {
    let (status, order) = open_order(
        ctx,
        token,
        shop,
        json!({ "type": "takeaway",
                "lines": [{ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["amountDue"], 30000);
    order
}

async fn shop_get(ctx: &Ctx, token: &str, shop: &str, path: &str) -> (StatusCode, Value) {
    call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{shop}/{path}"),
        Some(token),
        None,
    )
    .await
}

async fn shop_post(ctx: &Ctx, token: &str, shop: &str, path: &str, body: Value) -> (StatusCode, Value) {
    call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/{path}"),
        Some(token),
        Some(body),
    )
    .await
}

#[tokio::test]
async fn payments_and_cash_shifts() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let table = new_table(&ctx, &a, &shop, "Bàn 1").await;

    // Chưa mở ca: tiền mặt bị chặn, chuyển khoản được; đơn không bàn trả xong tự gửi bếp.
    let (_, none) = shop_get(&ctx, &staff, &shop, "shift").await;
    assert_eq!(none, Value::Null);
    let before_shift = takeaway_order(&ctx, &staff, &shop, &menu).await;
    let (status, body) = order_action(
        &ctx,
        &staff,
        &before_shift,
        "pay",
        json!({ "version": 1, "payments": [{ "method": "cash", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, paid) = order_action(
        &ctx,
        &staff,
        &before_shift,
        "pay",
        json!({ "version": 1, "payments": [{ "method": "transfer", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    assert_eq!(paid["status"], "paid");
    assert_eq!(paid["amountDue"], 0);
    assert_eq!(paid["lines"][0]["status"], "sent");
    assert!(paid["payments"][0]["shiftId"].is_null());
    assert!(paid["paidAt"].is_string());
    assert!(paid["closedBy"].is_string());

    // Mở ca: một ca mỗi quán; Nhân viên không thấy tiền hệ thống tính.
    let (status, shift) = shop_post(&ctx, &staff, &shop, "shift/open", json!({ "openingCash": 500000 })).await;
    assert_eq!(status, StatusCode::OK, "{shift}");
    assert_eq!(shift["openingCash"], 500000);
    assert!(shift["expectedCash"].is_null());
    let (status, _) = shop_post(&ctx, &manager, &shop, "shift/open", json!({ "openingCash": 0 })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = shop_post(&ctx, &staff, &shop, "shift/open", json!({ "openingCash": -1 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, seen) = shop_get(&ctx, &manager, &shop, "shift").await;
    assert_eq!(seen["id"], shift["id"]);
    assert_eq!(seen["expectedCash"], 500000);

    // Tiền mặt: tổng lệch → 400, version cũ → 409, khách đưa 50.000 → thối 20.000.
    let cash_order = takeaway_order(&ctx, &staff, &shop, &menu).await;
    let (status, _) = order_action(
        &ctx,
        &staff,
        &cash_order,
        "pay",
        json!({ "version": 1, "payments": [{ "method": "cash", "amount": 25000, "received": 50000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = order_action(
        &ctx,
        &staff,
        &cash_order,
        "pay",
        json!({ "version": 1, "payments": [
            { "method": "cash", "amount": 30000, "received": 50000 },
            { "method": "transfer", "amount": 1 }
        ] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = order_action(
        &ctx,
        &staff,
        &cash_order,
        "pay",
        json!({ "version": 0, "payments": [{ "method": "cash", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, cash_paid) = order_action(
        &ctx,
        &staff,
        &cash_order,
        "pay",
        json!({ "version": 1, "payments": [{ "method": "cash", "amount": 30000, "received": 50000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cash_paid}");
    let p = &cash_paid["payments"][0];
    assert_eq!(
        (p["kind"].clone(), p["method"].clone()),
        (json!("payment"), json!("cash"))
    );
    assert_eq!(
        (p["amount"].clone(), p["received"].clone(), p["change"].clone()),
        (json!(30000), json!(50000), json!(20000))
    );
    assert_eq!(p["shiftId"], shift["id"]);
    // Trả lại đơn đã đóng → 409.
    let (status, _) = order_action(
        &ctx,
        &staff,
        &cash_paid,
        "pay",
        json!({ "version": cash_paid["version"], "payments": [{ "method": "cash", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Đơn tại bàn còn món chưa gửi → chặn; quán chuyển sang tại quầy → trả xong tự gửi bếp.
    let (status, table_order) = open_order(
        &ctx,
        &staff,
        &shop,
        json!({ "type": "dine_in", "tableId": table,
                "lines": [{ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{table_order}");
    let split = json!({ "version": 1, "payments": [
        { "method": "cash", "amount": 10000 }, { "method": "transfer", "amount": 20000 }
    ] });
    let (status, body) = order_action(&ctx, &staff, &table_order, "pay", split.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &format!("/api/shops/{shop}"),
        Some(&a.owner_token),
        Some(json!({ "serviceMode": "counter" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, table_paid) = order_action(&ctx, &staff, &table_order, "pay", split).await;
    assert_eq!(status, StatusCode::OK, "{table_paid}");
    assert_eq!(table_paid["lines"][0]["status"], "sent");
    assert_eq!(table_paid["payments"].as_array().unwrap().len(), 2);

    // In hoá đơn: lần đầu không phải in lại; lần hai có cờ + nhật ký. Đơn đang mở không in hoá đơn.
    let (status, print) = order_action(&ctx, &staff, &cash_paid, "prints", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{print}");
    assert_eq!(print, json!({ "receiptPrints": 1, "reprint": false }));
    let (_, print) = order_action(&ctx, &staff, &cash_paid, "prints", json!({})).await;
    assert_eq!(print, json!({ "receiptPrints": 2, "reprint": true }));
    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=order.reprint",
        Some(&a.owner_token),
        None,
    )
    .await;
    assert_eq!(log["items"][0]["changes"]["receiptPrints"], 2);
    let open = takeaway_order(&ctx, &staff, &shop, &menu).await;
    let (status, _) = order_action(&ctx, &staff, &open, "prints", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Huỷ hoá đơn: Nhân viên 403, thiếu lý do 400, version cũ 409; hoàn tiền mặt theo khoản đã trả, trừ vào ca.
    let void_body = json!({ "version": cash_paid["version"], "reason": "Khách đổi ý" });
    let (status, _) = order_action(&ctx, &staff, &cash_paid, "void", void_body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = order_action(
        &ctx,
        &manager,
        &cash_paid,
        "void",
        json!({ "version": cash_paid["version"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = order_action(
        &ctx,
        &manager,
        &cash_paid,
        "void",
        json!({ "version": 0, "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = order_action(&ctx, &manager, &open, "void", json!({ "version": 1, "reason": "x" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, voided) = order_action(&ctx, &manager, &cash_paid, "void", void_body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{voided}");
    assert_eq!(voided["status"], "voided");
    assert_eq!(voided["cancelReason"], "Khách đổi ý");
    let refund = &voided["payments"][1];
    assert_eq!(
        (refund["kind"].clone(), refund["method"].clone()),
        (json!("refund"), json!("cash"))
    );
    assert_eq!(refund["amount"], 30000);
    assert_eq!(refund["refundOf"], voided["payments"][0]["id"]);
    assert_eq!(refund["shiftId"], shift["id"]);
    let (status, _) = order_action(
        &ctx,
        &manager,
        &voided,
        "void",
        json!({ "version": voided["version"], "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=order.void",
        Some(&a.owner_token),
        None,
    )
    .await;
    assert_eq!(log["items"][0]["changes"]["reason"], "Khách đổi ý");

    // Hoá đơn trả ở ngày làm việc trước → không huỷ được.
    let old = takeaway_order(&ctx, &staff, &shop, &menu).await;
    let (status, old) = order_action(
        &ctx,
        &staff,
        &old,
        "pay",
        json!({ "version": 1, "payments": [{ "method": "transfer", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{old}");
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    sqlx::query("UPDATE orders SET paid_at = paid_at - interval '2 days' WHERE id = $1")
        .bind(old["id"].as_str().unwrap().parse::<Uuid>().unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (status, body) = order_action(
        &ctx,
        &manager,
        &old,
        "void",
        json!({ "version": old["version"], "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // Lịch sử: Quản lý thấy cả đơn đóng trước khi mở ca; Nhân viên chỉ đơn đóng trong ca đang mở.
    let ids = |list: &Value| -> Vec<String> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|o| o["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let (status, all) = shop_get(&ctx, &manager, &shop, "orders/history").await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all.as_array().unwrap().len(), 4);
    assert!(ids(&all).contains(&before_shift["id"].as_str().unwrap().to_owned()));
    assert!(all.as_array().unwrap().iter().all(|o| o["status"] != "open"));
    let (status, mine) = shop_get(&ctx, &staff, &shop, "orders/history").await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert_eq!(mine.as_array().unwrap().len(), 3);
    assert!(!ids(&mine).contains(&before_shift["id"].as_str().unwrap().to_owned()));
    let before_path = format!("/api/orders/{}", before_shift["id"].as_str().unwrap());
    let (status, _) = call(&ctx.app, Method::GET, &before_path, Some(&staff), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = order_action(&ctx, &staff, &before_shift, "prints", json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/orders/{}", table_paid["id"].as_str().unwrap()),
        Some(&staff),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = shop_get(&ctx, &manager, &shop, "orders/history?from=2026-12-02&to=2026-12-01").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = shop_get(&ctx, &manager, &shop, "orders/history?from=2026-01-01&to=2026-12-01").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Chốt ca: tính = 500.000 + tiền mặt thu (30.000 + 10.000) − hoàn (30.000) = 510.000; đếm 505.000 → thiếu 5.000.
    let (status, closed) = shop_post(
        &ctx,
        &staff,
        &shop,
        "shift/close",
        json!({ "countedCash": 505000, "note": "Thiếu tiền lẻ" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert!(closed["closedAt"].is_string());
    assert_eq!(closed["countedCash"], 505000);
    assert!(closed["difference"].is_null());
    let (status, _) = shop_get(&ctx, &staff, &shop, "shifts").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, shifts) = shop_get(&ctx, &manager, &shop, "shifts").await;
    assert_eq!(status, StatusCode::OK, "{shifts}");
    let s = &shifts[0];
    assert_eq!(s["id"], shift["id"]);
    assert_eq!(
        (s["cashIn"].clone(), s["cashRefund"].clone()),
        (json!(40000), json!(30000))
    );
    assert_eq!(s["transferIn"], 50000);
    assert_eq!(
        (s["expectedCash"].clone(), s["difference"].clone()),
        (json!(510000), json!(-5000))
    );
    let (_, log) = call(
        &ctx.app,
        Method::GET,
        "/api/audit-log?action=shift.close",
        Some(&a.owner_token),
        None,
    )
    .await;
    assert_eq!(log["items"][0]["changes"]["difference"], -5000);

    // Sau chốt ca: chưa có ca, chốt lại → 400; Nhân viên không còn thấy hoá đơn; mở ca mới được.
    let (status, _) = shop_post(&ctx, &staff, &shop, "shift/close", json!({ "countedCash": 0 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, mine) = shop_get(&ctx, &staff, &shop, "orders/history").await;
    assert_eq!(mine, json!([]));
    let (status, _) = shop_post(&ctx, &staff, &shop, "shift/open", json!({ "openingCash": 505000 })).await;
    assert_eq!(status, StatusCode::OK);
    // Hoàn tiền mặt cần ca đang mở: đơn mới trả tiền mặt, chốt ca, huỷ → 400.
    let late = takeaway_order(&ctx, &staff, &shop, &menu).await;
    let (status, late) = order_action(
        &ctx,
        &staff,
        &late,
        "pay",
        json!({ "version": 1, "payments": [{ "method": "cash", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{late}");
    assert_eq!(late["payments"][0]["change"], 0);
    let (status, _) = shop_post(&ctx, &staff, &shop, "shift/close", json!({ "countedCash": 535000 })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = order_action(
        &ctx,
        &manager,
        &late,
        "void",
        json!({ "version": late["version"], "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn payments_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let shop_a = first_shop(&ctx, &a).await;
    let shop_b = first_shop(&ctx, &b).await;
    let menu_a = seed_order_menu(&ctx, &a).await;
    let (status, _) = shop_post(&ctx, &a.owner_token, &shop_a, "shift/open", json!({ "openingCash": 0 })).await;
    assert_eq!(status, StatusCode::OK);
    let order = takeaway_order(&ctx, &a.owner_token, &shop_a, &menu_a).await;
    let (status, paid) = order_action(
        &ctx,
        &a.owner_token,
        &order,
        "pay",
        json!({ "version": 1, "payments": [{ "method": "cash", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paid}");

    // B không thấy / thao tác được ca, đơn, hoá đơn của A.
    let bt = b.owner_token.as_str();
    for path in ["shift", "shifts", "orders/history"] {
        let (status, _) = shop_get(&ctx, bt, &shop_a, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    for path in ["shift/open", "shift/close"] {
        let (status, _) = shop_post(&ctx, bt, &shop_a, path, json!({ "openingCash": 0, "countedCash": 0 })).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    for action in ["pay", "void", "prints"] {
        let (status, _) = order_action(
            &ctx,
            bt,
            &paid,
            action,
            json!({ "version": paid["version"], "reason": "x", "payments": [] }),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{action}");
    }
    // Quán B không có ca: ca của A không dùng được.
    let (_, shift_b) = shop_get(&ctx, bt, &shop_b, "shift").await;
    assert_eq!(shift_b, Value::Null);

    // Ở mức DB: transaction của B không thấy / sửa / ghi dòng của A ở 2 bảng mới.
    let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
    for table in ["cash_shifts", "payments"] {
        let seen: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(seen, 0, "{table}");
        let updated = sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} SET tenant_id = tenant_id")))
            .execute(&mut *tx)
            .await
            .unwrap()
            .rows_affected();
        assert_eq!(updated, 0, "{table}");
    }
    let denied = sqlx::query(
        "INSERT INTO cash_shifts (id, tenant_id, shop_id, opened_by, opening_cash) \
         SELECT $1, $2, $3, opened_by, 0 FROM cash_shifts LIMIT 1",
    )
    .bind(Uuid::new_v4())
    .bind(a.id)
    .bind(shop_a.parse::<Uuid>().unwrap())
    .execute(&mut *tx)
    .await;
    // Không thấy dòng nào để chép → không ghi; ghi thẳng dòng tenant A → RLS chặn.
    assert_eq!(denied.unwrap().rows_affected(), 0);
    let denied = sqlx::query(
        "INSERT INTO cash_shifts (id, tenant_id, shop_id, opened_by, opening_cash) VALUES ($1, $2, $3, $4, 0)",
    )
    .bind(Uuid::new_v4())
    .bind(a.id)
    .bind(shop_a.parse::<Uuid>().unwrap())
    .bind(Uuid::new_v4())
    .execute(&mut *tx)
    .await;
    assert!(denied.is_err());
    tx.rollback().await.unwrap();
}

// ----------------------------------------------------------------------
// Màn Bếp / Bar (docs/plans/orders.md, việc T4).

async fn kitchen(ctx: &Ctx, token: &str, shop: &str, station: &str) -> (StatusCode, Value) {
    shop_get(ctx, token, shop, &format!("kitchen?stationId={station}")).await
}

/// Mã các đơn trong `pending` / `done` kèm tên món, theo thứ tự trả về.
fn kitchen_items(body: &Value, key: &str) -> Vec<(String, Vec<String>)> {
    body[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let names = o["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["itemName"].as_str().unwrap().to_owned())
                .collect();
            (o["code"].as_str().unwrap().to_owned(), names)
        })
        .collect()
}

async fn line_done(ctx: &Ctx, token: &str, order: &Value, line_id: &str, done: bool) -> (StatusCode, Value) {
    order_action(
        ctx,
        token,
        order,
        &format!("lines/{line_id}/done"),
        json!({ "done": done }),
    )
    .await
}

#[tokio::test]
async fn kitchen_by_station_and_undo() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let owner = a.owner_token.as_str();
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    // Danh mục "Đồ ăn" ở trạm khác với "Trà sữa".
    let (_, stations) = call(&ctx.app, Method::GET, "/api/stations", Some(owner), None).await;
    let other_station = stations
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .find(|id| *id != menu.station)
        .unwrap();
    let (status, cat) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/categories",
        Some(owner),
        Some(json!({ "name": "Đồ ăn", "stationId": other_station })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cat}");
    let (status, food) = call(
        &ctx.app,
        Method::POST,
        "/api/menu/items",
        Some(owner),
        Some(json!({ "categoryId": cat["id"], "name": "Bánh mì", "variants": [{ "name": "Thường", "price": 20000 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{food}");
    let tea = json!({ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar], "note": "ít đá" });
    let bread = json!({ "itemId": food["id"], "variantId": food["variants"][0]["id"] });

    // Đơn 1: trà + bánh, đã gửi. Đơn 2: trà chưa gửi. Đơn 3: trà đã gửi rồi huỷ đơn. Đơn 4: trà đã gửi rồi huỷ món.
    // Đơn 5: mang đi trả tiền trước (tự gửi bếp) → đơn `paid` vẫn hiện.
    let new_order = |lines: Value| open_order(&ctx, owner, &shop, json!({ "type": "takeaway", "lines": lines }));
    let (_, o1) = new_order(json!([tea, bread])).await;
    let (status, o1) = order_action(&ctx, owner, &o1, "send", json!({ "version": o1["version"] })).await;
    assert_eq!(status, StatusCode::OK, "{o1}");
    let (_, o2) = new_order(json!([tea])).await;
    let (_, o3) = new_order(json!([tea])).await;
    let (_, o3) = order_action(&ctx, owner, &o3, "send", json!({ "version": o3["version"] })).await;
    let (status, _) = order_action(
        &ctx,
        owner,
        &o3,
        "cancel",
        json!({ "version": o3["version"], "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, o4) = new_order(json!([tea])).await;
    let (_, o4) = order_action(&ctx, owner, &o4, "send", json!({ "version": o4["version"] })).await;
    let void_path = format!("lines/{}/void", o4["lines"][0]["id"].as_str().unwrap());
    let (status, _) = order_action(
        &ctx,
        owner,
        &o4,
        &void_path,
        json!({ "version": o4["version"], "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, o5) = new_order(json!([tea])).await;
    let (status, o5) = order_action(
        &ctx,
        owner,
        &o5,
        "pay",
        json!({ "version": o5["version"], "payments": [{ "method": "transfer", "amount": o5["total"] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o5}");
    assert_eq!(o5["status"], "paid");

    // Thiếu trạm → 400. Trạm "Trà sữa": đơn 1 và 5, chỉ món của trạm, đơn gửi sớm trước.
    let (status, _) = shop_get(&ctx, &staff, &shop, "kitchen").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, board) = kitchen(&ctx, &staff, &shop, &menu.station).await;
    assert_eq!(status, StatusCode::OK, "{board}");
    let code = |o: &Value| o["code"].as_str().unwrap().to_owned();
    let tea_name = "Trà sữa".to_owned();
    assert_eq!(
        kitchen_items(&board, "pending"),
        [(code(&o1), vec![tea_name.clone()]), (code(&o5), vec![tea_name.clone()])]
    );
    assert!(kitchen_items(&board, "done").is_empty());
    let first = &board["pending"][0];
    assert_eq!(first["type"], "takeaway");
    assert_eq!(first["lines"][0]["note"], "ít đá");
    assert_eq!(first["lines"][0]["variantName"], "M");
    assert_eq!(first["lines"][0]["options"][0]["optionName"], "100%");
    assert!(first["lines"][0]["sentAt"].is_string());
    assert!(board["now"].is_string());
    let (_, board_food) = kitchen(&ctx, &staff, &shop, &other_station).await;
    assert_eq!(
        kitchen_items(&board_food, "pending"),
        [(code(&o1), vec!["Bánh mì".to_owned()])]
    );

    // Món chưa gửi / đơn đã huỷ / món đã huỷ: 409.
    for (order, line) in [(&o2, &o2["lines"][0]), (&o3, &o3["lines"][0]), (&o4, &o4["lines"][0])] {
        let (status, body) = line_done(&ctx, &staff, order, line["id"].as_str().unwrap(), true).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
    }

    // Nhân viên đánh dấu xong, không cần / không đổi `version` của đơn.
    let tea_line = board["pending"][0]["lines"][0]["id"].as_str().unwrap().to_owned();
    let (status, _) = line_done(&ctx, &staff, &o1, &tea_line, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = line_done(&ctx, &staff, &o1, &tea_line, true).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let order_path = format!("/api/orders/{}", o1["id"].as_str().unwrap());
    let (_, fresh) = call(&ctx.app, Method::GET, &order_path, Some(owner), None).await;
    assert_eq!(fresh["version"], o1["version"]);
    let done_line = fresh["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == tea_line.as_str())
        .unwrap();
    assert_eq!(done_line["status"], "done");
    assert!(done_line["doneAt"].is_string());
    let (_, board) = kitchen(&ctx, &staff, &shop, &menu.station).await;
    assert_eq!(kitchen_items(&board, "pending"), [(code(&o5), vec![tea_name.clone()])]);
    assert_eq!(kitchen_items(&board, "done"), [(code(&o1), vec![tea_name.clone()])]);
    assert!(board["done"][0]["lines"][0]["doneAt"].is_string());

    // Hoàn tác trong 30 phút: về `sent`; hoàn tác món chưa xong → 409.
    let (status, _) = line_done(&ctx, &staff, &o1, &tea_line, false).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = line_done(&ctx, &staff, &o1, &tea_line, false).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, board) = kitchen(&ctx, &staff, &shop, &menu.station).await;
    assert_eq!(kitchen_items(&board, "pending").len(), 2);
    assert!(kitchen_items(&board, "done").is_empty());

    // Xong quá 30 phút: không còn ở "Vừa xong", hoàn tác → 409.
    let (status, _) = line_done(&ctx, &staff, &o1, &tea_line, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    sqlx::query("UPDATE order_lines SET done_at = now() - interval '31 minutes' WHERE id = $1")
        .bind(tea_line.parse::<Uuid>().unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (status, body) = line_done(&ctx, &staff, &o1, &tea_line, false).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (_, board) = kitchen(&ctx, &staff, &shop, &menu.station).await;
    assert!(kitchen_items(&board, "done").is_empty());

    // Xong cả đơn theo trạm: chỉ món của trạm đó; lần hai → 409; đơn đã huỷ → 409.
    let (status, body) = order_action(&ctx, &staff, &o1, "done", json!({ "stationId": other_station })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["done"], 1);
    let (status, _) = order_action(&ctx, &staff, &o1, "done", json!({ "stationId": other_station })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = order_action(&ctx, &staff, &o3, "done", json!({ "stationId": menu.station })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, board_food) = kitchen(&ctx, &staff, &shop, &other_station).await;
    assert!(kitchen_items(&board_food, "pending").is_empty());
    assert_eq!(
        kitchen_items(&board_food, "done"),
        [(code(&o1), vec!["Bánh mì".to_owned()])]
    );
}

#[tokio::test]
async fn kitchen_is_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let shop_a = first_shop(&ctx, &a).await;
    let shop_b = first_shop(&ctx, &b).await;
    let menu_a = seed_order_menu(&ctx, &a).await;
    let menu_b = seed_order_menu(&ctx, &b).await;
    let (_, order) = open_order(
        &ctx,
        &a.owner_token,
        &shop_a,
        json!({ "type": "takeaway",
                "lines": [{ "itemId": menu_a.item, "variantId": menu_a.m, "optionIds": [menu_a.sugar] }] }),
    )
    .await;
    let (status, order) = order_action(&ctx, &a.owner_token, &order, "send", json!({ "version": 1 })).await;
    assert_eq!(status, StatusCode::OK, "{order}");
    let line = order["lines"][0]["id"].as_str().unwrap().to_owned();

    // Nhân viên chỉ được gán quán 2 của A: không thấy / không sửa món ở quán 1 (404 như không tồn tại).
    let (status, shop2) = call(
        &ctx.app,
        Method::POST,
        "/api/shops",
        Some(&a.owner_token),
        Some(json!({ "name": "Quán 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let other_staff = user_token(&ctx, &a, "nv2", "Staff", vec![shop2["id"].as_str().unwrap()]).await;
    let (status, _) = kitchen(&ctx, &other_staff, &shop_a, &menu_a.station).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = line_done(&ctx, &other_staff, &order, &line, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = order_action(
        &ctx,
        &other_staff,
        &order,
        "done",
        json!({ "stationId": menu_a.station }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Cửa hàng B: quán, đơn, món, trạm của A như không tồn tại.
    let bt = b.owner_token.as_str();
    let (status, _) = kitchen(&ctx, bt, &shop_a, &menu_a.station).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = kitchen(&ctx, bt, &shop_b, &menu_a.station).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = line_done(&ctx, bt, &order, &line, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = order_action(&ctx, bt, &order, "done", json!({ "stationId": menu_b.station })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, board) = kitchen(&ctx, bt, &shop_b, &menu_b.station).await;
    assert_eq!(status, StatusCode::OK);
    assert!(kitchen_items(&board, "pending").is_empty());

    // Món của A vẫn chờ.
    let (_, board) = kitchen(&ctx, &a.owner_token, &shop_a, &menu_a.station).await;
    assert_eq!(board["pending"][0]["lines"][0]["id"], line.as_str());
}

// ----------------------------------------------------------------------
// Sửa tên / SĐT khách của đơn đang mở (docs/plans/orders.md, việc T6).

#[tokio::test]
async fn order_customer_note_is_editable() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let order = takeaway_order(&ctx, &staff, &shop, &menu).await;
    assert_eq!(order["customerNote"], Value::Null);

    // Nhân viên sửa được; version tăng.
    let (status, edited) = order_action(
        &ctx,
        &staff,
        &order,
        "customer",
        json!({ "version": 1, "customerNote": "  Chị Lan 0901234567 " }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["customerNote"], "Chị Lan 0901234567");
    assert_eq!(edited["version"], 2);

    // Version cũ → 409; quá 100 ký tự → 400.
    let (status, _) = order_action(
        &ctx,
        &staff,
        &order,
        "customer",
        json!({ "version": 1, "customerNote": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let long = "x".repeat(101);
    let (status, _) = order_action(
        &ctx,
        &staff,
        &order,
        "customer",
        json!({ "version": 2, "customerNote": long }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Chuỗi rỗng là xoá.
    let (status, cleared) = order_action(
        &ctx,
        &staff,
        &order,
        "customer",
        json!({ "version": 2, "customerNote": "" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["customerNote"], Value::Null);
    assert_eq!(cleared["version"], 3);

    // Cửa hàng khác: 404.
    let (status, _) = order_action(
        &ctx,
        &b.owner_token,
        &order,
        "customer",
        json!({ "version": 3, "customerNote": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Đơn đã trả: khoá (409).
    let (status, paid) = order_action(
        &ctx,
        &staff,
        &order,
        "pay",
        json!({ "version": 3, "payments": [{ "method": "transfer", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    let (status, _) = order_action(
        &ctx,
        &staff,
        &order,
        "customer",
        json!({ "version": paid["version"], "customerNote": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

// ----------------------------------------------------------------------
// Giới hạn đăng nhập / đổi mật khẩu sai (docs/plans/login-limit.md).
// Router gọi trực tiếp không có `ConnectInfo`: test tự chèn extension để giả IP người gọi.

async fn call_from(
    ctx: &Ctx,
    ip: &str,
    path: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut req = Request::builder()
        .method(Method::POST)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let mut req = req.body(Body::from(body.to_string())).unwrap();
    let addr: std::net::SocketAddr = format!("{ip}:40000").parse().unwrap();
    req.extensions_mut().insert(axum::extract::ConnectInfo(addr));
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
    (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn login_from(
    ctx: &Ctx,
    ip: &str,
    code: &str,
    username: &str,
    password: &str,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    call_from(
        ctx,
        ip,
        "/api/auth/login",
        None,
        json!({ "tenantCode": code, "username": username, "password": password }),
    )
    .await
}

fn assert_throttled(status: StatusCode, headers: &axum::http::HeaderMap, body: &Value) {
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["code"], "too_many_attempts");
    assert_eq!(body["message"], "Bạn đã nhập sai quá nhiều lần. Thử lại sau 15 phút.");
    let retry: u64 = headers["retry-after"].to_str().unwrap().parse().unwrap();
    assert!((1..=900).contains(&retry), "Retry-After = {retry}");
}

#[tokio::test]
async fn login_throttle_per_account_and_ip() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let (_, staff_temp) = create_staff(&ctx, &t.owner_token, "nv-throttle", vec![]).await;
    let ip_a = "10.1.0.1";

    // 5 lần sai từ máy A → lần 6, kể cả đúng mật khẩu, bị chặn.
    for _ in 0..5 {
        let (status, _, _) = login_from(&ctx, ip_a, &t.code, "chu", "sai-mat-khau-1").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, headers, body) = login_from(&ctx, ip_a, &t.code, "chu", "chu-pass-123").await;
    assert_throttled(status, &headers, &body);

    // Tài khoản khác cùng máy, và cùng tài khoản từ máy khác vẫn đăng nhập được.
    let (status, _, body) = login_from(&ctx, ip_a, &t.code, "nv-throttle", &staff_temp).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = login_from(&ctx, "10.1.0.2", &t.code, "chu", "chu-pass-123").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Tên đăng nhập không tồn tại bị chặn y như tài khoản thật.
    for _ in 0..5 {
        let (status, _, body) = login_from(&ctx, ip_a, &t.code, "khong-co-ai", "sai-mat-khau-1").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["message"], "Mã cửa hàng, tên đăng nhập hoặc mật khẩu không đúng.");
    }
    let (status, headers, body) = login_from(&ctx, ip_a, &t.code, "khong-co-ai", "sai-mat-khau-1").await;
    assert_throttled(status, &headers, &body);

    // Nhật ký cửa hàng: một dòng `login.throttled` mỗi lần bắt đầu chặn, không chứa mật khẩu.
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT actor_label, changes::text FROM audit_log WHERE action = 'login.throttled' ORDER BY id")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].0, "chu");
    assert_eq!(rows[1].0, "khong-co-ai");
    for (_, changes) in &rows {
        let changes: Value = serde_json::from_str(changes).unwrap();
        assert_eq!(changes, json!({ "scope": "acct_ip", "ip": ip_a }));
    }
}

#[tokio::test]
async fn login_success_clears_counter_and_ip_limit() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let ip = "10.2.0.1";

    // Đúng mật khẩu xoá bộ đếm `acct-ip`: 4 sai + 1 đúng + 4 sai vẫn chưa bị chặn.
    for round in 0..2 {
        for _ in 0..4 {
            let (status, _, _) = login_from(&ctx, ip, &t.code, "chu", "sai-mat-khau-1").await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "vòng {round}");
        }
        let (status, _, body) = login_from(&ctx, ip, &t.code, "chu", "chu-pass-123").await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    // Một máy dò nhiều tài khoản / mã cửa hàng không tồn tại: tổng 30 lần sai → máy đó bị chặn.
    let ip_b = "10.2.0.2";
    for i in 0..30 {
        let (status, _, _) = login_from(&ctx, ip_b, &format!("khong-co-{i}"), "chu", "sai-mat-khau-1").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "lần {i}");
    }
    let (status, headers, body) = login_from(&ctx, ip_b, &t.code, "chu", "chu-pass-123").await;
    assert_throttled(status, &headers, &body);
    // Máy khác không ảnh hưởng.
    let (status, _, body) = login_from(&ctx, "10.2.0.3", &t.code, "chu", "chu-pass-123").await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn platform_login_and_change_password_throttle() {
    let Some(ctx) = setup().await else { return };
    let username = format!("root-{}", short());
    let hash = bcrypt::hash("platform-pass-1", 4).unwrap();
    sqlx::query("INSERT INTO platform_users (id, username, display_name, password_hash) VALUES ($1, $2, 'Test', $3)")
        .bind(Uuid::new_v4())
        .bind(&username)
        .bind(hash)
        .execute(&ctx.pool)
        .await
        .unwrap();
    let ip = "10.3.0.1";
    let platform_login = |ip: &'static str, password: &'static str| {
        let username = username.clone();
        let ctx = &ctx;
        async move {
            call_from(
                ctx,
                ip,
                "/api/platform/auth/login",
                None,
                json!({ "username": username, "password": password }),
            )
            .await
        }
    };
    for _ in 0..5 {
        let (status, _, _) = platform_login(ip, "sai-mat-khau-1").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, headers, body) = platform_login(ip, "platform-pass-1").await;
    assert_throttled(status, &headers, &body);
    let (status, _, body) = platform_login("10.3.0.2", "platform-pass-1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = body["accessToken"].as_str().unwrap().to_owned();

    // Nhật ký nền tảng (tenant_id NULL, đọc được khi chưa đặt tenant).
    let changes: Vec<String> = sqlx::query_scalar(
        "SELECT changes::text FROM audit_log WHERE action = 'platform.login_throttled' AND actor_label = $1",
    )
    .bind(&username)
    .fetch_all(&ctx.pool)
    .await
    .unwrap();
    assert_eq!(changes.len(), 1);
    assert!(!changes[0].contains("platform-pass") && !changes[0].contains("sai-mat-khau"));

    // Đổi mật khẩu nền tảng: 5 lần sai mật khẩu hiện tại → 429.
    for _ in 0..5 {
        let (status, _, _) = call_from(
            &ctx,
            ip,
            "/api/platform/me/password",
            Some(&token),
            json!({ "currentPassword": "sai-mat-khau-1", "newPassword": "platform-pass-2" }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, headers, body) = call_from(
        &ctx,
        ip,
        "/api/platform/me/password",
        Some(&token),
        json!({ "currentPassword": "platform-pass-1", "newPassword": "platform-pass-2" }),
    )
    .await;
    assert_throttled(status, &headers, &body);

    // Đổi mật khẩu cửa hàng: tương tự.
    let t = new_tenant(&ctx).await;
    for _ in 0..5 {
        let (status, _, _) = call_from(
            &ctx,
            ip,
            "/api/me/password",
            Some(&t.owner_token),
            json!({ "currentPassword": "sai-mat-khau-1", "newPassword": "chu-pass-456" }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, headers, body) = call_from(
        &ctx,
        ip,
        "/api/me/password",
        Some(&t.owner_token),
        json!({ "currentPassword": "chu-pass-123", "newPassword": "chu-pass-456" }),
    )
    .await;
    assert_throttled(status, &headers, &body);
}

// ----------------------------------------------------------------------
// Kho 3a, T1 (docs/plans/inventory.md): nguyên liệu, nhà cung cấp, công thức, mức tồn tối thiểu.

async fn owner_call(ctx: &Ctx, t: &Tenant, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    call(&ctx.app, method, path, Some(&t.owner_token), body).await
}

async fn new_ingredient(ctx: &Ctx, t: &Tenant, name: &str, base_unit: &str) -> String {
    let (status, body) = owner_call(
        ctx,
        t,
        Method::POST,
        "/api/ingredients",
        Some(json!({ "name": name, "baseUnit": base_unit })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

async fn new_shop(ctx: &Ctx, t: &Tenant, name: &str) -> String {
    let (status, body) = owner_call(ctx, t, Method::POST, "/api/shops", Some(json!({ "name": name }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

/// Ghi thẳng một phiếu nhập đã hoàn tất + biến động kho (API phiếu là việc T2) để thử luật cần "đã có biến động".
async fn seed_movement(ctx: &Ctx, t: &Tenant, shop: &str, ingredient: &str) -> Uuid {
    let shop: Uuid = shop.parse().unwrap();
    let ingredient: Uuid = ingredient.parse().unwrap();
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    let owner: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE role = 'Owner' LIMIT 1")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO shop_stock (tenant_id, shop_id, ingredient_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(t.id)
    .bind(shop)
    .bind(ingredient)
    .execute(&mut *tx)
    .await
    .unwrap();
    let doc = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO stock_docs (id, tenant_id, shop_id, kind, business_date, code, status, created_by, \
           completed_by, completed_at) \
         VALUES ($1, $2, $3, 'receipt', current_date, $4, 'done', $5, $5, now())",
    )
    .bind(doc)
    .bind(t.id)
    .bind(shop)
    .bind(format!("NK-{}", short()))
    .bind(owner)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO stock_doc_lines (id, tenant_id, doc_id, ingredient_id, input_quantity, quantity, amount, value) \
         VALUES ($1, $2, $3, $4, 1000, 1000, 30000, 30000)",
    )
    .bind(Uuid::new_v4())
    .bind(t.id)
    .bind(doc)
    .bind(ingredient)
    .execute(&mut *tx)
    .await
    .unwrap();
    let movement = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO stock_movements (id, tenant_id, shop_id, ingredient_id, kind, quantity_delta, value_delta, \
           doc_id, created_by) VALUES ($1, $2, $3, $4, 'receipt', 1000, 30000, $5, $6)",
    )
    .bind(movement)
    .bind(t.id)
    .bind(shop)
    .bind(ingredient)
    .bind(doc)
    .bind(owner)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("UPDATE shop_stock SET quantity = quantity + 1000, value = value + 30000 WHERE shop_id = $1 AND ingredient_id = $2")
        .bind(shop)
        .bind(ingredient)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    movement
}

#[tokio::test]
async fn ingredients_and_suppliers() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let manager = user_token(&ctx, &a, "quanly", "Manager", vec![&shop]).await;
    let staff = user_token(&ctx, &a, "nhanvien", "Staff", vec![&shop]).await;

    // Tạo nguyên liệu kèm đơn vị nhập.
    let (status, milk) = owner_call(
        &ctx,
        &a,
        Method::POST,
        "/api/ingredients",
        Some(json!({ "name": " Sữa tươi ", "baseUnit": "ml", "units": [{ "name": "hộp", "factor": 1000 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{milk}");
    assert_eq!(milk["name"], "Sữa tươi");
    assert_eq!(milk["baseUnit"], "ml");
    assert_eq!(milk["active"], true);
    assert_eq!(milk["units"][0]["name"], "hộp");
    assert_eq!(milk["units"][0]["factor"], 1000);
    let milk_id = milk["id"].as_str().unwrap().to_owned();

    // Đầu vào sai.
    for body in [
        json!({ "name": "sữa TƯƠI", "baseUnit": "ml" }),
        json!({ "name": "Đường", "baseUnit": "kg" }),
        json!({ "name": "Đường" }),
        json!({ "name": "Đường", "baseUnit": "g", "units": [{ "name": "bao", "factor": 1 }] }),
        json!({ "name": "Đường", "baseUnit": "g", "units": [{ "name": "bao", "factor": 2 }, { "name": "BAO", "factor": 3 }] }),
    ] {
        let (status, res) = owner_call(&ctx, &a, Method::POST, "/api/ingredients", Some(body.clone())).await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::CONFLICT,
            "{body} → {status} {res}"
        );
    }

    // Xem: mọi vai trò; sửa: chỉ Chủ quán.
    for token in [&manager, &staff] {
        let (status, list) = call(&ctx.app, Method::GET, "/api/ingredients", Some(token), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(list.as_array().unwrap().len(), 1);
        let (status, _) = call(
            &ctx.app,
            Method::POST,
            "/api/ingredients",
            Some(token),
            Some(json!({ "name": "Trà", "baseUnit": "g" })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = call(
            &ctx.app,
            Method::PATCH,
            &format!("/api/ingredients/{milk_id}"),
            Some(token),
            Some(json!({ "name": "Sữa" })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    // PATCH thay cả danh sách đơn vị; trường thiếu giữ nguyên.
    let (status, body) = owner_call(
        &ctx,
        &a,
        Method::PATCH,
        &format!("/api/ingredients/{milk_id}"),
        Some(json!({ "units": [{ "name": "thùng", "factor": 12000 }, { "name": "hộp", "factor": 1000 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["name"], "Sữa tươi");
    let units: Vec<&str> = body["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["name"].as_str().unwrap())
        .collect();
    assert_eq!(units, vec!["thùng", "hộp"]);

    // Q15: đổi đơn vị gốc được khi chưa có biến động; có rồi thì chặn.
    let (status, body) = owner_call(
        &ctx,
        &a,
        Method::PATCH,
        &format!("/api/ingredients/{milk_id}"),
        Some(json!({ "baseUnit": "g" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["baseUnit"], "g");
    let movement = seed_movement(&ctx, &a, &shop, &milk_id).await;
    let (status, body) = owner_call(
        &ctx,
        &a,
        Method::PATCH,
        &format!("/api/ingredients/{milk_id}"),
        Some(json!({ "baseUnit": "ml" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    // Gửi lại đúng đơn vị đang dùng thì không sao.
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PATCH,
        &format!("/api/ingredients/{milk_id}"),
        Some(json!({ "baseUnit": "g", "name": "Sữa tươi" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Sổ biến động chỉ INSERT: UPDATE / DELETE bị trigger chặn, kể cả với role chủ bảng.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let res = sqlx::query("UPDATE stock_movements SET quantity_delta = 0 WHERE id = $1")
        .bind(movement)
        .execute(&mut *tx)
        .await;
    assert!(res.is_err(), "UPDATE phải bị chặn");
    tx.rollback().await.unwrap();
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let res = sqlx::query("DELETE FROM stock_movements WHERE id = $1")
        .bind(movement)
        .execute(&mut *tx)
        .await;
    assert!(res.is_err(), "DELETE phải bị chặn");
    tx.rollback().await.unwrap();
    let count: i64 = {
        let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
        sqlx::query_scalar("SELECT count(*) FROM stock_movements WHERE id = $1")
            .bind(movement)
            .fetch_one(&mut *tx)
            .await
            .unwrap()
    };
    assert_eq!(count, 1);

    // Nhà cung cấp: xem Quản lý trở lên, sửa Chủ quán.
    let (status, sup) = owner_call(
        &ctx,
        &a,
        Method::POST,
        "/api/suppliers",
        Some(json!({ "name": "Vinamilk", "phone": "0901 234 567", "note": "Giao thứ 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{sup}");
    let sup_id = sup["id"].as_str().unwrap().to_owned();
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::POST,
        "/api/suppliers",
        Some(json!({ "name": "VINAMILK" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, list) = call(&ctx.app, Method::GET, "/api/suppliers", Some(&manager), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (status, _) = call(&ctx.app, Method::GET, "/api/suppliers", Some(&staff), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &format!("/api/suppliers/{sup_id}"),
        Some(&manager),
        Some(json!({ "active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = owner_call(
        &ctx,
        &a,
        Method::PATCH,
        &format!("/api/suppliers/{sup_id}"),
        Some(json!({ "phone": "", "active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["phone"], Value::Null);
    assert_eq!(body["note"], "Giao thứ 2");
    assert_eq!(body["active"], false);

    // Nhật ký.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE action LIKE 'ingredient.%' OR action LIKE 'supplier.%' ORDER BY id",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        actions,
        vec![
            "ingredient.create",
            "ingredient.update",
            "ingredient.update",
            "ingredient.update",
            "supplier.create",
            "supplier.update"
        ]
    );
}

#[tokio::test]
async fn recipes_rules_and_permissions() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let manager = user_token(&ctx, &a, "quanly", "Manager", vec![&shop]).await;
    let staff = user_token(&ctx, &a, "nhanvien", "Staff", vec![&shop]).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let pearl = new_ingredient(&ctx, &a, "Trân châu", "g").await;

    let put = |token: String, path: String, body: Value| {
        let app = ctx.app.clone();
        async move { call(&app, Method::PUT, &path, Some(&token), Some(body)).await }
    };
    let variant_path = format!("/api/variants/{}/recipe", menu.m);
    let option_path = format!("/api/options/{}/recipe", menu.pearl);

    // Size M: 150 ml sữa + 30 g trân châu; tuỳ chọn "Trân châu": thêm 50 g.
    let (status, body) = put(
        a.owner_token.clone(),
        variant_path.clone(),
        json!({ "lines": [{ "ingredientId": milk, "quantity": 150 }, { "ingredientId": pearl, "quantity": 30 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["hasRecipe"], true);
    assert_eq!(body["lines"][0]["ingredientName"], "Sữa");
    assert_eq!(body["lines"][0]["baseUnit"], "ml");
    assert_eq!(body["lines"][0]["quantity"], 150);
    let (status, body) = put(
        a.owner_token.clone(),
        option_path.clone(),
        json!({ "lines": [{ "ingredientId": pearl, "quantity": 50 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Đầu vào sai: trùng nguyên liệu, lượng 0, nguyên liệu không có, đích không có.
    for lines in [
        json!([{ "ingredientId": milk, "quantity": 1 }, { "ingredientId": milk, "quantity": 2 }]),
        json!([{ "ingredientId": milk, "quantity": 0 }]),
        json!([{ "ingredientId": Uuid::new_v4(), "quantity": 1 }]),
    ] {
        let (status, _) = put(a.owner_token.clone(), variant_path.clone(), json!({ "lines": lines })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{lines}");
    }
    let (status, _) = put(
        a.owner_token.clone(),
        format!("/api/variants/{}/recipe", Uuid::new_v4()),
        json!({ "lines": [] }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Đích là tuỳ chọn thì id size không hợp lệ (và ngược lại).
    let (status, _) = put(
        a.owner_token.clone(),
        format!("/api/options/{}/recipe", menu.m),
        json!({ "lines": [] }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Quyền: Quản lý xem được, không sửa; Nhân viên không xem.
    let (status, _) = put(manager.clone(), variant_path.clone(), json!({ "lines": [] })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&ctx.app, Method::GET, "/api/recipes", Some(&staff), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, recipes) = call(&ctx.app, Method::GET, "/api/recipes", Some(&manager), None).await;
    assert_eq!(status, StatusCode::OK, "{recipes}");
    let item = &recipes["items"][0];
    assert_eq!(item["id"], menu.item.as_str());
    assert_eq!(item["variants"][0]["hasRecipe"], true);
    assert_eq!(item["variants"][0]["lines"].as_array().unwrap().len(), 2);
    assert_eq!(item["variants"][1]["hasRecipe"], false);
    let topping = recipes["optionGroups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["name"] == "Topping")
        .unwrap();
    assert_eq!(topping["options"][0]["lines"][0]["quantity"], 50);
    assert_eq!(topping["options"][1]["hasRecipe"], false);

    // Q23: không ngừng dùng nguyên liệu còn trong công thức (size hoặc tuỳ chọn).
    let deactivate = |id: &str| {
        let path = format!("/api/ingredients/{id}");
        let (ctx, a) = (&ctx, &a);
        async move { owner_call(ctx, a, Method::PATCH, &path, Some(json!({ "active": false }))).await }
    };
    let (status, _) = deactivate(&pearl).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = put(
        a.owner_token.clone(),
        variant_path.clone(),
        json!({ "lines": [{ "ingredientId": milk, "quantity": 200 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = deactivate(&pearl).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "còn trong công thức tuỳ chọn");
    let (status, _) = put(a.owner_token.clone(), option_path.clone(), json!({ "lines": [] })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = deactivate(&pearl).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Nguyên liệu đã ngừng không thêm vào công thức được.
    let (status, _) = put(
        a.owner_token.clone(),
        option_path.clone(),
        json!({ "lines": [{ "ingredientId": pearl, "quantity": 10 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Q24: nhật ký `recipe.update` ghi cũ → mới.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let changes: Value = sqlx::query_scalar(
        "SELECT changes FROM audit_log WHERE action = 'recipe.update' AND target_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(&menu.m)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(changes["lines"]["from"].as_array().unwrap().len(), 2);
    assert_eq!(changes["lines"]["to"][0]["quantity"], 200);
    assert_eq!(changes["lines"]["to"][0]["ingredientName"], "Sữa");

    // Dòng công thức thuộc đúng một đích (ràng buộc DB).
    let ingredient: Uuid = milk.parse().unwrap();
    let variant: Uuid = menu.m.parse().unwrap();
    let option: Uuid = menu.jelly.parse().unwrap();
    for (v, o) in [(Some(variant), Some(option)), (None, None)] {
        let res = sqlx::query(
            "INSERT INTO recipe_lines (id, tenant_id, variant_id, option_id, ingredient_id, quantity) \
             VALUES ($1, $2, $3, $4, $5, 1)",
        )
        .bind(Uuid::new_v4())
        .bind(a.id)
        .bind(v)
        .bind(o)
        .bind(ingredient)
        .execute(&mut *tx)
        .await;
        assert!(res.is_err(), "{v:?} {o:?}");
        tx.rollback().await.unwrap();
        tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    }
}

#[tokio::test]
async fn stock_min_per_shop() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop1 = first_shop(&ctx, &a).await;
    let shop2 = new_shop(&ctx, &a, "Quán 2").await;
    let manager = user_token(&ctx, &a, "quanly", "Manager", vec![&shop1]).await;
    let staff = user_token(&ctx, &a, "nhanvien", "Staff", vec![&shop1]).await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;

    let patch = |token: &str, shop: &str, ingredient: &str, body: Value| {
        let (app, token, path) = (
            ctx.app.clone(),
            token.to_owned(),
            format!("/api/shops/{shop}/stock/{ingredient}"),
        );
        async move { call(&app, Method::PATCH, &path, Some(&token), Some(body)).await }
    };

    // Quản lý được gán: đặt được, tạo dòng tồn.
    let (status, body) = patch(&manager, &shop1, &milk, json!({ "minQuantity": 2000 })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["minQuantity"], 2000);
    // Quán không được gán: 404; Nhân viên: 403; số âm: 400; nguyên liệu không có: 404.
    let (status, _) = patch(&manager, &shop2, &milk, json!({ "minQuantity": 1 })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = patch(&staff, &shop1, &milk, json!({ "minQuantity": 1 })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = patch(&manager, &shop1, &milk, json!({ "minQuantity": -1 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = patch(
        &manager,
        &shop1,
        &Uuid::new_v4().to_string(),
        json!({ "minQuantity": 1 }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Chủ quán: mọi quán; `null` bỏ mức tối thiểu.
    let (status, _) = patch(&a.owner_token, &shop2, &milk, json!({ "minQuantity": 500 })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = patch(&a.owner_token, &shop1, &milk, json!({ "minQuantity": null })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["minQuantity"], Value::Null);

    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let rows: Vec<(Uuid, Option<i64>, i64)> =
        sqlx::query_as("SELECT shop_id, min_quantity, quantity FROM shop_stock ORDER BY min_quantity NULLS FIRST")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], (shop1.parse().unwrap(), None, 0));
    assert_eq!(rows[1], (shop2.parse().unwrap(), Some(500), 0));
    let changes: Vec<Value> =
        sqlx::query_scalar("SELECT changes FROM audit_log WHERE action = 'stock.min' ORDER BY id")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert_eq!(changes.len(), 3);
    assert_eq!(changes[0]["minQuantity"], json!({ "from": null, "to": 2000 }));
    assert_eq!(changes[2]["minQuantity"], json!({ "from": 2000, "to": null }));
}

#[tokio::test]
async fn inventory_is_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let a_shop = first_shop(&ctx, &a).await;
    let b_shop = first_shop(&ctx, &b).await;
    let a_menu = seed_order_menu(&ctx, &a).await;
    let b_menu = seed_order_menu(&ctx, &b).await;
    let a_milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let b_milk = new_ingredient(&ctx, &b, "Sữa", "ml").await;
    let (_, a_sup) = owner_call(
        &ctx,
        &a,
        Method::POST,
        "/api/suppliers",
        Some(json!({ "name": "NCC A" })),
    )
    .await;
    let a_sup = a_sup["id"].as_str().unwrap().to_owned();
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PUT,
        &format!("/api/variants/{}/recipe", a_menu.m),
        Some(json!({ "lines": [{ "ingredientId": a_milk, "quantity": 100 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PUT,
        &format!("/api/options/{}/recipe", a_menu.pearl),
        Some(json!({ "lines": [{ "ingredientId": a_milk, "quantity": 10 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PATCH,
        &format!("/api/shops/{a_shop}/stock/{a_milk}"),
        Some(json!({ "minQuantity": 10 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    seed_movement(&ctx, &a, &a_shop, &a_milk).await;

    // Danh sách của B chỉ có của B.
    let (_, list) = owner_call(&ctx, &b, Method::GET, "/api/ingredients", None).await;
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![b_milk.as_str()]);
    let (_, list) = owner_call(&ctx, &b, Method::GET, "/api/suppliers", None).await;
    assert!(list.as_array().unwrap().is_empty());
    let (_, recipes) = owner_call(&ctx, &b, Method::GET, "/api/recipes", None).await;
    let items: Vec<&str> = recipes["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    assert_eq!(items, vec![b_menu.item.as_str()]);
    assert_eq!(recipes["items"][0]["variants"][0]["hasRecipe"], false);

    // B sửa chéo dữ liệu A: 404 như không tồn tại.
    let cases = [
        (
            Method::PATCH,
            format!("/api/ingredients/{a_milk}"),
            json!({ "name": "x" }),
        ),
        (Method::PATCH, format!("/api/suppliers/{a_sup}"), json!({ "name": "x" })),
        (
            Method::PUT,
            format!("/api/variants/{}/recipe", a_menu.m),
            json!({ "lines": [] }),
        ),
        (
            Method::PUT,
            format!("/api/options/{}/recipe", a_menu.pearl),
            json!({ "lines": [] }),
        ),
        (
            Method::PATCH,
            format!("/api/shops/{a_shop}/stock/{b_milk}"),
            json!({ "minQuantity": 1 }),
        ),
        (
            Method::PATCH,
            format!("/api/shops/{b_shop}/stock/{a_milk}"),
            json!({ "minQuantity": 1 }),
        ),
    ];
    for (method, path, body) in cases {
        let (status, res) = owner_call(&ctx, &b, method, &path, Some(body)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path} {res}");
    }
    // Công thức của B không trỏ được nguyên liệu của A.
    let (status, _) = owner_call(
        &ctx,
        &b,
        Method::PUT,
        &format!("/api/variants/{}/recipe", b_menu.m),
        Some(json!({ "lines": [{ "ingredientId": a_milk, "quantity": 1 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Từng bảng mới: trong transaction của B không thấy dòng nào của A, không ghi được dòng mang tenant A.
    let tables = [
        "ingredients",
        "ingredient_units",
        "suppliers",
        "recipe_lines",
        "shop_stock",
        "stock_doc_counters",
        "stock_docs",
        "stock_doc_lines",
        "stock_movements",
    ];
    let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
    for table in tables {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE tenant_id = $1"
        )))
        .bind(a.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let res = sqlx::query("INSERT INTO ingredients (id, tenant_id, name, base_unit) VALUES ($1, $2, 'lén', 'g')")
        .bind(Uuid::new_v4())
        .bind(a.id)
        .execute(&mut *tx)
        .await;
    assert!(res.is_err(), "RLS WITH CHECK phải chặn");
    tx.rollback().await.unwrap();
    // A vẫn thấy dữ liệu của mình (bảng có dữ liệu trong test này).
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    for table in [
        "ingredients",
        "suppliers",
        "recipe_lines",
        "shop_stock",
        "stock_docs",
        "stock_doc_lines",
        "stock_movements",
    ] {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert!(n > 0, "{table}");
    }
}

// ----------------------------------------------------------------------
// Kho 3a, T2 (docs/plans/inventory.md): phiếu kho, tồn, thẻ kho, trừ / đảo kho khi thanh toán / huỷ hoá đơn.

/// Dòng tồn của một nguyên liệu ở quán (GET /api/shops/{id}/stock).
async fn stock_of(ctx: &Ctx, token: &str, shop: &str, ingredient: &str) -> Value {
    let (status, rows) = shop_get(ctx, token, shop, "stock").await;
    assert_eq!(status, StatusCode::OK, "{rows}");
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["ingredientId"] == ingredient)
        .cloned()
        .unwrap()
}

/// (số lượng, giá trị) theo góc nhìn Chủ quán.
async fn qty_value(ctx: &Ctx, t: &Tenant, shop: &str, ingredient: &str) -> (i64, i64) {
    let row = stock_of(ctx, &t.owner_token, shop, ingredient).await;
    (row["quantity"].as_i64().unwrap(), row["value"].as_i64().unwrap())
}

async fn new_doc(ctx: &Ctx, token: &str, shop: &str, body: Value) -> (StatusCode, Value) {
    shop_post(ctx, token, shop, "stock-docs", body).await
}

/// POST `/api/stock-docs/{id}/<action>`.
async fn doc_action(ctx: &Ctx, token: &str, doc: &Value, action: &str, body: Value) -> (StatusCode, Value) {
    let path = format!("/api/stock-docs/{}/{action}", doc["id"].as_str().unwrap());
    call(&ctx.app, Method::POST, &path, Some(token), Some(body)).await
}

/// Quản lý tạo + hoàn tất phiếu nhập một dòng (đơn vị gốc).
async fn receive(ctx: &Ctx, token: &str, shop: &str, ingredient: &str, quantity: i64, amount: i64) -> Value {
    let (status, doc) = new_doc(
        ctx,
        token,
        shop,
        json!({ "kind": "receipt",
                "lines": [{ "ingredientId": ingredient, "inputQuantity": quantity, "amount": amount }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    let (status, done) = doc_action(ctx, token, &doc, "complete", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    done
}

#[tokio::test]
async fn stock_docs_cost_and_permissions() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop1 = first_shop(&ctx, &a).await;
    let shop2 = new_shop(&ctx, &a, "Quán 2").await;
    let manager = user_token(&ctx, &a, "quanly", "Manager", vec![&shop1]).await;
    let manager2 = user_token(&ctx, &a, "quanly2", "Manager", vec![&shop2]).await;
    let staff = user_token(&ctx, &a, "nhanvien", "Staff", vec![&shop1]).await;
    let (status, milk) = owner_call(
        &ctx,
        &a,
        Method::POST,
        "/api/ingredients",
        Some(json!({ "name": "Sữa", "baseUnit": "ml", "units": [{ "name": "hộp", "factor": 1000 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{milk}");
    let box_unit = milk["units"][0]["id"].clone();
    let milk = milk["id"].as_str().unwrap().to_owned();
    let (_, sup) = owner_call(&ctx, &a, Method::POST, "/api/suppliers", Some(json!({ "name": "NCC" }))).await;

    // Nhân viên: chỉ nháp kiểm / huỷ; không hoàn tất được.
    let receipt_body = json!({ "kind": "receipt", "supplierId": sup["id"], "supplierInvoiceNo": "HD01",
        "lines": [{ "ingredientId": milk, "unitId": box_unit, "inputQuantity": 2, "amount": 60000 }] });
    let (status, _) = new_doc(&ctx, &staff, &shop1, receipt_body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, count) = new_doc(
        &ctx,
        &staff,
        &shop1,
        json!({ "kind": "count", "lines": [{ "ingredientId": milk, "counted": 1 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{count}");
    assert_eq!(count["status"], "draft");
    assert!(count["code"].as_str().unwrap().starts_with("KK-"), "{count}");
    let (status, _) = doc_action(&ctx, &staff, &count, "complete", json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Quản lý quán khác: 404 ở quán không được gán.
    let (status, _) = new_doc(&ctx, &manager2, &shop1, receipt_body.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Đầu vào sai: NCC ở phiếu kiểm, dòng thiếu thành tiền, nguyên liệu trùng.
    let (status, _) = new_doc(
        &ctx,
        &manager,
        &shop1,
        json!({ "kind": "count", "supplierId": sup["id"], "lines": [] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = new_doc(
        &ctx,
        &manager,
        &shop1,
        json!({ "kind": "receipt", "lines": [{ "ingredientId": milk, "inputQuantity": 1 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = new_doc(
        &ctx,
        &manager,
        &shop1,
        json!({ "kind": "transfer", "toShopId": shop2,
                "lines": [{ "ingredientId": milk, "inputQuantity": 1 }, { "ingredientId": milk, "inputQuantity": 2 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Nhập 2 hộp (2.000 ml) 60.000 đ, rồi 1.000 ml 40.000 đ: bình quân.
    let (status, doc) = new_doc(&ctx, &manager, &shop1, receipt_body).await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    assert!(doc["code"].as_str().unwrap().starts_with("NK-"), "{doc}");
    assert_eq!(doc["lines"][0]["quantity"], 2000);
    assert_eq!(doc["lines"][0]["unitName"], "hộp");
    assert_eq!(doc["supplierName"], "NCC");
    // Hoàn tất xong thì khoá: không hoàn tất lại, không sửa / xoá.
    let (status, done) = doc_action(&ctx, &manager, &doc, "complete", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["status"], "done");
    assert_eq!(done["lines"][0]["value"], 60000);
    let (status, _) = doc_action(&ctx, &manager, &doc, "complete", json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let doc_path = format!("/api/stock-docs/{}", doc["id"].as_str().unwrap());
    let (status, _) = call(&ctx.app, Method::DELETE, &doc_path, Some(&manager), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &doc_path,
        Some(&manager),
        Some(json!({ "lines": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    receive(&ctx, &manager, &shop1, &milk, 1000, 40000).await;
    assert_eq!(qty_value(&ctx, &a, &shop1, &milk).await, (3000, 100000));
    let row = stock_of(&ctx, &manager, &shop1, &milk).await;
    assert_eq!(row["avgCostPerK"], 33333);
    // Nhân viên xem tồn nhưng không thấy giá trị / giá vốn / thành tiền.
    let row = stock_of(&ctx, &staff, &shop1, &milk).await;
    assert_eq!(row["quantity"], 3000);
    assert!(row["value"].is_null() && row["avgCostPerK"].is_null());
    let (status, seen) = call(&ctx.app, Method::GET, &doc_path, Some(&staff), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(seen["lines"][0]["amount"].is_null() && seen["totalAmount"].is_null());

    // Huỷ 500 ml (đổ): 100.000 × 500 / 3.000 = 16.666,7 → 16.667.
    let (status, waste) = new_doc(
        &ctx,
        &staff,
        &shop1,
        json!({ "kind": "waste", "lines": [{ "ingredientId": milk, "inputQuantity": 500, "reason": "spilled" }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{waste}");
    let (status, waste) = doc_action(&ctx, &manager, &waste, "complete", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{waste}");
    assert_eq!(waste["lines"][0]["value"], -16667);
    assert_eq!(qty_value(&ctx, &a, &shop1, &milk).await, (2500, 83333));

    // Kiểm kho (nháp của Nhân viên, tự sửa): số máy lấy lúc hoàn tất; thiếu 100 → 83.333 × 100 / 2.500 = 3.333.
    let count_path = format!("/api/stock-docs/{}", count["id"].as_str().unwrap());
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &count_path,
        Some(&staff),
        Some(json!({ "lines": [{ "ingredientId": milk, "counted": 2400 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, count) = doc_action(&ctx, &manager, &count, "complete", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{count}");
    assert_eq!(count["lines"][0]["expected"], 2500);
    assert_eq!(count["lines"][0]["value"], -3333);
    assert_eq!(qty_value(&ctx, &a, &shop1, &milk).await, (2400, 80000));

    // Huỷ phiếu huỷ hàng: đảo đúng số đã ghi; cần lý do; phiếu đã huỷ không huỷ lại.
    let (status, _) = doc_action(&ctx, &manager, &waste, "cancel", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = doc_action(&ctx, &staff, &waste, "cancel", json!({ "reason": "nhầm" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, cancelled) = doc_action(&ctx, &manager, &waste, "cancel", json!({ "reason": "Ghi nhầm" })).await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(cancelled["cancelReason"], "Ghi nhầm");
    let (status, _) = doc_action(&ctx, &manager, &waste, "cancel", json!({ "reason": "x" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(qty_value(&ctx, &a, &shop1, &milk).await, (2900, 96667));

    // Nháp: không huỷ (xoá thay); Nhân viên không sửa / xoá nháp của người khác; Quản lý xoá được.
    let (status, draft) = new_doc(
        &ctx,
        &staff,
        &shop1,
        json!({ "kind": "waste", "lines": [{ "ingredientId": milk, "inputQuantity": 1, "reason": "other",
                "note": "thử" }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    let (status, _) = doc_action(&ctx, &manager, &draft, "cancel", json!({ "reason": "x" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, other_draft) = new_doc(&ctx, &manager, &shop1, json!({ "kind": "count", "lines": [] })).await;
    assert_eq!(status, StatusCode::OK);
    let other_path = format!("/api/stock-docs/{}", other_draft["id"].as_str().unwrap());
    let (status, _) = call(&ctx.app, Method::DELETE, &other_path, Some(&staff), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = doc_action(&ctx, &manager, &other_draft, "complete", json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let draft_path = format!("/api/stock-docs/{}", draft["id"].as_str().unwrap());
    let (status, _) = call(&ctx.app, Method::DELETE, &draft_path, Some(&manager), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&ctx.app, Method::GET, &draft_path, Some(&manager), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Chuyển 400 ml sang quán 2: Quản lý chỉ cần ở quán gửi (Q29); quán nhận nhận đúng giá trị quán gửi trừ.
    let (status, transfer) = new_doc(
        &ctx,
        &manager,
        &shop1,
        json!({ "kind": "transfer", "toShopId": shop2, "lines": [{ "ingredientId": milk, "inputQuantity": 400 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{transfer}");
    assert!(transfer["code"].as_str().unwrap().starts_with("CK-"));
    let transfer_path = format!("/api/stock-docs/{}", transfer["id"].as_str().unwrap());
    // Nháp chuyển: quán nhận chưa thấy.
    let (status, _) = call(&ctx.app, Method::GET, &transfer_path, Some(&manager2), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, transfer) = doc_action(&ctx, &manager, &transfer, "complete", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{transfer}");
    assert_eq!(transfer["lines"][0]["value"], -13333);
    assert_eq!(qty_value(&ctx, &a, &shop1, &milk).await, (2500, 83334));
    assert_eq!(qty_value(&ctx, &a, &shop2, &milk).await, (400, 13333));
    let (status, _) = call(&ctx.app, Method::GET, &transfer_path, Some(&manager2), None).await;
    assert_eq!(status, StatusCode::OK);
    // Quản lý quán nhận không huỷ được (chỉ quán gửi).
    let (status, _) = doc_action(&ctx, &manager2, &transfer, "cancel", json!({ "reason": "x" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, list2) = shop_get(&ctx, &manager2, &shop2, "stock-docs").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list2["total"], 1);
    assert_eq!(list2["items"][0]["code"], transfer["code"]);
    let (status, card2) = shop_get(&ctx, &manager2, &shop2, &format!("stock/{milk}/movements")).await;
    assert_eq!(status, StatusCode::OK, "{card2}");
    assert_eq!(card2["items"][0]["kind"], "transfer_in");
    assert_eq!(card2["items"][0]["docCode"], transfer["code"]);
    assert_eq!(card2["items"][0]["balance"], 400);

    let (status, _) = doc_action(&ctx, &manager, &transfer, "cancel", json!({ "reason": "Chuyển nhầm" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(qty_value(&ctx, &a, &shop1, &milk).await, (2900, 96667));
    assert_eq!(qty_value(&ctx, &a, &shop2, &milk).await, (0, 0));

    // Thẻ kho quán 1: mới nhất trước, tồn sau mỗi biến động khớp tồn hiện tại; Nhân viên không thấy giá trị.
    let (status, card) = shop_get(&ctx, &staff, &shop1, &format!("stock/{milk}/movements?pageSize=3")).await;
    assert_eq!(status, StatusCode::OK, "{card}");
    // Nhập, nhập, huỷ, kiểm, đảo huỷ, chuyển đi, đảo chuyển.
    assert_eq!(card["total"], 7);
    assert_eq!(card["items"].as_array().unwrap().len(), 3);
    assert_eq!(card["items"][0]["kind"], "doc_reversal");
    assert_eq!(card["items"][0]["balance"], 2900);
    assert!(card["items"][0]["valueDelta"].is_null());
    let (_, card) = shop_get(&ctx, &manager, &shop1, &format!("stock/{milk}/movements")).await;
    assert_eq!(card["items"][0]["valueBalance"], 96667);
    assert_eq!(card["items"][6]["kind"], "receipt");
    assert_eq!(card["items"][6]["docCode"], doc["code"]);
    // Lọc danh sách phiếu.
    let (_, cancelled_list) = shop_get(&ctx, &staff, &shop1, "stock-docs?status=cancelled").await;
    assert_eq!(cancelled_list["total"], 2);
    let (_, receipts) = shop_get(&ctx, &manager, &shop1, "stock-docs?kind=receipt").await;
    assert_eq!(receipts["total"], 2);

    // Nhật ký: hoàn tất, huỷ, xoá nháp.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_log WHERE action LIKE 'stock_doc.%' ORDER BY id")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    for (action, n) in [
        ("stock_doc.complete", 5),
        ("stock_doc.cancel", 2),
        ("stock_doc.delete", 1),
    ] {
        assert_eq!(
            actions.iter().filter(|a| *a == action).count(),
            n,
            "{action} {actions:?}"
        );
    }
}

#[tokio::test]
async fn payment_deducts_stock_and_void_restores() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let manager = user_token(&ctx, &a, "quanly", "Manager", vec![&shop]).await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let pearl = new_ingredient(&ctx, &a, "Trân châu", "g").await;
    for (path, lines) in [
        (
            format!("/api/variants/{}/recipe", menu.m),
            json!([{ "ingredientId": milk, "quantity": 100 }]),
        ),
        (
            format!("/api/options/{}/recipe", menu.pearl),
            json!([{ "ingredientId": pearl, "quantity": 30 }, { "ingredientId": milk, "quantity": 10 }]),
        ),
    ] {
        let (status, body) = owner_call(&ctx, &a, Method::PUT, &path, Some(json!({ "lines": lines }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    receive(&ctx, &manager, &shop, &milk, 1000, 30000).await;
    receive(&ctx, &manager, &shop, &pearl, 500, 10000).await;

    // 2 ly M + trân châu (có công thức), 1 ly L (chưa có công thức: không trừ, Q7).
    let (status, order) = open_order(
        &ctx,
        &manager,
        &shop,
        json!({ "type": "takeaway", "lines": [
            { "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar, menu.pearl], "quantity": 2 },
            { "itemId": menu.item, "variantId": menu.l, "optionIds": [menu.sugar] },
        ] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    let (status, paid) = order_action(
        &ctx,
        &manager,
        &order,
        "pay",
        json!({ "version": order["version"], "payments": [{ "method": "transfer", "amount": order["amountDue"] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    // Sữa: (100 + 10) × 2 = 220 ml → 30 đ/ml = 6.600 đ. Trân châu: 30 × 2 = 60 g → 20 đ/g = 1.200 đ.
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (780, 23400));
    assert_eq!(qty_value(&ctx, &a, &shop, &pearl).await, (440, 8800));
    let (_, card) = shop_get(&ctx, &manager, &shop, &format!("stock/{milk}/movements")).await;
    assert_eq!(card["items"][0]["kind"], "sale");
    assert_eq!(card["items"][0]["orderCode"], order["code"]);
    assert_eq!(card["items"][0]["quantityDelta"], -220);

    // Huỷ hoá đơn: cộng lại đúng số đã trừ.
    let (status, voided) = order_action(
        &ctx,
        &manager,
        &paid,
        "void",
        json!({ "version": paid["version"], "reason": "Khách trả" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{voided}");
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (1000, 30000));
    assert_eq!(qty_value(&ctx, &a, &shop, &pearl).await, (500, 10000));
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let kinds: Vec<(String, i64)> =
        sqlx::query_as("SELECT kind, count(*) FROM stock_movements WHERE order_id = $1 GROUP BY kind ORDER BY kind")
            .bind(order["id"].as_str().unwrap().parse::<Uuid>().unwrap())
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert_eq!(kinds, vec![("sale".to_owned(), 2), ("sale_reversal".to_owned(), 2)]);
    tx.rollback().await.unwrap();

    // Đơn không có món nào có công thức: trả / huỷ không ghi biến động. Hết hàng vẫn bán (tồn âm).
    let (_, plain) = open_order(
        &ctx,
        &manager,
        &shop,
        json!({ "type": "takeaway", "lines": [{ "itemId": menu.item, "variantId": menu.l, "optionIds": [menu.sugar] }] }),
    )
    .await;
    let (status, plain_paid) = order_action(
        &ctx,
        &manager,
        &plain,
        "pay",
        json!({ "version": plain["version"], "payments": [{ "method": "transfer", "amount": plain["amountDue"] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = order_action(
        &ctx,
        &manager,
        &plain_paid,
        "void",
        json!({ "version": plain_paid["version"], "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, big) = open_order(
        &ctx,
        &manager,
        &shop,
        json!({ "type": "takeaway",
                "lines": [{ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar], "quantity": 12 }] }),
    )
    .await;
    let (status, _) = order_action(
        &ctx,
        &manager,
        &big,
        "pay",
        json!({ "version": big["version"], "payments": [{ "method": "transfer", "amount": big["amountDue"] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // 1.200 ml: 1.000 có tồn (30.000 đ) + 200 âm theo 30 đ/ml (6.000 đ).
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (-200, -6000));
    let row = stock_of(&ctx, &manager, &shop, &milk).await;
    assert_eq!(row["belowMin"], false);
}

#[tokio::test]
async fn concurrent_payments_keep_stock_consistent() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let tea = new_ingredient(&ctx, &a, "Trà", "g").await;
    // Hai nguyên liệu: mỗi thanh toán khoá cả hai dòng tồn (thứ tự cố định → không deadlock).
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PUT,
        &format!("/api/variants/{}/recipe", menu.m),
        Some(json!({ "lines": [{ "ingredientId": tea, "quantity": 5 }, { "ingredientId": milk, "quantity": 100 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    receive(&ctx, &a.owner_token, &shop, &milk, 10000, 300000).await;
    receive(&ctx, &a.owner_token, &shop, &tea, 1000, 50000).await;

    let mut orders = Vec::new();
    for _ in 0..8 {
        orders.push(takeaway_order(&ctx, &a.owner_token, &shop, &menu).await);
    }
    let mut set = tokio::task::JoinSet::new();
    for order in orders {
        let app = ctx.app.clone();
        let token = a.owner_token.clone();
        set.spawn(async move {
            let path = format!("/api/orders/{}/pay", order["id"].as_str().unwrap());
            call(
                &app,
                Method::POST,
                &path,
                Some(&token),
                Some(json!({ "version": order["version"], "payments": [{ "method": "transfer", "amount": 30000 }] })),
            )
            .await
        });
    }
    while let Some(res) = set.join_next().await {
        let (status, body) = res.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    // 8 × 100 ml × 30 đ = 24.000 đ; 8 × 5 g × 50 đ = 2.000 đ.
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (9200, 276000));
    assert_eq!(qty_value(&ctx, &a, &shop, &tea).await, (960, 48000));
    // Tồn luôn bằng tổng sổ biến động.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let mismatched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM shop_stock s CROSS JOIN LATERAL ( \
           SELECT COALESCE(SUM(quantity_delta), 0)::bigint AS q, COALESCE(SUM(value_delta), 0)::bigint AS v \
           FROM stock_movements m WHERE m.shop_id = s.shop_id AND m.ingredient_id = s.ingredient_id) t \
         WHERE s.quantity <> t.q OR s.value <> t.v",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(mismatched, 0);
    let sales: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_movements WHERE kind = 'sale'")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(sales, 16);
}

#[tokio::test]
async fn stock_docs_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let a_shop = first_shop(&ctx, &a).await;
    let b_shop = first_shop(&ctx, &b).await;
    let a_milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let b_milk = new_ingredient(&ctx, &b, "Sữa", "ml").await;
    let (_, a_sup) = owner_call(&ctx, &a, Method::POST, "/api/suppliers", Some(json!({ "name": "NCC" }))).await;
    let done = receive(&ctx, &a.owner_token, &a_shop, &a_milk, 100, 1000).await;
    let (_, draft) = new_doc(
        &ctx,
        &a.owner_token,
        &a_shop,
        json!({ "kind": "count", "lines": [{ "ingredientId": a_milk, "counted": 1 }] }),
    )
    .await;
    let b_token = b.owner_token.as_str();

    // B không đọc / sửa / hoàn tất / huỷ được phiếu, tồn, thẻ kho của A.
    for doc in [&done, &draft] {
        let path = format!("/api/stock-docs/{}", doc["id"].as_str().unwrap());
        let (status, _) = call(&ctx.app, Method::GET, &path, Some(b_token), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = call(
            &ctx.app,
            Method::PATCH,
            &path,
            Some(b_token),
            Some(json!({ "lines": [] })),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = call(&ctx.app, Method::DELETE, &path, Some(b_token), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = doc_action(&ctx, b_token, doc, "complete", json!({})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = doc_action(&ctx, b_token, doc, "cancel", json!({ "reason": "x" })).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    for path in ["stock", "stock-docs", &format!("stock/{a_milk}/movements")] {
        let (status, _) = shop_get(&ctx, b_token, &a_shop, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (status, _) = shop_get(&ctx, b_token, &b_shop, &format!("stock/{a_milk}/movements")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = new_doc(&ctx, b_token, &a_shop, json!({ "kind": "count", "lines": [] })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // B không trỏ được quán / nguyên liệu / NCC của A trong phiếu của mình.
    let cases = [
        json!({ "kind": "transfer", "toShopId": a_shop, "lines": [{ "ingredientId": b_milk, "inputQuantity": 1 }] }),
        json!({ "kind": "receipt", "lines": [{ "ingredientId": a_milk, "inputQuantity": 1, "amount": 1 }] }),
        json!({ "kind": "receipt", "supplierId": a_sup["id"], "lines": [] }),
    ];
    for body in cases {
        let (status, res) = new_doc(&ctx, b_token, &b_shop, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
    }
    // Tồn của B không lẫn của A; phiếu của B không thấy phiếu của A.
    let row = stock_of(&ctx, b_token, &b_shop, &b_milk).await;
    assert_eq!(row["quantity"], 0);
    let (_, rows) = shop_get(&ctx, b_token, &b_shop, "stock").await;
    assert_eq!(rows.as_array().unwrap().len(), 1);
    let (_, docs) = shop_get(&ctx, b_token, &b_shop, "stock-docs").await;
    assert_eq!(docs["total"], 0);
    // A vẫn đủ.
    assert_eq!(qty_value(&ctx, &a, &a_shop, &a_milk).await, (100, 1000));
}

// ----------------------------------------------------------------------
// Nhân sự 4a, T1 (docs/plans/hr.md): hồ sơ, phép năm, cài đặt, ca mẫu, lịch làm.

async fn me_id(ctx: &Ctx, token: &str) -> String {
    let (status, body) = call(&ctx.app, Method::GET, "/api/auth/me", Some(token), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

/// Lượt chấm công ghi thẳng (API chấm công là việc T2) để thử luật "ca đã có lượt chấm".
async fn seed_attendance(ctx: &Ctx, t: &Tenant, shift_id: &str) -> Uuid {
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO attendances (id, tenant_id, shop_id, user_id, shift_id, check_in_at, created_by) \
         SELECT $1, tenant_id, shop_id, user_id, id, starts_at, user_id FROM shifts WHERE id = $2",
    )
    .bind(id)
    .bind(Uuid::parse_str(shift_id).unwrap())
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    id
}

async fn new_work_shift(ctx: &Ctx, token: &str, shop: &str, body: Value) -> (StatusCode, Value) {
    call(
        &ctx.app,
        Method::POST,
        &format!("/api/shops/{shop}/work-shifts"),
        Some(token),
        Some(body),
    )
    .await
}

#[tokio::test]
async fn hr_tables_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let a_shop = first_shop(&ctx, &a).await;
    let b_shop = first_shop(&ctx, &b).await;
    let a_staff_token = user_token(&ctx, &a, "nv-a", "Staff", vec![&a_shop]).await;
    let a_staff = me_id(&ctx, &a_staff_token).await;
    let b_staff_token = user_token(&ctx, &b, "nv-b", "Staff", vec![&b_shop]).await;
    let b_staff = me_id(&ctx, &b_staff_token).await;

    // A có đủ dữ liệu ở cả 6 bảng mới.
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PATCH,
        &format!("/api/employees/{a_staff}"),
        Some(json!({ "idNumber": "001234567890", "jobTitle": "Pha chế" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PUT,
        &format!("/api/employees/{a_staff}/leave-allowance/2027"),
        Some(json!({ "days": 14 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, a_tpl) = owner_call(
        &ctx,
        &a,
        Method::POST,
        &format!("/api/shops/{a_shop}/shift-templates"),
        Some(json!({ "name": "Sáng", "startTime": "07:00", "endTime": "11:00" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{a_tpl}");
    let a_tpl = a_tpl["id"].as_str().unwrap().to_owned();
    let (status, a_shift) = new_work_shift(
        &ctx,
        &a.owner_token,
        &a_shop,
        json!({ "userId": a_staff, "workDate": "2027-01-04", "templateId": a_tpl }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{a_shift}");
    let a_shift = a_shift["id"].as_str().unwrap().to_owned();
    seed_attendance(&ctx, &a, &a_shift).await;
    {
        let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
        let user = Uuid::parse_str(&a_staff).unwrap();
        sqlx::query(
            "INSERT INTO leave_requests (id, tenant_id, user_id, kind, start_date, end_date, days, unpaid_days, \
               created_by) VALUES ($1, $2, $3, 'unpaid', '2027-01-10', '2027-01-10', 1, 1, $3)",
        )
        .bind(Uuid::new_v4())
        .bind(a.id)
        .bind(user)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    // B không đọc / sửa được gì của A: 404 như không tồn tại.
    let (_, list) = owner_call(&ctx, &b, Method::GET, "/api/employees", None).await;
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["userId"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&b_staff.as_str()));
    assert!(!ids.contains(&a_staff.as_str()));
    for (method, path, body) in [
        (Method::GET, format!("/api/employees/{a_staff}"), None),
        (
            Method::PATCH,
            format!("/api/employees/{a_staff}"),
            Some(json!({ "jobTitle": "x" })),
        ),
        (
            Method::PUT,
            format!("/api/employees/{a_staff}/leave-allowance/2027"),
            Some(json!({ "days": 1 })),
        ),
        (Method::GET, format!("/api/shops/{a_shop}/shift-templates"), None),
        (
            Method::PATCH,
            format!("/api/shift-templates/{a_tpl}"),
            Some(json!({ "name": "x" })),
        ),
        (
            Method::GET,
            format!("/api/shops/{a_shop}/work-shifts?from=2027-01-04&to=2027-01-10"),
            None,
        ),
        (
            Method::PATCH,
            format!("/api/work-shifts/{a_shift}"),
            Some(json!({ "startTime": "08:00" })),
        ),
        (Method::DELETE, format!("/api/work-shifts/{a_shift}"), None),
    ] {
        let (status, _) = owner_call(&ctx, &b, method.clone(), &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    // B xếp người của A vào quán B / dùng ca mẫu của A: bị chặn.
    let (status, _) = new_work_shift(
        &ctx,
        &b.owner_token,
        &b_shop,
        json!({ "userId": a_staff, "workDate": "2027-01-04", "startTime": "07:00", "endTime": "09:00" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = new_work_shift(
        &ctx,
        &b.owner_token,
        &b_shop,
        json!({ "userId": b_staff, "workDate": "2027-01-04", "templateId": a_tpl }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Ở mức DB: transaction của B không thấy dòng nào của A, không ghi được dòng mang tenant A.
    let tables = [
        "employee_profiles",
        "leave_allowances",
        "shift_templates",
        "shifts",
        "attendances",
        "leave_requests",
    ];
    let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
    for table in tables {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE tenant_id = $1"
        )))
        .bind(a.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let err = sqlx::query("INSERT INTO leave_allowances (tenant_id, user_id, year, days) VALUES ($1, $2, 2027, 1)")
        .bind(a.id)
        .bind(Uuid::parse_str(&a_staff).unwrap())
        .execute(&mut *tx)
        .await;
    assert!(err.is_err(), "RLS WITH CHECK phải chặn");
    drop(tx);
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    for table in tables {
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert!(n > 0, "{table}");
    }
}

#[tokio::test]
async fn employee_profiles_hide_sensitive_fields() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let shop1 = first_shop(&ctx, &t).await;
    let shop2 = new_shop(&ctx, &t, "Quán Hai").await;
    let manager_token = user_token(&ctx, &t, "quanly", "Manager", vec![&shop1]).await;
    let manager = me_id(&ctx, &manager_token).await;
    let staff1_token = user_token(&ctx, &t, "nv1", "Staff", vec![&shop1]).await;
    let staff1 = me_id(&ctx, &staff1_token).await;
    let staff2_token = user_token(&ctx, &t, "nv2", "Staff", vec![&shop2]).await;
    let staff2 = me_id(&ctx, &staff2_token).await;
    let owner = me_id(&ctx, &t.owner_token).await;

    // Chủ quán ghi đủ hồ sơ, kể cả CCCD / tài khoản ngân hàng.
    let (status, body) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        &format!("/api/employees/{staff1}"),
        Some(json!({
            "idNumber": "0012 3456 7890", "bankBin": "970436", "bankAccountNo": "0123456789",
            "bankAccountName": "NGUYEN VAN A", "address": "1 Lê Lợi", "jobTitle": "Pha chế",
            "birthDate": "2000-05-01", "gender": "male", "hiredOn": "2026-01-02",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["sensitive"]["idNumber"], "001234567890");
    assert_eq!(body["sensitive"]["bankAccountNo"], "0123456789");
    assert_eq!(body["jobTitle"], "Pha chế");
    assert_eq!(body["birthDate"], "2000-05-01");
    assert_eq!(body["leaveAllowance"]["days"], 12.0);
    assert_eq!(body["leaveAllowance"]["custom"], false);
    // Kiểm dữ liệu.
    for bad in [
        json!({ "idNumber": "12345" }),
        json!({ "gender": "nam" }),
        json!({ "birthDate": "01/05/2000" }),
        json!({ "leftOn": "2025-12-31" }),
        json!({ "bankBin": "" }),
    ] {
        let (status, _) = owner_call(
            &ctx,
            &t,
            Method::PATCH,
            &format!("/api/employees/{staff1}"),
            Some(bad.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Quản lý: chính mình + người cùng quán, không có trường nhạy cảm; không sửa được.
    let (status, list) = call(&ctx.app, Method::GET, "/api/employees", Some(&manager_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let mut ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["userId"].as_str().unwrap())
        .collect();
    ids.sort();
    let mut expected = vec![manager.as_str(), staff1.as_str()];
    expected.sort();
    assert_eq!(ids, expected);
    assert!(list.as_array().unwrap().iter().all(|e| e["sensitive"].is_null()));
    let text = list.to_string();
    assert!(!text.contains("001234567890") && !text.contains("0123456789"), "{text}");
    let (status, body) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/employees/{staff1}"),
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["sensitive"].is_null());
    assert_eq!(body["address"], "1 Lê Lợi");
    assert!(!body.to_string().contains("001234567890"));
    for other in [&staff2, &owner] {
        let (status, _) = call(
            &ctx.app,
            Method::GET,
            &format!("/api/employees/{other}"),
            Some(&manager_token),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &format!("/api/employees/{staff1}"),
        Some(&manager_token),
        Some(json!({ "jobTitle": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Nhân viên: chỉ hồ sơ mình, không có trường nhạy cảm (kể cả của mình).
    let (_, list) = call(&ctx.app, Method::GET, "/api/employees", Some(&staff1_token), None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["userId"], staff1.as_str());
    assert!(list[0]["sensitive"].is_null());
    for other in [&staff2, &manager] {
        let (status, _) = call(
            &ctx.app,
            Method::GET,
            &format!("/api/employees/{other}"),
            Some(&staff1_token),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    // Tự sửa SĐT, địa chỉ, liên hệ khẩn cấp; gửi kèm CCCD bị bỏ qua.
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        "/api/me/profile",
        Some(&staff1_token),
        Some(
            json!({ "phone": "0901 234 567", "address": "2 Hai Bà Trưng", "emergencyName": "Mẹ",
                     "emergencyPhone": "0912345678", "idNumber": "999999999" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["phone"], "0901234567");
    assert_eq!(body["address"], "2 Hai Bà Trưng");
    assert_eq!(body["emergencyName"], "Mẹ");
    assert!(body["sensitive"].is_null());
    let (_, body) = owner_call(&ctx, &t, Method::GET, &format!("/api/employees/{staff1}"), None).await;
    assert_eq!(body["sensitive"]["idNumber"], "001234567890");
    assert_eq!(body["jobTitle"], "Pha chế");

    // Xoá CCCD bằng chuỗi rỗng.
    let (_, body) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        &format!("/api/employees/{staff1}"),
        Some(json!({ "idNumber": "" })),
    )
    .await;
    assert!(body["sensitive"]["idNumber"].is_null());

    // Nhật ký: có tên trường nhạy cảm đã đổi, không có giá trị.
    let (_, log) = owner_call(&ctx, &t, Method::GET, "/api/audit-log?action=employee.update", None).await;
    let text = log.to_string();
    assert!(log["total"].as_i64().unwrap() >= 3, "{text}");
    assert!(
        !text.contains("001234567890") && !text.contains("0123456789") && !text.contains("970436"),
        "{text}"
    );
    assert!(!text.contains("NGUYEN VAN A") && !text.contains("999999999"), "{text}");
    let first = log["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["changes"]["jobTitle"].is_object())
        .unwrap();
    assert_eq!(first["changes"]["idNumber"], "đã đổi");
    assert_eq!(first["changes"]["bankAccountNo"], "đã đổi");
    assert_eq!(first["changes"]["jobTitle"]["to"], "Pha chế");
    assert_eq!(first["targetId"], staff1.as_str());

    // Phép năm: chỉ Chủ quán; bước 0,5; null = theo mặc định.
    let year = body["leaveAllowance"]["year"].as_i64().unwrap();
    let path = format!("/api/employees/{staff1}/leave-allowance/{year}");
    let (status, _) = call(
        &ctx.app,
        Method::PUT,
        &path,
        Some(&manager_token),
        Some(json!({ "days": 14 })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = owner_call(&ctx, &t, Method::PUT, &path, Some(json!({ "days": 12.3 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = owner_call(&ctx, &t, Method::PUT, &path, Some(json!({ "days": 14.5 }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "userId": staff1, "year": year, "days": 14.5, "custom": true })
    );
    let (_, body) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/employees/{staff1}"),
        Some(&staff1_token),
        None,
    )
    .await;
    assert_eq!(body["leaveAllowance"]["days"], 14.5);
    let (_, log) = owner_call(
        &ctx,
        &t,
        Method::GET,
        "/api/audit-log?action=leave_allowance.update",
        None,
    )
    .await;
    assert_eq!(log["items"][0]["changes"]["days"], json!({ "from": 12.0, "to": 14.5 }));

    // Cài đặt cửa hàng: 3 trường mới; phép mặc định đổi theo.
    let (status, body) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        "/api/tenant",
        Some(json!({ "lateGraceMinutes": 10, "earlyCheckinMinutes": 30, "defaultLeaveDays": 10.5 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["lateGraceMinutes"], 10);
    assert_eq!(body["earlyCheckinMinutes"], 30);
    assert_eq!(body["defaultLeaveDays"], 10.5);
    for bad in [
        json!({ "lateGraceMinutes": 61 }),
        json!({ "earlyCheckinMinutes": -1 }),
        json!({ "defaultLeaveDays": 10.2 }),
    ] {
        let (status, _) = owner_call(&ctx, &t, Method::PATCH, "/api/tenant", Some(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        "/api/tenant",
        Some(&manager_token),
        Some(json!({ "lateGraceMinutes": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, body) = owner_call(&ctx, &t, Method::PUT, &path, Some(json!({ "days": null }))).await;
    assert_eq!(body["days"], 10.5);
    assert_eq!(body["custom"], false);
    let (_, me) = call(&ctx.app, Method::GET, "/api/auth/me", Some(&staff1_token), None).await;
    assert_eq!(me["tenant"]["lateGraceMinutes"], 10);

    // IP của quán: chuẩn hoá, bỏ trùng, tối đa 5.
    let (status, body) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        &format!("/api/shops/{shop1}"),
        Some(json!({ "allowedIps": ["1.2.3.4", " 1.2.3.4 ", "2001:DB8::1"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["allowedIps"], json!(["1.2.3.4", "2001:db8::1"]));
    let six: Vec<String> = (1..=6).map(|i| format!("10.0.0.{i}")).collect();
    for bad in [json!({ "allowedIps": six }), json!({ "allowedIps": ["abc"] })] {
        let (status, _) = owner_call(&ctx, &t, Method::PATCH, &format!("/api/shops/{shop1}"), Some(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (_, shops) = call(&ctx.app, Method::GET, "/api/shops", Some(&staff1_token), None).await;
    assert_eq!(shops[0]["allowedIps"], json!(["1.2.3.4", "2001:db8::1"]));
}

#[tokio::test]
async fn work_shifts_templates_overlap_and_copy_week() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let s1 = first_shop(&ctx, &t).await;
    let s2 = new_shop(&ctx, &t, "Quán Hai").await;
    let m_token = user_token(&ctx, &t, "quanly", "Manager", vec![&s1]).await;
    let a_token = user_token(&ctx, &t, "nva", "Staff", vec![&s1, &s2]).await;
    let a = me_id(&ctx, &a_token).await;
    let b_token = user_token(&ctx, &t, "nvb", "Staff", vec![&s2]).await;
    let b = me_id(&ctx, &b_token).await;
    let c_token = user_token(&ctx, &t, "nvc", "Staff", vec![&s1]).await;
    let c = me_id(&ctx, &c_token).await;
    let tpl_path = format!("/api/shops/{s1}/shift-templates");

    // Ca mẫu: Quản lý tạo; Nhân viên xem được, không tạo được; trùng tên, nghỉ ≥ ca bị chặn; qua đêm được.
    let (status, sang) = call(
        &ctx.app,
        Method::POST,
        &tpl_path,
        Some(&m_token),
        Some(json!({ "name": "Sáng", "startTime": "07:00", "endTime": "11:00", "breakMinutes": 15 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{sang}");
    assert_eq!(sang["startTime"], "07:00");
    let sang_id = sang["id"].as_str().unwrap().to_owned();
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &tpl_path,
        Some(&a_token),
        Some(json!({ "name": "X", "startTime": "07:00", "endTime": "08:00" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (bad, want) in [
        (
            json!({ "name": "sáng", "startTime": "12:00", "endTime": "13:00" }),
            StatusCode::CONFLICT,
        ),
        (
            json!({ "name": "Y", "startTime": "12:00", "endTime": "13:00", "breakMinutes": 60 }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "name": "Y", "startTime": "12:00", "endTime": "12:00" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "name": "Y", "startTime": "7:00", "endTime": "12:00" }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, _) = call(&ctx.app, Method::POST, &tpl_path, Some(&m_token), Some(bad.clone())).await;
        assert_eq!(status, want, "{bad}");
    }
    let (status, dem) = call(
        &ctx.app,
        Method::POST,
        &tpl_path,
        Some(&m_token),
        Some(json!({ "name": "Đêm", "startTime": "22:00", "endTime": "06:00" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{dem}");
    let dem_id = dem["id"].as_str().unwrap().to_owned();
    let (status, list) = call(&ctx.app, Method::GET, &tpl_path, Some(&a_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 2);
    let (status, _) = call(&ctx.app, Method::GET, &tpl_path, Some(&b_token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Xếp ca theo ca mẫu: giờ địa phương (UTC+7) → UTC.
    let (status, first) = new_work_shift(
        &ctx,
        &m_token,
        &s1,
        json!({ "userId": a, "workDate": "2027-01-04", "templateId": sang_id }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["startsAt"], "2027-01-04T00:00:00Z");
    assert_eq!(first["endsAt"], "2027-01-04T04:00:00Z");
    assert_eq!(first["name"], "Sáng");
    assert_eq!(first["breakMinutes"], 15);
    assert_eq!(first["hasAttendance"], false);
    let first_id = first["id"].as_str().unwrap().to_owned();

    // Người không được gán quán: chặn (Q16). Nhân viên không xếp được.
    let (status, body) = new_work_shift(
        &ctx,
        &m_token,
        &s1,
        json!({ "userId": b, "workDate": "2027-01-04", "templateId": sang_id }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = new_work_shift(
        &ctx,
        &a_token,
        &s1,
        json!({ "userId": a, "workDate": "2027-01-05", "templateId": sang_id }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Chồng giờ cùng người ở quán khác: chặn (Q17); sát giờ thì được.
    let (status, body) = new_work_shift(
        &ctx,
        &t.owner_token,
        &s2,
        json!({ "userId": a, "workDate": "2027-01-04", "startTime": "10:30", "endTime": "12:00" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body["message"].as_str().unwrap().contains("Trùng giờ"));
    let (status, s2_shift) = new_work_shift(
        &ctx,
        &t.owner_token,
        &s2,
        json!({ "userId": a, "workDate": "2027-01-04", "startTime": "11:00", "endTime": "13:00" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{s2_shift}");

    // Ca qua đêm tính vào ngày bắt đầu; ca sáng hôm sau chồng phần đuôi bị chặn.
    let (status, night) = new_work_shift(
        &ctx,
        &m_token,
        &s1,
        json!({ "userId": a, "workDate": "2027-01-04", "templateId": dem_id }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{night}");
    assert_eq!(night["workDate"], "2027-01-04");
    assert_eq!(night["endsAt"], "2027-01-04T23:00:00Z");
    let (status, _) = new_work_shift(
        &ctx,
        &m_token,
        &s1,
        json!({ "userId": a, "workDate": "2027-01-05", "startTime": "05:00", "endTime": "08:00" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Hai request song song cho cùng người, cùng giờ: chỉ một thành công (khoá dòng users).
    let body = json!({ "userId": c, "workDate": "2027-01-06", "startTime": "14:00", "endTime": "18:00" });
    let (r1, r2) = tokio::join!(
        new_work_shift(&ctx, &m_token, &s1, body.clone()),
        new_work_shift(&ctx, &t.owner_token, &s1, body.clone()),
    );
    let mut statuses = [r1.0, r2.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);

    // Lịch: Nhân viên xem cả quán mình (Q15); không làm ở quán → 404; khoảng ngày bắt buộc, tối đa 62 ngày.
    let week = format!("/api/shops/{s1}/work-shifts?from=2027-01-04&to=2027-01-10");
    let (status, list) = call(&ctx.app, Method::GET, &week, Some(&c_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 3, "{list}");
    let (status, _) = call(&ctx.app, Method::GET, &week, Some(&b_token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{s1}/work-shifts?from=2027-01-01&to=2027-03-31"),
        Some(&m_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{s1}/work-shifts"),
        Some(&m_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Ca thu ngân vẫn ở `/shops/{id}/shifts`.
    let (status, _) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{s1}/shifts"),
        Some(&m_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Sửa giờ riêng một ca: kiểm chồng giờ (bỏ qua chính nó).
    let shift_path = format!("/api/work-shifts/{first_id}");
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &shift_path,
        Some(&m_token),
        Some(json!({ "endTime": "11:30" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &shift_path,
        Some(&m_token),
        Some(json!({ "endTime": "10:30" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["endTime"], "10:30");
    assert_eq!(body["templateId"], sang_id.as_str());
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &shift_path,
        Some(&m_token),
        Some(json!({ "userId": b })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Ca đã có lượt chấm: không xoá, không đổi người / ngày, vẫn sửa giờ (Q31).
    seed_attendance(&ctx, &t, &first_id).await;
    let (status, _) = call(&ctx.app, Method::DELETE, &shift_path, Some(&m_token), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &shift_path,
        Some(&m_token),
        Some(json!({ "userId": c })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &ctx.app,
        Method::PATCH,
        &shift_path,
        Some(&m_token),
        Some(json!({ "workDate": "2027-01-07" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, body) = call(
        &ctx.app,
        Method::PATCH,
        &shift_path,
        Some(&m_token),
        Some(json!({ "startTime": "07:30" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["hasAttendance"], true);
    // Quản lý không làm ở quán Hai: không thấy ca ở đó.
    let s2_path = format!("/api/work-shifts/{}", s2_shift["id"].as_str().unwrap());
    let (status, _) = call(&ctx.app, Method::DELETE, &s2_path, Some(&m_token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Chép tuần: A (2 ca) chép được ca đêm, ca sáng trùng ca A đã có ở quán Hai tuần sau; C bị bỏ gán quán.
    let (status, _) = new_work_shift(
        &ctx,
        &t.owner_token,
        &s2,
        json!({ "userId": a, "workDate": "2027-01-11", "startTime": "08:00", "endTime": "09:00" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        &format!("/api/users/{c}"),
        Some(json!({ "shopIds": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let copy = format!("/api/shops/{s1}/work-shifts/copy-week");
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &copy,
        Some(&m_token),
        Some(json!({ "fromWeek": "2027-01-05", "toWeek": "2027-01-11" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &ctx.app,
        Method::POST,
        &copy,
        Some(&a_token),
        Some(json!({ "fromWeek": "2027-01-04", "toWeek": "2027-01-11" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = call(
        &ctx.app,
        Method::POST,
        &copy,
        Some(&m_token),
        Some(json!({ "fromWeek": "2027-01-04", "toWeek": "2027-01-11" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["created"], 1, "{body}");
    let skipped = body["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 2, "{body}");
    assert!(skipped.iter().any(|s| s["userId"] == a.as_str()
        && s["workDate"] == "2027-01-11"
        && s["reason"].as_str().unwrap().contains("Trùng giờ")));
    assert!(skipped
        .iter()
        .any(|s| s["userId"] == c.as_str() && s["workDate"] == "2027-01-13"));
    let (_, next) = call(
        &ctx.app,
        Method::GET,
        &format!("/api/shops/{s1}/work-shifts?from=2027-01-11&to=2027-01-17"),
        Some(&m_token),
        None,
    )
    .await;
    let next = next.as_array().unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0]["name"], "Đêm");
    assert_eq!(next[0]["startsAt"], "2027-01-11T15:00:00Z");
    assert!(next[0]["leaveRequestId"].is_null());

    // Xoá ca chưa chấm: 204; nhật ký shift.*.
    let (status, _) = call(
        &ctx.app,
        Method::DELETE,
        &format!("/api/work-shifts/{}", next[0]["id"].as_str().unwrap()),
        Some(&m_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for action in [
        "shift.create",
        "shift.update",
        "shift.delete",
        "shift.copy_week",
        "shift_template.create",
    ] {
        let (_, log) = owner_call(&ctx, &t, Method::GET, &format!("/api/audit-log?action={action}"), None).await;
        assert!(log["total"].as_i64().unwrap() >= 1, "{action}");
    }
}

// ----------------------------------------------------------------------
// Nhân sự T2: chấm công, quản lý công, đơn nghỉ, bảng công.

/// Ca ghi thẳng quanh hiện tại (lệch `start` / `end` phút so với `now()`), để thử chấm công theo giờ server.
async fn seed_shift_now(ctx: &Ctx, t: &Tenant, shop: &str, user: &str, start: i32, end: i32) -> String {
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO shifts (id, tenant_id, shop_id, user_id, work_date, starts_at, ends_at, created_by) \
         SELECT $1, t.id, $2, $3, ((now() + make_interval(mins => $4)) AT TIME ZONE t.timezone)::date, \
           now() + make_interval(mins => $4), now() + make_interval(mins => $5), $3 \
         FROM tenants t WHERE t.id = app_tenant_id()",
    )
    .bind(id)
    .bind(Uuid::parse_str(shop).unwrap())
    .bind(Uuid::parse_str(user).unwrap())
    .bind(start)
    .bind(end)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    id.to_string()
}

async fn post(ctx: &Ctx, token: &str, path: &str, body: Value) -> (StatusCode, Value) {
    call(&ctx.app, Method::POST, path, Some(token), Some(body)).await
}

async fn patch(ctx: &Ctx, token: &str, path: &str, body: Value) -> (StatusCode, Value) {
    call(&ctx.app, Method::PATCH, path, Some(token), Some(body)).await
}

async fn get(ctx: &Ctx, token: &str, path: &str) -> (StatusCode, Value) {
    call(&ctx.app, Method::GET, path, Some(token), None).await
}

fn iso(t: chrono::DateTime<chrono::Utc>) -> String {
    t.to_rfc3339()
}

fn ago(minutes: i64) -> String {
    iso(chrono::Utc::now() - chrono::Duration::minutes(minutes))
}

/// Số dòng nhật ký `action` của cửa hàng.
async fn audit_count(ctx: &Ctx, t: &Tenant, action: &str) -> i64 {
    let (_, log) = owner_call(ctx, t, Method::GET, &format!("/api/audit-log?action={action}"), None).await;
    log["total"].as_i64().unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn attendance_check_in_out_and_manage() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &t).await;
    let staff_token = user_token(&ctx, &t, "nv1", "Staff", vec![&shop]).await;
    let staff = me_id(&ctx, &staff_token).await;
    let staff2_token = user_token(&ctx, &t, "nv2", "Staff", vec![&shop]).await;
    let staff2 = me_id(&ctx, &staff2_token).await;
    let mgr_token = user_token(&ctx, &t, "ql1", "Manager", vec![&shop]).await;
    let mgr = me_id(&ctx, &mgr_token).await;
    let check_in = json!({ "shopId": shop });

    // Ca bắt đầu 30 phút trước, hết sau 3 giờ: vào bây giờ khớp ca, muộn ~30 phút.
    let shift = seed_shift_now(&ctx, &t, &shop, &staff, -30, 180).await;
    let (status, a) = post(&ctx, &staff_token, "/api/attendance/check-in", check_in.clone()).await;
    assert_eq!(status, StatusCode::OK, "{a}");
    assert_eq!(a["shiftId"], json!(shift));
    assert_eq!(a["unscheduled"], false);
    assert_eq!(a["offSite"], false);
    assert_eq!(a["createdBy"], json!(staff));
    let late = a["lateMinutes"].as_i64().unwrap();
    assert!((29..=31).contains(&late), "{late}");
    let a_id = a["id"].as_str().unwrap().to_owned();
    // Đang có lượt mở: vào lại → 409; `me` trả lượt mở + ca.
    let (status, _) = post(&ctx, &staff_token, "/api/attendance/check-in", check_in.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, me) = get(&ctx, &staff_token, "/api/attendance/me").await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["open"]["id"], json!(a_id));
    assert_eq!(me["shifts"][0]["id"], json!(shift));
    assert_eq!(me["shifts"][0]["attendanceId"], json!(a_id));
    // Chấm ra ngay: về sớm ~3 giờ, công 0.
    let (status, out) = post(&ctx, &staff_token, "/api/attendance/check-out", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{out}");
    assert!(out["checkOutAt"].is_string());
    assert!(out["earlyMinutes"].as_i64().unwrap() >= 175, "{out}");
    assert_eq!(out["workedMinutes"], 0);
    let (status, _) = post(&ctx, &staff_token, "/api/attendance/check-out", json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // Ca đã có lượt hợp lệ: vào lại thành ngoài lịch thì được, nhưng không gắn lại ca đó — thử sau với nv2.

    // Quán có IP: chấm từ IP khác → ngoài quán (không chặn). Hai request song song → đúng một lượt mở.
    let (status, _) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        &format!("/api/shops/{shop}"),
        Some(json!({ "allowedIps": ["203.0.113.5"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (r1, r2) = tokio::join!(
        post(&ctx, &staff2_token, "/api/attendance/check-in", check_in.clone()),
        post(&ctx, &staff2_token, "/api/attendance/check-in", check_in.clone()),
    );
    let mut statuses = [r1.0, r2.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT], "{} {}", r1.1, r2.1);
    let open2 = if r1.0 == StatusCode::OK { r1.1 } else { r2.1 };
    assert_eq!(open2["offSite"], true);
    assert_eq!(open2["unscheduled"], true);
    assert_eq!(open2["workedMinutes"], 0);
    let open2_id = open2["id"].as_str().unwrap().to_owned();
    {
        let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM attendances WHERE user_id = $1")
            .bind(Uuid::parse_str(&staff2).unwrap())
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 1);
    }

    // Nhân viên không xem công của quán; Quản lý xem kèm cờ.
    let today = (chrono::Utc::now() + chrono::Duration::hours(7)).date_naive();
    let range = format!(
        "from={}&to={}",
        today - chrono::Duration::days(2),
        today + chrono::Duration::days(1)
    );
    let list_path = format!("/api/shops/{shop}/attendances?{range}");
    let (status, _) = get(&ctx, &staff_token, &list_path).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, list) = get(&ctx, &mgr_token, &list_path).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&a_id.as_str()) && ids.contains(&open2_id.as_str()));
    let row2 = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == json!(open2_id))
        .unwrap();
    assert_eq!(row2["missingCheckOut"], false);
    assert_eq!(row2["checkOutLocked"], false);

    // Q12: Quản lý không sửa công của mình; Chủ quán sửa được. Lý do bắt buộc.
    let (status, own) = post(&ctx, &mgr_token, "/api/attendance/check-in", check_in.clone()).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    let own_id = own["id"].as_str().unwrap().to_owned();
    let (status, _) = patch(
        &ctx,
        &mgr_token,
        &format!("/api/attendances/{own_id}"),
        json!({ "approved": true, "reason": "tự duyệt" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = patch(
        &ctx,
        &t.owner_token,
        &format!("/api/attendances/{own_id}"),
        json!({ "approved": true, "reason": "Chủ quán duyệt" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["approvedAt"].is_string());
    let (status, _) = patch(
        &ctx,
        &mgr_token,
        &format!("/api/attendances/{open2_id}"),
        json!({ "approved": true }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Duyệt ngoài lịch kèm sửa giờ vào lùi 3 giờ; chấm ra → công ~180 phút.
    let (status, body) = patch(
        &ctx,
        &mgr_token,
        &format!("/api/attendances/{open2_id}"),
        json!({ "checkInAt": ago(180), "approved": true, "reason": "Quên chấm vào" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["approvedBy"], json!(mgr));
    assert_eq!(body["edited"], true);
    assert_eq!(body["workedMinutes"], 0);
    let (status, out2) = post(&ctx, &staff2_token, "/api/attendance/check-out", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{out2}");
    let worked = out2["workedMinutes"].as_i64().unwrap();
    assert!((179..=181).contains(&worked), "{worked}");

    // Làm thêm chỉ cho lượt có ca (Q20).
    let (status, body) = patch(
        &ctx,
        &mgr_token,
        &format!("/api/attendances/{a_id}"),
        json!({ "overtimeMinutes": 15, "reason": "Ở lại dọn" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["workedMinutes"], 15);
    let (status, _) = patch(
        &ctx,
        &mgr_token,
        &format!("/api/attendances/{open2_id}"),
        json!({ "overtimeMinutes": 15, "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Thêm tay: ngoài lịch 2 giờ hôm qua, được duyệt luôn. Không thêm cho chính mình, không giờ tương lai.
    let manual_path = format!("/api/shops/{shop}/attendances");
    let (status, manual) = post(
        &ctx,
        &mgr_token,
        &manual_path,
        json!({ "userId": staff, "checkInAt": ago(26 * 60), "checkOutAt": ago(24 * 60), "reason": "Máy hỏng" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{manual}");
    assert_eq!(manual["workedMinutes"], 120);
    assert_eq!(manual["edited"], true);
    assert_eq!(manual["createdBy"], json!(mgr));
    assert!(manual["approvedAt"].is_string());
    let manual_id = manual["id"].as_str().unwrap().to_owned();
    let (status, _) = post(
        &ctx,
        &mgr_token,
        &manual_path,
        json!({ "userId": mgr, "checkInAt": ago(300), "checkOutAt": ago(240), "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = post(
        &ctx,
        &mgr_token,
        &manual_path,
        json!({ "userId": staff, "checkInAt": ago(-60), "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Gắn ca đã có lượt hợp lệ → 409.
    let (status, _) = post(
        &ctx,
        &mgr_token,
        &manual_path,
        json!({ "userId": staff, "shiftId": shift, "checkInAt": ago(20), "checkOutAt": ago(10), "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Huỷ lượt: bắt buộc lý do; huỷ rồi không sửa / huỷ lại.
    let void_path = format!("/api/attendances/{manual_id}/void");
    let (status, _) = post(&ctx, &mgr_token, &void_path, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = post(&ctx, &mgr_token, &void_path, json!({ "reason": "Nhập nhầm" })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["voidedAt"].is_string());
    assert_eq!(body["voidReason"], "Nhập nhầm");
    let (status, _) = post(&ctx, &mgr_token, &void_path, json!({ "reason": "lần nữa" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = patch(
        &ctx,
        &mgr_token,
        &format!("/api/attendances/{manual_id}"),
        json!({ "overtimeMinutes": 1, "reason": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    for action in [
        "attendance.create",
        "attendance.edit",
        "attendance.approve",
        "attendance.void",
    ] {
        assert!(audit_count(&ctx, &t, action).await >= 1, "{action}");
    }
    let (_, log) = owner_call(&ctx, &t, Method::GET, "/api/audit-log?action=attendance.void", None).await;
    assert_eq!(log["items"][0]["changes"]["voidReason"]["to"], "Nhập nhầm");

    // Sửa giờ ca đã có lượt chấm → tính lại muộn / công.
    let past = chrono::Datelike::year(&chrono::Utc::now()) - 1;
    let (status, ws) = new_work_shift(
        &ctx,
        &t.owner_token,
        &shop,
        json!({ "userId": staff, "workDate": format!("{past}-01-05"), "startTime": "08:00", "endTime": "12:00" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ws}");
    let ws_id = ws["id"].as_str().unwrap().to_owned();
    let seeded = {
        let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO attendances (id, tenant_id, shop_id, user_id, shift_id, check_in_at, check_out_at, created_by) \
             SELECT $1, tenant_id, shop_id, user_id, id, starts_at + interval '20 minutes', ends_at, user_id \
             FROM shifts WHERE id = $2",
        )
        .bind(id)
        .bind(Uuid::parse_str(&ws_id).unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        id
    };
    let minutes = |start: &'static str| {
        let (ctx, t, ws_id) = (&ctx, &t, ws_id.clone());
        async move {
            let (status, body) = owner_call(
                ctx,
                t,
                Method::PATCH,
                &format!("/api/work-shifts/{ws_id}"),
                Some(json!({ "startTime": start })),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
            let row: (i32, i32) = sqlx::query_as("SELECT late_minutes, worked_minutes FROM attendances WHERE id = $1")
                .bind(seeded)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
            row
        }
    };
    // Vào 08:20: ca 08:10 → muộn 10, công 08:20–12:00; ca 08:17 → trong du di.
    assert_eq!(minutes("08:10").await, (10, 220));
    assert_eq!(minutes("08:17").await, (0, 220));
}

#[tokio::test]
async fn leave_requests_flow() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &t).await;
    let shop2 = new_shop(&ctx, &t, "Quán hai").await;
    let staff_token = user_token(&ctx, &t, "nv1", "Staff", vec![&shop]).await;
    let staff = me_id(&ctx, &staff_token).await;
    let mgr_token = user_token(&ctx, &t, "ql1", "Manager", vec![&shop]).await;
    let mgr = me_id(&ctx, &mgr_token).await;
    let mgr2_token = user_token(&ctx, &t, "ql2", "Manager", vec![&shop2]).await;
    let y = chrono::Datelike::year(&chrono::Utc::now()) + 1;

    let (status, _) = owner_call(
        &ctx,
        &t,
        Method::PUT,
        &format!("/api/employees/{staff}/leave-allowance/{y}"),
        Some(json!({ "days": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for (day, start, end) in [
        ("01", "08:00", "12:00"),
        ("02", "13:00", "17:00"),
        ("03", "08:00", "12:00"),
    ] {
        let (status, body) = new_work_shift(
            &ctx,
            &t.owner_token,
            &shop,
            json!({ "userId": staff, "workDate": format!("{y}-03-{day}"), "startTime": start, "endTime": end }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let shifts_path = format!("/api/shops/{shop}/work-shifts?from={y}-03-01&to={y}-03-03");

    // Xin 3 ngày phép năm khi còn 2 → 2 phép năm + 1 không lương.
    let (status, req) = post(
        &ctx,
        &staff_token,
        "/api/leave-requests",
        json!({ "kind": "annual", "startDate": format!("{y}-03-01"), "endDate": format!("{y}-03-03"), "reason": "Về quê" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{req}");
    assert_eq!(req["status"], "pending");
    assert_eq!(req["days"], 3.0);
    assert_eq!(req["annualDays"], 2.0);
    assert_eq!(req["unpaidDays"], 1.0);
    assert_eq!(req["canDecide"], false);
    let id = req["id"].as_str().unwrap().to_owned();
    let action = |a: &str| format!("/api/leave-requests/{id}/{a}");

    // Quản lý quán khác không thấy đơn; Nhân viên không tự duyệt.
    let (status, _) = post(&ctx, &mgr2_token, &action("approve"), json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, list2) = get(&ctx, &mgr2_token, "/api/leave-requests").await;
    assert!(list2.as_array().unwrap().iter().all(|l| l["id"] != json!(id)));
    let (status, _) = post(&ctx, &staff_token, &action("approve"), json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, list) = get(&ctx, &mgr_token, "/api/leave-requests?status=pending").await;
    let row = list.as_array().unwrap().iter().find(|l| l["id"] == json!(id)).unwrap();
    assert_eq!(row["canDecide"], true);

    // Duyệt → 3 ca đánh dấu nghỉ có đơn.
    let (status, body) = post(&ctx, &mgr_token, &action("approve"), json!({ "note": "OK" })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "approved");
    assert_eq!(body["decidedBy"], json!(mgr));
    let (_, shifts) = get(&ctx, &t.owner_token, &shifts_path).await;
    assert_eq!(shifts.as_array().unwrap().len(), 3);
    assert!(shifts
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["leaveRequestId"] == json!(id)));
    let (status, _) = post(&ctx, &mgr_token, &action("approve"), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Trùng đơn đã duyệt → 409. Phép đã hết: nửa ngày phép năm thành không lương.
    let (status, _) = post(
        &ctx,
        &staff_token,
        "/api/leave-requests",
        json!({ "kind": "sick", "startDate": format!("{y}-03-02") }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, half) = post(
        &ctx,
        &staff_token,
        "/api/leave-requests",
        json!({ "kind": "annual", "startDate": format!("{y}-04-01"), "half": "am" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{half}");
    assert_eq!(half["days"], 0.5);
    assert_eq!(half["annualDays"], 0.0);
    assert_eq!(half["unpaidDays"], 0.5);
    // Rút đơn chờ; rút lại → 409.
    let withdraw = format!("/api/leave-requests/{}/withdraw", half["id"].as_str().unwrap());
    let (status, body) = post(&ctx, &staff_token, &withdraw, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "withdrawn");
    let (status, _) = post(&ctx, &staff_token, &withdraw, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Huỷ đơn đã duyệt: cần lý do, chỉ người duyệt / Chủ quán; ca trở lại.
    let (status, _) = post(&ctx, &mgr_token, &action("cancel"), json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(&ctx, &staff_token, &action("cancel"), json!({ "note": "x" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = post(
        &ctx,
        &mgr_token,
        &action("cancel"),
        json!({ "note": "Quán thiếu người" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "cancelled");
    assert_eq!(body["decisionNote"], "Quán thiếu người");
    let (_, shifts) = get(&ctx, &t.owner_token, &shifts_path).await;
    assert!(shifts.as_array().unwrap().iter().all(|s| s["leaveRequestId"].is_null()));
    // Phép trả lại: 1 ngày mới là phép năm.
    let (status, again) = post(
        &ctx,
        &staff_token,
        "/api/leave-requests",
        json!({ "kind": "annual", "startDate": format!("{y}-03-05") }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["annualDays"], 1.0);

    // Q27: không xin ngày đã qua; Quản lý tạo hộ thì được.
    let (status, _) = post(
        &ctx,
        &staff_token,
        "/api/leave-requests",
        json!({ "kind": "unpaid", "startDate": "2020-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = post(
        &ctx,
        &mgr_token,
        "/api/leave-requests",
        json!({ "userId": staff, "kind": "sick", "startDate": "2020-01-02" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["createdBy"], json!(mgr));
    assert_eq!(body["userId"], json!(staff));
    // Quản lý quán khác không tạo hộ được; Nhân viên không tạo hộ.
    let (status, _) = post(
        &ctx,
        &mgr2_token,
        "/api/leave-requests",
        json!({ "userId": staff, "kind": "sick", "startDate": format!("{y}-06-01") }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post(
        &ctx,
        &staff_token,
        "/api/leave-requests",
        json!({ "userId": mgr, "kind": "sick", "startDate": format!("{y}-06-01") }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Ràng buộc ngày.
    for bad in [
        json!({ "kind": "annual", "startDate": format!("{y}-06-01"), "endDate": format!("{y}-06-02"), "half": "am" }),
        json!({ "kind": "annual", "startDate": format!("{y}-12-31"), "endDate": format!("{}-01-01", y + 1) }),
        json!({ "kind": "annual", "startDate": format!("{y}-06-02"), "endDate": format!("{y}-06-01") }),
        json!({ "kind": "holiday", "startDate": format!("{y}-06-01") }),
    ] {
        let (status, _) = post(&ctx, &staff_token, "/api/leave-requests", bad.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Đơn của Quản lý: Chủ quán duyệt, Quản lý không tự duyệt.
    let (status, own) = post(
        &ctx,
        &mgr_token,
        "/api/leave-requests",
        json!({ "kind": "unpaid", "startDate": format!("{y}-05-01") }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    let own_approve = format!("/api/leave-requests/{}/approve", own["id"].as_str().unwrap());
    let (status, _) = post(&ctx, &mgr_token, &own_approve, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = post(&ctx, &t.owner_token, &own_approve, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Từ chối.
    let reject = format!("/api/leave-requests/{}/reject", again["id"].as_str().unwrap());
    let (status, body) = post(&ctx, &mgr_token, &reject, json!({ "note": "Trùng lịch" })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "rejected");

    for a in ["leave.approve", "leave.reject", "leave.cancel"] {
        assert!(audit_count(&ctx, &t, a).await >= 1, "{a}");
    }
}

#[tokio::test]
async fn timesheet_month_and_isolation() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &t).await;
    let staff_token = user_token(&ctx, &t, "nv1", "Staff", vec![&shop]).await;
    let staff = me_id(&ctx, &staff_token).await;
    let mgr_token = user_token(&ctx, &t, "ql1", "Manager", vec![&shop]).await;
    let py = chrono::Datelike::year(&chrono::Utc::now()) - 1;
    let month = format!("{py}-11");

    let mut shifts = Vec::new();
    for (day, start, end) in [
        ("02", "08:00", "12:00"),
        ("03", "08:00", "12:00"),
        ("04", "13:00", "17:00"),
    ] {
        let (status, body) = new_work_shift(
            &ctx,
            &t.owner_token,
            &shop,
            json!({ "userId": staff, "workDate": format!("{month}-{day}"), "startTime": start, "endTime": end }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        shifts.push(body);
    }
    let att_path = format!("/api/shops/{shop}/attendances");
    // Ca 2: vào muộn 20 phút, ra đúng giờ → muộn 20, công 220.
    let starts: chrono::DateTime<chrono::Utc> = shifts[0]["startsAt"].as_str().unwrap().parse().unwrap();
    let (status, a) = post(
        &ctx,
        &mgr_token,
        &att_path,
        json!({ "userId": staff, "shiftId": shifts[0]["id"], "checkInAt": iso(starts + chrono::Duration::minutes(20)),
                "checkOutAt": shifts[0]["endsAt"], "reason": "Bổ sung" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{a}");
    assert_eq!(
        (a["lateMinutes"].clone(), a["workedMinutes"].clone()),
        (json!(20), json!(220))
    );
    // Ngoài lịch ngày 5: 2 giờ (thêm tay = đã duyệt).
    let (status, b) = post(
        &ctx,
        &mgr_token,
        &att_path,
        json!({ "userId": staff, "checkInAt": format!("{month}-05T02:00:00Z"),
                "checkOutAt": format!("{month}-05T04:00:00Z"), "reason": "Bổ sung" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{b}");
    // Ngày 4 nghỉ ốm (Quản lý tạo hộ, duyệt); ngày 10 phép năm.
    for (kind, day) in [("sick", "04"), ("annual", "10")] {
        let (status, l) = post(
            &ctx,
            &mgr_token,
            "/api/leave-requests",
            json!({ "userId": staff, "kind": kind, "startDate": format!("{month}-{day}") }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{l}");
        let (status, l) = post(
            &ctx,
            &mgr_token,
            &format!("/api/leave-requests/{}/approve", l["id"].as_str().unwrap()),
            json!({}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{l}");
    }

    let check_row = |row: &Value| {
        assert_eq!(row["userId"], json!(staff));
        assert_eq!(row["workedMinutes"], 340, "{row}");
        assert_eq!(row["lateMinutes"], 20);
        assert_eq!(row["lateCount"], 1);
        assert_eq!(row["attendanceCount"], 2);
        assert_eq!(row["scheduledShifts"], 3);
        assert_eq!(row["absentShifts"], 1);
        assert_eq!(row["leaveShifts"], 1);
        assert_eq!(row["leave"]["year"], py);
        assert_eq!(row["leave"]["sickDays"], 1.0);
        assert_eq!(row["leave"]["annualDays"], 1.0);
        assert_eq!(row["leave"]["unpaidDays"], 0.0);
        assert_eq!(row["leave"]["allowance"], 12.0);
        assert_eq!(row["leave"]["annualUsed"], 1.0);
        assert_eq!(row["leave"]["annualRemaining"], 11.0);
    };
    let sheet_path = format!("/api/shops/{shop}/timesheet?month={month}");
    let (status, sheet) = get(&ctx, &mgr_token, &sheet_path).await;
    assert_eq!(status, StatusCode::OK, "{sheet}");
    assert_eq!(sheet["from"], json!(format!("{month}-01")));
    assert_eq!(sheet["to"], json!(format!("{month}-30")));
    let row = sheet["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["userId"] == json!(staff))
        .unwrap();
    check_row(row);
    let (status, _) = get(&ctx, &staff_token, &sheet_path).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = get(&ctx, &mgr_token, &format!("/api/shops/{shop}/timesheet?month=2027-13")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, mine) = get(&ctx, &staff_token, &format!("/api/me/timesheet?month={month}")).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    check_row(&mine["row"]);
    assert_eq!(mine["attendances"].as_array().unwrap().len(), 2);
    assert_eq!(mine["absentShifts"].as_array().unwrap().len(), 1);
    assert_eq!(mine["absentShifts"][0]["shiftId"], shifts[1]["id"]);

    // Cách ly: cửa hàng khác không đọc / sửa gì được (404).
    let other = new_tenant(&ctx).await;
    let a_id = a["id"].as_str().unwrap();
    let (_, leaves) = get(&ctx, &staff_token, "/api/leave-requests").await;
    let leave_id = leaves[0]["id"].as_str().unwrap().to_owned();
    let (_, other_leaves) = get(&ctx, &other.owner_token, "/api/leave-requests").await;
    assert_eq!(other_leaves, json!([]));
    for (method, path, body) in [
        (
            Method::GET,
            format!("/api/shops/{shop}/attendances?from={month}-01&to={month}-30"),
            None,
        ),
        (
            Method::POST,
            att_path.clone(),
            Some(json!({ "userId": staff, "checkInAt": ago(60), "reason": "x" })),
        ),
        (
            Method::PATCH,
            format!("/api/attendances/{a_id}"),
            Some(json!({ "overtimeMinutes": 5, "reason": "x" })),
        ),
        (
            Method::POST,
            format!("/api/attendances/{a_id}/void"),
            Some(json!({ "reason": "x" })),
        ),
        (Method::GET, sheet_path.clone(), None),
        (
            Method::POST,
            format!("/api/leave-requests/{leave_id}/cancel"),
            Some(json!({ "note": "x" })),
        ),
        (
            Method::POST,
            "/api/attendance/check-in".to_owned(),
            Some(json!({ "shopId": shop })),
        ),
        (
            Method::POST,
            "/api/leave-requests".to_owned(),
            Some(json!({ "userId": staff, "kind": "sick", "startDate": "2030-01-01" })),
        ),
    ] {
        let (status, _) = owner_call(&ctx, &other, method.clone(), &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let (_, mine) = get(&ctx, &other.owner_token, &format!("/api/me/timesheet?month={month}")).await;
    assert_eq!(mine["row"]["workedMinutes"], 0);
    assert_eq!(mine["attendances"], json!([]));
}

// ----------------------------------------------------------------------
// Báo cáo bán hàng (docs/plans/reports.md, việc T1).

async fn report(ctx: &Ctx, token: &str, path: &str) -> (StatusCode, Value) {
    call(
        &ctx.app,
        Method::GET,
        &format!("/api/reports/{path}"),
        Some(token),
        None,
    )
    .await
}

/// Ngày kinh doanh hôm nay của cửa hàng.
async fn business_today(ctx: &Ctx, t: &Tenant) -> chrono::NaiveDate {
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    sqlx::query_scalar("SELECT business_date(now())")
        .fetch_one(&mut *tx)
        .await
        .unwrap()
}

/// Đơn mang đi một ly M, trả ngay bằng `method`; trả về đơn đã trả.
async fn paid_takeaway(ctx: &Ctx, token: &str, shop: &str, menu: &OrderMenu, method: &str) -> Value {
    let order = takeaway_order(ctx, token, shop, menu).await;
    let (status, paid) = order_action(
        ctx,
        token,
        &order,
        "pay",
        json!({ "version": order["version"], "payments": [{ "method": method, "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    paid
}

/// Đặt giờ trả của đơn (thử mốc đổi ngày); ghi thẳng trong transaction của cửa hàng.
async fn set_paid_at(ctx: &Ctx, t: &Tenant, order: &Value, ts: &str) {
    let id: Uuid = order["id"].as_str().unwrap().parse().unwrap();
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    sqlx::query("UPDATE orders SET paid_at = $2::timestamptz WHERE id = $1")
        .bind(id)
        .bind(ts)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

fn find<'a>(rows: &'a Value, key: &str, value: &str) -> &'a Value {
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r[key] == value)
        .unwrap_or_else(|| panic!("không thấy {key} = {value} trong {rows}"))
}

#[tokio::test]
async fn sales_reports_match_orders() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let s1 = first_shop(&ctx, &a).await;
    let s2 = new_shop(&ctx, &a, "Quán hai").await;
    let menu = seed_order_menu(&ctx, &a).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&s1]).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&s1]).await;
    let owner = a.owner_token.clone();
    let (status, _) = shop_post(&ctx, &owner, &s1, "shift/open", json!({ "openingCash": 100000 })).await;
    assert_eq!(status, StatusCode::OK);

    // O1 (quán 1): M 30.000 + L trân châu 45.000; giảm dòng L 5.000, giảm đơn 10.000 → 60.000 tiền mặt; in 2 lần.
    let (status, o1) = open_order(
        &ctx,
        &owner,
        &s1,
        json!({ "type": "takeaway", "lines": [
            { "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar] },
            { "itemId": menu.item, "variantId": menu.l, "optionIds": [menu.sugar, menu.pearl] }
        ] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o1}");
    let l_line = find(&o1["lines"], "variantId", &menu.l)["id"].clone();
    let (status, o1) = order_action(
        &ctx,
        &manager,
        &o1,
        "discount",
        json!({ "version": o1["version"], "lineId": l_line, "kind": "amount", "value": 5000, "reason": "Khách quen" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o1}");
    let (status, o1) = order_action(
        &ctx,
        &owner,
        &o1,
        "discount",
        json!({ "version": o1["version"], "kind": "amount", "value": 10000, "reason": "Khai trương" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o1}");
    assert_eq!(o1["total"], 60000);
    let (status, o1) = order_action(
        &ctx,
        &owner,
        &o1,
        "pay",
        json!({ "version": o1["version"], "payments": [{ "method": "cash", "amount": 60000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o1}");
    for _ in 0..2 {
        let (status, _) = order_action(&ctx, &owner, &o1, "prints", json!({})).await;
        assert_eq!(status, StatusCode::OK);
    }

    // O2 (quán 1, tại chỗ không bàn): M ×2, gửi bếp, Quản lý huỷ 1 → 30.000 chuyển khoản.
    let (status, o2) = open_order(
        &ctx,
        &owner,
        &s1,
        json!({ "type": "dine_in", "lines": [
            { "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar], "quantity": 2 }
        ] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o2}");
    let (status, o2) = order_action(&ctx, &owner, &o2, "send", json!({ "version": o2["version"] })).await;
    assert_eq!(status, StatusCode::OK, "{o2}");
    let void_path = format!("lines/{}/void", o2["lines"][0]["id"].as_str().unwrap());
    let (status, o2) = order_action(
        &ctx,
        &manager,
        &o2,
        &void_path,
        json!({ "version": o2["version"], "quantity": 1, "reason": "Khách đổi ý" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o2}");
    let (status, _) = order_action(
        &ctx,
        &owner,
        &o2,
        "pay",
        json!({ "version": o2["version"], "payments": [{ "method": "transfer", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // O3: trả tiền mặt rồi huỷ hoá đơn (hoàn 30.000). O4: huỷ đơn chưa trả.
    let o3 = paid_takeaway(&ctx, &owner, &s1, &menu, "cash").await;
    let (status, body) = order_action(
        &ctx,
        &owner,
        &o3,
        "void",
        json!({ "version": o3["version"], "reason": "Nhập nhầm" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let o4 = takeaway_order(&ctx, &owner, &s1, &menu).await;
    let (status, _) = order_action(
        &ctx,
        &owner,
        &o4,
        "cancel",
        json!({ "version": o4["version"], "reason": "Khách bỏ về" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // O5 (quán 2): giao hàng Grab, trả qua app.
    let (status, o5) = open_order(
        &ctx,
        &owner,
        &s2,
        json!({ "type": "delivery", "channel": "grab",
                "lines": [{ "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{o5}");
    let (status, _) = order_action(
        &ctx,
        &owner,
        &o5,
        "pay",
        json!({ "version": o5["version"], "payments": [{ "method": "delivery_app", "amount": 30000 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Chốt ca quán 1: hệ thống 100.000 + 60.000 + 30.000 − 30.000 = 160.000; đếm 150.000 → thiếu 10.000.
    let (status, shift) = shop_post(&ctx, &owner, &s1, "shift/close", json!({ "countedCash": 150000 })).await;
    assert_eq!(status, StatusCode::OK, "{shift}");
    assert_eq!(shift["difference"], -10000);

    // O6, O7: trả lúc 03:59 và 04:00 giờ Việt Nam ngày 15/6 → ngày kinh doanh 14/6 và 15/6 (mốc 4:00).
    let o6 = paid_takeaway(&ctx, &owner, &s1, &menu, "transfer").await;
    set_paid_at(&ctx, &a, &o6, "2026-06-15T03:59:59+07:00").await;
    let o7 = paid_takeaway(&ctx, &owner, &s1, &menu, "transfer").await;
    set_paid_at(&ctx, &a, &o7, "2026-06-15T04:00:00+07:00").await;

    let today = business_today(&ctx, &a).await;
    let range = format!("from={}&to={today}", today - chrono::Days::new(1));

    // Tổng quan (Chủ quán, mọi quán): O1 60.000 + O2 30.000 + O5 30.000.
    let (status, sum) = report(&ctx, &owner, &format!("summary?{range}")).await;
    assert_eq!(status, StatusCode::OK, "{sum}");
    assert_eq!(sum["revenue"], 120000);
    assert_eq!(sum["orders"], 3);
    assert_eq!(sum["averageOrder"], 40000);
    assert_eq!(sum["grossSales"], 135000);
    assert_eq!(sum["lineDiscount"], 5000);
    assert_eq!(sum["orderDiscount"], 10000);
    assert_eq!(sum["discount"], 15000);
    assert_eq!(sum["cancelledOrders"], 1);
    assert_eq!(sum["cancelledAmount"], 30000);
    assert_eq!(sum["voidedOrders"], 1);
    assert_eq!(sum["voidedAmount"], 30000);
    assert_eq!(sum["previous"]["revenue"], 0);
    assert!(sum["revenueChange"].is_null());
    assert_eq!(sum["byShop"].as_array().unwrap().len(), 2);
    assert_eq!(find(&sum["byShop"], "shopId", &s1)["revenue"], 90000);
    assert_eq!(find(&sum["byShop"], "shopId", &s1)["orders"], 2);
    assert_eq!(find(&sum["byShop"], "shopId", &s2)["revenue"], 30000);

    // Theo ngày: đủ 2 ngày, hôm nay 120.000.
    let (status, tl) = report(&ctx, &owner, &format!("timeline?{range}&granularity=day")).await;
    assert_eq!(status, StatusCode::OK, "{tl}");
    let points = tl["points"].as_array().unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!(points[1]["date"], today.to_string());
    assert_eq!(points[1]["revenue"], 120000);
    assert_eq!(points[0]["revenue"], 0);

    // Loại đơn + kênh.
    let (status, ch) = report(&ctx, &owner, &format!("channels?{range}")).await;
    assert_eq!(status, StatusCode::OK, "{ch}");
    assert_eq!(
        ch["rows"],
        json!([
            { "type": "dine_in", "channel": null, "orders": 1, "revenue": 30000, "discount": 0 },
            { "type": "takeaway", "channel": null, "orders": 1, "revenue": 60000, "discount": 15000 },
            { "type": "delivery", "channel": "grab", "orders": 1, "revenue": 30000, "discount": 0 },
        ])
    );

    // Phương thức: tiền mặt 90.000 − hoàn 30.000; Σ thực thu = doanh thu.
    let (status, pm) = report(&ctx, &owner, &format!("payments?{range}")).await;
    assert_eq!(status, StatusCode::OK, "{pm}");
    assert_eq!(
        pm["rows"],
        json!([
            { "method": "cash", "payments": 2, "paid": 90000, "refunded": 30000, "net": 60000 },
            { "method": "transfer", "payments": 1, "paid": 30000, "refunded": 0, "net": 30000 },
            { "method": "delivery_app", "payments": 1, "paid": 30000, "refunded": 0, "net": 30000 },
        ])
    );

    // Món: giảm đơn 10.000 chia theo 30.000 / 40.000 → 4.285 / 5.715 (dư vào dòng lớn); Σ = doanh thu.
    let (status, it) = report(&ctx, &owner, &format!("items?{range}&groupBy=variant")).await;
    assert_eq!(status, StatusCode::OK, "{it}");
    let m = find(&it["rows"], "variantId", &menu.m);
    assert_eq!(m["quantity"], 3);
    assert_eq!(m["orderDiscount"], 4285);
    assert_eq!(m["revenue"], 85715);
    let l = find(&it["rows"], "variantId", &menu.l);
    assert_eq!(l["quantity"], 1);
    assert_eq!(l["grossSales"], 45000);
    assert_eq!(l["lineDiscount"], 5000);
    assert_eq!(l["orderDiscount"], 5715);
    assert_eq!(l["revenue"], 34285);
    assert_eq!(it["rows"][0]["variantId"], json!(menu.m));
    for group in ["item", "category"] {
        let (status, it) = report(&ctx, &owner, &format!("items?{range}&groupBy={group}")).await;
        assert_eq!(status, StatusCode::OK, "{it}");
        assert_eq!(it["rows"].as_array().unwrap().len(), 1);
        assert_eq!(it["rows"][0]["revenue"], 120000);
        assert_eq!(it["rows"][0]["quantity"], 4);
    }

    // Chống thất thoát.
    let (status, ls) = report(&ctx, &owner, &format!("losses?{range}")).await;
    assert_eq!(status, StatusCode::OK, "{ls}");
    let voided = ls["voidedLines"].as_array().unwrap();
    assert_eq!(voided.len(), 1);
    assert_eq!(voided[0]["quantity"], 1);
    assert_eq!(voided[0]["amount"], 30000);
    assert_eq!(voided[0]["reason"], "Khách đổi ý");
    assert_eq!(voided[0]["userName"], "ql1");
    let cancelled = ls["cancelledOrders"].as_array().unwrap();
    assert_eq!(cancelled.len(), 2);
    let void_row = find(&ls["cancelledOrders"], "status", "voided");
    assert_eq!(void_row["orderId"], o3["id"]);
    assert_eq!(void_row["reason"], "Nhập nhầm");
    assert_eq!(void_row["userName"], "Chủ quán");
    let cancel_row = find(&ls["cancelledOrders"], "status", "cancelled");
    assert_eq!(cancel_row["orderId"], o4["id"]);
    assert_eq!(cancel_row["total"], 30000);
    assert_eq!(cancel_row["reason"], "Khách bỏ về");
    let line_discount = find(&ls["discounts"], "target", "line");
    assert_eq!(line_discount["amount"], 5000);
    assert_eq!(line_discount["reason"], "Khách quen");
    assert_eq!(line_discount["userName"], "ql1");
    let order_discount = find(&ls["discounts"], "target", "order");
    assert_eq!(order_discount["amount"], 10000);
    assert_eq!(order_discount["userName"], "Chủ quán");
    assert_eq!(ls["reprints"].as_array().unwrap().len(), 1);
    assert_eq!(ls["reprints"][0]["orderId"], o1["id"]);
    assert_eq!(ls["shifts"].as_array().unwrap().len(), 1);
    assert_eq!(ls["shifts"][0]["difference"], -10000);
    let by_owner = find(&ls["byUser"], "userName", "Chủ quán");
    assert_eq!(by_owner["cancelledOrders"], 2);
    assert_eq!(by_owner["cancelledAmount"], 60000);
    assert_eq!(by_owner["discounts"], 1);
    assert_eq!(by_owner["reprints"], 1);
    assert_eq!(by_owner["shifts"], 1);
    assert_eq!(by_owner["shiftDifference"], -10000);
    let by_manager = find(&ls["byUser"], "userName", "ql1");
    assert_eq!(by_manager["voidedLines"], 1);
    assert_eq!(by_manager["voidedLinesAmount"], 30000);
    assert_eq!(by_manager["discountAmount"], 5000);

    // Mốc 4:00: 03:59:59 thuộc 14/6, 04:00 thuộc 15/6; theo giờ dùng giờ địa phương của lúc trả.
    let (_, d14) = report(&ctx, &owner, "summary?from=2026-06-14&to=2026-06-14").await;
    assert_eq!(d14["revenue"], 30000);
    let (_, d15) = report(&ctx, &owner, "summary?from=2026-06-15&to=2026-06-15").await;
    assert_eq!(d15["revenue"], 30000);
    assert_eq!(d15["orders"], 1);
    assert_eq!(d15["previous"]["revenue"], 30000);
    assert_eq!(d15["revenueChange"], 0.0);
    let (_, hours) = report(&ctx, &owner, "timeline?from=2026-06-14&to=2026-06-15&granularity=hour").await;
    let points = hours["points"].as_array().unwrap();
    assert_eq!(points.len(), 24);
    // Thứ tự từ mốc 4:00: 4…23, 0…3 — đơn 03:59 nằm cuối ngày kinh doanh.
    let order: Vec<i64> = points.iter().map(|p| p["hour"].as_i64().unwrap()).collect();
    assert_eq!(order[..2], [4, 5]);
    assert_eq!(order[19..], [23, 0, 1, 2, 3]);
    assert_eq!(points[0]["revenue"], 30000);
    assert_eq!(points[23]["revenue"], 30000);
    assert_eq!(
        points.iter().map(|p| p["revenue"].as_i64().unwrap()).sum::<i64>(),
        60000
    );

    // Quyền: Nhân viên bị chặn; Quản lý chỉ thấy quán được gán.
    let (status, _) = report(&ctx, &staff, &format!("summary?{range}")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = report(&ctx, &manager, &format!("summary?{range}&shopId={s2}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, mine) = report(&ctx, &manager, &format!("summary?{range}")).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert_eq!(mine["revenue"], 90000);
    assert_eq!(mine["byShop"].as_array().unwrap().len(), 1);
    let (_, mine) = report(&ctx, &manager, &format!("payments?{range}")).await;
    assert_eq!(mine["rows"][2]["net"], 0);
    let (status, one) = report(&ctx, &owner, &format!("items?{range}&shopId={s2}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(one["rows"][0]["revenue"], 30000);

    // Kỳ không hợp lệ → 400.
    for bad in [
        "summary",
        "summary?from=2026-06-15&to=2026-06-14",
        "summary?from=2026-01-01&to=2027-01-02",
        "timeline?from=2026-06-14&to=2026-06-14&granularity=week",
        "items?from=2026-06-14&to=2026-06-14&groupBy=shop",
    ] {
        let (status, body) = report(&ctx, &owner, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {body}");
    }
    let (status, _) = report(&ctx, &owner, "summary?from=2026-01-01&to=2027-01-01").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn sales_reports_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let a_shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    paid_takeaway(&ctx, &a.owner_token, &a_shop, &menu, "transfer").await;
    let today = business_today(&ctx, &a).await;
    let range = format!("from={today}&to={today}");

    // B gộp mọi quán: chỉ quán của B, không có doanh thu của A.
    let (status, sum) = report(&ctx, &b.owner_token, &format!("summary?{range}")).await;
    assert_eq!(status, StatusCode::OK, "{sum}");
    assert_eq!(sum["revenue"], 0);
    let shops = sum["byShop"].as_array().unwrap();
    assert_eq!(shops.len(), 1);
    assert_ne!(shops[0]["shopId"], json!(a_shop));
    for path in ["summary", "timeline", "channels", "payments", "items", "losses"] {
        let (status, _) = report(&ctx, &b.owner_token, &format!("{path}?{range}&shopId={a_shop}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (_, it) = report(&ctx, &b.owner_token, &format!("items?{range}")).await;
    assert!(it["rows"].as_array().unwrap().is_empty());
    let (_, pm) = report(&ctx, &b.owner_token, &format!("payments?{range}")).await;
    assert!(pm["rows"].as_array().unwrap().iter().all(|r| r["net"] == 0));

    // A thấy đơn của mình.
    let (_, sum) = report(&ctx, &a.owner_token, &format!("summary?{range}")).await;
    assert_eq!(sum["revenue"], 30000);
}

// ----------------------------------------------------------------------
// Báo cáo kho + food cost (docs/plans/reports.md, T2).

/// Trả đơn bằng chuyển khoản đúng số còn phải trả.
async fn pay_transfer(ctx: &Ctx, token: &str, order: &Value) -> Value {
    let (status, paid) = order_action(
        ctx,
        token,
        order,
        "pay",
        json!({ "version": order["version"], "payments": [{ "method": "transfer", "amount": order["amountDue"] }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{paid}");
    paid
}

/// Tạo + hoàn tất phiếu kho.
async fn done_doc(ctx: &Ctx, token: &str, shop: &str, body: Value) -> Value {
    let (status, doc) = new_doc(ctx, token, shop, body).await;
    assert_eq!(status, StatusCode::OK, "{doc}");
    let (status, done) = doc_action(ctx, token, &doc, "complete", json!({})).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    done
}

async fn stock_report(ctx: &Ctx, token: &str, kind: &str, query: &str) -> (StatusCode, Value) {
    call(
        &ctx.app,
        Method::GET,
        &format!("/api/reports/{kind}?{query}"),
        Some(token),
        None,
    )
    .await
}

fn stock_row<'a>(body: &'a Value, shop: &str, ingredient: &str) -> &'a Value {
    body["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["shopId"] == shop && r["ingredientId"] == ingredient)
        .unwrap_or_else(|| panic!("thiếu dòng {shop}/{ingredient}: {body}"))
}

fn qv(row: &Value, column: &str) -> (i64, i64) {
    (
        row[column]["quantity"].as_i64().unwrap(),
        row[column]["value"].as_i64().unwrap(),
    )
}

#[tokio::test]
async fn food_cost_and_stock_reports() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let owner = a.owner_token.clone();
    let shop1 = first_shop(&ctx, &a).await;
    let shop2 = new_shop(&ctx, &a, "Quán 2").await;
    let menu = seed_order_menu(&ctx, &a).await;
    let manager = user_token(&ctx, &a, "quanly", "Manager", vec![&shop1]).await;
    let staff = user_token(&ctx, &a, "nhanvien", "Staff", vec![&shop1]).await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let pearl = new_ingredient(&ctx, &a, "Trân châu", "g").await;
    for (path, lines) in [
        (
            format!("/api/variants/{}/recipe", menu.m),
            json!([{ "ingredientId": milk, "quantity": 100 }]),
        ),
        (
            format!("/api/options/{}/recipe", menu.pearl),
            json!([{ "ingredientId": pearl, "quantity": 30 }]),
        ),
    ] {
        let (status, body) = owner_call(&ctx, &a, Method::PUT, &path, Some(json!({ "lines": lines }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    // Nhập: sữa 2.000 ml 60.000 đ (30 đ/ml), trân châu 1.000 g 20.000 đ (20 đ/g).
    receive(&ctx, &owner, &shop1, &milk, 2000, 60000).await;
    receive(&ctx, &owner, &shop1, &pearl, 1000, 20000).await;

    // Đơn A (quán 1): 2 ly M + trân châu (70.000, có công thức) + 1 ly L (40.000, chưa có công thức); giảm đơn
    // 10.000 → chia 6.363 + 3.636, dư 1 vào dòng lớn: 6.364 / 3.636 → doanh thu 63.636 + 36.364 = 100.000.
    // Giá vốn dòng 1: sữa 200 ml = 6.000 + trân châu 60 g = 1.200 → 7.200.
    let (status, order_a) = open_order(
        &ctx,
        &owner,
        &shop1,
        json!({ "type": "takeaway", "lines": [
            { "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar, menu.pearl], "quantity": 2 },
            { "itemId": menu.item, "variantId": menu.l, "optionIds": [menu.sugar] },
        ] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order_a}");
    let (status, order_a) = order_action(
        &ctx,
        &owner,
        &order_a,
        "discount",
        json!({ "version": order_a["version"], "kind": "amount", "value": 10000, "reason": "khách quen" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order_a}");
    assert_eq!(order_a["total"], 100000);
    pay_transfer(&ctx, &owner, &order_a).await;
    // Đơn B: trả rồi huỷ hoá đơn → không vào food cost; kho trừ rồi cộng lại (cột bán = 0 cho đơn này).
    let order_b = takeaway_order(&ctx, &owner, &shop1, &menu).await;
    let paid_b = pay_transfer(&ctx, &owner, &order_b).await;
    let (status, _) = order_action(
        &ctx,
        &owner,
        &paid_b,
        "void",
        json!({ "version": paid_b["version"], "reason": "Khách trả" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(qty_value(&ctx, &a, &shop1, &milk).await, (1800, 54000));
    assert_eq!(qty_value(&ctx, &a, &shop1, &pearl).await, (940, 18800));

    // Huỷ sữa 300 ml (đổ) = 9.000; huỷ trân châu 40 g (hết hạn) = 800 rồi huỷ phiếu đó (đảo +800).
    done_doc(
        &ctx,
        &owner,
        &shop1,
        json!({ "kind": "waste", "lines": [{ "ingredientId": milk, "inputQuantity": 300, "reason": "spilled" }] }),
    )
    .await;
    let expired = done_doc(
        &ctx,
        &owner,
        &shop1,
        json!({ "kind": "waste", "lines": [{ "ingredientId": pearl, "inputQuantity": 40, "reason": "expired" }] }),
    )
    .await;
    assert_eq!(expired["lines"][0]["value"], -800);
    let (status, _) = doc_action(&ctx, &owner, &expired, "cancel", json!({ "reason": "Ghi nhầm" })).await;
    assert_eq!(status, StatusCode::OK);
    // Kiểm: sữa thiếu 50 ml (45.000 × 50 / 1.500 = 1.500); trân châu thừa 10 g theo 20.000 đ/kg = 200.
    done_doc(
        &ctx,
        &owner,
        &shop1,
        json!({ "kind": "count", "lines": [{ "ingredientId": milk, "counted": 1450 },
                                          { "ingredientId": pearl, "counted": 950 }] }),
    )
    .await;
    // Chuyển 450 ml sữa sang quán 2: 43.500 × 450 / 1.450 = 13.500.
    done_doc(
        &ctx,
        &owner,
        &shop1,
        json!({ "kind": "transfer", "toShopId": shop2, "lines": [{ "ingredientId": milk, "inputQuantity": 450 }] }),
    )
    .await;
    // Đơn C (quán 2): 1 ly M = 30.000, sữa 100 ml = 3.000.
    let order_c = takeaway_order(&ctx, &owner, &shop2, &menu).await;
    pay_transfer(&ctx, &owner, &order_c).await;

    let today = business_today(&ctx, &a).await;
    let q1 = format!("from={today}&to={today}&shopId={shop1}");

    // Food cost quán 1.
    let (status, fc) = stock_report(&ctx, &manager, "food-cost", &q1).await;
    assert_eq!(status, StatusCode::OK, "{fc}");
    let s = &fc["summary"];
    assert_eq!(s["revenue"], 100000);
    assert_eq!(s["costedRevenue"], 63636);
    assert_eq!(s["missingCostRevenue"], 36364);
    assert_eq!(s["theoreticalCost"], 7200);
    assert_eq!(s["wasteCost"], 9000);
    assert_eq!(s["countCost"], 1300);
    assert_eq!(s["actualCost"], 17500);
    assert_eq!(s["theoreticalRatio"], 0.1131);
    assert_eq!(s["actualRatio"], 0.275);
    assert_eq!(s["grossProfit"], 92800);
    assert_eq!(s["actualGrossProfit"], 82500);
    let items = fc["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["itemId"], menu.item.as_str());
    assert_eq!(items[0]["itemName"], "Trà sữa");
    assert_eq!(items[0]["quantity"], 3);
    assert_eq!(items[0]["revenue"], 100000);
    assert_eq!(items[0]["cost"], 7200);
    assert_eq!(items[0]["missingCostQuantity"], 1);
    assert_eq!(items[0]["grossProfit"], 92800);

    // Chủ quán, mọi quán: thêm đơn C.
    let all = format!("from={today}&to={today}");
    let (status, fc) = stock_report(&ctx, &owner, "food-cost", &all).await;
    assert_eq!(status, StatusCode::OK, "{fc}");
    assert_eq!(fc["summary"]["revenue"], 130000);
    assert_eq!(fc["summary"]["theoreticalCost"], 10200);
    assert_eq!(fc["summary"]["actualCost"], 20500);
    assert_eq!(fc["shopIds"].as_array().unwrap().len(), 2);

    // Kho quán 1: từng cột đúng từng đồng; tồn cuối khớp `shop_stock`.
    let (status, st) = stock_report(&ctx, &manager, "stock", &q1).await;
    assert_eq!(status, StatusCode::OK, "{st}");
    let m1 = stock_row(&st, &shop1, &milk);
    assert_eq!(m1["ingredientName"], "Sữa");
    assert_eq!(m1["baseUnit"], "ml");
    assert_eq!(qv(m1, "opening"), (0, 0));
    assert_eq!(qv(m1, "receipt"), (2000, 60000));
    assert_eq!(qv(m1, "sale"), (-200, -6000));
    assert_eq!(qv(m1, "waste"), (-300, -9000));
    assert_eq!(qv(m1, "count"), (-50, -1500));
    assert_eq!(qv(m1, "transferOut"), (-450, -13500));
    assert_eq!(qv(m1, "transferIn"), (0, 0));
    assert_eq!(qv(m1, "docReversal"), (0, 0));
    assert_eq!(qv(m1, "closing"), (1000, 30000));
    assert_eq!(qv(m1, "closing"), qty_value(&ctx, &a, &shop1, &milk).await);
    let p1 = stock_row(&st, &shop1, &pearl);
    assert_eq!(qv(p1, "receipt"), (1000, 20000));
    assert_eq!(qv(p1, "sale"), (-60, -1200));
    assert_eq!(qv(p1, "waste"), (-40, -800));
    assert_eq!(qv(p1, "count"), (10, 200));
    assert_eq!(qv(p1, "docReversal"), (40, 800));
    assert_eq!(qv(p1, "closing"), (950, 19000));
    assert_eq!(qv(p1, "closing"), qty_value(&ctx, &a, &shop1, &pearl).await);
    assert_eq!(st["rows"].as_array().unwrap().len(), 2);
    assert_eq!(st["totalValue"]["closing"], 49000);
    assert_eq!(st["totalValue"]["receipt"], 80000);
    // Hao hụt theo lý do: phiếu "hết hạn" đã huỷ trong kỳ → 0 → không hiện.
    assert_eq!(st["wasteByReason"], json!([{ "reason": "spilled", "value": 9000 }]));
    let variances = st["countVariances"].as_array().unwrap();
    assert_eq!(variances.len(), 2);
    let v = |ing: &str| variances.iter().find(|r| r["ingredientId"] == ing).unwrap().clone();
    assert_eq!(
        (v(&milk)["quantity"].clone(), v(&milk)["value"].clone()),
        (json!(-50), json!(-1500))
    );
    assert_eq!(
        (v(&pearl)["quantity"].clone(), v(&pearl)["value"].clone()),
        (json!(10), json!(200))
    );

    // Mọi quán: quán 2 nhận chuyển + bán; tồn cuối khớp.
    let (status, st) = stock_report(&ctx, &owner, "stock", &all).await;
    assert_eq!(status, StatusCode::OK, "{st}");
    let m2 = stock_row(&st, &shop2, &milk);
    assert_eq!(qv(m2, "transferIn"), (450, 13500));
    assert_eq!(qv(m2, "sale"), (-100, -3000));
    assert_eq!(qv(m2, "closing"), (350, 10500));
    assert_eq!(qv(m2, "closing"), qty_value(&ctx, &a, &shop2, &milk).await);
    assert_eq!(st["totalValue"]["closing"], 59500);
    assert_eq!(st["totalValue"]["transferIn"], 13500);

    // Kỳ sau (ngày mai): mọi thứ thành tồn đầu kỳ, không có biến động trong kỳ.
    let tomorrow = today.succ_opt().unwrap();
    let (status, st) = stock_report(
        &ctx,
        &owner,
        "stock",
        &format!("from={tomorrow}&to={tomorrow}&shopId={shop1}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{st}");
    let m1 = stock_row(&st, &shop1, &milk);
    assert_eq!(qv(m1, "opening"), (1000, 30000));
    assert_eq!(qv(m1, "receipt"), (0, 0));
    assert_eq!(qv(m1, "closing"), (1000, 30000));
    assert_eq!(st["wasteByReason"], json!([]));
    let (_, fc) = stock_report(&ctx, &owner, "food-cost", &format!("from={tomorrow}&to={tomorrow}")).await;
    assert_eq!(fc["summary"]["revenue"], 0);
    assert!(fc["summary"]["theoreticalRatio"].is_null());
    // Kỳ trước hôm nay: chưa có gì.
    let yesterday = today.pred_opt().unwrap();
    let (_, st) = stock_report(&ctx, &owner, "stock", &format!("from={yesterday}&to={yesterday}")).await;
    assert_eq!(st["rows"], json!([]));

    // Quyền: Nhân viên bị chặn; Quản lý không xem quán không được gán (404), mặc định chỉ quán được gán.
    for kind in ["food-cost", "stock"] {
        let (status, _) = stock_report(&ctx, &staff, kind, &q1).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{kind}");
        let (status, _) = stock_report(&ctx, &manager, kind, &format!("from={today}&to={today}&shopId={shop2}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{kind}");
        let (status, _) = stock_report(&ctx, &owner, kind, &format!("from={today}&to={yesterday}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}");
        let far = today - chrono::Days::new(366);
        let (status, _) = stock_report(&ctx, &owner, kind, &format!("from={far}&to={today}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}");
        let (status, _) = stock_report(&ctx, &owner, kind, &format!("from={today}&to={today}&shopId=abc")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}");
    }
    let (_, fc) = stock_report(&ctx, &manager, "food-cost", &format!("from={today}&to={today}")).await;
    assert_eq!(fc["summary"]["revenue"], 100000);
    assert_eq!(fc["shopIds"], json!([shop1]));
    let (_, st) = stock_report(&ctx, &manager, "stock", &format!("from={today}&to={today}")).await;
    assert!(st["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["shopId"] == shop1.as_str()));
    // Thiếu kỳ → 400 (luật chung của T1).
    let (status, _) = stock_report(&ctx, &manager, "stock", &format!("to={today}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn stock_reports_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let a_shop = first_shop(&ctx, &a).await;
    let a_milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    receive(&ctx, &a.owner_token, &a_shop, &a_milk, 100, 1000).await;
    let pa = {
        let d = business_today(&ctx, &a).await;
        format!("from={d}&to={d}")
    };
    let pb = {
        let d = business_today(&ctx, &b).await;
        format!("from={d}&to={d}")
    };

    // B không xem được quán của A (404) và báo cáo của B không có dữ liệu A.
    for kind in ["food-cost", "stock"] {
        let (status, _) = stock_report(&ctx, &b.owner_token, kind, &format!("{pb}&shopId={a_shop}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{kind}");
    }
    let (status, st) = stock_report(&ctx, &b.owner_token, "stock", &pb).await;
    assert_eq!(status, StatusCode::OK, "{st}");
    assert_eq!(st["rows"], json!([]));
    assert_eq!(st["totalValue"]["receipt"], 0);
    let (_, fc) = stock_report(&ctx, &b.owner_token, "food-cost", &pb).await;
    assert_eq!(fc["summary"]["revenue"], 0);
    // A vẫn thấy đủ.
    let (_, st) = stock_report(&ctx, &a.owner_token, "stock", &pa).await;
    assert_eq!(qv(stock_row(&st, &a_shop, &a_milk), "closing"), (100, 1000));
}

// ---------- Sửa sau 4a: người đã khoá ----------

#[tokio::test]
async fn disabled_users_are_blocked_in_hr() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &t).await;
    let staff_token = user_token(&ctx, &t, "nvkhoa", "Staff", vec![&shop]).await;
    let staff = me_id(&ctx, &staff_token).await;
    let mgr_token = user_token(&ctx, &t, "qlkhoa", "Manager", vec![&shop]).await;
    let today = chrono::Utc::now().date_naive();
    let work_date = (today + chrono::Duration::days(3)).to_string();
    let shift_body = json!({ "userId": staff, "workDate": work_date, "startTime": "08:00", "endTime": "12:00" });

    // Chưa khoá: xếp ca được.
    let (status, body) = new_work_shift(&ctx, &mgr_token, &shop, shift_body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, _) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        &format!("/api/users/{staff}"),
        Some(json!({ "disabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Người bị khoá không chấm công được (phiên hết hiệu lực), cũng không đăng nhập lại được.
    let (status, _) = post(
        &ctx,
        &staff_token,
        "/api/attendance/check-in",
        json!({ "shopId": shop }),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = login(&ctx, &t.code, "nvkhoa", "user-pass-123").await;
    assert_ne!(status, StatusCode::OK);

    // Xếp ca mới (Quản lý / Chủ quán) → 400 `user_disabled`.
    let other_day = (today + chrono::Duration::days(4)).to_string();
    for token in [&mgr_token, &t.owner_token] {
        let (status, body) = new_work_shift(
            &ctx,
            token,
            &shop,
            json!({ "userId": staff, "workDate": other_day, "startTime": "13:00", "endTime": "17:00" }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "user_disabled");
    }

    // Thêm tay lượt chấm → 400 `user_disabled`.
    let (status, body) = post(
        &ctx,
        &mgr_token,
        &format!("/api/shops/{shop}/attendances"),
        json!({ "userId": staff, "checkInAt": ago(120), "checkOutAt": ago(60), "reason": "Quên chấm" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], "user_disabled");

    // Tạo đơn nghỉ hộ (Quản lý, Chủ quán) → 400 `user_disabled`.
    for token in [&mgr_token, &t.owner_token] {
        let (status, body) = post(
            &ctx,
            token,
            "/api/leave-requests",
            json!({ "userId": staff, "kind": "sick", "startDate": work_date }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["code"], "user_disabled");
    }

    // Mở khoá: thao tác lại được.
    let (status, _) = owner_call(
        &ctx,
        &t,
        Method::PATCH,
        &format!("/api/users/{staff}"),
        Some(json!({ "disabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = post(
        &ctx,
        &mgr_token,
        "/api/leave-requests",
        json!({ "userId": staff, "kind": "sick", "startDate": work_date }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

// ---------- Sửa sau 6a: food cost thiếu giá một phần ----------

#[tokio::test]
async fn food_cost_flags_lines_with_partial_ingredient_cost() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let owner = a.owner_token.clone();
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let pearl = new_ingredient(&ctx, &a, "Trân châu", "g").await;
    for (path, lines) in [
        (
            format!("/api/variants/{}/recipe", menu.m),
            json!([{ "ingredientId": milk, "quantity": 100 }]),
        ),
        (
            format!("/api/options/{}/recipe", menu.pearl),
            json!([{ "ingredientId": pearl, "quantity": 30 }]),
        ),
    ] {
        let (status, body) = owner_call(&ctx, &a, Method::PUT, &path, Some(json!({ "lines": lines }))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    // Chỉ nhập sữa (30 đ/ml); trân châu chưa nhập → xuất bán với giá trị 0.
    receive(&ctx, &owner, &shop, &milk, 1000, 30000).await;

    // M + trân châu (35.000, thiếu giá trân châu: giá vốn 3.000 chỉ là một phần) + M (30.000, đủ: 3.000)
    // + L (40.000, chưa có công thức).
    let (status, order) = open_order(
        &ctx,
        &owner,
        &shop,
        json!({ "type": "takeaway", "lines": [
            { "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar, menu.pearl] },
            { "itemId": menu.item, "variantId": menu.m, "optionIds": [menu.sugar] },
            { "itemId": menu.item, "variantId": menu.l, "optionIds": [menu.sugar] },
        ] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    assert_eq!(order["amountDue"], 105000);
    pay_transfer(&ctx, &owner, &order).await;

    let today = business_today(&ctx, &a).await;
    let (status, fc) = stock_report(
        &ctx,
        &owner,
        "food-cost",
        &format!("from={today}&to={today}&shopId={shop}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{fc}");
    let s = &fc["summary"];
    assert_eq!(s["revenue"], 105000);
    assert_eq!(s["costedRevenue"], 30000);
    assert_eq!(s["missingCostRevenue"], 75000);
    assert_eq!(s["partialCostRevenue"], 35000);
    assert_eq!(s["partialCost"], 3000);
    assert_eq!(s["theoreticalCost"], 3000);
    assert_eq!(s["theoreticalRatio"], 0.1);
    assert_eq!(s["grossProfit"], 102000);
    let item = &fc["items"][0];
    assert_eq!(item["quantity"], 3);
    assert_eq!(item["costedRevenue"], 30000);
    assert_eq!(item["cost"], 3000);
    assert_eq!(item["missingCostQuantity"], 2);
    assert_eq!(item["partialCostQuantity"], 1);
    assert_eq!(item["costRatio"], 0.1);
}

// ----------------------------------------------------------------------
// Lương 5a, T1 (docs/plans/payroll.md): cài đặt, mức lương, phụ cấp, thưởng / phạt, ứng, khoá tháng đã chốt.

/// Ghi thẳng kỳ lương (API chốt là việc T2). `status`: `locked` hoặc `reopened`.
async fn set_payroll_run(ctx: &Ctx, t: &Tenant, month: &str, status: &str) -> Uuid {
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payroll_runs (id, tenant_id, month, status, locked_at, locked_by, reopened_at, reopened_by, \
           reopen_reason) \
         SELECT $1, u.tenant_id, $2::date, $3, now(), u.id, r.at, CASE WHEN r.at IS NULL THEN NULL ELSE u.id END, \
           CASE WHEN r.at IS NULL THEN NULL ELSE 'sửa công' END \
         FROM users u, (SELECT CASE WHEN $3 = 'reopened' THEN now() END AS at) r WHERE u.role = 'Owner' LIMIT 1 \
         ON CONFLICT (tenant_id, month) DO UPDATE SET status = EXCLUDED.status, reopened_at = EXCLUDED.reopened_at, \
           reopened_by = EXCLUDED.reopened_by, reopen_reason = EXCLUDED.reopen_reason RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(format!("{month}-01"))
    .bind(status)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    id
}

async fn ok_post(ctx: &Ctx, token: &str, path: &str, body: Value) -> Value {
    let (status, res) = post(ctx, token, path, body).await;
    assert_eq!(status, StatusCode::OK, "{path}: {res}");
    res
}

fn id_of(value: &Value) -> String {
    value["id"].as_str().unwrap().to_owned()
}

/// Dữ liệu lương đủ mọi loại của một cửa hàng (tháng 11/2026).
struct PaySeed {
    staff: String,
    rate: String,
    kind: String,
    allowance: String,
    adjustment: String,
    advance: String,
}

async fn seed_pay(ctx: &Ctx, t: &Tenant, staff: &str) -> PaySeed {
    let o = &t.owner_token;
    let rate = ok_post(
        ctx,
        o,
        &format!("/api/employees/{staff}/pay-rates"),
        json!({ "kind": "hourly", "amount": 25_000, "effectiveFrom": "2026-11-01", "note": " Thử việc " }),
    )
    .await;
    assert_eq!(rate["note"], "Thử việc");
    let kind = ok_post(
        ctx,
        o,
        "/api/allowance-types",
        json!({ "name": "Ăn trưa", "basis": "per_workday" }),
    )
    .await;
    let allowance = ok_post(
        ctx,
        o,
        &format!("/api/employees/{staff}/allowances"),
        json!({ "allowanceTypeId": kind["id"], "amount": 30_000, "effectiveFrom": "2026-11-01" }),
    )
    .await;
    let adjustment = ok_post(
        ctx,
        o,
        "/api/pay-adjustments",
        json!({ "userId": staff, "month": "2026-11", "amount": -50_000, "reason": "Vỡ ly" }),
    )
    .await;
    let advance = ok_post(
        ctx,
        o,
        "/api/salary-advances",
        json!({ "userId": staff, "advancedOn": "2026-11-20", "amount": 1_000_000 }),
    )
    .await;
    PaySeed {
        staff: staff.to_owned(),
        rate: id_of(&rate),
        kind: id_of(&kind),
        allowance: id_of(&allowance),
        adjustment: id_of(&adjustment),
        advance: id_of(&advance),
    }
}

/// Mọi API nhập liệu lương trên dữ liệu `s`.
fn pay_calls(s: &PaySeed) -> Vec<(Method, String, Option<Value>)> {
    let PaySeed {
        staff,
        rate,
        kind,
        allowance,
        adjustment,
        advance,
    } = s;
    vec![
        (Method::GET, format!("/api/employees/{staff}/pay-rates"), None),
        (
            Method::POST,
            format!("/api/employees/{staff}/pay-rates"),
            Some(json!({ "kind": "hourly", "amount": 1, "effectiveFrom": "2026-11-02" })),
        ),
        (Method::DELETE, format!("/api/pay-rates/{rate}"), None),
        (
            Method::PATCH,
            format!("/api/allowance-types/{kind}"),
            Some(json!({ "name": "x" })),
        ),
        (Method::GET, format!("/api/employees/{staff}/allowances"), None),
        (
            Method::POST,
            format!("/api/employees/{staff}/allowances"),
            Some(json!({ "allowanceTypeId": kind, "amount": 1, "effectiveFrom": "2026-11-02" })),
        ),
        (Method::DELETE, format!("/api/employee-allowances/{allowance}"), None),
        (
            Method::POST,
            format!("/api/pay-adjustments/{adjustment}/void"),
            Some(json!({ "reason": "x" })),
        ),
        (
            Method::POST,
            format!("/api/salary-advances/{advance}/void"),
            Some(json!({ "reason": "x" })),
        ),
    ]
}

const PAY_TABLES: [&str; 8] = [
    "pay_rates",
    "allowance_types",
    "employee_allowances",
    "pay_adjustments",
    "salary_advances",
    "payroll_runs",
    "payslips",
    "payslip_lines",
];

#[tokio::test]
async fn payroll_tables_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let (a_staff, _) = create_staff(&ctx, &a.owner_token, "nv-a", vec![]).await;
    let (b_staff, _) = create_staff(&ctx, &b.owner_token, "nv-b", vec![]).await;
    let s = seed_pay(&ctx, &a, &a_staff).await;
    let run = set_payroll_run(&ctx, &a, "2026-10", "locked").await;
    let staff_id = Uuid::parse_str(&a_staff).unwrap();
    let slip = Uuid::new_v4();
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    sqlx::query(
        "INSERT INTO payslips (id, tenant_id, run_id, user_id, pay_kind, gross, deductions, advances, carried_debt, \
           net) VALUES ($1, $2, $3, $4, 'hourly', 10, 0, 0, 0, 10)",
    )
    .bind(slip)
    .bind(a.id)
    .bind(run)
    .bind(staff_id)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO payslip_lines (id, tenant_id, payslip_id, sort_order, kind, label, amount) \
         VALUES ($1, $2, $3, 0, 'regular', 'Giờ công', 10)",
    )
    .bind(Uuid::new_v4())
    .bind(a.id)
    .bind(slip)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    // API: dữ liệu của A với B là 404; danh sách của B rỗng.
    for (method, path, body) in pay_calls(&s) {
        let (status, _) = owner_call(&ctx, &b, method.clone(), &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let (_, types) = get(&ctx, &b.owner_token, "/api/allowance-types").await;
    assert_eq!(types, json!([]));
    let (status, rates) = get(&ctx, &b.owner_token, "/api/pay-rates").await;
    assert_eq!(status, StatusCode::OK);
    // B chỉ thấy người của B (Chủ quán + nv-b), chưa ai có mức lương.
    let rates = rates.as_array().unwrap();
    assert_eq!(rates.len(), 2, "{rates:?}");
    assert!(rates.iter().any(|r| r["userId"] == b_staff));
    assert!(rates.iter().all(|r| r["userId"] != a_staff && r["current"].is_null()));
    for path in ["pay-adjustments", "salary-advances"] {
        let (status, list) = get(
            &ctx,
            &b.owner_token,
            &format!("/api/{path}?month=2026-11&userId={a_staff}"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(list, json!({ "month": "2026-11", "locked": false, "items": [] }));
        // Kỳ đã chốt của A không khoá tháng của B.
        let (_, list) = get(&ctx, &b.owner_token, &format!("/api/{path}?month=2026-10")).await;
        assert_eq!(list["locked"], false);
    }
    // B ghi khoản cho người của A / dùng loại phụ cấp của A: 400.
    for (path, body) in [
        (
            "/api/pay-adjustments".to_owned(),
            json!({ "userId": a_staff, "month": "2026-11", "amount": 1, "reason": "x" }),
        ),
        (
            "/api/salary-advances".to_owned(),
            json!({ "userId": a_staff, "advancedOn": "2026-11-01", "amount": 1 }),
        ),
        (
            format!("/api/employees/{b_staff}/allowances"),
            json!({ "allowanceTypeId": s.kind, "amount": 1, "effectiveFrom": "2026-11-01" }),
        ),
    ] {
        let (status, _) = post(&ctx, &b.owner_token, &path, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
    }

    // DB: transaction của B không thấy, không sửa / xoá được dòng nào của A; mọi bảng của A đều có dữ liệu.
    for table in PAY_TABLES {
        let sql = |s: String| sqlx::AssertSqlSafe(s);
        let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
        let n: i64 = sqlx::query_scalar(sql(format!("SELECT count(*) FROM {table} WHERE tenant_id = $1")))
            .bind(a.id)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(n, 0, "{table}");
        let deleted = sqlx::query(sql(format!("DELETE FROM {table} WHERE tenant_id = $1")))
            .bind(a.id)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_eq!(deleted.rows_affected(), 0, "{table}");
        drop(tx);
        // Chép một dòng của A sang transaction của B (giữ tenant_id của A): WITH CHECK chặn.
        let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
        let row: Value = sqlx::query_scalar(sql(format!("SELECT to_jsonb(x) FROM {table} x LIMIT 1")))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        drop(tx);
        let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
        let err = sqlx::query(sql(format!(
            "INSERT INTO {table} SELECT * FROM jsonb_populate_record(NULL::{table}, $1)"
        )))
        .bind(row)
        .execute(&mut *tx)
        .await
        .unwrap_err();
        assert!(err.to_string().contains("row-level security"), "{table}: {err}");
    }
    // Khoá ngoại ghép: dòng của B không trỏ được sang người của A.
    let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
    let err = sqlx::query(
        "INSERT INTO pay_rates (id, tenant_id, user_id, kind, amount, effective_from, created_by) \
         VALUES ($1, $2, $3, 'hourly', 1, '2026-11-01', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(b.id)
    .bind(staff_id)
    .bind(Uuid::parse_str(&b_staff).unwrap())
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert!(err.to_string().contains("foreign key"), "{err}");
}

#[tokio::test]
async fn payroll_inputs_are_owner_only() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &t).await;
    let manager = user_token(&ctx, &t, "ql1", "Manager", vec![&shop]).await;
    let staff = user_token(&ctx, &t, "nv1", "Staff", vec![&shop]).await;
    let staff_id = me_id(&ctx, &staff).await;
    let s = seed_pay(&ctx, &t, &staff_id).await;

    let mut calls = pay_calls(&s);
    calls.extend([
        (Method::GET, "/api/pay-rates".to_owned(), None),
        (Method::GET, "/api/allowance-types".to_owned(), None),
        (
            Method::POST,
            "/api/allowance-types".to_owned(),
            Some(json!({ "name": "Xăng", "basis": "monthly" })),
        ),
        (Method::GET, "/api/pay-adjustments?month=2026-11".to_owned(), None),
        (
            Method::POST,
            "/api/pay-adjustments".to_owned(),
            Some(json!({ "userId": staff_id, "month": "2026-11", "amount": 1, "reason": "x" })),
        ),
        (Method::GET, "/api/salary-advances?month=2026-11".to_owned(), None),
        (
            Method::POST,
            "/api/salary-advances".to_owned(),
            Some(json!({ "userId": staff_id, "advancedOn": "2026-11-20", "amount": 1 })),
        ),
        (
            Method::PATCH,
            "/api/tenant".to_owned(),
            Some(json!({ "standardWorkdays": 24 })),
        ),
        // Nhật ký có số tiền lương: chỉ Chủ quán xem được (Q27).
        (Method::GET, "/api/audit-log".to_owned(), None),
        (Method::GET, "/api/audit-log?action=pay_rate.create".to_owned(), None),
    ]);
    for token in [&manager, &staff] {
        for (method, path, body) in &calls {
            let (status, _) = call(&ctx.app, method.clone(), path, Some(token), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        }
    }

    // Cài đặt lương: mặc định, sửa, giá trị sai; vai trò khác nhận `null` ở cả `me` và lúc đăng nhập.
    let (_, me) = get(&ctx, &t.owner_token, "/api/auth/me").await;
    assert_eq!(me["tenant"]["standardWorkdays"], 26);
    assert_eq!(me["tenant"]["overtimeMultiplier"], 1.0);
    assert_eq!(me["tenant"]["latePenaltyAmount"], 0);
    assert_eq!(me["tenant"]["absencePenaltyAmount"], 0);
    let settings = json!({ "standardWorkdays": 24, "overtimeMultiplier": 1.55, "latePenaltyAmount": 20_000,
                           "absencePenaltyAmount": 100_000 });
    let (status, body) = patch(&ctx, &t.owner_token, "/api/tenant", settings.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, login_body) = login(&ctx, &t.code, "nv1", "nv1-pass-123").await;
    let (_, manager_me) = get(&ctx, &manager, "/api/auth/me").await;
    let (_, staff_me) = get(&ctx, &staff, "/api/auth/me").await;
    assert_eq!(manager_me["tenant"]["dayStartHour"], 4);
    for (key, value) in settings.as_object().unwrap() {
        assert_eq!(&body[key], value, "{key}");
        for other in [&manager_me["tenant"], &staff_me["tenant"]] {
            assert_eq!(other.get(key), Some(&Value::Null), "{key}");
        }
        assert!(login_body["user"]["tenant"][key].is_null(), "{key}");
    }
    let (_, log) = get(&ctx, &t.owner_token, "/api/audit-log?action=tenant.update_settings").await;
    assert_eq!(
        log["items"][0]["changes"]["overtimeMultiplier"],
        json!({ "from": 1.0, "to": 1.55 })
    );
    for bad in [
        json!({ "standardWorkdays": 0 }),
        json!({ "standardWorkdays": 32 }),
        json!({ "overtimeMultiplier": 0.9 }),
        json!({ "overtimeMultiplier": 5.1 }),
        json!({ "overtimeMultiplier": 1.555 }),
        json!({ "latePenaltyAmount": -1 }),
        json!({ "absencePenaltyAmount": -1 }),
    ] {
        let (status, _) = patch(&ctx, &t.owner_token, "/api/tenant", bad.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
}

#[tokio::test]
async fn payroll_inputs_validate_and_audit() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let o = t.owner_token.as_str();
    let (staff, _) = create_staff(&ctx, o, "nv1", vec![]).await;
    let s = seed_pay(&ctx, &t, &staff).await;
    let rates = format!("/api/employees/{staff}/pay-rates");
    let allowances = format!("/api/employees/{staff}/allowances");
    let ghost = Uuid::new_v4();

    // Giá trị sai → 400.
    let rate = |kind: &str, amount: i64, from: &str| json!({ "kind": kind, "amount": amount, "effectiveFrom": from });
    let assign =
        |amount: i64, from: &str| json!({ "allowanceTypeId": s.kind, "amount": amount, "effectiveFrom": from });
    let adjust = |month: &str, amount: i64, reason: &str| json!({ "userId": staff, "month": month, "amount": amount, "reason": reason });
    let advance = |on: &str, amount: i64| json!({ "userId": staff, "advancedOn": on, "amount": amount });
    let tomorrow = (business_today(&ctx, &t).await + chrono::Duration::days(1)).to_string();
    for (path, body) in [
        (rates.as_str(), rate("daily", 1, "2026-11-05")),
        (&rates, rate("hourly", 0, "2026-11-05")),
        (&rates, rate("hourly", 1_000_000_001, "2026-11-05")),
        (&rates, rate("hourly", 1, "2026-11-31")),
        (&rates, rate("hourly", 1, "1999-11-01")),
        (&allowances, assign(-1, "2026-11-05")),
        (&allowances, assign(1, "05/11/2026")),
        (
            &allowances,
            json!({ "allowanceTypeId": ghost, "amount": 1, "effectiveFrom": "2026-11-05" }),
        ),
        ("/api/allowance-types", json!({ "name": "Xăng" })),
        ("/api/allowance-types", json!({ "name": " ", "basis": "monthly" })),
        ("/api/allowance-types", json!({ "name": "Xăng", "basis": "daily" })),
        ("/api/pay-adjustments", adjust("2026-13", 1, "x")),
        ("/api/pay-adjustments", adjust("2026-11", 0, "x")),
        ("/api/pay-adjustments", adjust("2026-11", 1, &"x".repeat(201))),
        (
            "/api/pay-adjustments",
            json!({ "userId": ghost, "month": "2026-11", "amount": 1, "reason": "x" }),
        ),
        ("/api/salary-advances", advance("2026-11-20", 0)),
        ("/api/salary-advances", advance(&tomorrow, 1)),
        (
            "/api/salary-advances",
            json!({ "userId": ghost, "advancedOn": "2026-11-20", "amount": 1 }),
        ),
    ] {
        let (status, res) = post(&ctx, o, path, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path} {body}: {res}");
    }
    for path in ["/api/pay-adjustments", "/api/salary-advances?month=2026-1"] {
        assert_eq!(get(&ctx, o, path).await.0, StatusCode::BAD_REQUEST, "{path}");
    }
    let ghost_rates = format!("/api/employees/{ghost}/pay-rates");
    assert_eq!(get(&ctx, o, &ghost_rates).await.0, StatusCode::NOT_FOUND);

    // Trùng → 409: cùng người cùng ngày; tên phụ cấp không phân biệt hoa thường.
    for (path, body) in [
        (rates.as_str(), rate("monthly", 7_800_000, "2026-11-01")),
        (&allowances, assign(40_000, "2026-11-01")),
        ("/api/allowance-types", json!({ "name": "ăn TRƯA", "basis": "monthly" })),
    ] {
        let (status, res) = post(&ctx, o, path, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}: {res}");
        assert_ne!(res["code"], "payroll_locked");
    }

    // Lịch sử mức lương: mới nhất trước; xoá được, xoá lần hai 404.
    let second = ok_post(&ctx, o, &rates, rate("monthly", 7_800_000, "2026-12-01")).await;
    assert_eq!(second["effectiveFrom"], "2026-12-01");
    let (_, list) = get(&ctx, o, &rates).await;
    assert_eq!(
        (&list[0]["kind"], &list[1]["kind"]),
        (&json!("monthly"), &json!("hourly"))
    );
    let path = format!("/api/pay-rates/{}", id_of(&second));
    assert_eq!(
        owner_call(&ctx, &t, Method::DELETE, &path, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        owner_call(&ctx, &t, Method::DELETE, &path, None).await.0,
        StatusCode::NOT_FOUND
    );

    // Loại phụ cấp: đã gán thì không đổi cách tính, đổi tên / ngừng dùng được; ngừng dùng chỉ còn cho dừng (0 đ).
    let kind = format!("/api/allowance-types/{}", s.kind);
    let (status, _) = patch(&ctx, o, &kind, json!({ "basis": "monthly" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, body) = patch(&ctx, o, &kind, json!({ "name": "Cơm trưa", "active": false })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        (&body["name"], &body["basis"]),
        (&json!("Cơm trưa"), &json!("per_workday"))
    );
    let (status, _) = post(&ctx, o, &allowances, assign(35_000, "2026-12-01")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let stop = ok_post(&ctx, o, &allowances, assign(0, "2026-12-01")).await;
    assert_eq!((&stop["amount"], &stop["typeActive"]), (&json!(0), &json!(false)));
    let free = ok_post(
        &ctx,
        o,
        "/api/allowance-types",
        json!({ "name": "Xăng", "basis": "monthly" }),
    )
    .await;
    assert_eq!(free["sortOrder"], 1);
    let path = format!("/api/allowance-types/{}", id_of(&free));
    let (status, body) = patch(&ctx, o, &path, json!({ "basis": "per_workday" })).await;
    assert_eq!((status, &body["basis"]), (StatusCode::OK, &json!("per_workday")));

    // Huỷ: bắt buộc lý do, không huỷ hai lần; dòng vẫn còn trong danh sách.
    let (status, body) = post(&ctx, o, "/api/pay-adjustments", adjust("2026-11", 1, "  ")).await;
    assert_eq!(
        (status, &body["code"]),
        (StatusCode::BAD_REQUEST, &json!("reason_required"))
    );
    for (name, id) in [("pay-adjustments", &s.adjustment), ("salary-advances", &s.advance)] {
        let path = format!("/api/{name}/{id}/void");
        for bad in [json!({}), json!({ "reason": " " })] {
            let (status, body) = post(&ctx, o, &path, bad).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body["code"], "reason_required");
        }
        let body = ok_post(&ctx, o, &path, json!({ "reason": "Nhập nhầm" })).await;
        assert_eq!(body["voidReason"], "Nhập nhầm");
        assert!(body["voidedAt"].is_string() && body["voidedByName"].is_string());
        let (status, _) = post(&ctx, o, &path, json!({ "reason": "lần hai" })).await;
        assert_eq!(status, StatusCode::CONFLICT);
        let (_, list) = get(&ctx, o, &format!("/api/{name}?month=2026-11&userId={staff}")).await;
        assert_eq!(list["items"].as_array().unwrap().len(), 1);
        assert_eq!(list["items"][0]["voidReason"], "Nhập nhầm");
        let (_, list) = get(&ctx, o, &format!("/api/{name}?month=2026-12")).await;
        assert_eq!(list["items"], json!([]));
    }

    // Người đã bị khoá tài khoản vẫn nhập được (Q18).
    let (status, _) = patch(&ctx, o, &format!("/api/users/{staff}"), json!({ "disabled": true })).await;
    assert_eq!(status, StatusCode::OK);
    ok_post(&ctx, o, "/api/pay-adjustments", adjust("2026-11", 200_000, "Thưởng")).await;

    // Mỗi thay đổi thành công một dòng nhật ký (Q27); thao tác lỗi không ghi.
    for (action, n) in [
        ("pay_rate.create", 2),
        ("pay_rate.delete", 1),
        ("allowance_type.create", 2),
        ("allowance_type.update", 2),
        ("allowance.create", 2),
        ("pay_adjustment.create", 2),
        ("pay_adjustment.void", 1),
        ("advance.create", 1),
        ("advance.void", 1),
    ] {
        assert_eq!(audit_count(&ctx, &t, action).await, n, "{action}");
    }
    let (_, log) = get(&ctx, o, "/api/audit-log?action=pay_adjustment.void").await;
    let changes = &log["items"][0]["changes"];
    assert_eq!(changes["amount"], json!({ "from": -50_000 }));
    assert_eq!(changes["voidReason"]["to"], "Nhập nhầm");
}

fn assert_locked((status, body): (StatusCode, Value), month: &str) {
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["code"], "payroll_locked", "{body}");
    assert!(body["message"].as_str().unwrap().contains(month), "{body}");
}

#[tokio::test]
async fn locked_payroll_month_blocks_inputs() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let o = t.owner_token.as_str();
    let (staff, _) = create_staff(&ctx, o, "nv1", vec![]).await;
    let s = seed_pay(&ctx, &t, &staff).await;
    let rates = format!("/api/employees/{staff}/pay-rates");
    let allowances = format!("/api/employees/{staff}/allowances");
    let rate = |from: &str| json!({ "kind": "hourly", "amount": 30_000, "effectiveFrom": from });
    let assign = |from: &str| json!({ "allowanceTypeId": s.kind, "amount": 1, "effectiveFrom": from });
    let adjust = |month: &str| json!({ "userId": staff, "month": month, "amount": 1, "reason": "x" });
    let advance = |on: &str| json!({ "userId": staff, "advancedOn": on, "amount": 1 });
    let delete = format!("/api/pay-rates/{}", s.rate);
    let delete_allowance = format!("/api/employee-allowances/{}", s.allowance);
    let void_adjustment = format!("/api/pay-adjustments/{}/void", s.adjustment);
    let void_advance = format!("/api/salary-advances/{}/void", s.advance);
    let reason = json!({ "reason": "x" });

    set_payroll_run(&ctx, &t, "2026-11", "locked").await;
    let m = "11/2026";
    // Hiệu lực trong tháng đã chốt (ngày đầu, ngày cuối) và lùi về trước đều bị chặn.
    for from in ["2026-11-02", "2026-11-30", "2026-10-15", "2025-01-01"] {
        assert_locked(post(&ctx, o, &rates, rate(from)).await, m);
        assert_locked(post(&ctx, o, &allowances, assign(from)).await, m);
    }
    assert_locked(owner_call(&ctx, &t, Method::DELETE, &delete, None).await, m);
    assert_locked(owner_call(&ctx, &t, Method::DELETE, &delete_allowance, None).await, m);
    assert_locked(post(&ctx, o, "/api/pay-adjustments", adjust("2026-11")).await, m);
    assert_locked(post(&ctx, o, "/api/salary-advances", advance("2026-11-01")).await, m);
    assert_locked(post(&ctx, o, "/api/salary-advances", advance("2026-11-30")).await, m);
    assert_locked(post(&ctx, o, &void_adjustment, reason.clone()).await, m);
    assert_locked(post(&ctx, o, &void_advance, reason.clone()).await, m);
    for name in ["pay-adjustments", "salary-advances"] {
        let (_, list) = get(&ctx, o, &format!("/api/{name}?month=2026-11")).await;
        assert_eq!(list["locked"], true);
        assert_eq!(list["items"].as_array().unwrap().len(), 1);
    }

    // Tháng sau vẫn nhập được; khoản chỉ thuộc một tháng thì tháng trước cũng được.
    ok_post(&ctx, o, &rates, rate("2026-12-01")).await;
    ok_post(&ctx, o, &allowances, assign("2026-12-01")).await;
    for month in ["2026-10", "2026-12"] {
        ok_post(&ctx, o, "/api/pay-adjustments", adjust(month)).await;
    }
    ok_post(&ctx, o, "/api/salary-advances", advance("2026-10-31")).await;
    ok_post(&ctx, o, "/api/salary-advances", advance("2026-12-01")).await;

    // Mở lại kỳ: sửa được hết.
    set_payroll_run(&ctx, &t, "2026-11", "reopened").await;
    ok_post(&ctx, o, &rates, rate("2026-10-15")).await;
    for path in [&delete, &delete_allowance] {
        let (status, _) = owner_call(&ctx, &t, Method::DELETE, path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{path}");
    }
    ok_post(&ctx, o, &void_adjustment, reason.clone()).await;
    ok_post(&ctx, o, &void_advance, reason).await;
}

/// Mỗi người một dòng: mức mới nhất đã tới hiệu lực theo ngày kinh doanh + mức sắp tới gần nhất; xoá phụ cấp gán nhầm rồi nhập lại đúng ngày.
#[tokio::test]
async fn current_pay_rates_and_allowance_delete() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let o = t.owner_token.as_str();
    let mut staff = Vec::new();
    for name in ["nv1", "nv2", "nv3", "nv4"] {
        staff.push(create_staff(&ctx, o, name, vec![]).await.0);
    }
    let today = business_today(&ctx, &t).await;
    let day = |offset: i64| (today + chrono::Duration::days(offset)).to_string();
    // nv1: cũ → hôm nay → mai → tuần sau; nv2: chỉ có mức cũ, bị khoá tài khoản; nv3: chỉ có mức từ mai; nv4: chưa có mức.
    for (who, amount, offset) in [(0, 6, 7), (0, 3, 1), (0, 2, 0), (0, 1, -30), (1, 4, -1), (2, 5, 1)] {
        let path = format!("/api/employees/{}/pay-rates", staff[who]);
        let body = json!({ "kind": "hourly", "amount": amount, "effectiveFrom": day(offset) });
        ok_post(&ctx, o, &path, body).await;
    }
    let (status, _) = patch(
        &ctx,
        o,
        &format!("/api/users/{}", staff[1]),
        json!({ "disabled": true }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, list) = get(&ctx, o, "/api/pay-rates").await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 5, "Chủ quán + 4 nhân viên: {list:?}");
    assert_eq!(list[4]["userId"], staff[1], "người đã khoá xếp cuối");
    let brief = |rate: &Value| {
        (
            rate["amount"].as_i64(),
            rate["effectiveFrom"].as_str().map(str::to_owned),
        )
    };
    let some = |amount: i64, offset: i64| (Some(amount), Some(day(offset)));
    let none = (None, None);
    for (who, now, next) in [
        (0, some(2, 0), some(3, 1)),
        (1, some(4, -1), none.clone()),
        (2, none.clone(), some(5, 1)),
        (3, none.clone(), none),
    ] {
        let row = list.iter().find(|r| r["userId"] == staff[who]).unwrap();
        assert_eq!((brief(&row["current"]), brief(&row["next"])), (now, next), "{row}");
        assert_eq!(row["disabledAt"].is_string(), who == 1, "{row}");
        assert!(row["userName"].is_string() && row["role"] == "Staff", "{row}");
    }
    let nv1 = list.iter().find(|r| r["userId"] == staff[0]).unwrap();
    assert!(nv1["current"]["id"].is_string() && nv1["current"]["kind"] == "hourly");

    let s = seed_pay(&ctx, &t, &staff[3]).await;
    let path = format!("/api/employee-allowances/{}", s.allowance);
    let (status, _) = owner_call(&ctx, &t, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = owner_call(&ctx, &t, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let allowances = format!("/api/employees/{}/allowances", staff[3]);
    let body = json!({ "allowanceTypeId": s.kind, "amount": 35_000, "effectiveFrom": "2026-11-01" });
    ok_post(&ctx, o, &allowances, body).await;
    let (_, list) = get(&ctx, o, &allowances).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["amount"], 35_000);
    let (_, log) = get(&ctx, o, "/api/audit-log?action=allowance.delete").await;
    assert_eq!(log["items"].as_array().unwrap().len(), 1);
    assert_eq!(log["items"][0]["changes"]["amount"], json!({ "from": 30_000 }));
}

/// Chốt lương đang chạy (giữ khoá dòng `tenants`): lượt nhập phải chờ, rồi thấy kỳ vừa chốt → 409.
/// Ngược lại, thao tác không thuộc lương vẫn chạy bình thường.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn payroll_input_waits_for_running_lock() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let (staff, _) = create_staff(&ctx, &t.owner_token, "nv1", vec![]).await;

    let mut locking = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    sqlx::query("SELECT 1 FROM tenants WHERE id = app_tenant_id() FOR NO KEY UPDATE")
        .execute(&mut *locking)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO payroll_runs (id, tenant_id, month, status, locked_at, locked_by) \
         SELECT $1, tenant_id, '2026-11-01', 'locked', now(), id FROM users WHERE role = 'Owner'",
    )
    .bind(Uuid::new_v4())
    .execute(&mut *locking)
    .await
    .unwrap();

    let (app, token) = (ctx.app.clone(), t.owner_token.clone());
    let body = json!({ "kind": "hourly", "amount": 1, "effectiveFrom": "2026-11-01" });
    let path = format!("/api/employees/{staff}/pay-rates");
    let mut input = tokio::spawn(async move { call(&app, Method::POST, &path, Some(&token), Some(body)).await });
    let waited = tokio::time::timeout(std::time::Duration::from_millis(700), &mut input).await;
    assert!(waited.is_err(), "lượt nhập phải chờ thao tác chốt");

    // Tạo tài khoản (khoá ngoại tới `tenants`) không bị chặn trong lúc chốt.
    let create = create_staff(&ctx, &t.owner_token, "nv2", vec![]);
    tokio::time::timeout(std::time::Duration::from_secs(10), create)
        .await
        .expect("khoá chốt lương không được chặn thao tác khác");

    locking.commit().await.unwrap();
    assert_locked(input.await.unwrap(), "11/2026");
}

// ----------------------------------------------------------------------
// Lương 5a, T2 (docs/plans/payroll.md): bảng lương, chốt, mở lại, đã trả, phiếu của tôi.

/// Ca `08:00–16:00` ngày `date`; `minutes` = Some((phút vào muộn, phút làm thêm)) thì có lượt chấm ra đúng giờ. Trả (ca, lượt).
async fn worked_shift(
    ctx: &Ctx,
    t: &Tenant,
    shop: &str,
    user: &str,
    date: &str,
    minutes: Option<(i64, i64)>,
) -> (Value, Value) {
    let o = &t.owner_token;
    let body = json!({ "userId": user, "workDate": date, "startTime": "08:00", "endTime": "16:00" });
    let (status, shift) = new_work_shift(ctx, o, shop, body).await;
    assert_eq!(status, StatusCode::OK, "{shift}");
    let Some((late, overtime)) = minutes else {
        return (shift, Value::Null);
    };
    let starts: chrono::DateTime<chrono::Utc> = shift["startsAt"].as_str().unwrap().parse().unwrap();
    let attendance = ok_post(
        ctx,
        o,
        &format!("/api/shops/{shop}/attendances"),
        json!({ "userId": user, "shiftId": shift["id"], "checkInAt": iso(starts + chrono::Duration::minutes(late)),
                "checkOutAt": shift["endsAt"], "reason": "Bổ sung" }),
    )
    .await;
    if overtime > 0 {
        let path = format!("/api/attendances/{}", id_of(&attendance));
        let (status, body) = patch(
            ctx,
            o,
            &path,
            json!({ "overtimeMinutes": overtime, "reason": "Khách đông" }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    (shift, attendance)
}

async fn approved_leave(ctx: &Ctx, t: &Tenant, body: Value) -> Value {
    let leave = ok_post(ctx, &t.owner_token, "/api/leave-requests", body).await;
    let path = format!("/api/leave-requests/{}/approve", id_of(&leave));
    ok_post(ctx, &t.owner_token, &path, json!({})).await
}

async fn add_rate(ctx: &Ctx, t: &Tenant, user: &str, kind: &str, amount: i64, from: &str) {
    let path = format!("/api/employees/{user}/pay-rates");
    let body = json!({ "kind": kind, "amount": amount, "effectiveFrom": from });
    ok_post(ctx, &t.owner_token, &path, body).await;
}

async fn payroll_of(ctx: &Ctx, t: &Tenant, month: &str) -> Value {
    let (status, body) = get(ctx, &t.owner_token, &format!("/api/payroll/{month}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn lock_payroll(ctx: &Ctx, t: &Tenant, month: &str) -> (StatusCode, Value) {
    post(
        ctx,
        &t.owner_token,
        &format!("/api/payroll/{month}/lock"),
        json!({ "confirm": true }),
    )
    .await
}

fn assert_code((status, body): (StatusCode, Value), expected: StatusCode, code: &str) {
    assert_eq!(status, expected, "{body}");
    assert_eq!(body["code"], code, "{body}");
}

/// Tổng tiền các dòng cùng loại.
fn line_sum(slip: &Value, kind: &str) -> i64 {
    let lines = slip["lines"].as_array().unwrap();
    lines
        .iter()
        .filter(|l| l["kind"] == kind)
        .map(|l| l["amount"].as_i64().unwrap())
        .sum()
}

fn issue_kinds(body: &Value) -> Vec<(String, Value)> {
    let items = body["issues"].as_array().unwrap();
    items
        .iter()
        .map(|i| (i["kind"].as_str().unwrap().to_owned(), i["userId"].clone()))
        .collect()
}

/// Nháp → chốt → sửa công không đổi phiếu → đã trả → bỏ đã trả → mở lại → chốt lại ra số mới; phiếu của tôi.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn payroll_month_flow() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let o = t.owner_token.as_str();
    let shop = first_shop(&ctx, &t).await;
    let an_token = user_token(&ctx, &t, "nv-an", "Staff", vec![&shop]).await;
    let an = me_id(&ctx, &an_token).await;
    let binh_token = user_token(&ctx, &t, "binh", "Manager", vec![&shop]).await;
    let binh = me_id(&ctx, &binh_token).await;
    let (chi, _) = create_staff(&ctx, o, "chi", vec![shop.clone()]).await;
    let (status, _) = patch(
        &ctx,
        o,
        "/api/tenant",
        json!({ "overtimeMultiplier": 1.5, "latePenaltyAmount": 20_000 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // An theo giờ: hai ngày làm (một ngày làm thêm 60, một ngày muộn 30), một ngày phép có ca 8 giờ.
    add_rate(&ctx, &t, &an, "hourly", 25_000, "2026-11-01").await;
    worked_shift(&ctx, &t, &shop, &an, "2026-11-02", Some((0, 60))).await;
    let (_, late) = worked_shift(&ctx, &t, &shop, &an, "2026-11-03", Some((30, 0))).await;
    let (leave_shift, _) = worked_shift(&ctx, &t, &shop, &an, "2026-11-04", None).await;
    let annual = json!({ "userId": an, "kind": "annual", "startDate": "2026-11-04" });
    let leave = approved_leave(&ctx, &t, annual).await;
    assert_eq!(leave["payrollLocked"], false);
    let lunch = ok_post(
        &ctx,
        o,
        "/api/allowance-types",
        json!({ "name": "Ăn trưa", "basis": "per_workday" }),
    )
    .await;
    ok_post(
        &ctx,
        o,
        &format!("/api/employees/{an}/allowances"),
        json!({ "allowanceTypeId": lunch["id"], "amount": 30_000, "effectiveFrom": "2026-11-01" }),
    )
    .await;
    let adjust =
        |amount: i64, reason: &str| json!({ "userId": an, "month": "2026-11", "amount": amount, "reason": reason });
    ok_post(&ctx, o, "/api/pay-adjustments", adjust(-50_000, "Vỡ ly")).await;
    let voided = ok_post(&ctx, o, "/api/pay-adjustments", adjust(999, "Nhầm")).await;
    ok_post(
        &ctx,
        o,
        &format!("/api/pay-adjustments/{}/void", id_of(&voided)),
        json!({ "reason": "Nhầm" }),
    )
    .await;
    ok_post(
        &ctx,
        o,
        "/api/salary-advances",
        json!({ "userId": an, "advancedOn": "2026-11-20", "amount": 100_000, "note": "Tiền nhà" }),
    )
    .await;

    // Bình cố định tháng như ví dụ 2 của plan (hệ số 1,5): trừ 2,5 ngày, làm thêm 60 phút.
    add_rate(&ctx, &t, &binh, "monthly", 7_800_000, "2026-01-01").await;
    worked_shift(&ctx, &t, &shop, &binh, "2026-11-02", Some((0, 60))).await;
    worked_shift(&ctx, &t, &shop, &binh, "2026-11-12", None).await;
    for body in [
        json!({ "userId": binh, "kind": "unpaid", "startDate": "2026-11-10" }),
        json!({ "userId": binh, "kind": "sick", "startDate": "2026-11-11", "half": "am" }),
    ] {
        approved_leave(&ctx, &t, body).await;
    }
    // Chi chưa có mức lương nhưng có công; thêm một đơn nghỉ chờ duyệt.
    worked_shift(&ctx, &t, &shop, &chi, "2026-11-05", Some((0, 0))).await;
    ok_post(
        &ctx,
        o,
        "/api/leave-requests",
        json!({ "userId": chi, "kind": "sick", "startDate": "2026-11-30" }),
    )
    .await;

    let draft = payroll_of(&ctx, &t, "2026-11").await;
    assert_eq!(
        (&draft["status"], &draft["monthEnded"]),
        (&json!("draft"), &json!(true))
    );
    assert_eq!(
        (&draft["from"], &draft["to"]),
        (&json!("2026-11-01"), &json!("2026-11-30"))
    );
    let slips = &draft["payslips"];
    assert_eq!(slips.as_array().unwrap().len(), 3, "Chủ quán không có phiếu: {draft}");
    let slip = find(slips, "userId", &an);
    assert_eq!((&slip["payKind"], &slip["noRate"]), (&json!("hourly"), &json!(false)));
    for (kind, amount) in [
        ("regular", 387_500),
        ("overtime", 37_500),
        ("paid_leave", 200_000),
        ("allowance", 60_000),
        ("late_penalty", -20_000),
        ("adjustment", -50_000),
        ("advance", -100_000),
    ] {
        assert_eq!(line_sum(slip, kind), amount, "{kind}: {slip}");
    }
    assert_eq!(slip["gross"], 685_000);
    assert_eq!(slip["deductions"], 70_000);
    assert_eq!(slip["net"], 515_000);
    let regular = find(&slip["lines"], "kind", "regular");
    assert_eq!(regular["quantity"], 930.0);
    assert_eq!((&regular["shopId"], &regular["unit"]), (&json!(shop), &json!("minute")));
    assert!(regular["shopName"].is_string());
    let slip_b = find(slips, "userId", &binh);
    assert_eq!(line_sum(slip_b, "base"), 7_800_000);
    assert_eq!(line_sum(slip_b, "day_deduction"), -750_000);
    assert_eq!(line_sum(slip_b, "overtime"), 56_250);
    assert_eq!(slip_b["net"], 7_106_250);
    let slip_c = find(slips, "userId", &chi);
    assert_eq!((&slip_c["noRate"], &slip_c["net"]), (&json!(true), &json!(0)));
    assert!(slip_c["payKind"].is_null());

    // Giờ công trùng bảng công (Q20).
    let (_, sheet) = get(&ctx, o, &format!("/api/shops/{shop}/timesheet?month=2026-11")).await;
    assert_eq!(sheet["payrollLocked"], false);
    for s in slips.as_array().unwrap() {
        let row = find(&sheet["rows"], "userId", s["userId"].as_str().unwrap());
        assert_eq!(row["workedMinutes"], s["workedMinutes"], "{row}");
    }

    let issues_path = "/api/payroll/2026-11/issues";
    let (status, issues) = get(&ctx, o, issues_path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        issue_kinds(&issues),
        [
            ("pending_leave".to_owned(), json!(chi)),
            ("no_rate".to_owned(), json!(chi))
        ]
    );

    // Chưa chốt: nhân viên chưa thấy phiếu; mở lại / đánh dấu trả → 409.
    let (_, mine) = get(&ctx, &an_token, "/api/me/payslips").await;
    assert_eq!(mine, json!([]));
    let (status, _) = get(&ctx, &an_token, "/api/me/payslips/2026-11").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let reopen = "/api/payroll/2026-11/reopen";
    let paid = format!("/api/payroll/2026-11/payslips/{an}/paid");
    let reason = json!({ "reason": "Sửa công" });
    let cash = json!({ "method": "cash" });
    let not_locked = "payroll_not_locked";
    assert_code(
        post(&ctx, o, reopen, reason.clone()).await,
        StatusCode::CONFLICT,
        not_locked,
    );
    assert_code(
        post(&ctx, o, &paid, cash.clone()).await,
        StatusCode::CONFLICT,
        not_locked,
    );

    // Chốt: bắt buộc xác nhận, tháng đã kết thúc; tháng sai dạng → 400.
    let lock_path = "/api/payroll/2026-11/lock";
    let (status, _) = post(&ctx, o, lock_path, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let this_month = business_today(&ctx, &t).await.format("%Y-%m").to_string();
    assert_eq!(payroll_of(&ctx, &t, &this_month).await["monthEnded"], false);
    assert_code(
        lock_payroll(&ctx, &t, &this_month).await,
        StatusCode::CONFLICT,
        "month_not_ended",
    );
    let (status, _) = get(&ctx, o, "/api/payroll/2026-13").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, locked) = lock_payroll(&ctx, &t, "2026-11").await;
    assert_eq!(status, StatusCode::OK, "{locked}");
    assert_eq!(locked["status"], "locked");
    assert!(locked["lockedAt"].is_string() && locked["lockedByName"].is_string());
    // Ảnh chụp trùng nháp từng dòng.
    assert_eq!(locked["payslips"], draft["payslips"]);
    assert_locked(lock_payroll(&ctx, &t, "2026-11").await, "11/2026");
    let (_, issues) = get(&ctx, o, issues_path).await;
    assert_eq!(issues["issues"], json!([]));

    // Sửa công, đơn nghỉ, mức phạt sau khi chốt: được, có cờ cảnh báo, phiếu giữ nguyên.
    let edit = format!("/api/attendances/{}", id_of(&late));
    let starts: chrono::DateTime<chrono::Utc> = late["shiftStartsAt"].as_str().unwrap().parse().unwrap();
    let (status, edited) = patch(
        &ctx,
        o,
        &edit,
        json!({ "checkInAt": iso(starts), "reason": "Chấm nhầm" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(
        (&edited["payrollLocked"], &edited["workedMinutes"]),
        (&json!(true), &json!(480))
    );
    let (_, list) = get(
        &ctx,
        o,
        &format!("/api/shops/{shop}/attendances?from=2026-11-01&to=2026-12-01"),
    )
    .await;
    assert!(list.as_array().unwrap().iter().all(|a| a["payrollLocked"] == true));
    let (_, leaves) = get(&ctx, &an_token, "/api/leave-requests").await;
    assert_eq!(leaves[0]["payrollLocked"], true);
    let (_, sheet) = get(&ctx, &an_token, "/api/me/timesheet?month=2026-11").await;
    assert_eq!(sheet["payrollLocked"], true);
    let (_, sheet) = get(&ctx, &an_token, "/api/me/timesheet?month=2026-10").await;
    assert_eq!(sheet["payrollLocked"], false);
    let (_, log) = get(&ctx, o, "/api/audit-log?action=attendance.edit").await;
    assert!(log["items"][0]["changes"].get("payrollLocked").is_none(), "{log}");
    let (status, _) = patch(&ctx, o, "/api/tenant", json!({ "latePenaltyAmount": 1 })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        payroll_of(&ctx, &t, "2026-11").await["payslips"],
        draft["payslips"],
        "phiếu là ảnh chụp"
    );

    // Phiếu của tôi: chỉ của mình; khoản ứng không lộ người ghi.
    let (_, mine) = get(&ctx, &an_token, "/api/me/payslips").await;
    assert_eq!(mine.as_array().unwrap().len(), 1);
    assert_eq!(
        (&mine[0]["month"], &mine[0]["net"]),
        (&json!("2026-11"), &json!(515_000))
    );
    assert!(mine[0].get("lines").is_none());
    let (status, mine) = get(&ctx, &an_token, "/api/me/payslips/2026-11").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&mine, slip);
    let (_, his) = get(&ctx, &binh_token, "/api/me/payslips/2026-11").await;
    assert_eq!(&his, slip_b);
    let (status, _) = get(&ctx, o, "/api/me/payslips/2026-11").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "Chủ quán không có phiếu");
    let (_, advances) = get(&ctx, &an_token, "/api/me/salary-advances").await;
    assert_eq!(advances.as_array().unwrap().len(), 1);
    assert_eq!(
        (&advances[0]["amount"], &advances[0]["note"]),
        (&json!(100_000), &json!("Tiền nhà"))
    );
    assert!(advances[0].get("createdByName").is_none());
    let (_, advances) = get(&ctx, &binh_token, "/api/me/salary-advances").await;
    assert_eq!(advances, json!([]));

    // Đã trả: cách trả, ngày trả hợp lệ; trả hai lần → 409; đã trả thì không mở lại được.
    for bad in [
        json!({ "method": "card" }),
        json!({ "method": "cash", "paidAt": ago(-60) }),
        json!({ "method": "cash", "paidAt": "2026-10-01T00:00:00Z" }),
        json!({ "method": "cash", "paidAt": "05/12/2026" }),
    ] {
        let (status, _) = post(&ctx, o, &paid, bad.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let transfer = json!({ "method": "transfer", "paidAt": "2026-12-05T03:00:00Z" });
    let done = ok_post(&ctx, o, &paid, transfer).await;
    assert_eq!(
        (&done["paidMethod"], &done["net"]),
        (&json!("transfer"), &json!(515_000))
    );
    assert!(done["paidByName"].is_string() && done["lines"].is_array());
    assert_code(
        post(&ctx, o, &paid, cash.clone()).await,
        StatusCode::CONFLICT,
        "already_paid",
    );
    assert_code(
        post(&ctx, o, reopen, json!({})).await,
        StatusCode::BAD_REQUEST,
        "reason_required",
    );
    assert_code(
        post(&ctx, o, reopen, reason.clone()).await,
        StatusCode::CONFLICT,
        "already_paid",
    );
    let (_, mine) = get(&ctx, &an_token, "/api/me/payslips/2026-11").await;
    assert!(
        mine["paidAt"].as_str().unwrap().starts_with("2026-12-05T03:00:00"),
        "{mine}"
    );
    let owner_id = me_id(&ctx, o).await;
    let (status, _) = post(
        &ctx,
        o,
        &format!("/api/payroll/2026-11/payslips/{owner_id}/paid"),
        cash.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_code(
        owner_call(&ctx, &t, Method::DELETE, &paid, Some(json!({}))).await,
        StatusCode::BAD_REQUEST,
        "reason_required",
    );
    let (status, undone) = owner_call(&ctx, &t, Method::DELETE, &paid, Some(json!({ "reason": "Bấm nhầm" }))).await;
    assert_eq!(status, StatusCode::OK, "{undone}");
    assert!(undone["paidAt"].is_null() && undone["paidMethod"].is_null() && undone["paidByName"].is_null());
    let (status, _) = owner_call(&ctx, &t, Method::DELETE, &paid, Some(json!({ "reason": "x" }))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Mở lại → nháp tính theo dữ liệu mới (hết muộn, đủ 480 phút); phiếu biến mất với nhân viên; chốt lại ra số mới.
    let reopened = ok_post(&ctx, o, reopen, reason).await;
    assert_eq!(reopened["status"], "draft");
    assert_eq!(reopened["reopenReason"], "Sửa công");
    assert!(reopened["reopenedByName"].is_string() && reopened["lockedAt"].is_null());
    let (_, mine) = get(&ctx, &an_token, "/api/me/payslips").await;
    assert_eq!(mine, json!([]));
    let (status, relocked) = lock_payroll(&ctx, &t, "2026-11").await;
    assert_eq!(status, StatusCode::OK, "{relocked}");
    assert_eq!(relocked["reopenReason"], "Sửa công");
    let slip = find(&relocked["payslips"], "userId", &an);
    // regular 960 phút = 400.000, không còn phạt muộn.
    assert_eq!((&slip["gross"], &slip["deductions"]), (&json!(697_500), &json!(50_000)));
    assert_eq!(slip["net"], 547_500);
    let ids: Vec<&Value> = relocked["payslips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["userId"])
        .collect();
    assert_eq!(ids.len(), 3);

    for (action, count) in [
        ("payroll.lock", 2),
        ("payroll.reopen", 1),
        ("payroll.pay", 1),
        ("payroll.unpay", 1),
    ] {
        assert_eq!(audit_count(&ctx, &t, action).await, count, "{action}");
    }
    let (_, log) = get(&ctx, o, "/api/audit-log?action=payroll.unpay").await;
    assert_eq!(log["items"][0]["changes"]["reason"]["to"], "Bấm nhầm");
    assert_eq!(log["items"][0]["targetLabel"], "nv-an · 11/2026");
    let (_, log) = get(&ctx, o, "/api/audit-log?action=payroll.reopen").await;
    assert_eq!(log["items"][0]["changes"]["reason"]["to"], "Sửa công");
    assert_eq!(log["items"][0]["targetLabel"], "11/2026");

    // Huỷ đơn phép sau khi chốt lại: ca trở lại, phiếu vẫn giữ.
    assert_eq!(leave_shift["leaveRequestId"], Value::Null);
    let cancel = format!("/api/leave-requests/{}/cancel", id_of(&leave));
    let cancelled = ok_post(&ctx, o, &cancel, json!({ "note": "Huỷ" })).await;
    assert_eq!(cancelled["payrollLocked"], true);
    assert_eq!(payroll_of(&ctx, &t, "2026-11").await["payslips"], relocked["payslips"]);
}

/// Nợ ứng nối tháng và thứ tự chốt / mở lại (mục 8.4); người nghỉ việc, bị khoá (Q18); lượt mở, ngoài lịch chưa duyệt.
#[tokio::test]
async fn payroll_debt_chain_and_month_order() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let o = t.owner_token.as_str();
    let shop = first_shop(&ctx, &t).await;
    let (an, _) = create_staff(&ctx, o, "nv-an", vec![shop.clone()]).await;
    let (quit, _) = create_staff(&ctx, o, "nghi", vec![shop.clone()]).await;
    let (blocked, _) = create_staff(&ctx, o, "khoa", vec![shop.clone()]).await;
    add_rate(&ctx, &t, &an, "monthly", 2_000_000, "2026-09-01").await;
    let advance = json!({ "userId": an, "advancedOn": "2026-09-15", "amount": 2_500_000 });
    let advance = ok_post(&ctx, o, "/api/salary-advances", advance).await;

    let (_, issues) = get(&ctx, o, "/api/payroll/2026-09/issues").await;
    assert_eq!(issue_kinds(&issues), [("carried_debt".to_owned(), json!(an))]);
    assert_eq!(issues["issues"][0]["amount"], 500_000);
    // Tháng 9 chưa chốt: tháng 10 chưa thấy nợ, có cảnh báo.
    let october = payroll_of(&ctx, &t, "2026-10").await;
    assert_eq!(october["payslips"][0]["advances"], 0);
    let (_, issues) = get(&ctx, o, "/api/payroll/2026-10/issues").await;
    assert_eq!(issue_kinds(&issues), [("previous_month_open".to_owned(), Value::Null)]);

    let (status, september) = lock_payroll(&ctx, &t, "2026-09").await;
    assert_eq!(status, StatusCode::OK, "{september}");
    let slip = &september["payslips"][0];
    assert_eq!((&slip["net"], &slip["carriedDebt"]), (&json!(0), &json!(500_000)));
    let october = payroll_of(&ctx, &t, "2026-10").await;
    let slip = &october["payslips"][0];
    assert_eq!(line_sum(slip, "advance_debt"), -500_000);
    assert_eq!((&slip["advances"], &slip["net"]), (&json!(500_000), &json!(1_500_000)));
    let (_, issues) = get(&ctx, o, "/api/payroll/2026-10/issues").await;
    assert_eq!(issues["issues"], json!([]));

    // Tháng 10 đang chốt: không mở lại tháng 9, không chốt tháng 9 / mở nợ khác.
    let (status, _) = lock_payroll(&ctx, &t, "2026-10").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payroll_of(&ctx, &t, "2026-09").await["nextMonthLocked"], true);
    let reason = json!({ "reason": "x" });
    assert_locked(
        post(&ctx, o, "/api/payroll/2026-09/reopen", reason.clone()).await,
        "10/2026",
    );
    assert_locked(lock_payroll(&ctx, &t, "2026-08").await, "09/2026");
    let void = format!("/api/salary-advances/{}/void", id_of(&advance));
    assert_locked(post(&ctx, o, &void, reason.clone()).await, "09/2026");
    // Mở từ tháng mới nhất về trước; huỷ khoản ứng → hết nợ.
    for month in ["2026-10", "2026-09"] {
        ok_post(&ctx, o, &format!("/api/payroll/{month}/reopen"), reason.clone()).await;
    }
    ok_post(&ctx, o, &void, reason.clone()).await;
    for month in ["2026-09", "2026-10"] {
        let (status, body) = lock_payroll(&ctx, &t, month).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let slip = &body["payslips"][0];
        assert_eq!(
            (&slip["net"], &slip["carriedDebt"], &slip["advances"]),
            (&json!(2_000_000), &json!(0), &json!(0))
        );
    }

    // Tháng 11: "nghi" nghỉ việc 15/11 không có công (có lương tháng) → không phiếu, có cảnh báo; có công → có phiếu,
    // lương chia theo ngày; "khoa" bị khoá hôm nay nên tháng 11 vẫn là người đang làm.
    for user in [&quit, &blocked] {
        add_rate(&ctx, &t, user, "monthly", 3_000_000, "2026-11-01").await;
    }
    let (status, _) = patch(
        &ctx,
        o,
        &format!("/api/employees/{quit}"),
        json!({ "leftOn": "2026-11-15" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = patch(&ctx, o, &format!("/api/users/{blocked}"), json!({ "disabled": true })).await;
    assert_eq!(status, StatusCode::OK);
    let has = |body: &Value, user: &str| {
        let slips = body["payslips"].as_array().unwrap();
        slips.iter().any(|s| s["userId"] == user)
    };
    let november = payroll_of(&ctx, &t, "2026-11").await;
    assert!(!has(&november, &quit) && has(&november, &blocked) && has(&november, &an));
    let (_, issues) = get(&ctx, o, "/api/payroll/2026-11/issues").await;
    assert_eq!(issue_kinds(&issues), [("payslip_skipped".to_owned(), json!(quit))]);
    assert_eq!(issues["issues"][0]["amount"], 1_500_000);
    worked_shift(&ctx, &t, &shop, &quit, "2026-11-02", Some((0, 0))).await;
    let november = payroll_of(&ctx, &t, "2026-11").await;
    assert_eq!(find(&november["payslips"], "userId", &quit)["gross"], 1_500_000);
    // Tháng bị khoá trở đi: không công thì không có phiếu.
    let next = business_today(&ctx, &t).await.format("%Y-%m").to_string();
    assert!(!has(&payroll_of(&ctx, &t, &next).await, &blocked));

    // Lượt còn mở và lượt ngoài lịch chưa duyệt của tháng 11.
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    for (check_in, check_out) in [
        ("2026-11-20T02:00:00Z", Some("2026-11-20T04:00:00Z")),
        ("2026-11-21T02:00:00Z", None),
    ] {
        sqlx::query(
            "INSERT INTO attendances (id, tenant_id, shop_id, user_id, check_in_at, check_out_at, unscheduled, \
               created_by) VALUES ($1, $2, $3, $4, $5::timestamptz, $6::timestamptz, true, $4)",
        )
        .bind(Uuid::new_v4())
        .bind(t.id)
        .bind(Uuid::parse_str(&shop).unwrap())
        .bind(Uuid::parse_str(&an).unwrap())
        .bind(check_in)
        .bind(check_out)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    let (_, issues) = get(&ctx, o, "/api/payroll/2026-11/issues").await;
    assert_eq!(
        issue_kinds(&issues),
        [
            ("unapproved_attendance".to_owned(), json!(an)),
            ("open_attendance".to_owned(), json!(an))
        ]
    );
    assert_eq!(issues["issues"][0]["date"], "2026-11-20");
    assert!(issues["issues"][0]["shopName"].is_string());
}

#[tokio::test]
async fn payroll_is_owner_only_and_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let staff_id = me_id(&ctx, &staff).await;
    add_rate(&ctx, &a, &staff_id, "monthly", 5_000_000, "2026-11-01").await;
    let (status, _) = lock_payroll(&ctx, &a, "2026-11").await;
    assert_eq!(status, StatusCode::OK);

    let paid = format!("/api/payroll/2026-11/payslips/{staff_id}/paid");
    let calls = [
        (Method::GET, "/api/payroll/2026-11", None),
        (Method::GET, "/api/payroll/2026-11/issues", None),
        (
            Method::POST,
            "/api/payroll/2026-10/lock",
            Some(json!({ "confirm": true })),
        ),
        (
            Method::POST,
            "/api/payroll/2026-11/reopen",
            Some(json!({ "reason": "x" })),
        ),
        (Method::POST, paid.as_str(), Some(json!({ "method": "cash" }))),
        (Method::DELETE, paid.as_str(), Some(json!({ "reason": "x" }))),
    ];
    for token in [&manager, &staff] {
        for (method, path, body) in &calls {
            let (status, _) = call(&ctx.app, method.clone(), path, Some(token), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        }
    }
    // Quản lý không thấy phiếu của nhân viên qua đường "của tôi".
    let (_, mine) = get(&ctx, &manager, "/api/me/payslips").await;
    assert_eq!(mine, json!([]));
    let (status, mine) = get(&ctx, &staff, "/api/me/payslips/2026-11").await;
    assert_eq!((status, &mine["net"]), (StatusCode::OK, &json!(5_000_000)));

    // Cửa hàng B: tháng vẫn nháp, không có phiếu / người của A, không trả / mở lại được phiếu của A.
    let other = payroll_of(&ctx, &b, "2026-11").await;
    assert_eq!((&other["status"], &other["payslips"]), (&json!("draft"), &json!([])));
    let reopen = post(
        &ctx,
        &b.owner_token,
        "/api/payroll/2026-11/reopen",
        json!({ "reason": "x" }),
    )
    .await;
    assert_code(reopen, StatusCode::CONFLICT, "payroll_not_locked");
    let (status, _) = lock_payroll(&ctx, &b, "2026-11").await;
    assert_eq!(status, StatusCode::OK);
    for (method, body) in [
        (Method::POST, json!({ "method": "cash" })),
        (Method::DELETE, json!({ "reason": "x" })),
    ] {
        let (status, _) = owner_call(&ctx, &b, method, &paid, Some(body)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (_, mine) = get(&ctx, &b.owner_token, "/api/me/payslips").await;
    assert_eq!(mine, json!([]));
    let mine = payroll_of(&ctx, &a, "2026-11").await;
    assert_eq!(mine["payslips"].as_array().unwrap().len(), 1);
    assert!(mine["payslips"][0]["paidAt"].is_null());
}

/// Chốt song song chỉ một lần thắng; đánh dấu đã trả song song với mở lại: không bao giờ mất phiếu đã trả.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn payroll_lock_reopen_and_pay_do_not_race() {
    let Some(ctx) = setup().await else { return };
    let t = new_tenant(&ctx).await;
    let o = t.owner_token.as_str();
    let (staff, _) = create_staff(&ctx, o, "nv1", vec![]).await;
    add_rate(&ctx, &t, &staff, "monthly", 5_000_000, "2026-11-01").await;
    let paid = format!("/api/payroll/2026-11/payslips/{staff}/paid");
    let reason = json!({ "reason": "x" });

    for _ in 0..4 {
        let (first, second) = tokio::join!(lock_payroll(&ctx, &t, "2026-11"), lock_payroll(&ctx, &t, "2026-11"));
        let (won, lost) = if first.0 == StatusCode::OK {
            (first, second)
        } else {
            (second, first)
        };
        assert_eq!(won.0, StatusCode::OK, "{}", won.1);
        assert_locked(lost, "11/2026");
        assert_eq!(won.1["payslips"].as_array().unwrap().len(), 1);

        let (pay, reopen) = tokio::join!(
            post(&ctx, o, &paid, json!({ "method": "cash" })),
            post(&ctx, o, "/api/payroll/2026-11/reopen", reason.clone())
        );
        let now = payroll_of(&ctx, &t, "2026-11").await;
        if pay.0 == StatusCode::OK {
            assert_code(reopen, StatusCode::CONFLICT, "already_paid");
            assert_eq!(now["status"], "locked");
            assert!(now["payslips"][0]["paidAt"].is_string());
            let (status, _) = owner_call(&ctx, &t, Method::DELETE, &paid, Some(reason.clone())).await;
            assert_eq!(status, StatusCode::OK);
            ok_post(&ctx, o, "/api/payroll/2026-11/reopen", reason.clone()).await;
        } else {
            assert_code(pay, StatusCode::CONFLICT, "payroll_not_locked");
            assert_eq!(reopen.0, StatusCode::OK, "{}", reopen.1);
            assert_eq!(now["status"], "draft");
        }
    }

    // Mở lại đang chạy (giữ khoá): đánh dấu đã trả phải chờ, rồi thấy tháng không còn chốt.
    let (status, _) = lock_payroll(&ctx, &t, "2026-11").await;
    assert_eq!(status, StatusCode::OK);
    let mut reopening = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    sqlx::query("SELECT 1 FROM tenants WHERE id = app_tenant_id() FOR NO KEY UPDATE")
        .execute(&mut *reopening)
        .await
        .unwrap();
    sqlx::query("DELETE FROM payslips")
        .execute(&mut *reopening)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE payroll_runs SET status = 'reopened', reopened_at = now(), reopened_by = locked_by, \
           reopen_reason = 'x'",
    )
    .execute(&mut *reopening)
    .await
    .unwrap();
    let (app, token) = (ctx.app.clone(), t.owner_token.clone());
    let mut pay = tokio::spawn(async move {
        let body = json!({ "method": "cash" });
        call(&app, Method::POST, &paid, Some(&token), Some(body)).await
    });
    let waited = tokio::time::timeout(std::time::Duration::from_millis(700), &mut pay).await;
    assert!(waited.is_err(), "đánh dấu đã trả phải chờ thao tác mở lại");
    reopening.commit().await.unwrap();
    assert_code(pay.await.unwrap(), StatusCode::CONFLICT, "payroll_not_locked");
}

// ----------------------------------------------------------------------
// Gộp bàn, tách / chuyển món, trả riêng (docs/plans/orders-2b.md, việc T1).

/// Món trong đơn: `(size, tuỳ chọn thêm, số lượng)`.
fn dish(menu: &OrderMenu, variant: &str, extra: Option<&str>, quantity: i64) -> Value {
    let mut options = vec![menu.sugar.as_str()];
    options.extend(extra);
    json!({ "itemId": menu.item, "variantId": variant, "optionIds": options, "quantity": quantity })
}

async fn table_order(ctx: &Ctx, token: &str, shop: &str, table: &str, lines: Vec<Value>) -> Value {
    let (status, order) = open_order(
        ctx,
        token,
        shop,
        json!({ "type": "dine_in", "tableId": table, "lines": lines }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{order}");
    order
}

/// Gọi `action` và bắt buộc thành công.
async fn ok_action(ctx: &Ctx, token: &str, order: &Value, action: &str, mut body: Value) -> Value {
    body["version"] = order["version"].clone();
    let (status, res) = order_action(ctx, token, order, action, body).await;
    assert_eq!(status, StatusCode::OK, "{action}: {res}");
    res
}

async fn get_order(ctx: &Ctx, token: &str, order: &Value) -> Value {
    let (status, res) = get(ctx, token, &format!("/api/orders/{}", order["id"].as_str().unwrap())).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    res
}

async fn open_orders(ctx: &Ctx, token: &str, shop: &str) -> Vec<Value> {
    let (status, res) = shop_get(ctx, token, shop, "orders?status=open").await;
    assert_eq!(status, StatusCode::OK, "{res}");
    res.as_array().unwrap().clone()
}

fn picks(lines: &[(&Value, i64)]) -> Value {
    lines
        .iter()
        .map(|(l, q)| json!({ "lineId": l["id"], "quantity": q }))
        .collect()
}

#[tokio::test]
async fn split_to_free_table_shares_discount() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let mut tables = Vec::new();
    for name in ["Bàn 1", "Bàn 2", "Bàn 3"] {
        tables.push(new_table(&ctx, &a, &shop, name).await);
    }

    // Ví dụ mục 3: 2 × 35.000 + 60.000 = 130.000, giảm cả đơn 13.000.
    let order = table_order(
        &ctx,
        &manager,
        &shop,
        &tables[0],
        vec![
            dish(&menu, &menu.m, Some(&menu.pearl), 2),
            dish(&menu, &menu.m, None, 2),
        ],
    )
    .await;
    let order = ok_action(&ctx, &staff, &order, "send", json!({})).await;
    let order = ok_action(
        &ctx,
        &manager,
        &order,
        "discount",
        json!({ "kind": "amount", "value": 13000, "reason": "Khách quen" }),
    )
    .await;
    assert_eq!(order["total"], 117000);
    let tea = order["lines"][0].clone();
    let rice = order["lines"][1].clone();
    // Đổi giá thực đơn sau khi gọi: tách không tính lại giá.
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    sqlx::query("UPDATE item_variants SET price = price + 9000")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // Xem trước: đúng số, không ghi gì.
    let preview = ok_action(
        &ctx,
        &staff,
        &order,
        "split-preview",
        json!({ "lines": picks(&[(&tea, 1)]) }),
    )
    .await;
    assert_eq!(
        preview,
        json!({ "taken": { "subtotal": 35000, "discountAmount": 3500, "total": 31500 },
                "remaining": { "subtotal": 95000, "discountAmount": 9500, "total": 85500 } })
    );
    assert_eq!(get_order(&ctx, &staff, &order).await, order);

    // Chọn sai: 400; món không có trong đơn: 404; `version` lệch: 409.
    let v = order["version"].clone();
    for (lines, expected) in [
        (json!([]), StatusCode::BAD_REQUEST),
        (picks(&[(&tea, 1), (&tea, 1)]), StatusCode::BAD_REQUEST),
        (picks(&[(&tea, 0)]), StatusCode::BAD_REQUEST),
        (picks(&[(&tea, 3)]), StatusCode::BAD_REQUEST),
        (picks(&[(&tea, 2), (&rice, 2)]), StatusCode::BAD_REQUEST),
        (
            json!([{ "lineId": Uuid::new_v4(), "quantity": 1 }]),
            StatusCode::NOT_FOUND,
        ),
    ] {
        for (action, body) in [
            ("split-preview", json!({ "version": v, "lines": lines })),
            ("split", json!({ "version": v, "lines": lines, "tableId": tables[1] })),
            (
                "split-pay",
                json!({ "version": v, "lines": lines, "expectedTotal": 1, "payments": [] }),
            ),
        ] {
            let (status, res) = order_action(&ctx, &staff, &order, action, body).await;
            assert_eq!(status, expected, "{action} {lines}: {res}");
        }
    }
    let one_tea = picks(&[(&tea, 1)]);
    for (body, expected) in [
        (json!({ "version": 1, "tableId": tables[1] }), StatusCode::CONFLICT),
        (json!({ "version": v }), StatusCode::BAD_REQUEST),
        (
            json!({ "version": v, "tableId": tables[1], "toOrderId": order["id"], "toVersion": v }),
            StatusCode::BAD_REQUEST,
        ),
        // Bàn của chính đơn / bàn đang có đơn.
        (json!({ "version": v, "tableId": tables[0] }), StatusCode::CONFLICT),
        (
            json!({ "version": v, "tableId": Uuid::new_v4() }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let mut body = body;
        body["lines"] = one_tea.clone();
        let (status, res) = order_action(&ctx, &staff, &order, "split", body).await;
        assert_eq!(status, expected, "{res}");
    }
    assert_eq!(get_order(&ctx, &staff, &order).await, order);

    // Nhân viên tách 1 trà sang bàn trống: đơn mới giữ giờ gửi, người gọi, giá; tổng hai đơn không đổi.
    let left = ok_action(
        &ctx,
        &staff,
        &order,
        "split",
        json!({ "lines": one_tea, "tableId": tables[1] }),
    )
    .await;
    assert_eq!(left["id"], order["id"]);
    assert_eq!((&left["total"], &left["discountValue"]), (&json!(85500), &json!(9500)));
    assert_eq!(left["version"], json!(v.as_i64().unwrap() + 1));
    assert_eq!(left["lines"][0]["quantity"], 1);
    let new = open_orders(&ctx, &staff, &shop)
        .await
        .into_iter()
        .find(|o| o["id"] != order["id"])
        .unwrap();
    assert_eq!(new["total"], 31500);
    assert_eq!(new["discountReason"], "Khách quen");
    assert_eq!(new["tableName"], "Bàn 2");
    assert_eq!(new["splitFrom"], order["id"]);
    assert_eq!(new["splitFromCode"], order["code"]);
    assert_eq!(new["number"], json!(order["number"].as_i64().unwrap() + 1));
    let moved = &new["lines"][0];
    assert_ne!(moved["id"], tea["id"]);
    for key in [
        "unitPrice",
        "status",
        "sentAt",
        "doneAt",
        "createdBy",
        "createdAt",
        "options",
        "stationId",
    ] {
        assert_eq!(moved[key], tea[key], "{key}");
    }
    assert_eq!(moved["returned"], false);
    assert_eq!(audit_count(&ctx, &a, "order.split").await, 1);

    // Giảm dòng theo số tiền: 60.000 giảm 10.001, tách 1 trong 2 → 5.000 + 5.001. Giảm cả đơn theo %: giữ nguyên %.
    let left = ok_action(
        &ctx,
        &manager,
        &left,
        "discount",
        json!({ "kind": "percent", "value": 10, "reason": "x" }),
    )
    .await;
    let left = ok_action(
        &ctx,
        &manager,
        &left,
        "discount",
        json!({ "lineId": rice["id"], "kind": "amount", "value": 10001, "reason": "Đổ" }),
    )
    .await;
    let before = left["total"].as_i64().unwrap();
    let left = ok_action(
        &ctx,
        &staff,
        &left,
        "split",
        json!({ "lines": picks(&[(&rice, 1)]), "tableId": tables[2] }),
    )
    .await;
    let third = open_orders(&ctx, &staff, &shop)
        .await
        .into_iter()
        .find(|o| o["tableName"] == "Bàn 3")
        .unwrap();
    assert_eq!(third["lines"][0]["discountAmount"], 5000);
    assert_eq!(third["lines"][0]["discountReason"], "Đổ");
    assert_eq!(third["discountValue"], 10);
    assert_eq!(third["total"], 22500);
    assert_eq!(
        find(&left["lines"], "id", rice["id"].as_str().unwrap())["discountAmount"],
        5001
    );
    let after = left["total"].as_i64().unwrap() + 22500;
    assert!((after - before).abs() <= 1, "{before} → {after}");
}

#[tokio::test]
async fn merge_and_move_lines_between_tables() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let shop2 = new_shop(&ctx, &a, "Quán 2").await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let staff2 = user_token(&ctx, &a, "nv2", "Staff", vec![&shop2]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let t3 = new_table(&ctx, &a, &shop, "Bàn 3").await;
    let t5 = new_table(&ctx, &a, &shop, "Bàn 5").await;
    let t7 = new_table(&ctx, &a, &shop, "Bàn 7").await;

    // Bàn 5 có đủ bốn trạng thái: done, sent, void (huỷ một phần), new.
    let from = table_order(
        &ctx,
        &staff,
        &shop,
        &t5,
        vec![dish(&menu, &menu.m, None, 1), dish(&menu, &menu.l, None, 3)],
    )
    .await;
    let from = ok_action(&ctx, &staff, &from, "send", json!({})).await;
    let done_id = from["lines"][0]["id"].as_str().unwrap().to_owned();
    let (status, _) = line_done(&ctx, &staff, &from, &done_id, true).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let void_path = format!("lines/{}/void", from["lines"][1]["id"].as_str().unwrap());
    let from = ok_action(
        &ctx,
        &manager,
        &from,
        &void_path,
        json!({ "reason": "Hết", "quantity": 1 }),
    )
    .await;
    let from = ok_action(
        &ctx,
        &staff,
        &from,
        "lines",
        json!({ "lines": [dish(&menu, &menu.m, Some(&menu.pearl), 1)] }),
    )
    .await;
    assert_eq!(from["total"], 30000 + 80000 + 35000);
    let to = table_order(&ctx, &staff, &shop, &t3, vec![dish(&menu, &menu.m, None, 1)]).await;

    let body = |to: &Value, from: &Value| json!({ "version": to["version"], "fromOrderId": from["id"], "fromVersion": from["version"] });
    // Chính nó, đơn mang đi: 400. Đơn quán khác: 404. Người quán khác: 404. `version` lệch ở một trong hai đơn: 409.
    let takeaway = takeaway_order(&ctx, &staff, &shop, &menu).await;
    let (_, other_shop) = open_order(&ctx, &a.owner_token, &shop2, json!({ "type": "dine_in" })).await;
    let mut stale_from = body(&to, &from);
    stale_from["fromVersion"] = json!(1);
    let mut stale_to = body(&to, &from);
    stale_to["version"] = json!(99);
    let owner = a.owner_token.as_str();
    for (token, input, expected) in [
        (owner, body(&to, &to), StatusCode::BAD_REQUEST),
        (owner, body(&to, &takeaway), StatusCode::BAD_REQUEST),
        (owner, body(&to, &other_shop), StatusCode::NOT_FOUND),
        (&staff2, body(&to, &from), StatusCode::NOT_FOUND),
        (owner, stale_from, StatusCode::CONFLICT),
        (owner, stale_to, StatusCode::CONFLICT),
    ] {
        let (status, res) = order_action(&ctx, token, &to, "merge", input).await;
        assert_eq!(status, expected, "{res}");
    }

    // Q5: một trong hai đơn giảm giá cả đơn thì chặn cả gộp lẫn chuyển món.
    let discount = json!({ "kind": "percent", "value": 10, "reason": "x" });
    let to_off = ok_action(&ctx, &manager, &to, "discount", discount).await;
    let pick = json!([{ "lineId": done_id, "quantity": 1 }]);
    for (target, source) in [(&to_off, &from), (&from, &to_off)] {
        let (status, res) = order_action(&ctx, &staff, target, "merge", body(target, source)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
        let (status, res) = order_action(
            &ctx,
            &staff,
            source,
            "split",
            json!({ "version": source["version"], "lines": pick, "toOrderId": target["id"],
                    "toVersion": target["version"] }),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
        assert!(res["message"].as_str().unwrap().contains("giảm giá"), "{res}");
    }
    let to = ok_action(&ctx, &manager, &to_off, "discount", json!({ "kind": null })).await;

    // Chuyển 1 món xong sang bàn 3 (đơn đang mở): tổng hai đơn không đổi, giữ trạng thái.
    let from_total = from["total"].as_i64().unwrap() + to["total"].as_i64().unwrap();
    let (status, _) = order_action(
        &ctx,
        &staff,
        &from,
        "split",
        json!({ "version": from["version"], "lines": pick, "toOrderId": to["id"] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let from = ok_action(
        &ctx,
        &staff,
        &from,
        "split",
        json!({ "lines": pick, "toOrderId": to["id"], "toVersion": to["version"] }),
    )
    .await;
    let to = get_order(&ctx, &staff, &to).await;
    assert_eq!(
        from["total"].as_i64().unwrap() + to["total"].as_i64().unwrap(),
        from_total
    );
    let done_line = find(&to["lines"], "id", &done_id).clone();
    assert_eq!(done_line["status"], "done");

    // Gộp bàn 5 vào bàn 3.
    let merged = ok_action(
        &ctx,
        &staff,
        &to,
        "merge",
        json!({ "fromOrderId": from["id"], "fromVersion": from["version"] }),
    )
    .await;
    assert_eq!(merged["id"], to["id"]);
    assert_eq!(merged["total"], from_total);
    assert_eq!(merged["mergedTables"], json!(["Bàn 5"]));
    assert_eq!(merged["lines"].as_array().unwrap().len(), 4);
    for l in from["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["status"] != "void")
    {
        let mut expected = l.clone();
        expected["orderId"] = to["id"].clone();
        assert_eq!(find(&merged["lines"], "id", l["id"].as_str().unwrap()), &expected);
    }
    let source = get_order(&ctx, &manager, &from).await;
    assert_eq!(source["status"], "merged");
    assert_eq!(source["mergedInto"], to["id"]);
    assert_eq!(source["mergedIntoCode"], to["code"]);
    assert_eq!((&source["total"], &source["amountDue"]), (&json!(0), &json!(0)));
    // Dòng đã huỷ ở lại đơn nguồn.
    assert_eq!(source["lines"].as_array().unwrap().len(), 1);
    assert_eq!(source["lines"][0]["status"], "void");
    assert_eq!(audit_count(&ctx, &a, "order.merge").await, 1);

    // Màn Bếp: món chờ hiện ở bàn 3, không gửi lại món chưa gửi.
    let (_, k) = kitchen(&ctx, &staff, &shop, &menu.station).await;
    assert_eq!(k["pending"].as_array().unwrap().len(), 1, "{k}");
    assert_eq!(k["pending"][0]["tableName"], "Bàn 3");
    assert_eq!(k["pending"][0]["lines"][0]["quantity"], 2);
    assert_eq!(k["done"][0]["tableName"], "Bàn 3");

    // Đơn đã gộp: không sửa, không gộp tiếp, không huỷ hoá đơn, không đánh dấu xong được.
    let v = source["version"].clone();
    for (action, extra) in [
        ("send", json!({})),
        ("cancel", json!({ "reason": "x" })),
        ("void", json!({ "reason": "x" })),
        ("split-preview", json!({ "lines": pick })),
        ("done", json!({ "stationId": menu.station })),
        (
            "merge",
            json!({ "fromOrderId": to["id"], "fromVersion": merged["version"] }),
        ),
    ] {
        let mut input = extra;
        input["version"] = v.clone();
        let (status, res) = order_action(&ctx, &manager, &source, action, input).await;
        assert_eq!(status, StatusCode::CONFLICT, "{action}: {res}");
    }

    // Bàn 5 trống ngay: mở đơn mới, gộp bàn 3 vào đó → nhớ cả chuỗi bàn đã gộp.
    let again = table_order(&ctx, &staff, &shop, &t5, vec![]).await;
    let chain = ok_action(
        &ctx,
        &staff,
        &again,
        "merge",
        json!({ "fromOrderId": merged["id"], "fromVersion": merged["version"] }),
    )
    .await;
    assert_eq!(chain["total"], from_total);
    assert_eq!(chain["mergedTables"], json!(["Bàn 5", "Bàn 3"]));
    table_order(&ctx, &staff, &shop, &t7, vec![]).await;

    // Trả tiền: báo cáo chỉ tính một lần, đơn gộp không phải đơn huỷ; lịch sử có hiện đơn gộp.
    let chain = ok_action(&ctx, &staff, &chain, "send", json!({})).await;
    ok_action(
        &ctx,
        &staff,
        &chain,
        "pay",
        json!({ "payments": [{ "method": "transfer", "amount": from_total }] }),
    )
    .await;
    let today = business_today(&ctx, &a).await;
    let (status, summary) = report(&ctx, owner, &format!("summary?from={today}&to={today}&shopId={shop}")).await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    let row = find(&summary["byShop"], "shopId", &shop);
    assert_eq!(row["revenue"], from_total);
    assert_eq!(row["orders"], 1);
    assert_eq!(row["cancelledOrders"], 0);
    assert_eq!(row["voidedOrders"], 0);
    let (_, losses) = report(&ctx, owner, &format!("losses?from={today}&to={today}&shopId={shop}")).await;
    assert_eq!(losses["cancelledOrders"], json!([]));
    assert_eq!(losses["voidedLines"].as_array().unwrap().len(), 1, "{losses}");
    let (_, history) = shop_get(&ctx, &manager, &shop, "orders/history").await;
    let statuses: Vec<&str> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses.iter().filter(|s| **s == "merged").count(), 2, "{statuses:?}");
}

/// Hai máy gộp chéo (A vào B, B vào A) cùng lúc: đúng một bên được, không treo, không lỗi 500.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cross_merge_does_not_deadlock() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    for _ in 0..6 {
        let mut orders = Vec::new();
        for quantity in [1, 2] {
            let (_, o) = open_order(
                &ctx,
                &a.owner_token,
                &shop,
                json!({ "type": "dine_in", "lines": [dish(&menu, &menu.m, None, quantity)] }),
            )
            .await;
            orders.push(o);
        }
        let merge = |to: &Value, from: &Value| {
            let (to, from) = (to.clone(), from.clone());
            let ctx = &ctx;
            let token = a.owner_token.as_str();
            async move {
                order_action(
                    ctx,
                    token,
                    &to,
                    "merge",
                    json!({ "version": to["version"], "fromOrderId": from["id"], "fromVersion": from["version"] }),
                )
                .await
            }
        };
        let (x, y) = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            tokio::join!(merge(&orders[0], &orders[1]), merge(&orders[1], &orders[0]))
        })
        .await
        .expect("gộp chéo bị treo");
        let mut statuses = [x.0.as_u16(), y.0.as_u16()];
        statuses.sort();
        assert_eq!(statuses, [200, 409], "{} / {}", x.1, y.1);
        let winner = if x.0 == StatusCode::OK { x.1 } else { y.1 };
        assert_eq!(winner["total"], 90000);
    }
}

#[tokio::test]
async fn split_pay_part_of_table() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let table = new_table(&ctx, &a, &shop, "Bàn 1").await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let (status, _) = owner_call(
        &ctx,
        &a,
        Method::PUT,
        &format!("/api/variants/{}/recipe", menu.m),
        Some(json!({ "lines": [{ "ingredientId": milk, "quantity": 100 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    receive(&ctx, &manager, &shop, &milk, 1000, 30000).await;

    // 3 M đã gửi (giảm 10.000 đ), rồi gọi thêm 1 L chưa gửi.
    let order = table_order(&ctx, &staff, &shop, &table, vec![dish(&menu, &menu.m, None, 3)]).await;
    let order = ok_action(&ctx, &staff, &order, "send", json!({})).await;
    let tea = order["lines"][0].clone();
    let order = ok_action(
        &ctx,
        &manager,
        &order,
        "discount",
        json!({ "lineId": tea["id"], "kind": "amount", "value": 10000, "reason": "x" }),
    )
    .await;
    let order = ok_action(
        &ctx,
        &staff,
        &order,
        "lines",
        json!({ "lines": [dish(&menu, &menu.l, None, 1)] }),
    )
    .await;
    assert_eq!(order["total"], 120000);
    let unsent = order["lines"][1].clone();

    // Lỗi ở mọi bước (món chưa gửi, sai tổng, lệch tiền đã hiện, tiền mặt chưa mở ca): không có gì thay đổi.
    let v = order["version"].clone();
    let transfer = |amount: i64| json!([{ "method": "transfer", "amount": amount }]);
    for (line, version, expected_total, payments, expected) in [
        (&unsent, v.clone(), 40000, transfer(40000), StatusCode::BAD_REQUEST),
        (&tea, v.clone(), 26667, transfer(26666), StatusCode::BAD_REQUEST),
        (&tea, v.clone(), 26666, transfer(26666), StatusCode::CONFLICT),
        (&tea, json!(1), 26667, transfer(26667), StatusCode::CONFLICT),
        (
            &tea,
            v.clone(),
            26667,
            json!([{ "method": "cash", "amount": 26667 }]),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, res) = order_action(
            &ctx,
            &staff,
            &order,
            "split-pay",
            json!({ "version": version, "lines": picks(&[(line, 1)]), "expectedTotal": expected_total,
                    "payments": payments }),
        )
        .await;
        assert_eq!(status, expected, "{res}");
    }
    assert_eq!(open_orders(&ctx, &staff, &shop).await, vec![order.clone()]);
    let (_, history) = shop_get(&ctx, &manager, &shop, "orders/history").await;
    assert_eq!(history, json!([]));
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (1000, 30000));
    assert_eq!(audit_count(&ctx, &a, "order.split_pay").await, 0);

    // Nhân viên thu riêng 1 M (26.667 đ): đơn mới đã trả ở cùng bàn, đơn gốc vẫn mở, món chưa gửi không cản.
    let (status, _) = shop_post(&ctx, &staff, &shop, "shift/open", json!({ "openingCash": 0 })).await;
    assert_eq!(status, StatusCode::OK);
    let pay_one = json!({ "lines": picks(&[(&tea, 1)]), "expectedTotal": 26667,
        "payments": [{ "method": "cash", "amount": 6667, "received": 10000 }, { "method": "transfer", "amount": 20000 }] });
    let paid = ok_action(&ctx, &staff, &order, "split-pay", pay_one).await;
    assert_eq!(paid["status"], "paid");
    assert_eq!(paid["total"], 26667);
    assert_eq!(paid["tableId"], order["tableId"]);
    assert_eq!(paid["splitFromCode"], order["code"]);
    assert_eq!(paid["number"], json!(order["number"].as_i64().unwrap() + 1));
    assert_eq!(paid["payments"].as_array().unwrap().len(), 2);
    assert_eq!(paid["payments"][0]["change"], 3333);
    assert_eq!(paid["lines"][0]["sentAt"], tea["sentAt"]);
    let left = get_order(&ctx, &staff, &order).await;
    assert_eq!((&left["status"], &left["total"]), (&json!("open"), &json!(93333)));
    assert_eq!(left["lines"][0]["quantity"], 2);
    assert_eq!(left["lines"][1]["status"], "new");
    assert_eq!(left["payments"], json!([]));
    // Chỉ trừ kho phần đã trả; bếp vẫn chờ đủ 3 ly.
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (900, 27000));
    let (_, k) = kitchen(&ctx, &staff, &shop, &menu.station).await;
    let waiting: i64 = k["pending"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["lines"][0]["quantity"].as_i64().unwrap())
        .sum();
    assert_eq!(waiting, 3);
    assert_eq!(audit_count(&ctx, &a, "order.split_pay").await, 1);

    // Trả nốt phần còn lại: kho và doanh thu cộng lại đúng như một đơn.
    let left = ok_action(&ctx, &staff, &left, "send", json!({})).await;
    let rest = ok_action(&ctx, &staff, &left, "pay", json!({ "payments": transfer(93333) })).await;
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (700, 21000));
    let today = business_today(&ctx, &a).await;
    let revenue = |body: &Value| find(&body["byShop"], "shopId", &shop)["revenue"].clone();
    let path = format!("summary?from={today}&to={today}&shopId={shop}");
    let (_, summary) = report(&ctx, &a.owner_token, &path).await;
    assert_eq!(revenue(&summary), 120000);

    // Huỷ hoá đơn trả riêng: hoàn đúng tiền và kho của phần đó, không đụng đơn gốc.
    let voided = ok_action(&ctx, &manager, &paid, "void", json!({ "reason": "Nhầm" })).await;
    let refunds: Vec<(&str, i64)> = voided["payments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "refund")
        .map(|p| (p["method"].as_str().unwrap(), p["amount"].as_i64().unwrap()))
        .collect();
    assert_eq!(refunds, vec![("cash", 6667), ("transfer", 20000)]);
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (800, 24000));
    let (_, shift) = shop_get(&ctx, &manager, &shop, "shift").await;
    assert_eq!(shift["expectedCash"], 0);
    assert_eq!(get_order(&ctx, &manager, &rest).await["status"], "paid");
    ok_action(&ctx, &manager, &rest, "void", json!({ "reason": "Nhầm" })).await;
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (1000, 30000));
    let (_, summary) = report(&ctx, &a.owner_token, &path).await;
    assert_eq!(revenue(&summary), 0);

    // Đơn không bàn: món chưa gửi được trả riêng rồi tự gửi bếp; phần còn lại vẫn chưa gửi. Giao hàng giữ kênh.
    let (_, delivery) = open_order(
        &ctx,
        &staff,
        &shop,
        json!({ "type": "delivery", "channel": "grab", "channelRef": "GF-1", "customerNote": "Lan",
                "lines": [dish(&menu, &menu.l, None, 2)] }),
    )
    .await;
    let paid = ok_action(
        &ctx,
        &staff,
        &delivery,
        "split-pay",
        json!({ "lines": picks(&[(&delivery["lines"][0], 1)]), "expectedTotal": 40000,
                "payments": [{ "method": "delivery_app", "amount": 40000 }] }),
    )
    .await;
    assert_eq!(paid["lines"][0]["status"], "sent");
    assert_eq!(
        (&paid["channel"], &paid["channelRef"], &paid["customerNote"]),
        (&json!("grab"), &json!("GF-1"), &json!("Lan"))
    );
    assert_eq!(get_order(&ctx, &staff, &delivery).await["lines"][0]["status"], "new");
}

#[tokio::test]
async fn merge_and_split_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let mut seeded = Vec::new();
    for t in [&a, &b] {
        let shop = first_shop(&ctx, t).await;
        let menu = seed_order_menu(&ctx, t).await;
        let table = new_table(&ctx, t, &shop, "Bàn 1").await;
        let free = new_table(&ctx, t, &shop, "Bàn 2").await;
        let order = table_order(&ctx, &t.owner_token, &shop, &table, vec![dish(&menu, &menu.m, None, 2)]).await;
        seeded.push((order, free));
    }
    let (order_a, table_a) = &seeded[0];
    let (order_b, table_b) = &seeded[1];
    let bt = b.owner_token.as_str();
    let one = |o: &Value| picks(&[(&o["lines"][0], 1)]);

    // Đơn của A ở đường dẫn: 404 ở mọi API mới.
    for (action, body) in [
        (
            "merge",
            json!({ "version": 1, "fromOrderId": order_b["id"], "fromVersion": 1 }),
        ),
        (
            "split",
            json!({ "version": 1, "lines": one(order_a), "tableId": table_b }),
        ),
        ("split-preview", json!({ "version": 1, "lines": one(order_a) })),
        (
            "split-pay",
            json!({ "version": 1, "lines": one(order_a), "expectedTotal": 30000,
                    "payments": [{ "method": "transfer", "amount": 30000 }] }),
        ),
    ] {
        let (status, res) = order_action(&ctx, bt, order_a, action, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{action}: {res}");
    }
    // Đơn, món, bàn của A trong thân yêu cầu vào đơn của B.
    for (action, body, expected) in [
        (
            "merge",
            json!({ "version": 1, "fromOrderId": order_a["id"], "fromVersion": 1 }),
            StatusCode::NOT_FOUND,
        ),
        (
            "split",
            json!({ "version": 1, "lines": one(order_b), "toOrderId": order_a["id"], "toVersion": 1 }),
            StatusCode::NOT_FOUND,
        ),
        (
            "split",
            json!({ "version": 1, "lines": one(order_a), "tableId": table_b }),
            StatusCode::NOT_FOUND,
        ),
        (
            "split",
            json!({ "version": 1, "lines": one(order_b), "tableId": table_a }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, res) = order_action(&ctx, bt, order_b, action, body).await;
        assert_eq!(status, expected, "{action}: {res}");
    }
    assert_eq!(&get_order(&ctx, &a.owner_token, order_a).await, order_a);
    assert_eq!(&get_order(&ctx, bt, order_b).await, order_b);

    // Ràng buộc DB: trạng thái lạ, `merged` thiếu đơn đích, đơn đích của cửa hàng khác, `returned` mà chưa huỷ.
    let id = |o: &Value| o["id"].as_str().unwrap().parse::<Uuid>().unwrap();
    for (sql, arg) in [
        (
            "UPDATE orders SET status = 'xyz' WHERE id = $1 AND $2::uuid IS NOT NULL",
            id(order_b),
        ),
        (
            "UPDATE orders SET status = 'merged' WHERE id = $1 AND $2::uuid IS NOT NULL",
            id(order_b),
        ),
        ("UPDATE orders SET merged_into = $2 WHERE id = $1", id(order_a)),
        (
            "UPDATE orders SET status = 'merged', merged_into = $2 WHERE id = $1",
            id(order_a),
        ),
        (
            "UPDATE orders SET status = 'merged', merged_into = $2 WHERE id = $1",
            id(order_b),
        ),
        ("UPDATE orders SET split_from = $2 WHERE id = $1", id(order_a)),
        (
            "UPDATE order_lines SET returned = true WHERE order_id = $1 AND $2::uuid IS NOT NULL",
            id(order_b),
        ),
    ] {
        let mut tx = db::tenant_tx(&ctx.pool, b.id).await.unwrap();
        let res = sqlx::query(sql).bind(id(order_b)).bind(arg).execute(&mut *tx).await;
        assert!(res.is_err(), "{sql}");
        tx.rollback().await.unwrap();
    }
}

// ----------------------------------------------------------------------
// Trả lại món sau khi thanh toán (docs/plans/orders-2b.md, việc T2).

/// Đơn tại chỗ không bàn (tự gửi bếp khi trả).
async fn counter_order(ctx: &Ctx, token: &str, shop: &str, lines: Vec<Value>) -> Value {
    let (status, order) = open_order(ctx, token, shop, json!({ "type": "dine_in", "lines": lines })).await;
    assert_eq!(status, StatusCode::OK, "{order}");
    order
}

/// Giảm giá dòng (`line`) hoặc cả đơn.
async fn discounted(ctx: &Ctx, token: &str, order: &Value, line: Option<&Value>, kind: &str, value: i64) -> Value {
    let body = json!({ "lineId": line.map(|l| l["id"].clone()), "kind": kind, "value": value, "reason": "Khách quen" });
    ok_action(ctx, token, order, "discount", body).await
}

/// Khoản đã trả thứ `n` của đơn: `{ paymentId, amount }`.
fn refund_of(order: &Value, n: usize, amount: i64) -> Value {
    json!({ "paymentId": order["payments"][n]["id"], "amount": amount })
}

fn return_body(lines: Value, restock: bool, refunds: Vec<Value>) -> Value {
    json!({ "lines": lines, "reason": "Món nguội", "restock": restock, "refunds": refunds })
}

/// Tiền hoàn theo xem trước: tổng đơn − phần còn lại.
async fn refund_due(ctx: &Ctx, token: &str, order: &Value, lines: &Value) -> i64 {
    let preview = ok_action(ctx, token, order, "split-preview", json!({ "lines": lines })).await;
    order["total"].as_i64().unwrap() - preview["remaining"]["total"].as_i64().unwrap()
}

/// Σ đã trả − Σ đã hoàn.
fn net_paid(order: &Value) -> i64 {
    let sign = |p: &Value| if p["kind"] == "refund" { -1 } else { 1 };
    let payments = order["payments"].as_array().unwrap();
    payments.iter().map(|p| sign(p) * p["amount"].as_i64().unwrap()).sum()
}

fn refund_amounts(order: &Value) -> Vec<(&str, i64)> {
    order["payments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "refund")
        .map(|p| (p["method"].as_str().unwrap(), p["amount"].as_i64().unwrap()))
        .collect()
}

/// Sổ kho của đơn: (loại, số lượng, giá trị) theo thứ tự ghi.
async fn order_movements(ctx: &Ctx, t: &Tenant, order: &Value) -> Vec<(String, i64, i64)> {
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    sqlx::query_as(
        "SELECT kind, quantity_delta, value_delta FROM stock_movements WHERE order_id = $1::uuid ORDER BY created_at, id",
    )
    .bind(order["id"].as_str().unwrap())
    .fetch_all(&mut *tx)
    .await
    .unwrap()
}

/// Tồn = Σ sổ kho ở mọi dòng; sổ của đơn ròng 0 ở từng (dòng món, nguyên liệu) nếu `closed`.
async fn assert_ledger(ctx: &Ctx, t: &Tenant, closed: &[&Value]) {
    let mut tx = db::tenant_tx(&ctx.pool, t.id).await.unwrap();
    let mismatched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM shop_stock s CROSS JOIN LATERAL ( \
           SELECT COALESCE(SUM(quantity_delta), 0)::bigint AS q, COALESCE(SUM(value_delta), 0)::bigint AS v \
           FROM stock_movements m WHERE m.shop_id = s.shop_id AND m.ingredient_id = s.ingredient_id) t \
         WHERE s.quantity <> t.q OR s.value <> t.v",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(mismatched, 0, "tồn lệch sổ");
    for order in closed {
        let left: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM (SELECT 1 FROM stock_movements WHERE order_id = $1::uuid \
             GROUP BY order_line_id, ingredient_id HAVING SUM(quantity_delta) <> 0 OR SUM(value_delta) <> 0) x",
        )
        .bind(order["id"].as_str().unwrap())
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(left, 0, "kho của đơn đã huỷ chưa về 0");
    }
}

async fn set_recipe(ctx: &Ctx, t: &Tenant, path: &str, lines: &[(&str, i64)]) {
    let lines: Vec<Value> = lines
        .iter()
        .map(|(i, q)| json!({ "ingredientId": i, "quantity": q }))
        .collect();
    let path = format!("/api/{path}/recipe");
    let (status, body) = owner_call(ctx, t, Method::PUT, &path, Some(json!({ "lines": lines }))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Mọi báo cáo của hôm nay khớp nhau; trả (tổng quan, thất thoát, food cost).
async fn assert_reports_match(ctx: &Ctx, t: &Tenant, shop: &str) -> (Value, Value, Value) {
    let today = business_today(ctx, t).await;
    let q = format!("from={today}&to={today}&shopId={shop}");
    let mut res = std::collections::HashMap::new();
    for kind in [
        "summary",
        "timeline",
        "channels",
        "payments",
        "items",
        "losses",
        "food-cost",
        "stock",
    ] {
        let (status, body) = report(ctx, &t.owner_token, &format!("{kind}?{q}")).await;
        assert_eq!(status, StatusCode::OK, "{kind}: {body}");
        res.insert(kind, body);
    }
    let sum = |kind: &str, list: &str, key: &str| -> i64 {
        let rows = res[kind][list].as_array().unwrap();
        rows.iter().map(|r| r[key].as_i64().unwrap()).sum()
    };
    let revenue = res["summary"]["revenue"].as_i64().unwrap();
    let int = |v: &Value| v.as_i64().unwrap();
    assert_eq!(
        int(&res["summary"]["grossSales"]) - int(&res["summary"]["discount"]),
        revenue
    );
    assert_eq!(sum("timeline", "points", "revenue"), revenue);
    assert_eq!(sum("channels", "rows", "revenue"), revenue);
    assert_eq!(sum("payments", "rows", "net"), revenue);
    assert_eq!(sum("items", "rows", "revenue"), revenue);
    let fc = &res["food-cost"]["summary"];
    assert_eq!(int(&fc["revenue"]), revenue);
    assert_eq!(
        int(&fc["theoreticalCost"]) + int(&fc["wasteCost"]) + int(&fc["countCost"]) + int(&fc["returnedCost"]),
        int(&fc["actualCost"])
    );
    // Cột xuất bán của kho = giá vốn công thức + phần thiếu giá + món đã làm bị trả lại.
    assert_eq!(
        -int(&res["stock"]["totalValue"]["sale"]),
        int(&fc["theoreticalCost"]) + int(&fc["partialCost"]) + int(&fc["returnedCost"])
    );
    let mut take = |k: &str| res.remove(k).unwrap();
    (take("summary"), take("losses"), take("food-cost"))
}

#[tokio::test]
async fn return_items_refunds_stock_and_reports() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let staff = user_token(&ctx, &a, "nv1", "Staff", vec![&shop]).await;
    let manager = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let manager_id = me_id(&ctx, &manager).await;
    let table = new_table(&ctx, &a, &shop, "Bàn 1").await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let pearl = new_ingredient(&ctx, &a, "Trân châu", "g").await;
    set_recipe(&ctx, &a, &format!("variants/{}", menu.m), &[(&milk, 100)]).await;
    set_recipe(&ctx, &a, &format!("options/{}", menu.pearl), &[(&pearl, 30)]).await;
    receive(&ctx, &manager, &shop, &milk, 1000, 33333).await;
    receive(&ctx, &manager, &shop, &pearl, 1000, 20000).await;

    // Ví dụ mục 3: 2 × 35.000 + 60.000, giảm cả đơn 13.000 → 117.000, trả tiền mặt 50.000 + chuyển khoản 67.000.
    let lines = vec![
        dish(&menu, &menu.m, Some(&menu.pearl), 2),
        dish(&menu, &menu.m, None, 2),
    ];
    let order = table_order(&ctx, &staff, &shop, &table, lines).await;
    let order = ok_action(&ctx, &staff, &order, "send", json!({})).await;
    let order = discounted(&ctx, &manager, &order, None, "amount", 13000).await;
    let tea = order["lines"][0].clone();
    let rice = order["lines"][1].clone();
    let one_tea = picks(&[(&tea, 1)]);
    let (status, _) = shop_post(&ctx, &staff, &shop, "shift/open", json!({ "openingCash": 100000 })).await;
    assert_eq!(status, StatusCode::OK);

    // Đơn chưa trả.
    let mut body = return_body(one_tea.clone(), false, vec![]);
    body["version"] = order["version"].clone();
    let (status, res) = order_action(&ctx, &manager, &order, "return", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
    assert!(res["message"].as_str().unwrap().contains("chưa thanh toán"));

    let pay = json!({ "payments": [{ "method": "cash", "amount": 50000 }, { "method": "transfer", "amount": 67000 }] });
    let paid = ok_action(&ctx, &staff, &order, "pay", pay).await;
    let stock_paid = (
        qty_value(&ctx, &a, &shop, &milk).await,
        qty_value(&ctx, &a, &shop, &pearl).await,
    );
    assert_eq!((stock_paid.0 .0, stock_paid.1), (600, (940, 18800)));
    assert_eq!(refund_due(&ctx, &manager, &paid, &one_tea).await, 31500);

    // Sai quyền, `version`, lý do, món, khoản hoàn: không có gì thay đổi.
    let other = pay_transfer(&ctx, &manager, &takeaway_order(&ctx, &manager, &shop, &menu).await).await;
    let v = paid["version"].clone();
    let ok_refund = || vec![refund_of(&paid, 0, 31500)];
    let with = |key: &str, value: Value, mut body: Value| {
        body[key] = value;
        body
    };
    let good = with("version", v.clone(), return_body(one_tea.clone(), false, ok_refund()));
    let refunds = |r: Value| with("refunds", r, good.clone());
    for (token, body, expected, message) in [
        (&staff, good.clone(), StatusCode::FORBIDDEN, ""),
        (
            &manager,
            with("version", json!(1), good.clone()),
            StatusCode::CONFLICT,
            "máy khác",
        ),
        (
            &manager,
            with("reason", json!("  "), good.clone()),
            StatusCode::BAD_REQUEST,
            "lý do",
        ),
        (
            &manager,
            with("lines", json!([]), good.clone()),
            StatusCode::BAD_REQUEST,
            "Chưa chọn",
        ),
        (
            &manager,
            with("lines", picks(&[(&tea, 3)]), good.clone()),
            StatusCode::BAD_REQUEST,
            "Số lượng",
        ),
        (
            &manager,
            with("lines", picks(&[(&other["lines"][0], 1)]), good.clone()),
            StatusCode::NOT_FOUND,
            "món",
        ),
        (
            &manager,
            with("lines", picks(&[(&tea, 2), (&rice, 2)]), good.clone()),
            StatusCode::BAD_REQUEST,
            "huỷ hoá đơn",
        ),
        (&manager, refunds(json!([])), StatusCode::BAD_REQUEST, "phải bằng"),
        (
            &manager,
            refunds(json!([refund_of(&paid, 0, 31499)])),
            StatusCode::BAD_REQUEST,
            "phải bằng",
        ),
        (
            &manager,
            refunds(json!([refund_of(&paid, 0, 50001)])),
            StatusCode::BAD_REQUEST,
            "vượt",
        ),
        (
            &manager,
            refunds(json!([refund_of(&paid, 0, 31000), refund_of(&paid, 0, 500)])),
            StatusCode::BAD_REQUEST,
            "trùng",
        ),
        // Khoản của đơn khác.
        (
            &manager,
            refunds(json!([refund_of(&other, 0, 31500)])),
            StatusCode::BAD_REQUEST,
            "không thuộc",
        ),
    ] {
        let (status, res) = order_action(&ctx, token, &paid, "return", body.clone()).await;
        assert_eq!(status, expected, "{body}: {res}");
        let text = res["message"].as_str().unwrap_or_default();
        assert!(text.contains(message), "{message}: {res}");
    }
    assert_eq!(get_order(&ctx, &manager, &paid).await, paid);
    assert_eq!(audit_count(&ctx, &a, "order.return").await, 0);
    ok_action(&ctx, &manager, &other, "void", json!({ "reason": "x" })).await;
    let stock_paid = (
        qty_value(&ctx, &a, &shop, &milk).await,
        qty_value(&ctx, &a, &shop, &pearl).await,
    );

    // Lần 1: trả 1 trà đã làm (`restock` mặc định), hoàn 31.500 tiền mặt; hoá đơn còn 85.500, tồn không đổi.
    let mut body = return_body(one_tea.clone(), false, ok_refund());
    body.as_object_mut().unwrap().remove("restock");
    let r1 = ok_action(&ctx, &manager, &paid, "return", body).await;
    assert_eq!((&r1["status"], &r1["total"]), (&json!("paid"), &json!(85500)));
    assert_eq!(r1["paidAt"], paid["paidAt"]);
    assert_eq!(r1["discountReason"], "Khách quen");
    assert_eq!(r1["amountDue"], 0);
    assert_eq!(refund_amounts(&r1), vec![("cash", 31500)]);
    assert_eq!(net_paid(&r1), 85500);
    let returned: Vec<&Value> = r1["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["returned"] == true)
        .collect();
    assert_eq!(returned.len(), 1);
    assert_ne!(returned[0]["id"], tea["id"]);
    assert_eq!(
        (&returned[0]["status"], &returned[0]["quantity"]),
        (&json!("void"), &json!(1))
    );
    assert_eq!(returned[0]["voidReason"], "Món nguội");
    assert_eq!(returned[0]["voidedBy"], manager_id);
    assert!(returned[0]["voidedAt"].is_string());
    let kept = find(&r1["lines"], "id", tea["id"].as_str().unwrap());
    assert_eq!((&kept["quantity"], &kept["returned"]), (&json!(1), &json!(false)));
    assert_eq!(
        (
            qty_value(&ctx, &a, &shop, &milk).await,
            qty_value(&ctx, &a, &shop, &pearl).await
        ),
        stock_paid
    );
    // Sổ: 3 `sale` lúc trả; mỗi nguyên liệu một `sale_reversal` + một `sale` bằng đúng nửa dòng (6.667 → 3.333).
    let ledger = order_movements(&ctx, &a, &paid).await;
    assert_eq!(ledger.len(), 7);
    let mut extra = ledger[3..].to_vec();
    extra.sort();
    let m = |kind: &str, q, v| (kind.to_owned(), q, v);
    assert_eq!(
        extra,
        vec![
            m("sale", -100, -3333),
            m("sale", -30, -600),
            m("sale_reversal", 30, 600),
            m("sale_reversal", 100, 3333),
        ]
    );
    let (_, shift) = shop_get(&ctx, &manager, &shop, "shift").await;
    assert_eq!(shift["expectedCash"], 100000 + 50000 - 31500);

    let (summary, losses, fc) = assert_reports_match(&ctx, &a, &shop).await;
    assert_eq!((&summary["revenue"], &summary["orders"]), (&json!(85500), &json!(1)));
    assert_eq!(losses["voidedLines"], json!([]));
    let row = &losses["returnedLines"][0];
    assert_eq!(
        (&row["amount"], &row["quantity"], &row["restock"]),
        (&json!(31500), &json!(1), &json!(false))
    );
    assert_eq!(
        (&row["userId"], &row["reason"]),
        (&json!(manager_id), &json!("Món nguội"))
    );
    let user = find(&losses["byUser"], "userId", &manager_id);
    assert_eq!(
        (&user["returnedLines"], &user["returnedLinesAmount"]),
        (&json!(1), &json!(31500))
    );
    assert_eq!(
        (&user["voidedLines"], &user["voidedLinesAmount"]),
        (&json!(0), &json!(0))
    );
    let s = &fc["summary"];
    assert_eq!((&s["returnedCost"], &s["partialCost"]), (&json!(3933), &json!(0)));
    // Bán ra: sữa 6.667 + 6.667 (hai dòng, mỗi dòng 200 ml) + trân châu 1.200 = 14.534.
    assert_eq!(
        (&s["theoreticalCost"], &s["actualCost"]),
        (&json!(10601), &json!(14534))
    );
    assert_eq!(s["costedRevenue"], 85500);

    // Khoản tiền mặt chỉ còn hoàn được 18.500.
    let one_rice = picks(&[(&rice, 1)]);
    let due = refund_due(&ctx, &manager, &r1, &one_rice).await;
    let mut body = return_body(one_rice.clone(), true, vec![refund_of(&r1, 0, due)]);
    body["version"] = r1["version"].clone();
    let (status, res) = order_action(&ctx, &manager, &r1, "return", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
    assert!(res["message"].as_str().unwrap().contains("18500"));

    // Lần 2: trả nốt trà (cả dòng) và 1 cơm chưa làm, hoàn bằng hai cách; cộng lại kho.
    let both = picks(&[(&tea, 1), (&rice, 1)]);
    let due = refund_due(&ctx, &manager, &r1, &both).await;
    let refunds = vec![refund_of(&r1, 0, 18500), refund_of(&r1, 1, due - 18500)];
    let r2 = ok_action(&ctx, &manager, &r1, "return", return_body(both, true, refunds)).await;
    assert_eq!(net_paid(&r2), r2["total"].as_i64().unwrap());
    assert_eq!(find(&r2["lines"], "id", tea["id"].as_str().unwrap())["returned"], true);
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await.0, stock_paid.0 .0 + 200);
    assert_eq!(
        qty_value(&ctx, &a, &shop, &pearl).await,
        (stock_paid.1 .0 + 30, stock_paid.1 .1 + 600)
    );
    let (_, losses, fc) = assert_reports_match(&ctx, &a, &shop).await;
    assert_eq!(losses["returnedLines"].as_array().unwrap().len(), 3);
    let user = find(&losses["byUser"], "userId", &manager_id);
    assert_eq!(user["returnedLinesAmount"], json!(31500 + due));
    // Món chưa làm: không thêm giá vốn trả lại.
    assert_eq!(fc["summary"]["returnedCost"], 3933);
    let (_, k) = kitchen(&ctx, &staff, &shop, &menu.station).await;
    assert_eq!(k["pending"][0]["lines"].as_array().unwrap().len(), 1);
    // Món cuối cùng: chặn, nhắc huỷ hoá đơn; món đã trả lại không trả lần nữa.
    for (lines, message) in [(one_rice, "huỷ hoá đơn"), (one_tea, "đã huỷ")] {
        let mut body = return_body(lines, false, vec![]);
        body["version"] = r2["version"].clone();
        let (status, res) = order_action(&ctx, &manager, &r2, "return", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(res["message"].as_str().unwrap().contains(message), "{res}");
    }

    // Huỷ hoá đơn sau khi trả lại nhiều lần: khoản tiền mặt đã hoàn hết, chỉ hoàn phần chuyển khoản còn lại (không
    // cần ca đang mở); tiền và kho về đúng 0.
    let (status, _) = shop_post(&ctx, &staff, &shop, "shift/close", json!({ "countedCash": 100000 })).await;
    assert_eq!(status, StatusCode::OK);
    let left = r2["total"].as_i64().unwrap();
    let voided = ok_action(&ctx, &manager, &r2, "void", json!({ "reason": "Khách bỏ" })).await;
    assert_eq!(net_paid(&voided), 0);
    assert_eq!(refund_amounts(&voided).last(), Some(&("transfer", left)));
    assert_eq!(refund_amounts(&voided).len(), 4);
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (1000, 33333));
    assert_eq!(qty_value(&ctx, &a, &shop, &pearl).await, (1000, 20000));
    assert_ledger(&ctx, &a, &[&paid]).await;
    let (summary, losses, fc) = assert_reports_match(&ctx, &a, &shop).await;
    assert_eq!(
        (&summary["revenue"], &summary["voidedAmount"]),
        (&json!(0), &json!(left + 30000))
    );
    assert_eq!(losses["returnedLines"].as_array().unwrap().len(), 3);
    assert_eq!(fc["summary"]["returnedCost"], 0);

    // Đơn đã huỷ hoá đơn.
    let mut body = return_body(picks(&[(&rice, 1)]), false, vec![]);
    body["version"] = voided["version"].clone();
    let (status, _) = order_action(&ctx, &manager, &voided, "return", body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(audit_count(&ctx, &a, "order.return").await, 2);
}

/// Mọi cách giảm giá: trả từng suất một rồi huỷ hoá đơn, tiền và kho luôn khớp và về đúng 0.
#[tokio::test]
async fn return_items_with_every_discount_kind() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let owner = a.owner_token.as_str();
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let syrup = new_ingredient(&ctx, &a, "Siro", "ml").await;
    let cup = new_ingredient(&ctx, &a, "Ly", "pcs").await;
    // Sữa giá lẻ, siro 1 đ cho cả lô, ly chưa nhập (giá 0, tồn âm).
    set_recipe(
        &ctx,
        &a,
        &format!("variants/{}", menu.m),
        &[(&milk, 7), (&syrup, 1), (&cup, 1)],
    )
    .await;
    receive(&ctx, owner, &shop, &milk, 1000, 9973).await;
    receive(&ctx, owner, &shop, &syrup, 1000, 1000).await;
    let start = [
        qty_value(&ctx, &a, &shop, &milk).await,
        qty_value(&ctx, &a, &shop, &syrup).await,
        (0, 0),
    ];
    let mut orders = Vec::new();
    for (line_discount, order_discount) in [
        (None, None),
        (Some(("percent", 33)), None),
        (Some(("amount", 10001)), None),
        (None, Some(("percent", 7))),
        (None, Some(("amount", 10001))),
        (Some(("percent", 15)), Some(("amount", 7777))),
        (Some(("amount", 999)), Some(("percent", 33))),
        (Some(("percent", 100)), None),
        (None, Some(("percent", 100))),
    ] {
        let lines = vec![dish(&menu, &menu.m, None, 3), dish(&menu, &menu.l, None, 1)];
        let mut order = counter_order(&ctx, owner, &shop, lines).await;
        let line = order["lines"][0].clone();
        if let Some((kind, value)) = line_discount {
            order = discounted(&ctx, owner, &order, Some(&line), kind, value).await;
        }
        if let Some((kind, value)) = order_discount {
            order = discounted(&ctx, owner, &order, None, kind, value).await;
        }
        let total = order["total"].as_i64().unwrap();
        let payments = if total > 0 {
            json!([{ "method": "transfer", "amount": total }])
        } else {
            json!([])
        };
        order = ok_action(&ctx, owner, &order, "pay", json!({ "payments": payments })).await;
        for restock in [false, true, false] {
            let one = picks(&[(&line, 1)]);
            let due = refund_due(&ctx, owner, &order, &one).await;
            assert!(due >= 0);
            // Hoàn 0 đ: không có khoản nào.
            let refunds = if due > 0 {
                vec![refund_of(&order, 0, due)]
            } else {
                vec![]
            };
            let before = qty_value(&ctx, &a, &shop, &milk).await;
            let cup_before = qty_value(&ctx, &a, &shop, &cup).await;
            order = ok_action(&ctx, owner, &order, "return", return_body(one, restock, refunds)).await;
            assert_eq!(net_paid(&order), order["total"].as_i64().unwrap());
            if restock {
                assert_eq!(qty_value(&ctx, &a, &shop, &milk).await.0, before.0 + 7);
                assert_eq!(qty_value(&ctx, &a, &shop, &cup).await, (cup_before.0 + 1, 0));
            } else {
                assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, before);
                assert_eq!(qty_value(&ctx, &a, &shop, &cup).await, cup_before);
            }
        }
        orders.push(order);
    }
    assert_ledger(&ctx, &a, &[]).await;
    let (_, losses, fc) = assert_reports_match(&ctx, &a, &shop).await;
    // Món trả lại có ly giá 0: giá vốn đã ghi vẫn tính đủ; ly L không công thức chỉ là "chưa có giá vốn".
    assert!(fc["summary"]["returnedCost"].as_i64().unwrap() > 0);
    assert_eq!(fc["summary"]["partialCost"], 0);
    let refunded: i64 = orders.iter().flat_map(refund_amounts).map(|(_, a)| a).sum();
    assert_eq!(losses["byUser"][0]["returnedLinesAmount"], refunded);
    for order in &orders {
        let voided = ok_action(&ctx, owner, order, "void", json!({ "reason": "x" })).await;
        assert_eq!(net_paid(&voided), 0);
    }
    for (ingredient, expected) in [&milk, &syrup, &cup].into_iter().zip(start) {
        assert_eq!(qty_value(&ctx, &a, &shop, ingredient).await, expected);
    }
    assert_ledger(&ctx, &a, &orders.iter().collect::<Vec<_>>()).await;
}

#[tokio::test]
async fn return_items_shift_day_and_status_rules() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let owner = a.owner_token.as_str();
    let two = || vec![dish(&menu, &menu.m, None, 2)];
    let send_return = |order: Value, refunds: Vec<Value>| {
        let ctx = &ctx;
        async move {
            let mut body = return_body(picks(&[(&order["lines"][0], 1)]), false, refunds);
            body["version"] = order["version"].clone();
            order_action(ctx, owner, &order, "return", body).await
        }
    };

    // Tiền mặt cần ca đang mở: chốt ca A rồi thì chặn; mở ca B thì trừ vào ca B, ca A không đổi.
    let open = |cash: i64| shop_post(&ctx, owner, &shop, "shift/open", json!({ "openingCash": cash }));
    assert_eq!(open(0).await.0, StatusCode::OK);
    let order = counter_order(&ctx, owner, &shop, two()).await;
    let pay = json!({ "payments": [{ "method": "cash", "amount": 40000 }, { "method": "transfer", "amount": 20000 }] });
    let paid = ok_action(&ctx, owner, &order, "pay", pay).await;
    let (status, closed) = shop_post(&ctx, owner, &shop, "shift/close", json!({ "countedCash": 40000 })).await;
    assert_eq!((status, &closed["difference"]), (StatusCode::OK, &json!(0)));
    let (status, res) = send_return(paid.clone(), vec![refund_of(&paid, 0, 30000)]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["message"].as_str().unwrap().contains("chưa mở ca"), "{res}");
    assert_eq!(get_order(&ctx, owner, &paid).await, paid);
    assert_eq!(open(50000).await.0, StatusCode::OK);
    let mixed = vec![refund_of(&paid, 0, 25000), refund_of(&paid, 1, 5000)];
    let (status, back) = send_return(paid.clone(), mixed).await;
    assert_eq!(status, StatusCode::OK, "{back}");
    let (_, shift) = shop_get(&ctx, owner, &shop, "shift").await;
    assert_eq!(
        (&shift["expectedCash"], &shift["cashRefund"], &shift["transferRefund"]),
        (&json!(25000), &json!(25000), &json!(5000))
    );
    let today = business_today(&ctx, &a).await;
    let (_, shifts) = shop_get(&ctx, owner, &shop, &format!("shifts?from={today}&to={today}")).await;
    assert_eq!(
        find(&shifts, "id", closed["id"].as_str().unwrap())["expectedCash"],
        40000
    );
    let (status, closed) = shop_post(&ctx, owner, &shop, "shift/close", json!({ "countedCash": 25000 })).await;
    assert_eq!((status, &closed["difference"]), (StatusCode::OK, &json!(0)));
    // Chuyển khoản: không cần ca.
    let paid = pay_transfer(&ctx, owner, &counter_order(&ctx, owner, &shop, two()).await).await;
    let (status, res) = send_return(paid.clone(), vec![refund_of(&paid, 0, 30000)]).await;
    assert_eq!(status, StatusCode::OK, "{res}");

    // Hoá đơn trả hôm trước.
    let paid = pay_transfer(&ctx, owner, &counter_order(&ctx, owner, &shop, two()).await).await;
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    sqlx::query("UPDATE orders SET paid_at = paid_at - interval '1 day' WHERE id = $1::uuid")
        .bind(paid["id"].as_str().unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (status, res) = send_return(paid.clone(), vec![refund_of(&paid, 0, 30000)]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["message"].as_str().unwrap().contains("hôm nay"), "{res}");

    // Đơn đã huỷ khi chưa trả, đơn đã gộp.
    let cancelled = counter_order(&ctx, owner, &shop, two()).await;
    let cancelled = ok_action(&ctx, owner, &cancelled, "cancel", json!({ "reason": "x" })).await;
    assert_eq!(send_return(cancelled, vec![]).await.0, StatusCode::CONFLICT);
    let from = counter_order(&ctx, owner, &shop, two()).await;
    let to = counter_order(&ctx, owner, &shop, two()).await;
    let merge = json!({ "fromOrderId": from["id"], "fromVersion": from["version"] });
    ok_action(&ctx, owner, &to, "merge", merge).await;
    let mut merged = get_order(&ctx, owner, &from).await;
    merged["lines"] = from["lines"].clone();
    let (status, res) = send_return(merged, vec![]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(res["message"].as_str().unwrap().contains("đã gộp"), "{res}");

    // Đơn trả riêng (T1): trả lại món ở đơn mới, đơn gốc không đổi.
    let table = counter_order(&ctx, owner, &shop, vec![dish(&menu, &menu.m, None, 5)]).await;
    let part = json!({ "lines": picks(&[(&table["lines"][0], 2)]), "expectedTotal": 60000,
                       "payments": [{ "method": "transfer", "amount": 60000 }] });
    let part = ok_action(&ctx, owner, &table, "split-pay", part).await;
    let main = get_order(&ctx, owner, &table).await;
    let (status, back) = send_return(part.clone(), vec![refund_of(&part, 0, 30000)]).await;
    assert_eq!((status, &back["total"]), (StatusCode::OK, &json!(30000)), "{back}");
    assert_eq!(back["splitFrom"], table["id"]);
    assert_eq!(get_order(&ctx, owner, &table).await, main);
}

/// Tồn âm: trả lại món đã làm không đổi tồn, giá trị lẫn giá gần nhất (lần xuất sau vẫn đúng giá).
#[tokio::test]
async fn return_items_with_negative_stock_keeps_last_cost() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let owner = a.owner_token.as_str();
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    set_recipe(&ctx, &a, &format!("variants/{}", menu.m), &[(&milk, 100)]).await;
    receive(&ctx, owner, &shop, &milk, 100, 3000).await;
    let paid = counter_order(&ctx, owner, &shop, vec![dish(&menu, &menu.m, None, 3)]).await;
    let paid = pay_transfer(&ctx, owner, &paid).await;
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (-200, -6000));
    // Nhập chưa đủ bù âm, giá lô 50 đ/ml: giá gần nhất thành 50 đ.
    receive(&ctx, owner, &shop, &milk, 150, 7500).await;
    let before = stock_of(&ctx, owner, &shop, &milk).await;
    assert_eq!(
        (&before["quantity"], &before["avgCostPerK"]),
        (&json!(-50), &json!(50000))
    );
    let one = picks(&[(&paid["lines"][0], 1)]);
    let refund = vec![refund_of(&paid, 0, 30000)];
    let back = ok_action(&ctx, owner, &paid, "return", return_body(one, false, refund)).await;
    let after = stock_of(&ctx, owner, &shop, &milk).await;
    for key in ["quantity", "value", "avgCostPerK"] {
        assert_eq!(after[key], before[key], "{key}");
    }
    // Chưa làm: cộng lại đúng giá trị đã trừ (100 ml = 3.000 đ).
    let one = picks(&[(&paid["lines"][0], 1)]);
    let refund = vec![refund_of(&back, 0, 30000)];
    ok_action(&ctx, owner, &back, "return", return_body(one, true, refund)).await;
    let last = qty_value(&ctx, &a, &shop, &milk).await;
    assert_eq!(last.0, 50);
    assert_eq!(last.1, before["value"].as_i64().unwrap() + 3000);
    assert_ledger(&ctx, &a, &[]).await;
}

/// Hoá đơn chưa từng trả lại món: huỷ hoá đơn như trước 2b — mỗi khoản một khoản hoàn cả số tiền, mỗi `sale` một
/// `sale_reversal` ngược dấu. Đơn trả trước khi có kho: không đụng sổ, vẫn trả lại món được.
#[tokio::test]
async fn void_without_returns_is_unchanged() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let owner = a.owner_token.as_str();
    // Trả trước khi có công thức / kho.
    let old = counter_order(&ctx, owner, &shop, vec![dish(&menu, &menu.m, None, 3)]).await;
    let old = pay_transfer(&ctx, owner, &old).await;

    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let pearl = new_ingredient(&ctx, &a, "Trân châu", "g").await;
    set_recipe(&ctx, &a, &format!("variants/{}", menu.m), &[(&milk, 100)]).await;
    set_recipe(
        &ctx,
        &a,
        &format!("options/{}", menu.pearl),
        &[(&pearl, 30), (&milk, 10)],
    )
    .await;
    receive(&ctx, owner, &shop, &milk, 1000, 33333).await;
    let one = picks(&[(&old["lines"][0], 1)]);
    let refund = vec![refund_of(&old, 0, 30000)];
    let old = ok_action(&ctx, owner, &old, "return", return_body(one, true, refund)).await;
    let old = ok_action(&ctx, owner, &old, "void", json!({ "reason": "x" })).await;
    assert_eq!(refund_amounts(&old), vec![("transfer", 30000), ("transfer", 60000)]);
    assert_eq!(order_movements(&ctx, &a, &old).await, vec![]);

    // Đơn trả bình thường: dữ liệu giống hệt đơn trước migration 2b (`returned = false`, không có đơn gốc).
    let (status, _) = shop_post(&ctx, owner, &shop, "shift/open", json!({ "openingCash": 0 })).await;
    assert_eq!(status, StatusCode::OK);
    let lines = vec![
        dish(&menu, &menu.m, Some(&menu.pearl), 3),
        dish(&menu, &menu.m, None, 1),
    ];
    let order = counter_order(&ctx, owner, &shop, lines).await;
    let pay =
        json!({ "payments": [{ "method": "cash", "amount": 35000 }, { "method": "transfer", "amount": 100000 }] });
    let paid = ok_action(&ctx, owner, &order, "pay", pay).await;
    let sales = order_movements(&ctx, &a, &paid).await;
    assert_eq!(sales.len(), 3);
    let voided = ok_action(&ctx, owner, &paid, "void", json!({ "reason": "Nhầm bàn" })).await;
    assert_eq!(
        (&voided["status"], &voided["total"]),
        (&json!("voided"), &json!(135000))
    );
    assert_eq!(refund_amounts(&voided), vec![("cash", 35000), ("transfer", 100000)]);
    for (n, p) in voided["payments"].as_array().unwrap()[2..].iter().enumerate() {
        assert_eq!(p["refundOf"], voided["payments"][n]["id"]);
        assert!(p["shiftId"].is_string());
    }
    let mut undo = order_movements(&ctx, &a, &paid).await.split_off(3);
    let mut expected: Vec<_> = sales
        .iter()
        .map(|(_, q, v)| ("sale_reversal".to_owned(), -q, -v))
        .collect();
    undo.sort();
    expected.sort();
    assert_eq!(undo, expected);
    assert_eq!(qty_value(&ctx, &a, &shop, &milk).await, (1000, 33333));
    assert_ledger(&ctx, &a, &[&paid]).await;
    let mut tx = db::tenant_tx(&ctx.pool, a.id).await.unwrap();
    let changes: Value =
        sqlx::query_scalar("SELECT changes FROM audit_log WHERE action = 'order.void' AND target_id = $1")
            .bind(paid["id"].as_str().unwrap())
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(
        changes,
        json!({ "status": { "from": "paid", "to": "voided" }, "total": 135000, "reason": "Nhầm bàn",
                "refunds": [{ "method": "cash", "amount": 35000 }, { "method": "transfer", "amount": 100000 }] })
    );
}

/// Hai máy cùng trả lại món (hoặc một máy huỷ hoá đơn) một lúc: chỉ một được, không hoàn vượt; nhiều đơn song song
/// không treo và sổ kho vẫn khớp.
#[tokio::test]
async fn concurrent_returns_never_refund_twice() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let milk = new_ingredient(&ctx, &a, "Sữa", "ml").await;
    let tea = new_ingredient(&ctx, &a, "Trà", "g").await;
    set_recipe(&ctx, &a, &format!("variants/{}", menu.m), &[(&tea, 5), (&milk, 100)]).await;
    receive(&ctx, &a.owner_token, &shop, &milk, 10000, 333333).await;
    receive(&ctx, &a.owner_token, &shop, &tea, 1000, 50000).await;
    let mut set = tokio::task::JoinSet::new();
    let mut paid = Vec::new();
    for n in 0..6 {
        let order = counter_order(&ctx, &a.owner_token, &shop, vec![dish(&menu, &menu.m, None, 2)]).await;
        let order = pay_transfer(&ctx, &a.owner_token, &order).await;
        let one = picks(&[(&order["lines"][0], 1)]);
        for second in [false, true] {
            let mut body = return_body(one.clone(), second, vec![refund_of(&order, 0, 30000)]);
            let mut action = "return";
            if second && n % 2 == 1 {
                (action, body) = ("void", json!({ "reason": "x" }));
            }
            body["version"] = order["version"].clone();
            let path = format!("/api/orders/{}/{action}", order["id"].as_str().unwrap());
            let (app, token) = (ctx.app.clone(), a.owner_token.clone());
            set.spawn(async move { (n, call(&app, Method::POST, &path, Some(&token), Some(body)).await) });
        }
        paid.push(order);
    }
    let mut statuses = vec![Vec::new(); 6];
    let run = async {
        while let Some(res) = set.join_next().await {
            let (n, (status, _)) = res.unwrap();
            statuses[n].push(status.as_u16());
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(30), run)
        .await
        .expect("bị treo");
    for (order, mut s) in paid.iter().zip(statuses) {
        s.sort();
        assert_eq!(s, vec![200, 409]);
        let now = get_order(&ctx, &a.owner_token, order).await;
        let expected = if now["status"] == "voided" { 0 } else { 30000 };
        assert_eq!(net_paid(&now), expected);
    }
    assert_ledger(&ctx, &a, &[]).await;
    assert_reports_match(&ctx, &a, &shop).await;
}

#[tokio::test]
async fn returns_are_isolated() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let b = new_tenant(&ctx).await;
    let mut seeded = Vec::new();
    for t in [&a, &b] {
        let shop = first_shop(&ctx, t).await;
        let menu = seed_order_menu(&ctx, t).await;
        let order = counter_order(&ctx, &t.owner_token, &shop, vec![dish(&menu, &menu.m, None, 2)]).await;
        seeded.push((pay_transfer(&ctx, &t.owner_token, &order).await, shop, menu));
    }
    let ((order_a, shop_a, _), (order_b, shop_b, menu_b)) = (&seeded[0], &seeded[1]);
    let bt = b.owner_token.as_str();
    let one = |o: &Value| picks(&[(&o["lines"][0], 1)]);
    let version = order_a["version"].clone();
    for (order, lines, refund, expected) in [
        // Đơn của A; món của A trong đơn của B; khoản tiền của A trong đơn của B.
        (
            order_a,
            one(order_a),
            refund_of(order_a, 0, 30000),
            StatusCode::NOT_FOUND,
        ),
        (
            order_b,
            one(order_a),
            refund_of(order_b, 0, 30000),
            StatusCode::NOT_FOUND,
        ),
        (
            order_b,
            one(order_b),
            refund_of(order_a, 0, 30000),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let mut body = return_body(lines, false, vec![refund]);
        body["version"] = version.clone();
        let (status, res) = order_action(&ctx, bt, order, "return", body).await;
        assert_eq!(status, expected, "{res}");
    }
    assert_eq!(&get_order(&ctx, &a.owner_token, order_a).await, order_a);
    assert_eq!(&get_order(&ctx, bt, order_b).await, order_b);

    // Quản lý quán khác trong cùng cửa hàng.
    let shop2 = new_shop(&ctx, &b, "Quán 2").await;
    let other = user_token(&ctx, &b, "ql2", "Manager", vec![&shop2]).await;
    let mut body = return_body(one(order_b), false, vec![refund_of(order_b, 0, 30000)]);
    body["version"] = version;
    let (status, _) = order_action(&ctx, &other, order_b, "return", body.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // B trả lại món: báo cáo của A không có gì.
    let (status, res) = order_action(&ctx, bt, order_b, "return", body).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let (_, losses, _) = assert_reports_match(&ctx, &b, shop_b).await;
    assert_eq!(losses["returnedLines"].as_array().unwrap().len(), 1);
    let (summary, losses, _) = assert_reports_match(&ctx, &a, shop_a).await;
    assert_eq!(
        (&summary["revenue"], &losses["returnedLines"]),
        (&json!(60000), &json!([]))
    );

    // Món huỷ lúc phục vụ vẫn ở "món huỷ", không lẫn với món trả lại.
    let order = counter_order(&ctx, bt, shop_b, vec![dish(menu_b, &menu_b.m, None, 2)]).await;
    let order = ok_action(&ctx, bt, &order, "send", json!({})).await;
    let path = format!("lines/{}/void", order["lines"][0]["id"].as_str().unwrap());
    ok_action(&ctx, bt, &order, &path, json!({ "reason": "Đổ", "quantity": 1 })).await;
    let (_, losses, _) = assert_reports_match(&ctx, &b, shop_b).await;
    assert_eq!(losses["voidedLines"].as_array().unwrap().len(), 1);
    assert_eq!(losses["returnedLines"].as_array().unwrap().len(), 1);
}

/// Báo cáo Thất thoát tìm được người giảm giá sau khi món / đơn đã giảm bị gộp, tách, trả riêng.
#[tokio::test]
async fn discount_user_survives_merge_and_split() {
    let Some(ctx) = setup().await else { return };
    let a = new_tenant(&ctx).await;
    let shop = first_shop(&ctx, &a).await;
    let menu = seed_order_menu(&ctx, &a).await;
    let owner = a.owner_token.as_str();
    let m1 = user_token(&ctx, &a, "ql1", "Manager", vec![&shop]).await;
    let m2 = user_token(&ctx, &a, "ql2", "Manager", vec![&shop]).await;
    let (id1, id2) = (me_id(&ctx, &m1).await, me_id(&ctx, &m2).await);
    let lines = |n: i64| vec![dish(&menu, &menu.m, None, n), dish(&menu, &menu.l, None, 1)];
    let open = |n: i64| counter_order(&ctx, owner, &shop, lines(n));
    let merge = |from: &Value| json!({ "fromOrderId": from["id"], "fromVersion": from["version"] });

    // 1. ql1 giảm món ở đơn X, X gộp vào Y; ql2 giảm món khác của Y sau đó.
    let (x, y) = (open(1).await, open(1).await);
    let x = discounted(&ctx, &m1, &x, Some(&x["lines"][0]), "amount", 1000).await;
    let y_line = y["lines"][0].clone();
    let y = ok_action(&ctx, owner, &y, "merge", merge(&x)).await;
    let own = find(&y["lines"], "id", y_line["id"].as_str().unwrap()).clone();
    let y = discounted(&ctx, &m2, &y, Some(&own), "amount", 2000).await;
    pay_transfer(&ctx, owner, &y).await;

    // 2. ql1 giảm dòng 3 suất rồi tách 1 suất trả riêng (dòng mới); ql2 giảm lại phần còn ở đơn gốc với lý do khác.
    let z = open(3).await;
    let z = discounted(&ctx, &m1, &z, Some(&z["lines"][0]), "amount", 3000).await;
    let split = json!({ "lines": picks(&[(&z["lines"][0], 1)]), "expectedTotal": 29000,
                        "payments": [{ "method": "transfer", "amount": 29000 }] });
    let part = ok_action(&ctx, owner, &z, "split-pay", split).await;
    let z = get_order(&ctx, owner, &z).await;
    let body = json!({ "lineId": z["lines"][0]["id"], "kind": "amount", "value": 4000, "reason": "Lý do khác" });
    let z = ok_action(&ctx, &m2, &z, "discount", body).await;
    pay_transfer(&ctx, owner, &z).await;

    // 3. ql1 giảm cả đơn, trả riêng một phần, rồi ql2 đặt lại giảm giá đơn gốc.
    let w = open(2).await;
    let w = discounted(&ctx, &m1, &w, None, "percent", 10).await;
    let split = json!({ "lines": picks(&[(&w["lines"][0], 1)]), "expectedTotal": 27000,
                        "payments": [{ "method": "transfer", "amount": 27000 }] });
    let w_part = ok_action(&ctx, owner, &w, "split-pay", split).await;
    let w = get_order(&ctx, owner, &w).await;
    let w = discounted(&ctx, &m2, &w, None, "percent", 20).await;
    pay_transfer(&ctx, owner, &w).await;

    // 4. Hai người giảm cùng kiểu, cùng lý do, trước và sau khi tách: không đoán, để trống phần tách ra.
    let u = open(3).await;
    let u = discounted(&ctx, &m1, &u, Some(&u["lines"][0]), "amount", 3000).await;
    let split = json!({ "lines": picks(&[(&u["lines"][0], 1)]), "expectedTotal": 29000,
                        "payments": [{ "method": "transfer", "amount": 29000 }] });
    let u_part = ok_action(&ctx, owner, &u, "split-pay", split).await;
    let u = get_order(&ctx, owner, &u).await;
    let u = discounted(&ctx, &m2, &u, Some(&u["lines"][0]), "amount", 5000).await;
    pay_transfer(&ctx, owner, &u).await;

    let (_, losses, _) = assert_reports_match(&ctx, &a, &shop).await;
    let who = |order: &Value, amount: i64| -> Value {
        let rows = losses["discounts"].as_array().unwrap();
        let row = rows
            .iter()
            .find(|r| r["orderId"] == order["id"] && r["amount"] == amount)
            .unwrap_or_else(|| panic!("thiếu giảm giá {amount}: {rows:?}"));
        assert_eq!(row["userName"].is_null(), row["userId"].is_null());
        row["userId"].clone()
    };
    assert_eq!((who(&y, 1000), who(&y, 2000)), (json!(id1), json!(id2)));
    assert_eq!((who(&part, 1000), who(&z, 4000)), (json!(id1), json!(id2)));
    assert_eq!((who(&w_part, 3000), who(&w, 14000)), (json!(id1), json!(id2)));
    assert_eq!((who(&u_part, 1000), who(&u, 5000)), (Value::Null, json!(id2)));
}
