# Quản lý bán hàng — Frontend

Next.js 16 + MUI, dựng từ khung `core-fe` (qua dự án Alert-Aggregation). Bản build là trang tĩnh, backend Rust phục vụ.
Quy ước và lệnh: [`CLAUDE.md`](CLAUDE.md).

```bash
corepack pnpm install
cp .env.example .env.local
corepack pnpm dev            # http://localhost:3000 (cửa hàng), /platform (nền tảng)
```

Chưa có backend: đặt `NEXT_PUBLIC_AUTH_SKIP=true` trong `.env.local` để bỏ qua đăng nhập.
