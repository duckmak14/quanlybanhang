-- Giai đoạn 2b (docs/plans/orders-2b.md mục 2): gộp / tách bàn, trả riêng một phần (T1), trả lại món (T2).
-- Không có bảng mới nên không thêm policy RLS; khoá ngoại mới đều kèm `tenant_id`.

-- ----------------------------------------------------------------------
-- Đơn: `merged` = đã gộp vào đơn khác (0 đ, món chưa huỷ đã chuyển sang `merged_into`).

ALTER TABLE orders DROP CONSTRAINT orders_status_check;
ALTER TABLE orders ADD CONSTRAINT orders_status_check
    CHECK (status IN ('open', 'paid', 'cancelled', 'voided', 'merged'));

-- Khoá ngoại kèm `shop_id`: đơn đích / đơn gốc luôn cùng quán.
ALTER TABLE orders
    ADD COLUMN merged_into UUID,
    -- Đơn gốc khi đơn này được tách ra (tách bàn, trả riêng).
    ADD COLUMN split_from  UUID,
    ADD CONSTRAINT orders_merged_into_fkey
        FOREIGN KEY (tenant_id, shop_id, merged_into) REFERENCES orders (tenant_id, shop_id, id),
    ADD CONSTRAINT orders_split_from_fkey
        FOREIGN KEY (tenant_id, shop_id, split_from) REFERENCES orders (tenant_id, shop_id, id),
    ADD CONSTRAINT orders_merged_check
        CHECK ((status = 'merged') = (merged_into IS NOT NULL) AND merged_into <> id),
    ADD CONSTRAINT orders_split_check CHECK (split_from <> id);
CREATE INDEX ix_orders_merged_into ON orders (merged_into) WHERE merged_into IS NOT NULL;
CREATE INDEX ix_orders_split_from ON orders (split_from) WHERE split_from IS NOT NULL;

-- ----------------------------------------------------------------------
-- Dòng món: `returned` = dòng `void` do khách trả lại sau khi đã thanh toán (T2), khác với huỷ món lúc đang phục vụ.

ALTER TABLE order_lines ADD COLUMN returned BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE order_lines ADD CONSTRAINT order_lines_returned_check CHECK (NOT returned OR status = 'void');

-- ----------------------------------------------------------------------
-- Một khoản đã trả nay hoàn được nhiều lần (trả lại món nhiều lần, rồi huỷ hoá đơn). "Tổng hoàn ≤ đã trả" kiểm ở
-- server khi đang khoá đơn.

DROP INDEX ux_payments_refund_of;
CREATE INDEX ix_payments_refund_of ON payments (tenant_id, refund_of) WHERE refund_of IS NOT NULL;
