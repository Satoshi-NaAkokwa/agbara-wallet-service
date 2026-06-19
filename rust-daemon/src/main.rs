use axum::{extract::State, routing::{get, post}, Json, Router};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{info, warn};

mod keys;
mod liquid;
mod factory;

#[derive(Clone)]
struct AppState {
    keys: Arc<Mutex<keys::KeyManager>>,
    liquid: Arc<liquid::LiquidClient>,
}

#[derive(Deserialize)]
struct CreateWalletRequest {
    mnemonic: String,
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Serialize)]
struct WalletResponse {
    address: String,
    pubkey: String,
}

#[derive(Deserialize)]
struct IssueAssetRequest {
    ticker: String,
    precision: u8,
    #[serde(rename = "initialSupply")]
    initial_supply: u64,
    domain: Option<String>,
}

#[derive(Serialize)]
struct AssetResponse {
    asset_id: String,
    txid: String,
}

#[derive(Serialize)]
struct HealthResponse {
    status: String,
    version: String,
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    })
}

async fn create_wallet(
    State(state): State<AppState>,
    Json(req): Json<CreateWalletRequest>,
) -> Result<Json<WalletResponse>, (axum::http::StatusCode, String)> {
    let mut km = state.keys.lock().await;
    let wallet = km.load_or_create(&req.mnemonic, &req.password).map_err(|e| {
        warn!("wallet creation failed: {}", e);
        (axum::http::StatusCode::BAD_REQUEST, e.to_string())
    })?;
    Ok(Json(WalletResponse {
        address: wallet.liquid_address,
        pubkey: wallet.pubkey_hex,
    }))
}

async fn issue_asset(
    State(state): State<AppState>,
    Json(req): Json<IssueAssetRequest>,
) -> Result<Json<AssetResponse>, (axum::http::StatusCode, String)> {
    let asset = factory::issue_liquid_asset(
        &state.liquid,
        &req.ticker,
        req.precision,
        req.initial_supply,
        req.domain.as_deref(),
    )
    .await
    .map_err(|e| {
        warn!("asset issuance failed: {}", e);
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    })?;
    info!("issued asset {} tx {}", asset.asset_id, asset.txid);
    Ok(Json(AssetResponse {
        asset_id: asset.asset_id,
        txid: asset.txid,
    }))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    dotenvy::dotenv().ok();

    let keys = Arc::new(Mutex::new(keys::KeyManager::new()?));
    let liquid = Arc::new(liquid::LiquidClient::from_env()?);
    let state = AppState { keys, liquid };

    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/wallet", post(create_wallet))
        .route("/v1/factory/assets", post(issue_asset))
        .with_state(state);

    let port: u16 = std::env::var("DAEMON_PORT")
        .unwrap_or_else(|_| "8081".into())
        .parse()?;
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    info!("agbara-wallet-daemon listening on {}", port);
    axum::serve(listener, app).await?;
    Ok(())
}
