# CLAUDE.md — frontend (Next.js 16)

Nạp khi Claude làm việc trong `frontend/`. Luật của Next.js do `next dev` tự sinh, nhập từ file dưới đây (không xoá `AGENTS.md`):

@AGENTS.md

## Cấu trúc
| Thư mục | Vai trò |
|---|---|
| `src/app/` | Route: `/auth/login`, `/dashboard`, `/dashboard/{users,shops,audit,menu,shop-menu,tables,pos,shift,orders,reports}`, `/dashboard/inventory/{ingredients,recipes,suppliers,stock,stock-docs}`, `/dashboard/hr/{employees,schedule,attendance,leave,timesheet}`, `/dashboard/payroll/{monthly,rates,advances}`, `/dashboard/my-payslips`, `/platform/login`, `/platform` |
| `src/sections/<màn>/view/` | Màn hình: `overview`, `user`, `shop`, `menu` (thực đơn, món theo quán), `tables`, `pos` (bán hàng), `checkout` (thanh toán, VietQR, in), `shift` (ca thu ngân), `invoice` (hoá đơn, trả lại món), `inventory` (kho: nguyên liệu, công thức, NCC, tồn kho + thẻ kho, phiếu kho), `hr` (nhân sự: hồ sơ, lịch làm, ca mẫu, chấm công, đơn nghỉ, bảng công), `payroll` (lương, chỉ Chủ quán: bảng lương tháng, mức lương & phụ cấp, ứng lương; phiếu lương của tôi cho mọi vai trò), `reports` (báo cáo: lọc trên URL, tab, CSV), `audit`, `platform`, `auth`, `error` |
| `src/api/tenant.ts`, `src/api/platform.ts` | Hook SWR / hàm gọi API của người dùng cửa hàng và của trang nền tảng |
| `src/types/api.ts` | Kiểu DTO, khớp JSON backend (camelCase), nhãn vai trò / trạng thái |
| `src/utils/axios.ts` | Hai axios instance (cửa hàng, nền tảng) + danh sách `endpoints` |
| `src/auth/context/jwt`, `src/auth/context/platform` | Phiên cửa hàng (`accessToken`) và phiên nền tảng (`platformToken`), tách biệt |
| `src/routes/paths.ts`, `src/layouts/dashboard/config-navigation.tsx` | Đường dẫn và menu |
| `src/components`, `theme`, `assets`, `layouts/common` | Khung template `core-fe`: dùng lại, chỉ sửa khi thật cần |

## Lệnh
```bash
pnpm install                # máy chưa có pnpm: corepack pnpm ...
pnpm dev                    # :3000, /api chuyển sang BACKEND_URL (mặc định :5000); NEXT_PUBLIC_AUTH_SKIP=true nếu chưa có backend
pnpm lint
pnpm test                   # vitest
pnpm exec tsc --noEmit
pnpm build                  # xuất tĩnh ra out/ (backend phục vụ qua Static:Root)
```

## Quy ước
- Next.js 16 khác dữ liệu huấn luyện: trước khi dùng API của Next, đọc tài liệu trong `node_modules/next/dist/docs/`.
- **Bản build là trang tĩnh** (`output: 'export'`): không server component động, không `redirect()` phía server,
  không route handler, không rewrites / headers / proxy, không dynamic route thiếu `generateStaticParams`.
  `next.config.mjs` chỉ bật rewrites `/api` khi `next dev`.
- Gọi API qua hook trong `src/api/*.ts` và `endpoints`, không gọi `axios` thẳng trong component.
  Trang nền tảng dùng `platformAxios` (token riêng), không dùng instance của cửa hàng.
- Màn mới: `app/dashboard/<x>/page.tsx` + `sections/<x>/view/` + `routes/paths.ts` + `config-navigation.tsx`.
- Ẩn menu theo vai trò chỉ là giao diện; quyền thật do backend chặn.
- Giữ `trailingSlash: true` trong `next.config.mjs`.

## Kiểm theo loại thay đổi
| Loại | Bằng chứng tối thiểu |
|---|---|
| Mọi thay đổi | `pnpm lint`, `pnpm exec tsc --noEmit`, `pnpm test`, `pnpm build` |
| Giao diện | Mở trang ở khổ 1280 và 390 px; không lỗi console mới |
| Gọi API mới | Chạy với backend thật hoặc ghi rõ "chưa thử với backend thật" |
