# Plan: Giai đoạn 3a — Nguyên liệu + kho

Trạng thái: **đã xong** (T1–T4, gộp vào `main`), duyệt với mặc định Q1–Q30. Nhánh `feat/inventory` (tách từ `main` @ `4406fa1`). Thuộc lộ trình [`fnb.md`](fnb.md).
Mức **Lớn**: migration mới, bảng tenant mới, móc vào thanh toán. Nguyên tắc chung: kho chỉ ghi thêm, không xoá
chứng từ đã hoàn tất, số lượng nguyên theo đơn vị gốc, tiền nguyên (đồng), cho phép tồn âm kèm cảnh báo.

## 1. Quyết định (Q1–Q26 đã chốt theo mặc định)
| # | Quyết định |
|---|---|
| Q1 | Chia 3a (mục 2–6 file này) / 3b: bán thành phẩm, công nợ NCC, đơn đặt hàng, chuyển 2 bước, nhập Excel |
| Q2 | Mỗi quán một kho; không có kho tổng; chuyển giữa quán bằng phiếu chuyển |
| Q3 | Mỗi nguyên liệu một đơn vị gốc + đơn vị nhập có hệ số nguyên ("bao = 25.000 g") |
| Q4 | Giá vốn bình quân gia quyền theo (quán, nguyên liệu): lưu tổng số lượng + tổng giá trị |
| Q5 | Trừ kho khi **thanh toán**; huỷ đơn đã trả → đảo lại; món huỷ trước thanh toán không trừ |
| Q6 | Công thức theo size; tuỳ chọn có công thức cộng thêm (dùng chung mọi size) |
| Q7 | Món chưa có công thức vẫn bán, không trừ; màn công thức gắn cờ "chưa có công thức" |
| Q8 | Phiếu: nháp → hoàn tất (khoá); huỷ phiếu hoàn tất = dòng đảo ngược + lý do + nhật ký |
| Q9 | Kiểm kho một phần được; số máy lấy lúc hoàn tất; chênh lệch tính theo giá vốn hiện tại |
| Q10 | Chuyển quán một bước, theo giá vốn bình quân quán gửi |
| Q11 | Nhà cung cấp: tên, SĐT, ghi chú; phiếu nhập chọn NCC không bắt buộc |
| Q12 | Mức tồn tối thiểu theo quán; dưới mức thì tô đỏ (chưa gửi thông báo) |
| Q13 | Chủ quán: danh mục, công thức, NCC. Quản lý (quán được gán): tạo / hoàn tất mọi phiếu, đặt mức tối thiểu. Nhân viên: xem tồn, tạo phiếu **nháp** kiểm / huỷ |
| Q14 | Giá vốn, giá trị tồn chỉ Chủ quán + Quản lý thấy |
| Q15 | Đơn vị gốc cố định: `g`, `ml`, `pcs` (cái); hiển thị tự đổi kg / l |
| Q16 | Nguyên liệu, công thức, NCC dùng chung cửa hàng; tồn, giá vốn, mức tối thiểu theo quán |
| Q17 | Tồn ≤ 0 vẫn trừ theo giá vốn gần nhất (chưa nhập bao giờ → 0); nhập làm tồn dương lại → giá vốn = giá lô nhập |
| Q18 | Mỗi lần trừ lưu số lượng + giá trị, gắn đơn và dòng món |
| Q19 | Huỷ đơn đã trả → cộng lại đúng số lượng + giá trị đã ghi |
| Q20 | Phiếu nhập: số lượng theo đơn vị nhập + thành tiền dòng; không có phí / chiết khấu cả phiếu |
| Q21 | Phiếu tính vào kho lúc hoàn tất, không lùi ngày; số / ngày hoá đơn NCC là trường thông tin |
| Q22 | Lý do huỷ / hao hụt theo dòng: `spoiled`, `expired`, `spilled`, `remade`, `other` (`other` bắt buộc ghi chú) |
| Q23 | Không ngừng dùng nguyên liệu khi còn trong công thức; ngừng dùng thì ẩn khỏi phiếu mới |
| Q24 | Không lưu phiên bản công thức; sửa công thức ghi `audit_log` (cũ → mới) |
| Q25 | Mục menu "Kho": Nguyên liệu, Công thức, Tồn kho (+ thẻ kho), Phiếu kho, Nhà cung cấp |
| Q26 | Trừ kho cùng transaction với thanh toán; lỗi thì thanh toán không thành công |

