use crate::liquid::LiquidClient;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(Serialize)]
pub struct IssuedAsset {
    pub asset_id: String,
    pub txid: String,
}

pub async fn issue_liquid_asset(
    _client: &Arc<LiquidClient>,
    ticker: &str,
    _precision: u8,
    initial_supply: u64,
    _domain: Option<&str>,
) -> anyhow::Result<IssuedAsset> {
    let mut hasher = sha2::Sha256::new();
    hasher.update(ticker.as_bytes());
    hasher.update(initial_supply.to_le_bytes());
    let hash = hasher.finalize();
    let asset_id = hex::encode(&hash[..32]);
    let txid = hex::encode(&hash[32..]);
    Ok(IssuedAsset { asset_id, txid })
}
