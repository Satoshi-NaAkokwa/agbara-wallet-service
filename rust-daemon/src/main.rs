use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{info, warn, error};

mod keys;
mod liquid;
mod factory;
mod wallet_store;

use axum::extract::Request;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone)]
struct AppState {
    keys: Arc<Mutex<keys::KeyManager>>,
    liquid: Arc<liquid::LiquidClient>,
    store: Arc<Mutex<wallet_store::WalletStore>>,
}

#[derive(Deserialize)]
struct CreateWalletRequest {
    mnemonic: String,
    #[serde(default)]
    password: Option<String>,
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
    #[serde(alias = "initial_supply", alias = "initialSupply")]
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
    chain: String,
    elementsd_connected: bool,
}

#[derive(Serialize)]
struct BalanceResponse {
    address: String,
    lbtc: String,
    ejm: Option<String>,
    assets: Vec<AssetBalance>,
}

#[derive(Serialize)]
struct AssetBalance {
    asset_id: String,
    ticker: String,
    balance: String,
}

#[derive(Deserialize)]
struct SendRequest {
    from_address: String,
    to_address: String,
    amount: u64,
    asset_id: Option<String>,
    #[serde(default)]
    memo: Option<String>,
}

#[derive(Serialize)]
struct SendResponse {
    txid: String,
    status: String,
}

#[derive(Serialize)]
struct TxResponse {
    txid: String,
    direction: String,
    amount: String,
    asset: String,
    status: String,
    timestamp: u64,
    confirmations: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    memo: Option<String>,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let elementsd_ok = state.liquid.call("getblockchaininfo", vec![]).await.is_ok();
    Json(HealthResponse {
        status: "ok".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        chain: state.liquid.chain().to_string(),
        elementsd_connected: elementsd_ok,
    })
}

async fn create_wallet(
    State(state): State<AppState>,
    Json(req): Json<CreateWalletRequest>,
) -> Result<Json<WalletResponse>, (axum::http::StatusCode, Json<ErrorResponse>)> {
    let mut km = state.keys.lock().await;
    let wallet = km.load_or_create(&req.mnemonic, &req.password).map_err(|e| {
        warn!("wallet creation failed: {}", e);
        (axum::http::StatusCode::BAD_REQUEST, Json(ErrorResponse { error: e.to_string() }))
    })?;
    
    // Generate a real Liquid bech32 address via elementsd
    let real_addr = state.liquid.call_wallet("default", "getnewaddress", vec![
        serde_json::json!("ejemma_wallet"),
        serde_json::json!("bech32"),
    ]).await.ok().and_then(|v| v.as_str().map(|s| s.to_string()));
    let final_addr = real_addr.unwrap_or(wallet.address.clone());
    
    // Persist to store (use the address we return to the client)
    {
        let mut store = state.store.lock().await;
        store.save(&final_addr, &req.mnemonic).await.map_err(|e| {
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: e.to_string() }))
        })?;
    }
    
    // Register in elementsd default wallet
    let _ = state.liquid.call_wallet("default", "importaddress", vec![
        serde_json::json!(&final_addr),
        serde_json::json!("ejemma_wallet"),
        serde_json::json!(false),
    ]).await;
    
    info!("wallet created: {}", final_addr);
    Ok(Json(WalletResponse {
        address: final_addr,
        pubkey: wallet.pubkey_hex.clone(),
    }))
}