## 2. Dữ liệu (migration `20261222000000_inventory.sql`, chỉ T1 tạo)
Mọi bảng: `tenant_id NOT NULL`, `ENABLE` + `FORCE ROW LEVEL SECURITY`, policy `tenant_isolation`, `UNIQUE (tenant_id, id)`,
khoá ngoại theo cặp `(tenant_id, …)`, `created_at` / `updated_at` khi có sửa.

| Bảng | Cột chính | Ràng buộc |
|---|---|---|
| `ingredients` | `name`, `base_unit` (`g`/`ml`/`pcs`), `active`, `sort_order` | tên duy nhất (`lower`) trong cửa hàng; `base_unit` không đổi sau khi đã có biến động kho |
| `ingredient_units` | `ingredient_id`, `name` ("bao"), `factor` INT > 1 | tên duy nhất trong nguyên liệu |
| `suppliers` | `name`, `phone`, `note`, `active` | tên duy nhất |
| `recipe_lines` | `variant_id` **hoặc** `option_id`, `ingredient_id`, `quantity` BIGINT > 0 (đơn vị gốc) | đúng một trong hai đích; duy nhất (đích, nguyên liệu) |
| `shop_stock` | `shop_id`, `ingredient_id`, `quantity` BIGINT (âm được), `value` BIGINT, `last_cost_per_k` BIGINT (đồng / 1.000 đơn vị gốc, cho Q17), `min_quantity` BIGINT NULL | khoá chính `(tenant_id, shop_id, ingredient_id)` |
| `stock_doc_counters` | `shop_id`, `kind`, `business_date`, `last_no` | như `order_counters` |
| `stock_docs` | `shop_id`, `kind` (`receipt`/`waste`/`count`/`transfer`), `code`, `status` (`draft`/`done`/`cancelled`), `to_shop_id` (chuyển), `supplier_id`, `supplier_invoice_no`, `supplier_invoice_date`, `note`, `created_by`, `completed_by/at`, `cancelled_by/at`, `cancel_reason` | mã duy nhất trong cửa hàng; `to_shop_id ≠ shop_id` |
| `stock_doc_lines` | `doc_id`, `ingredient_id`, `unit_name`, `unit_factor`, `input_quantity`, `quantity` (gốc), `amount` (nhập), `counted` / `expected` (kiểm, `expected` điền lúc hoàn tất), `reason` + `note` (huỷ), `value` (giá trị đã ghi lúc hoàn tất) | duy nhất (phiếu, nguyên liệu) |
| `stock_movements` | `shop_id`, `ingredient_id`, `kind` (`receipt`, `sale`, `sale_reversal`, `waste`, `count`, `transfer_out`, `transfer_in`, `doc_reversal`), `quantity_delta`, `value_delta`, `doc_id`, `order_id`, `order_line_id`, `created_by`, `created_at` | **chỉ INSERT** (không UPDATE / DELETE); `shop_stock` cập nhật cùng transaction |

- Mã phiếu: `NK|HH|KK|CK-<mã quán>-yyyymmdd-001` (nhập / huỷ / kiểm / chuyển), cấp lúc tạo nháp, theo ngày kinh doanh.
- Phiếu nháp **xoá được** (chưa đụng kho); phiếu đã hoàn tất chỉ huỷ được (đảo ngược).

## 3. Tính giá vốn (`src/stock.rs`, hàm thuần, unit test)
- Nhập `q` với thành tiền `a`: tồn > 0 → `value += a`; tồn ≤ 0 → `value = a × (tồn mới / q)` làm tròn (Q17: giá = giá lô).
  `last_cost_per_k = value × 1000 / quantity` khi tồn > 0.
- Xuất `q` (bán, huỷ, chuyển đi, kiểm thiếu): tồn ≥ q → giá trị ra = `round(value × q / tồn)`, ra hết thì lấy trọn
  `value` (không để dư lẻ); tồn < q → phần có tồn tính như trên, phần âm tính theo `last_cost_per_k`.
- Kiểm thừa: cộng theo `last_cost_per_k`. Chuyển đến: cộng đúng giá trị quán gửi đã trừ.
- Đảo ngược (huỷ đơn / huỷ phiếu): ghi dòng ngược dấu đúng `quantity_delta` + `value_delta` đã ghi (Q19).
- Khoá dòng `shop_stock` theo thứ tự `ingredient_id` (`INSERT … ON CONFLICT DO NOTHING` rồi `SELECT … FOR UPDATE`)
  để hai thanh toán song song không deadlock.

