mod attendance;
mod audit_log;
mod auth;
mod employees;
mod ingredients;
mod kitchen;
mod leave;
mod menu;
mod order_return;
mod order_split;
mod orders;
mod pay_inputs;
mod payments;
mod payroll;
mod payroll_lock;
mod platform;
mod recipes;
mod reports;
mod reports_stock;
pub(crate) mod shops;
mod stations;
mod stock;
mod stock_docs;
mod tables;
mod tenant;
mod timesheets;
mod users;
mod work_shifts;

use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::Uri;
use axum::routing::{delete, get, patch, post, put};
use axum::Router;
use std::path::Path;
use tower::util::{MapRequest, MapRequestLayer};
use tower::Layer;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

pub type App = MapRequest<Router, fn(Request) -> Request>;

fn api() -> Router<AppState> {
    Router::new()
        // Người dùng cửa hàng.
        .route("/auth/login", post(auth::login))
        .route("/auth/me", get(auth::me))
        .route("/me/password", post(auth::change_password))
        .route("/users", get(users::list).post(users::create))
        .route("/users/{id}", patch(users::update))
        .route("/users/{id}/reset-password", post(users::reset_password))
        .route("/shops", get(shops::list).post(shops::create))
        .route("/shops/{id}", patch(shops::update))
        .route("/tenant", patch(tenant::update_settings))
        .route("/stations", get(stations::list).post(stations::create))
        .route("/stations/{id}", put(stations::update))
        // Thực đơn (Chủ quán) và thực đơn / bàn theo quán.
        .route("/menu", get(menu::get_menu))
        .route("/menu/categories", post(menu::create_category))
        .route("/menu/categories/{id}", put(menu::update_category))
        .route("/menu/items", post(menu::create_item))
        .route("/menu/items/{id}", put(menu::update_item))
        .route("/menu/option-groups", post(menu::create_option_group))
        .route("/menu/option-groups/{id}", put(menu::update_option_group))
        .route("/menu/reorder", post(menu::reorder))
        .route("/shops/{id}/menu", get(menu::get_shop_menu))
        .route("/shops/{id}/items", get(menu::list_shop_items))
        .route("/shops/{id}/items/{item_id}", patch(menu::update_shop_item))
        .route("/shops/{id}/tables", get(tables::list).post(tables::create_table))
        .route("/shops/{id}/tables/reorder", post(tables::reorder))
        .route("/shops/{id}/tables/{table_id}", put(tables::update_table))
        .route("/shops/{id}/areas", post(tables::create_area))
        .route("/shops/{id}/areas/{area_id}", put(tables::update_area))
        // Đơn hàng (gọi món).
        .route("/shops/{id}/orders", get(orders::list).post(orders::create))
        .route("/orders/{id}", get(orders::get_order))
        .route("/orders/{id}/lines", post(orders::add_lines))
        .route(
            "/orders/{id}/lines/{line_id}",
            patch(orders::update_line).delete(orders::delete_line),
        )
        .route("/orders/{id}/lines/{line_id}/void", post(orders::void_line))
        .route("/orders/{id}/send", post(orders::send))
        .route("/orders/{id}/discount", post(orders::discount))
        .route("/orders/{id}/move", post(orders::move_table))
        .route("/orders/{id}/cancel", post(orders::cancel))
        // Gộp bàn, tách / chuyển món, trả riêng một phần.
        .route("/orders/{id}/merge", post(order_split::merge))
        .route("/orders/{id}/split", post(order_split::split))
        .route("/orders/{id}/split-preview", post(order_split::split_preview))
        .route("/orders/{id}/split-pay", post(order_split::split_pay))
        .route("/orders/{id}/return", post(order_return::return_lines))
        // Thanh toán, ca thu ngân, in, lịch sử hoá đơn.
        .route("/shops/{id}/orders/history", get(payments::history))
        .route("/shops/{id}/shift", get(payments::current_shift))
        .route("/shops/{id}/shift/open", post(payments::open_shift))
        .route("/shops/{id}/shift/close", post(payments::close_shift))
        .route("/shops/{id}/shifts", get(payments::list_shifts))
        .route("/orders/{id}/pay", post(payments::pay))
        .route("/orders/{id}/void", post(payments::void_order))
        .route("/orders/{id}/prints", post(payments::print_receipt))
        // Màn Bếp / Bar.
        .route("/shops/{id}/kitchen", get(kitchen::list))
        .route("/orders/{id}/done", post(kitchen::set_order_done))
        .route("/orders/{id}/lines/{line_id}/done", post(kitchen::set_line_done))
        .route("/orders/{id}/customer", post(orders::update_customer))
        // Kho: nguyên liệu, nhà cung cấp, công thức, mức tồn tối thiểu.
        .route(
            "/ingredients",
            get(ingredients::list_ingredients).post(ingredients::create_ingredient),
        )
        .route("/ingredients/{id}", patch(ingredients::update_ingredient))
        .route(
            "/suppliers",
            get(ingredients::list_suppliers).post(ingredients::create_supplier),
        )
        .route("/suppliers/{id}", patch(ingredients::update_supplier))
        .route("/recipes", get(recipes::list))
        .route("/variants/{id}/recipe", put(recipes::put_variant_recipe))
        .route("/options/{id}/recipe", put(recipes::put_option_recipe))
        .route("/shops/{id}/stock/{ingredient_id}", patch(stock::set_min))
        // Kho: tồn, thẻ kho, phiếu kho.
        .route("/shops/{id}/stock", get(stock::list))
        .route("/shops/{id}/stock/{ingredient_id}/movements", get(stock::movements))
        .route("/shops/{id}/stock-docs", get(stock_docs::list).post(stock_docs::create))
        .route(
            "/stock-docs/{id}",
            get(stock_docs::get_doc)
                .patch(stock_docs::update)
                .delete(stock_docs::delete),
        )
        .route("/stock-docs/{id}/complete", post(stock_docs::complete))
        .route("/stock-docs/{id}/cancel", post(stock_docs::cancel))
        // Nhân sự: hồ sơ, phép năm, ca mẫu, lịch làm (docs/plans/hr.md).
        .route("/employees", get(employees::list))
        .route("/employees/{id}", get(employees::get_one).patch(employees::update))
        .route(
            "/employees/{id}/leave-allowance/{year}",
            put(employees::put_leave_allowance),
        )
        .route("/me/profile", patch(employees::update_me))
        .route(
            "/shops/{id}/shift-templates",
            get(work_shifts::list_templates).post(work_shifts::create_template),
        )
        .route("/shift-templates/{id}", patch(work_shifts::update_template))
        .route(
            "/shops/{id}/work-shifts",
            get(work_shifts::list_shifts).post(work_shifts::create_shift),
        )
        .route("/shops/{id}/work-shifts/copy-week", post(work_shifts::copy_week))
        .route(
            "/work-shifts/{id}",
            patch(work_shifts::update_shift).delete(work_shifts::delete_shift),
        )
        // Nhân sự: chấm công, quản lý công, đơn nghỉ, bảng công (T2).
        .route("/attendance/me", get(attendance::me))
        .route("/attendance/check-in", post(attendance::check_in))
        .route("/attendance/check-out", post(attendance::check_out))
        .route(
            "/shops/{id}/attendances",
            get(attendance::list).post(attendance::create),
        )
        .route("/attendances/{id}", patch(attendance::update))
        .route("/attendances/{id}/void", post(attendance::void))
        .route("/leave-requests", get(leave::list).post(leave::create))
        .route("/leave-requests/{id}/approve", post(leave::approve))
        .route("/leave-requests/{id}/reject", post(leave::reject))
        .route("/leave-requests/{id}/withdraw", post(leave::withdraw))
        .route("/leave-requests/{id}/cancel", post(leave::cancel))
        .route("/shops/{id}/timesheet", get(timesheets::shop))
        .route("/me/timesheet", get(timesheets::me))
        // Lương: dữ liệu đầu vào (docs/plans/payroll.md, T1), chỉ Chủ quán.
        .route(
            "/employees/{id}/pay-rates",
            get(pay_inputs::list_rates).post(pay_inputs::create_rate),
        )
        .route("/pay-rates", get(pay_inputs::list_current_rates))
        .route("/pay-rates/{id}", delete(pay_inputs::delete_rate))
        .route(
            "/allowance-types",
            get(pay_inputs::list_types).post(pay_inputs::create_type),
        )
        .route("/allowance-types/{id}", patch(pay_inputs::update_type))
        .route(
            "/employees/{id}/allowances",
            get(pay_inputs::list_allowances).post(pay_inputs::create_allowance),
        )
        .route("/employee-allowances/{id}", delete(pay_inputs::delete_allowance))
        .route(
            "/pay-adjustments",
            get(pay_inputs::list_adjustments).post(pay_inputs::create_adjustment),
        )
        .route("/pay-adjustments/{id}/void", post(pay_inputs::void_adjustment))
        .route(
            "/salary-advances",
            get(pay_inputs::list_advances).post(pay_inputs::create_advance),
        )
        .route("/salary-advances/{id}/void", post(pay_inputs::void_advance))
        // Lương: bảng lương tháng (Chủ quán), phiếu lương của tôi (mọi vai trò) (T2).
        .route("/payroll/{month}", get(payroll::get))
        .route("/payroll/{month}/issues", get(payroll::issues))
        .route("/payroll/{month}/lock", post(payroll::lock))
        .route("/payroll/{month}/reopen", post(payroll::reopen))
        .route(
            "/payroll/{month}/payslips/{user_id}/paid",
            post(payroll::mark_paid).delete(payroll::unmark_paid),
        )
        .route("/me/payslips", get(payroll::my_payslips))
        .route("/me/payslips/{month}", get(payroll::my_payslip))
        .route("/me/salary-advances", get(payroll::my_advances))
        // Báo cáo bán hàng (docs/plans/reports.md, T1).
        .route("/reports/summary", get(reports::summary))
        .route("/reports/timeline", get(reports::timeline))
        .route("/reports/channels", get(reports::channels))
        .route("/reports/payments", get(reports::payments))
        .route("/reports/items", get(reports::items))
        .route("/reports/losses", get(reports::losses))
        .route("/audit-log", get(audit_log::list))
        // Báo cáo kho + food cost (docs/plans/reports.md, T2).
        .route("/reports/food-cost", get(reports_stock::food_cost))
        .route("/reports/stock", get(reports_stock::stock))
        // Nền tảng.
        .route("/platform/auth/login", post(platform::login))
        .route("/platform/auth/me", get(platform::me))
        .route("/platform/me/password", post(platform::change_password))
        .route(
            "/platform/tenants",
            get(platform::list_tenants).post(platform::create_tenant),
        )
        .route("/platform/tenants/{id}", patch(platform::update_tenant))
        .route("/platform/tenants/{id}/users", get(platform::list_tenant_users))
        .route(
            "/platform/tenants/{id}/users/{user_id}/reset-password",
            post(platform::reset_tenant_user_password),
        )
        .fallback(|| async { AppError::NotFound("Không tìm thấy API.".to_owned()) })
}