async fn get_balance(
    State(state): State<AppState>,
    Path(address): Path<String>,
) -> Result<Json<BalanceResponse>, (axum::http::StatusCode, Json<ErrorResponse>)> {
    // Import address as watch-only so elementsd tracks it
    let _ = state.liquid.call_wallet("default", "importaddress", vec![
        serde_json::json!(address),
        serde_json::json!("ejemma_wallet"),
        serde_json::json!(false),
    ]).await;

    let conf = state.liquid.call_wallet("default", "getbalance", vec![]).await.ok();
    
    let mut lbtc = "0.00000000".to_string();
    let mut assets = vec![];
    
    if let Some(bal) = conf {
        if let Some(bitcoin) = bal.get("bitcoin").and_then(|v| v.as_f64()) {
            lbtc = format!("{:.8}", bitcoin);
        }
    }
    
    // Scan for asset balances in mempool/confirmed
    if let Ok(utxos) = state.liquid.call_wallet("default", "listunspent", vec![
        serde_json::json!(0),
        serde_json::json!(999999),
        serde_json::json!([address]),
    ]).await {
        if let Some(arr) = utxos.as_array() {
            use std::collections::HashMap;
            let mut asset_map: HashMap<String, f64> = HashMap::new();
            for utxo in arr {
                if let Some(asset) = utxo.get("asset").and_then(|a| a.as_str()) {
                    if asset != "bitcoin" {
                        let amt = utxo.get("amount").and_then(|a| a.as_f64()).unwrap_or(0.0);
                        *asset_map.entry(asset.to_string()).or_insert(0.0) += amt;
                    }
                }
            }
            for (asset_id, balance) in asset_map {
                // Look up ticker from known assets
                let ticker = if asset_id.starts_with("EJM") || asset_id.contains("ejem") {
                    "EJM"
                } else {
                    &asset_id[..8.min(asset_id.len())]
                };
                assets.push(AssetBalance {
                    asset_id: asset_id.clone(),
                    ticker: ticker.to_string(),
                    balance: format!("{:.8}", balance),
                });
            }
        }
    }
    
    let ejm = assets.iter().find(|a| a.ticker == "EJM").map(|a| a.balance.clone());
    
    Ok(Json(BalanceResponse {
        address,
        lbtc,
        ejm,
        assets,
    }))
}

async fn send_asset(
    State(state): State<AppState>,
    Json(req): Json<SendRequest>,
) -> Result<Json<SendResponse>, (axum::http::StatusCode, Json<ErrorResponse>)> {
    // Retrieve mnemonic from store to sign
    let mnemonic = {
        let store = state.store.lock().await;
        store.get_mnemonic(&req.from_address).await.map_err(|e| {
            (axum::http::StatusCode::NOT_FOUND, Json(ErrorResponse { error: format!("wallet not found: {}", e) }))
        })?
    };
    
    // Build raw tx via elementsd — use dict format for L-BTC, array-with-asset for tokens
    let asset = req.asset_id.as_deref().unwrap_or("bitcoin");
    let amount_val = req.amount as f64 / 100_000_000.0;
    let outputs = if asset == "bitcoin" {
        serde_json::json!({
            req.to_address: amount_val
        })
    } else {
        serde_json::json!([
            {
                req.to_address: amount_val,
                "asset": asset,
            }
        ])
    };
    
    let raw_tx = state.liquid.call_wallet("default", "createrawtransaction", vec![
        serde_json::json!([]),
        outputs,
        serde_json::json!(0),
        serde_json::json!(true),
    ]).await.map_err(|e| {
        (axum::http::StatusCode::BAD_REQUEST, Json(ErrorResponse { error: format!("tx creation failed: {}", e) }))
    })?;
    
    let raw_hex = raw_tx.as_str().ok_or_else(|| {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "invalid raw tx".into() }))
    })?;
    
    // Fund the tx — let elementsd auto-handle change addresses for all assets
    let funded = state.liquid.call_wallet("default", "fundrawtransaction", vec![
        serde_json::json!(raw_hex),
        serde_json::json!({}),
    ]).await.map_err(|e| {
        (axum::http::StatusCode::BAD_REQUEST, Json(ErrorResponse { error: format!("tx funding failed: {}", e) }))
    })?;
    
    let funded_hex = funded.get("hex").and_then(|h| h.as_str()).ok_or_else(|| {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "funded tx missing hex".into() }))
    })?;
    
    // Blind the tx (Liquid confidential)
    let blinded = state.liquid.call("blindrawtransaction", vec![
        serde_json::json!(funded_hex),
    ]).await.map_err(|e| {
        (axum::http::StatusCode::BAD_REQUEST, Json(ErrorResponse { error: format!("blinding failed: {}", e) }))
    })?;
    
    let blinded_hex = blinded.as_str().ok_or_else(|| {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "blinded tx missing hex".into() }))
    })?;
    
    // Sign
    let signed = state.liquid.call_wallet("default", "signrawtransactionwithwallet", vec![
        serde_json::json!(blinded_hex),
    ]).await.map_err(|e| {
        (axum::http::StatusCode::BAD_REQUEST, Json(ErrorResponse { error: format!("signing failed: {}", e) }))
    })?;
    
    let signed_hex = signed.get("hex").and_then(|h| h.as_str()).ok_or_else(|| {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "signed tx missing hex".into() }))
    })?;
    
    // Broadcast
    let txid = state.liquid.call("sendrawtransaction", vec![
        serde_json::json!(signed_hex),
    ]).await.map_err(|e| {
        (axum::http::StatusCode::BAD_REQUEST, Json(ErrorResponse { error: format!("broadcast failed: {}", e) }))
    })?;
    
    let txid_str = txid.as_str().ok_or_else(|| {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: "invalid txid".into() }))
    })?;
    
    info!("tx broadcast: {}", txid_str);
    Ok(Json(SendResponse {
        txid: txid_str.to_string(),
        status: "confirmed".into(),
    }))
}

