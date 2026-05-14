use axum::{middleware, routing::{delete, get, patch, post}, Router};
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::{compression::CompressionLayer, cors::CorsLayer, trace::TraceLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod middleware as mw;
mod routes;
mod state;
mod ws;

use state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG")
                .unwrap_or_else(|_| "arrow_api=debug,tower_http=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    let state = Arc::new(AppState::init().await?);

    let public_routes = Router::new()
        .route("/health/live", get(routes::health::live))
        .route("/health/ready", get(routes::health::ready))
        .route("/auth/nonce", get(routes::auth::get_nonce))
        .route("/auth/verify", post(routes::auth::verify_signature))
        .route("/auth/refresh", post(routes::auth::refresh_token))
        .route("/users/:username", get(routes::users::get_public_profile));

    let protected_routes = Router::new()
        // Users
        .route("/users/me", get(routes::users::get_me))
        .route("/users/me", patch(routes::users::update_profile))
        // Wallets
        .route("/wallets", get(routes::wallets::list_wallets))
        .route("/wallets", post(routes::wallets::add_wallet))
        .route("/wallets/verify", post(routes::wallets::verify_wallet))
        .route("/wallets/:address/balance", get(routes::wallets::get_balance))
        .route("/wallets/:address/transactions", get(routes::wallets::get_transactions))
        .route("/wallets/:address", delete(routes::wallets::remove_wallet))
        // Analytics
        .route("/analytics/portfolio", get(routes::analytics::get_portfolio))
        .route("/analytics/portfolio/history", get(routes::analytics::get_portfolio_history))
        .route("/analytics/pnl", get(routes::analytics::get_pnl))
        .route("/analytics/behavior", get(routes::analytics::get_behavior))
        // Watchlists
        .route("/watchlists", get(routes::watchlists::list))
        .route("/watchlists", post(routes::watchlists::create))
        .route("/watchlists/:id", delete(routes::watchlists::delete_watchlist))
        .route("/watchlists/:id/wallets", post(routes::watchlists::add_wallet))
        .route("/watchlists/:id/wallets/:address", delete(routes::watchlists::remove_wallet))
        // Alerts
        .route("/alerts", get(routes::alerts::list))
        .route("/alerts", post(routes::alerts::create))
        .route("/alerts/:id", delete(routes::alerts::delete_alert))
        .route("/alerts/:id/toggle", post(routes::alerts::toggle))
        .route("/alerts/history", get(routes::alerts::history))
        // Social
        .route("/social/follow/:username", post(routes::social::follow))
        .route("/social/unfollow/:username", delete(routes::social::unfollow))
        .route("/social/followers", get(routes::social::followers))
        .route("/social/following", get(routes::social::following))
        .route("/social/feed", get(routes::social::get_feed))
        // WebSocket
        .route("/ws", get(ws::handlers::ws_handler))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            mw::auth::require_auth,
        ));

    let app = Router::new()
        .merge(public_routes)
        .merge(protected_routes)
        .layer(TraceLayer::new_for_http())
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .with_state(state);

    let port = std::env::var("API_PORT").unwrap_or_else(|_| "8080".into());
    let host = std::env::var("API_HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let addr = format!("{}:{}", host, port);

    let listener = TcpListener::bind(&addr).await?;
    tracing::info!("Arrow API listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;

    Ok(())
}