## 4. Trừ kho khi thanh toán (móc vào `routes/payments.rs`)
- `pay`: với mỗi dòng món không `void`: công thức size × số lượng + Σ công thức tuỳ chọn × số lượng → gom theo nguyên liệu
  → một `stock_movements` `sale` cho mỗi (dòng món, nguyên liệu). Cùng transaction (Q26).
- `void_order`: đảo mọi movement `sale` của đơn bằng `sale_reversal`.
- Đơn đã thanh toán **trước** khi có Giai đoạn 3 không bị trừ / đảo lùi.

## 5. API
| Method | Đường dẫn | Quyền |
|---|---|---|
| GET / POST | `/api/ingredients` (kèm `units`) | xem: mọi người; sửa: Owner |
| PATCH | `/api/ingredients/{id}` (sửa cả danh sách `units`) | Owner |
| GET / POST, PATCH | `/api/suppliers`, `/api/suppliers/{id}` | xem: Manager+; sửa: Owner |
| GET | `/api/recipes` (món → size / tuỳ chọn → dòng công thức, cờ `hasRecipe`) | Manager+ |
| PUT | `/api/variants/{id}/recipe`, `/api/options/{id}/recipe` (thay cả danh sách) | Owner |
| GET | `/api/shops/{id}/stock` (tồn, mức tối thiểu, `belowMin`; `value` / `avgCost` chỉ Manager+) | Work |
| PATCH | `/api/shops/{id}/stock/{ingredientId}` `{minQuantity}` | Manage |
| GET | `/api/shops/{id}/stock/{ingredientId}/movements` (thẻ kho, phân trang) | Work (giá trị chỉ Manager+) |
| GET / POST | `/api/shops/{id}/stock-docs` (lọc `kind`, `status`) | xem: Work; tạo: Manage, Staff chỉ `count` / `waste` |
| GET / PATCH / DELETE | `/api/stock-docs/{id}` (sửa / xoá khi `draft`) | người tạo hoặc Manage |
| POST | `/api/stock-docs/{id}/complete` | Manage (chuyển: Manage ở quán gửi) |
| POST | `/api/stock-docs/{id}/cancel` `{reason}` | Manage |

Nhật ký: `ingredient.*`, `supplier.*`, `recipe.update` (cũ → mới), `stock_doc.complete`, `stock_doc.cancel`, `stock.min`.

## 6. Màn hình (mục menu "Kho", dùng được trên máy tính bảng)
Nguyên liệu · Nhà cung cấp · Công thức (theo món → size, tuỳ chọn; cờ "chưa có") · Tồn kho (chọn quán, tô đỏ dưới mức,
bấm → thẻ kho) · Phiếu kho (danh sách + màn sửa phiếu theo loại; kiểm kho nhập số đếm, hoàn tất thấy chênh lệch).

## 7. Kiểm
- Unit test `stock.rs`: nhập / xuất / ra hết / tồn âm / nhập lại sau âm / kiểm thừa thiếu / đảo ngược.
- Test tích hợp: cách ly tenant cho từng bảng mới; quyền (Staff chỉ nháp kiểm / huỷ, Quản lý chỉ quán được gán);
  thanh toán trừ đúng theo công thức size + tuỳ chọn; huỷ đơn cộng lại đúng; huỷ phiếu đảo đúng; chuyển quán;
  hai thanh toán song song cùng nguyên liệu không lệch tồn; `stock_movements` không UPDATE / DELETE được.
- Migration chạy trên DB trống **và** DB đang có dữ liệu Giai đoạn 2.
- Đủ bộ kiểm CLAUDE.md mục 6.

## 8. Việc con (mỗi việc một phiên, worktree riêng)
| # | Việc | Phụ thuộc |
|---|---|---|
| T1 | Backend nền: migration (toàn bộ bảng mục 2), API nguyên liệu, NCC, công thức, mức tối thiểu; test cách ly | — |
| T2 | Backend kho: `stock.rs`, phiếu kho 4 loại + hoàn tất / huỷ, tồn, thẻ kho, trừ / đảo khi thanh toán / huỷ đơn | T1 |
| T3 | Frontend danh mục: màn Nguyên liệu, Nhà cung cấp, Công thức | T1 |
| T4 | Frontend kho: màn Tồn kho + thẻ kho, Phiếu kho | T2 |

