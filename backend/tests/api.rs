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
