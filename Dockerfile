# Một image duy nhất: frontend build tĩnh + backend Rust phục vụ cả trang lẫn /api trên cổng 5000.
#   docker build -t quanlybanhang .

# --------- frontend (Next.js export tĩnh → out/) ---------
FROM node:24-alpine AS frontend
WORKDIR /app
RUN npm install -g pnpm@10 --no-fund --no-audit
COPY frontend/package.json frontend/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile --ignore-scripts
COPY frontend/ ./
ENV NEXT_TELEMETRY_DISABLED=1
RUN pnpm build

# --------- backend (Rust) ---------
FROM rust:1-slim-trixie AS backend
WORKDIR /app
# Cache dependency build: build một main rỗng trước, rồi mới chép mã thật.
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && echo "" > src/lib.rs && cargo build --release && rm -rf src
COPY backend/src ./src
COPY backend/migrations ./migrations
RUN touch src/main.rs src/lib.rs && cargo build --release

# --------- runtime ---------
FROM debian:trixie-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=backend /app/target/release/qlbh-api /app/qlbh-api
COPY backend/appsettings.json /app/appsettings.json
COPY --from=frontend /app/out /app/wwwroot

# Không chạy bằng root.
RUN chgrp -R 0 /app && chmod -R g=u /app
USER 1001

ENV CONTENT_ROOT=/app
EXPOSE 5000
CMD ["/app/qlbh-api"]