T1 trước; xong thì T2 và T3 song song; cuối là T4. Chỉ T1 tạo migration (tránh lệch DB test dùng chung).

## 9. Câu hỏi còn lại (mặc định ở ➡️)
27. **Mã phiếu** `NK-Q1-20261222-001` (mục 2)? ➡️ **Đồng ý**.
28. **Xoá phiếu nháp** (chưa đụng kho) được xoá hẳn? ➡️ **Có**, có ghi nhật ký.
29. **Chuyển quán**: Quản lý chỉ cần được gán ở quán **gửi**? ➡️ **Có** (quán nhận thấy phiếu trong thẻ kho).
30. **Chia việc** T1 → (T2 ∥ T3) → T4 như mục 8? ➡️ **Đồng ý**.

## 10. Chi tiết T1 đã làm (quyết định tự đưa ra, cho T2 / T3 dựa vào)
- **Migration** `20261222000000_inventory.sql`: đủ 9 bảng mục 2, RLS ENABLE + FORCE + `tenant_isolation`, khoá duy nhất
  và khoá ngoại kèm `tenant_id`. Thêm so với bảng mục 2: `stock_docs.business_date` (ngày làm việc của mã phiếu),
  `sort_order` ở `ingredient_units` / `recipe_lines` / `stock_doc_lines`.
- **`stock_movements` chỉ INSERT**: trigger `BEFORE UPDATE OR DELETE` (từng dòng) + `BEFORE TRUNCATE` báo lỗi
  `restrict_violation`. Không dùng REVOKE vì role app là chủ bảng (tự cấp lại được). FK tới `tenants` không CASCADE.
  FK `(tenant_id, shop_id, ingredient_id) → shop_stock`: T2 phải `INSERT … ON CONFLICT DO NOTHING` dòng tồn trước khi ghi.
- Ràng buộc DB T2 cần theo: movement `sale` / `sale_reversal` có `order_id` + `order_line_id`, không `doc_id`; loại khác
  có `doc_id`. `stock_docs`: `to_shop_id` chỉ khi `transfer` và khác `shop_id`; trường NCC chỉ khi `receipt`;
  `draft` không có trường hoàn tất / huỷ, `done` có `completed_*`, `cancelled` có đủ `completed_*` + `cancelled_*` +
  `cancel_reason` (phiếu nháp không "huỷ" mà xoá). Dòng phiếu: `reason = 'other'` bắt buộc `note`; xoá phiếu xoá dòng
  (CASCADE), nhưng phiếu có movement trỏ tới thì FK chặn xoá.
- **Q15**: chặn đổi `baseUnit` khi đã có `stock_movements` **hoặc** `stock_doc_lines` (kể cả phiếu nháp, vì số lượng
  dòng nháp đã theo đơn vị gốc). Công thức không chặn đổi đơn vị (Chủ quán tự sửa lượng).
- **Q23**: chặn ngừng dùng khi nguyên liệu còn trong bất kỳ dòng công thức nào (kể cả size / tuỳ chọn đã ngừng bán).
  PUT công thức từ chối nguyên liệu đã ngừng. Hai thao tác khoá dòng `ingredients` (FOR UPDATE / FOR SHARE) nên không đua.
- **Đơn vị nhập**: PATCH `units` thay cả danh sách (xoá + thêm lại, id mới); nhật ký so theo tên + hệ số. Hệ số 2–10⁹,
  tối đa 20 đơn vị, tên ≤ 30 ký tự, không trùng (không phân biệt hoa thường).
- **Công thức**: lượng 1–10⁹ (đơn vị gốc), tối đa 50 dòng, không trùng nguyên liệu. `GET /api/recipes` trả mọi món /
  nhóm kể cả đã ngừng, mỗi size / tuỳ chọn có `hasRecipe` + `lines` (kèm `ingredientName`, `baseUnit`). Nhật ký
  `recipe.update`, `targetType` = `item_variant` / `option`, nhãn "Món / Size" hoặc "Nhóm / Tuỳ chọn",
  `changes.lines.{from,to}`.
