use crate::liquid::LiquidClient;
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Serialize)]
pub struct IssuedAsset {
    pub asset_id: String,
    pub txid: String,
}

pub async fn issue_liquid_asset(
    client: &Arc<LiquidClient>,
    wallet: &str,
    ticker: &str,
    precision: u8,
    initial_supply: u64,
    domain: Option<&str>,
) -> anyhow::Result<IssuedAsset> {
    let wallet_name = wallet;
    let _ = client.call_wallet(wallet_name, "createwallet", vec![json!(wallet_name)]).await;
    let _ = client.call_wallet(wallet_name, "loadwallet", vec![json!(wallet_name)]).await;

    // 2. Get a new bech32 address for receiving
    let addr_resp = client
        .call_wallet(wallet_name, "getnewaddress", vec![json!(""), json!("bech32")])
        .await?;
    let addr = addr_resp
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("getnewaddress returned non-string"))?;

    // 3. Check balance — testnet requires external funding from faucet
    let balance_resp = client.call_wallet(wallet_name, "getbalance", vec![]).await?;
    let balance = balance_resp
        .get("bitcoin")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);

    if balance <= 0.0 {
        return Err(anyhow::anyhow!(
            "Wallet has zero L-BTC balance. Asset issuance requires testnet coins. Get free testnet L-BTC from: https://liquid.network/testnet/faucet or https://faucet.blockstream.com/liquidtestnet. Send to: {}",
            addr
        ));
    }

    // 4. Build asset contract for deterministic asset id
    let contract = json!({
        "entity": {
            "domain": domain.unwrap_or("ugogbe.info")
        },
        "issuer_pubkey": "000000000000000000000000000000000000000000000000000000000000000001",
        "name": ticker,
        "precision": precision,
        "ticker": ticker,
        "version": 0
    });

    // 5. Hash the contract for the contract_hash parameter
    let contract_hash = {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(contract.to_string().as_bytes());
        hex::encode(h.finalize())
    };

    // 6. Call issueasset: asset_amount (in decimal units, not satoshi!), token_amount=0, blind=true, contract_hash
    let issue_amount = initial_supply as f64 / 10f64.powi(precision as i32);
    let issue_resp = client
        .call_wallet(
            wallet_name,
            "issueasset",
            vec![
                serde_json::json!(issue_amount),
                json!(0),
                json!(true),
                json!(contract_hash),
            ],
        )
        .await?;

    let asset_id = issue_resp
        .get("asset")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("issueasset missing asset id"))?
        .to_string();

    let txid = issue_resp
        .get("txid")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("issueasset missing txid"))?
        .to_string();

    Ok(IssuedAsset { asset_id, txid })
}