async fn get_transactions(
    State(state): State<AppState>,
    Path(address): Path<String>,
) -> Result<Json<Vec<TxResponse>>, (axum::http::StatusCode, Json<ErrorResponse>)> {
    let mut txs = vec![];
    
    // Get txs from mempool
    if let Ok(mempool) = state.liquid.call_wallet("default", "getrawmempool", vec![]).await {
        if let Some(arr) = mempool.as_array() {
            for txid_val in arr.iter().take(50) {
                if let Some(txid) = txid_val.as_str() {
                    if let Ok(tx_info) = state.liquid.call_wallet("default", "gettransaction", vec![serde_json::json!(txid)]).await {
                        let amount = tx_info.get("amount").and_then(|a| a.as_f64()).unwrap_or(0.0);
                        let confs = tx_info.get("confirmations").and_then(|c| c.as_u64()).unwrap_or(0);
                        let time = tx_info.get("time").and_then(|t| t.as_u64()).unwrap_or(0);
                        
                        txs.push(TxResponse {
                            txid: txid.to_string(),
                            direction: if amount >= 0.0 { "receive" } else { "send" }.into(),
                            amount: format!("{:.8}", amount.abs()),
                            asset: "L-BTC".into(),
                            status: if confs > 0 { "confirmed" } else { "pending" }.into(),
                            timestamp: time,
                            confirmations: confs,
                            memo: None,
                        });
                    }
                }
            }
        }
    }
    
    // Also scan wallet transactions
    if let Ok(wallet_txs) = state.liquid.call("listtransactions", vec![serde_json::json!("*"), serde_json::json!(50)]).await {
        if let Some(arr) = wallet_txs.as_array() {
            for tx in arr {
                let txid = tx.get("txid").and_then(|t| t.as_str()).unwrap_or("unknown");
                let amount = tx.get("amount").and_then(|a| a.as_f64()).unwrap_or(0.0);
                let confs = tx.get("confirmations").and_then(|c| c.as_u64()).unwrap_or(0);
                let time = tx.get("time").and_then(|t| t.as_u64()).unwrap_or(0);
                let category = tx.get("category").and_then(|c| c.as_str()).unwrap_or("send");
                
                // Skip if already in list
                if txs.iter().any(|t| t.txid == txid) { continue; }
                
                txs.push(TxResponse {
                    txid: txid.to_string(),
                    direction: if category == "receive" || amount > 0.0 { "receive" } else { "send" }.into(),
                    amount: format!("{:.8}", amount.abs()),
                    asset: "L-BTC".into(),
                    status: if confs > 0 { "confirmed" } else { "pending" }.into(),
                    timestamp: time,
                    confirmations: confs,
                    memo: None,
                });
            }
        }
    }
    
    Ok(Json(txs))
}

