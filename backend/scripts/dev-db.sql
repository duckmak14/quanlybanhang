-- Tạo DB + role cho máy dev (Postgres cài sẵn trên máy). Chạy một lần bằng tài khoản superuser:
--   psql -U postgres -f backend/scripts/dev-db.sql
-- Role của app KHÔNG được là superuser / BYPASSRLS (RLS sẽ vô hiệu); app kiểm điều này khi khởi động.
-- Mật khẩu dưới đây chỉ dùng cho máy dev.
CREATE ROLE qlbh LOGIN PASSWORD 'qlbh' NOSUPERUSER NOBYPASSRLS NOCREATEDB NOCREATEROLE;
CREATE DATABASE qlbh OWNER qlbh;
-- DB riêng cho `cargo test` (test tích hợp tự migrate, tạo tenant ngẫu nhiên).
CREATE DATABASE qlbh_test OWNER qlbh;