/// Toàn bộ HTTP: `/api/*`, `/healthz`, và (nếu có `static_root`) frontend đã build tĩnh.
pub fn app(state: AppState, static_root: Option<&Path>) -> App {
    let mut router = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .nest("/api", api());
    if let Some(root) = static_root {
        // Next export với trailingSlash: mỗi trang là `<đường dẫn>/index.html`; ServeDir tự chuyển `/x` → `/x/`.
        let not_found = ServeFile::new(root.join("404.html"));
        router = router.fallback_service(ServeDir::new(root).not_found_service(not_found));
    }
    let router = router
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .layer(CatchPanicLayer::new())
        .with_state(state);
    MapRequestLayer::new(trim_api_trailing_slash as fn(Request) -> Request).layer(router)
}

/// Frontend bật `trailingSlash`: bỏ dấu `/` cuối của đường dẫn `/api/...` trước khi định tuyến. Không đụng đường dẫn
/// trang tĩnh (ServeDir cần dấu `/` cuối để trả `index.html` của thư mục).
fn trim_api_trailing_slash(mut req: Request) -> Request {
    if let Some(uri) = trimmed_api_uri(req.uri()) {
        *req.uri_mut() = uri;
    }
    req
}

fn trimmed_api_uri(uri: &Uri) -> Option<Uri> {
    let path = uri.path();
    if !path.starts_with("/api/") || !path.ends_with('/') {
        return None;
    }
    let trimmed = path.trim_end_matches('/');
    let path_and_query = match uri.query() {
        Some(q) => format!("{trimmed}?{q}"),
        None => trimmed.to_owned(),
    };
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = Some(path_and_query.parse().ok()?);
    Uri::from_parts(parts).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_only_api_paths() {
        let t = |s: &str| trimmed_api_uri(&s.parse().unwrap()).map(|u| u.to_string());
        assert_eq!(t("/api/users/"), Some("/api/users".to_owned()));
        assert_eq!(t("/api/audit-log/?page=2"), Some("/api/audit-log?page=2".to_owned()));
        assert_eq!(t("/api/users"), None);
        assert_eq!(t("/auth/login/"), None);
        assert_eq!(t("/"), None);
    }
}