- **Mức tối thiểu**: `PATCH /api/shops/{id}/stock/{ingredientId}` `{minQuantity: number | null}` (0–10¹², `null` bỏ),
  `require_shop(Manage)`; trả `{shopId, ingredientId, minQuantity}`. Nhật ký `stock.min`, `targetType = ingredient`,
  nhãn "Quán / Nguyên liệu", `changes.minQuantity`.
- **Quyền**: thêm `CurrentUser::require_manager()` (Chủ quán / Quản lý, không xét quán) cho GET NCC, GET công thức.
- Route ở `routes/ingredients.rs` (nguyên liệu + NCC), `routes/recipes.rs`, `routes/stock.rs` (T2 thêm xem tồn / thẻ kho
  vào đây). Frontend: kiểu `Ingredient`, `Supplier`, `Recipes`, `RecipeTarget`, `StockMin`, `BaseUnit` (+ nhãn);
  hook `useIngredients`, `useSuppliers(enabled)`, `useRecipes(enabled)`, hàm `create/updateIngredient`,
  `create/updateSupplier`, `saveRecipe(target, id, lines)`, `setStockMin` — chưa có màn hình (T3).
- Migration đã chạy trên `qlbh_test` (có dữ liệu Giai đoạn 2) và trên schema trống mới tạo (role `qlbh` không có
  CREATEDB nên thử bằng `search_path` sang schema riêng, chạy đủ 6 migration từ đầu, rồi xoá schema).

## 11. Chi tiết T2 đã làm (quyết định tự đưa ra, cho T4 dựa vào)
- **Không thêm migration.** Đủ cột từ T1.
- **`src/stock.rs`** (hàm thuần): `Stock::{receive, issue, surplus, count, reverse}` theo mục 3; làm tròn nửa xa số 0
  qua `i128`. Thêm so với mục 3: sau mỗi biến động, tồn > 0 thì `last_cost_per_k = value × 1000 / quantity`
  (kẹp ≥ 0, vì đảo phiếu có thể làm giá trị âm khi tồn dương); nhập mà tồn vẫn ≤ 0 thì `last_cost_per_k` = giá lô.
  **Chuyển đến** dùng cùng luật nhập với thành tiền = giá trị quán gửi đã trừ (quán nhận đang dương: cộng đúng giá trị
  đó; đang âm: theo Q17). `sale_usage` gom lượng theo (dòng món, nguyên liệu).
- **Sổ kho** `routes::stock::Ledger`: `INSERT … ON CONFLICT DO NOTHING` rồi `SELECT … FOR UPDATE` mọi dòng tồn cần
  dùng trong **một** câu, xếp theo `(ingredient_id, shop_id)` (cả phiếu chuyển 2 quán); biến động ghi một lệnh,
  `created_at = clock_timestamp()` theo thứ tự ghi; `shop_stock` lưu ở `save` cùng transaction.
- **Phiếu** (`routes/stock_docs.rs`): `PATCH` thay **toàn bộ** nội dung nháp (đầu phiếu + dòng; trường thiếu = trống),
  không đổi loại. Dòng: nhập `inputQuantity` + `amount` (+ `unitId`), huỷ `inputQuantity` + `reason` (+ `note`, + `unitId`),
  chuyển `inputQuantity` (+ `unitId`), kiểm `counted` theo đơn vị gốc (+ `note`, không có đơn vị nhập). Trường không
  thuộc loại phiếu → 400. Nguyên liệu / NCC đã ngừng → 400 khi tạo / sửa nháp (hoàn tất không kiểm lại). Tối đa 200 dòng.
  Phiếu nháp rỗng được; hoàn tất cần ≥ 1 dòng.
- **Ghi lúc hoàn tất**: `stock_doc_lines.value` = `value_delta` đã ghi vào **quán phiếu** (âm = xuất; chuyển: số âm của
  quán gửi). Kiểm: `expected` = số máy lúc hoàn tất, khớp thì không có biến động (`value = 0`); `quantity` để `null`.
- **Quyền**: xem phiếu — làm ở quán phiếu, hoặc làm ở quán nhận khi phiếu chuyển đã hoàn tất / huỷ (nháp chuyển quán nhận
  không thấy → 404). Danh sách `GET /shops/{id}/stock-docs` gồm cả phiếu chuyển đến (không nháp), lọc `kind`, `status`,
  phân trang `page` / `pageSize` (≤ 200), trả `{items, total}` (không kèm `lines`). Sửa / xoá nháp: người tạo hoặc Quản lý
  ở quán. Nhân viên không thấy `amount`, `value`, `totalAmount`, `totalValue`.
