//! qlbh-api: nạp cấu hình, kết nối Postgres, chạy migration, phục vụ HTTP (API + frontend tĩnh).
use anyhow::Context;
use axum::extract::Request;
use axum::ServiceExt;
use qlbh_api::{auth, config, db, routes, state, throttle};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")))
        .init();

    // Thư mục chứa appsettings.json (mặc định thư mục hiện tại).
    let content_root = std::env::var_os("CONTENT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let config = config::Config::load(&content_root)?;

    let pool = db::connect(&config.database_url).await?;
    db::ensure_rls_enforced(&pool).await?;
    if config.run_migrations {
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .context("chạy migration")?;
    }
    db::seed_platform_admin(
        &pool,
        config.platform_username.as_deref(),
        config.platform_password.as_deref(),
    )
    .await?;

    let state = state::AppState {
        pool,
        jwt: Arc::new(auth::Jwt::new(&config.jwt)),
        throttle: Arc::new(throttle::Throttle::default()),
        trust_forwarded_for: config.trust_forwarded_for,
    };
    if config.trust_forwarded_for {
        tracing::info!("Security:TrustForwardedFor bật: lấy IP người gọi từ X-Forwarded-For");
    }

    match &config.static_root {
        Some(root) => tracing::info!(root = %root.display(), "phục vụ frontend tĩnh"),
        None => tracing::info!("không có frontend tĩnh (Static:Root), chỉ phục vụ API"),
    }

    let listener = tokio::net::TcpListener::bind(&config.address)
        .await
        .with_context(|| format!("binding {}", config.address))?;
    tracing::info!("Now listening on: http://{}", listener.local_addr()?);

    let app = routes::app(state, config.static_root.as_deref());
    axum::serve(
        listener,
        ServiceExt::<Request>::into_make_service_with_connect_info::<SocketAddr>(app),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Application is shutting down...");
}