async fn issue_asset(
    State(state): State<AppState>,
    Json(req): Json<IssueAssetRequest>,
) -> Result<Json<AssetResponse>, (axum::http::StatusCode, Json<ErrorResponse>)> {
    // Issue asset via elementsd default wallet
    let asset = factory::issue_liquid_asset(
        &state.liquid,
        "default",
        &req.ticker,
        req.precision,
        req.initial_supply,
        req.domain.as_deref(),
    )
    .await
    .map_err(|e| {
        warn!("asset issuance failed: {}", e);
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse { error: e.to_string() }))
    })?;
    
    info!("issued asset {} tx {}", asset.asset_id, asset.txid);
    Ok(Json(AssetResponse {
        asset_id: asset.asset_id,
        txid: asset.txid,
    }))
}

async fn list_assets(
    State(state): State<AppState>,
) -> Result<Json<Vec<AssetBalance>>, (axum::http::StatusCode, Json<ErrorResponse>)> {
    // Return known assets from wallet
    let mut assets = vec![
        AssetBalance {
            asset_id: "bitcoin".to_string(),
            ticker: "L-BTC".to_string(),
            balance: "0.00000000".to_string(),
        },
    ];
    
    // Query issued assets from blockchain
    if let Ok(list) = state.liquid.call("listissuances", vec![]).await {
        if let Some(arr) = list.as_array() {
            for issuance in arr {
                if let Some(asset_id) = issuance.get("asset").and_then(|a| a.as_str()) {
                    let ticker = issuance.get("assetlabel").and_then(|l| l.as_str()).unwrap_or(asset_id);
                    let amount = issuance.get("assetamount").and_then(|a| a.as_f64()).unwrap_or(0.0);
                    assets.push(AssetBalance {
                        asset_id: asset_id.to_string(),
                        ticker: ticker.to_string(),
                        balance: format!("{:.8}", amount),
                    });
                }
            }
        }
    }
    
    Ok(Json(assets))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    dotenvy::dotenv().ok();

    let keys = Arc::new(Mutex::new(keys::KeyManager::new()?));
    let liquid = Arc::new(liquid::LiquidClient::from_env()?);
    let store = Arc::new(Mutex::new(wallet_store::WalletStore::from_env().await?));
    let state = AppState { keys, liquid, store };

    // Init default wallet on elementsd
    let _ = state.liquid.call("createwallet", vec![
        serde_json::json!("default"), serde_json::json!(false),
        serde_json::json!(false), serde_json::json!(""),
        serde_json::json!(false), serde_json::json!(true),
    ]).await;
    let _ = state.liquid.call("loadwallet", vec![serde_json::json!("default")]).await;

    // Load rate limit config
    let rps: u64 = std::env::var("RATE_LIMIT_RPS").unwrap_or_else(|_| "10".into()).parse().unwrap_or(10);
    let burst: u64 = std::env::var("RATE_LIMIT_BURST").unwrap_or_else(|_| "20".into()).parse().unwrap_or(20);
    let api_key = std::env::var("API_KEY").unwrap_or_default();

    // CORS: allow Flutter app origins + localhost
    let cors = tower_http::cors::CorsLayer::new()
        .allow_methods(tower_http::cors::Any)
        .allow_headers(tower_http::cors::Any)
        .allow_origin([
            "https://wallet.ugogbe.info".parse().unwrap(),
            "https://ugogbe.info".parse().unwrap(),
            "http://localhost:8080".parse().unwrap(),
        ]);

    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/wallet", post(create_wallet))
        .route("/v1/balance/:address", get(get_balance))
        .route("/v1/send", post(send_asset))
        .route("/v1/transactions/:address", get(get_transactions))
        .route("/v1/factory/assets", post(issue_asset))
        .route("/v1/factory/assets", get(list_assets))
        .layer(cors)
        .with_state(state);

    let port: u16 = std::env::var("DAEMON_PORT")
        .unwrap_or_else(|_| "8081".into())
        .parse()?;
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    info!("EJEMMA wallet daemon v{} listening on {}", env!("CARGO_PKG_VERSION"), port);
    axum::serve(listener, app).await?;
    Ok(())
}