- **API trả**: tạo / sửa / xem / hoàn tất / huỷ trả `StockDocDetail` (kèm `lines`); `DELETE` trả 204. Tồn:
  `GET /shops/{id}/stock` mọi nguyên liệu (kể cả ngừng, xem `active`), `belowMin = minQuantity != null && quantity < min`,
  giá vốn tên **`avgCostPerK`** (đồng / 1.000 đơn vị gốc, = `last_cost_per_k`) thay cho `avgCost` ở mục 5.
  Thẻ kho trả `{items, total}`, mới nhất trước, kèm `balance` (tồn sau biến động), `valueBalance`, `docCode` /
  `orderCode`; mặc định 50, tối đa 200 dòng mỗi trang.
- **Thanh toán**: `deduct_for_order` chạy trong `pay` sau khi ghi khoản tiền, trước khi đổi trạng thái đơn; `void_order`
  gọi `reverse_order` (không có `sale` thì bỏ qua). Tuỳ chọn lấy `optionId` trong JSON `order_lines.options`.
- **Nhật ký**: `stock_doc.complete` (`kind`, `code`, `lines`, `totalValue`, `toShopId`), `stock_doc.cancel` (`reason`,
  `status`), `stock_doc.delete` (`kind`, `code`, `lines`); `targetType = stock_doc`, nhãn "Mã phiếu · Quán".
- Frontend (chưa có màn hình): kiểu `StockRow`, `StockMovement(+Kind, nhãn)`, `StockDoc`, `StockDocDetail`,
  `StockDocLine`, `StockDocKind` / `StockDocStatus` / `WasteReason` (+ nhãn); `endpoints.stock.{list, movements}`,
  `endpoints.stockDocs`; hook `useShopStock`, `useStockMovements`, `useStockDocs`, `useStockDoc`, hàm
  `create/update/delete/complete/cancelStockDoc`.
- `routes::audit_log::Page` đổi trường sang `pub` để dùng lại cho thẻ kho / danh sách phiếu.

## 12. Chi tiết T3 đã làm (frontend danh mục)
- **Màn**: `/dashboard/inventory/{ingredients,recipes,suppliers}` (`sections/inventory/`), nhóm menu mới **"Kho"** đặt
  giữa "Bán hàng" và "Quản lý". Nhân viên chỉ thấy Nguyên liệu; Công thức, Nhà cung cấp hiện cho Quản lý trở lên.
  Chưa thêm mục Tồn kho / Phiếu kho (T4 thêm vào cùng nhóm, có comment chỗ chèn) — không để link chết.
- **Quyền giao diện** (Q13 / Q14): nút Thêm / Sửa nguyên liệu, NCC, công thức chỉ Chủ quán; nút "Mức tồn tối thiểu" cho
  Chủ quán + Quản lý (chọn quán trong danh sách quán được làm việc `me.shops`, nhớ quán cuối như các màn theo quán).
  Quản lý / Nhân viên vẫn thấy dòng chữ "chỉ Chủ quán sửa".
- **Mức tối thiểu**: API xem tồn (`GET /api/shops/{id}/stock`) thuộc T2 nên T3 **chưa đọc được mức hiện tại**: hộp thoại
  chỉ đặt mức mới hoặc "Bỏ mức". T4 nên hiện mức hiện tại ở màn Tồn kho và có thể dùng lại `StockMinDialog`
  (`sections/inventory/components.tsx`) kèm giá trị ban đầu.
- **Nhập số lượng**: luôn số nguyên theo đơn vị gốc (g / ml / cái), dưới ô hiện "= 1,5 kg" khi ≥ 1.000; hiển thị tự đổi
  kg / l từ 1.000 (`formatQuantity`, tối đa 3 chữ số thập phân, định dạng vi-VN). Hệ số đơn vị nhập cũng nhập theo đơn
  vị gốc ("bao" = 25000 → "= 25 kg").
