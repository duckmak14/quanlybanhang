//! qlbh-api: backend Quản lý bán hàng, SaaS multi-tenant. Xem `docs/plans/saas.md`.
pub mod audit;
pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod payroll;
pub mod pricing;
pub mod reports;
pub mod routes;
pub mod state;
pub mod stock;
pub mod throttle;
pub mod timesheet;
pub mod validate;