- **Công thức**: tab Món (món → size) / Tuỳ chọn (nhóm → tuỳ chọn); lọc "Chỉ chưa có công thức", "Hiện đã ngừng bán",
  tìm theo tên món / size (tìm tên món giữ mọi size). Cảnh báo đầu trang đếm size / tuỳ chọn **đang bán** chưa có công
  thức. Chạm cả dòng để sửa (Chủ quán). Ô chọn nguyên liệu chỉ liệt kê nguyên liệu đang dùng và chưa có trong công
  thức; dòng cũ trỏ nguyên liệu đã ngừng hiện "(ngừng dùng)" và chặn lưu tới khi bỏ dòng.
- **Ngừng dùng** nguyên liệu / NCC: công tắc trong hộp thoại sửa; lỗi backend (còn trong công thức, đổi đơn vị gốc khi
  đã có phiếu, trùng tên) hiện nguyên văn ở snackbar. Kiểm form phía trình duyệt khớp giới hạn backend (hệ số 2–10⁹,
  ≤ 20 đơn vị, tên ≤ 30 ký tự, không trùng; công thức ≤ 50 dòng, lượng 1–10⁹, không lặp nguyên liệu).
- **Máy tính bảng**: nút / ô chạm ≥ 44 px, dòng công thức cao ≥ 56 px, bảng không dùng `size="small"`; khổ điện thoại
  hộp thoại công thức cho ô nguyên liệu xuống dòng riêng.
- Đã chạy thử với backend thật (cửa hàng thử `t3kho6050`, 2 quán, Chủ quán / Quản lý / Nhân viên): tạo công thức, lưu
  mức tối thiểu (Quản lý), ngừng dùng nguyên liệu còn trong công thức bị chặn và hiện lỗi, menu ẩn đúng theo vai trò.
- Không sửa `types/api.ts`, `utils/axios.ts`, `api/tenant.ts` (đủ từ T1). Hàm thuần ở `sections/inventory/utils.ts`
  có test `__tests__/utils.test.ts`.

## 13. Chi tiết T4 đã làm (frontend tồn kho, phiếu kho)
- **Màn**: `/dashboard/inventory/stock` (Tồn kho) và `/dashboard/inventory/stock-docs` (Phiếu kho), nhóm menu "Kho" theo
  thứ tự Q25: Nguyên liệu · Công thức · Tồn kho · Phiếu kho · Nhà cung cấp. Tồn kho, Phiếu kho hiện cho mọi vai trò.
  Không sửa backend, `types/api.ts`, `utils/axios.ts`, `api/tenant.ts` (đủ từ T2).
- **Tồn kho**: chọn quán (`me.shops`, nhớ quán cuối), tìm, lọc "Chỉ dưới mức / âm", "Hiện nguyên liệu ngừng dùng"
  (ngừng dùng mà còn tồn ≠ 0 vẫn hiện). Dòng dưới mức / âm tô đỏ, nhãn "Dưới mức" / "Âm", xếp lên đầu; cảnh báo đầu trang
  đếm số dòng. Giá vốn hiện theo đơn vị dễ đọc từ `avgCostPerK`: g → đ/kg, ml → đ/l, cái → đ/cái (chia 1.000); giá
  trị + tổng giá trị tồn chỉ Quản lý trở lên (Q14). Nút "Mức" (Quản lý+) mở `StockMinDialog` với quán cố định và mức
  hiện tại điền sẵn (thêm prop `shop`, `current`, `onSaved`; màn Nguyên liệu dùng như cũ).
- **Thẻ kho**: chạm dòng → hộp thoại (toàn màn ở khổ < md), phân trang 20/50/100/200, cột thời gian (múi giờ cửa
  hàng), loại, chứng từ (link `?doc=<id>` tới phiếu; đơn: link sang màn Hoá đơn kèm mã), số lượng có dấu, tồn sau, giá
  trị / giá trị tồn (Quản lý+), người ghi.
- **Phiếu kho**: nút tạo theo quyền (Q13: Nhân viên chỉ Kiểm kho / Huỷ hao hụt), lọc chip loại + trạng thái, phân trang.
  Phiếu chuyển hiện "Chuyển đi → X" / "Chuyển đến ← Y"; với quán nhận, cột giá trị đảo dấu (backend ghi theo quán gửi).
  Mở `?doc=<id>` hiện phiếu đó (đọc `useSearchParams`, trang bọc `Suspense` cho bản xuất tĩnh); đóng thì bỏ `?doc`.
- **Hộp thoại phiếu** (`stock-doc-dialog.tsx`): tạo / sửa nháp, xoá nháp (xác nhận), hoàn tất (lưu trước nếu có thay đổi
  rồi xác nhận), huỷ phiếu đã hoàn tất (bắt buộc lý do ≤ 200 ký tự). Không đóng bằng chạm nền / Esc; nút Đóng hỏi khi
  còn thay đổi chưa lưu. Quyền giao diện `docPermissions`: chỉ thao tác ở quán phiếu (quán nhận chỉ xem); nháp — người
  tạo hoặc Quản lý; hoàn tất / huỷ — Quản lý trở lên.
  - Nhập: NCC (không bắt buộc, chỉ NCC đang dùng), số / ngày hoá đơn NCC, dòng = nguyên liệu + đơn vị (gốc hoặc đơn vị
    nhập) + số lượng + thành tiền; dưới ô hiện "= 1 kg" và "Đơn giá 150.000 đ/gói" (Q20), tổng tiền phiếu.
  - Huỷ: lý do theo dòng (mặc định "Hỏng"), "Khác" bắt buộc ghi chú (ô đỏ + chặn lưu) (Q22).
  - Kiểm: nhập số đếm theo đơn vị gốc, **không** hiện số máy trước khi hoàn tất (đếm mù); sau hoàn tất hiện đếm được,
    số máy, chênh lệch có màu, giá trị (Q9).
  - Chuyển: chọn quán nhận trong `me.shops` trừ quán gửi (Q29).
  - Backend chỉ chụp tên + hệ số đơn vị (không lưu `unitId`): mở lại nháp thì tìm đơn vị theo tên + hệ số; không thấy
    (đơn vị đã đổi ở màn Nguyên liệu) thì báo và bắt chọn lại đơn vị + số lượng.
- **Hàm thuần** `sections/inventory/stock-utils.ts` (test `__tests__/stock-utils.test.ts`): định dạng tiền / giá vốn /
  biến động, đọc tiền, lọc tồn, quyền giao diện, dòng nháp ↔ dòng phiếu, gửi đúng trường theo loại, kiểm form khớp giới
  hạn backend (≤ 200 dòng, số lượng 1–10⁹, quy ra gốc ≤ 10¹², tiền ≤ 10¹², ghi chú dòng ≤ 200, ghi chú phiếu ≤ 500,
  số hoá đơn ≤ 50), chênh lệch kiểm, đọc `?doc=`.
- **Máy tính bảng**: nút `size="large"`, dòng bảng ≥ 52–56 px, chip lọc cao 40 px; khổ < md các ô của dòng phiếu xếp dọc
  (chỉ đặt `flex` từ md, tránh `flex-basis` thành chiều cao khi xếp dọc).
- **Chưa làm được do API** (để giai đoạn sau, không sửa backend):
  1. Quản lý chỉ chọn được quán nhận trong quán **được gán** (`me.shops`): chưa có API liệt kê mọi quán (id + tên) cho
     người không phải Chủ quán, dù backend cho chuyển tới quán bất kỳ của cửa hàng.
  2. Link mã đơn trong thẻ kho chỉ mở màn Hoá đơn (chưa có màn / API mở thẳng một đơn theo id ngoài khoảng ngày).
- **Đã chạy thử với backend thật** (cửa hàng `t4kho7402`, 2 quán, Chủ quán / Quản lý / Nhân viên): nhập kho 2 gói cà phê
  (1 kg, 300.000 đ) + 1 l sữa (50.000 đ) → công thức size M 20 g + 30 ml → bán 1 đơn mang đi và thanh toán ở màn Bán hàng
  → tồn 980 g / 970 ml, thẻ kho có dòng "Bán" (−20 g, −6.000 đ) → huỷ hoá đơn → tồn về 1 kg / 1 l, giá trị 350.000 đ →
  đặt mức tối thiểu 1 l, tô đỏ đúng → kiểm kho đếm 950 g: số máy 1 kg, chênh −50 g, −15.000 đ → huỷ phiếu kiểm (lý do)
  → chuyển 380 ml sữa sang Quán Hai: Quán Hai thấy phiếu "Chuyển đến", tồn 380 ml, 19.000 đ; Quán Một còn 620 ml.
  Nhân viên: chỉ nút Kiểm / Huỷ, không cột giá trị, tạo nháp huỷ "Khác" bị chặn tới khi có ghi chú, không có nút Hoàn tất.
  Khổ 1280 và 390 px.
