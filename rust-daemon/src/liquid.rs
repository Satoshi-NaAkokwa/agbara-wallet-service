use anyhow::Context;
use serde_json::{json, Value};

pub struct LiquidClient {
    rpc_url: String,
    rpc_user: String,
    rpc_password: String,
    client: reqwest::Client,
    chain: String,
}

impl LiquidClient {
    pub fn from_env() -> anyhow::Result<Self> {
        let chain = std::env::var("LIQUID_CHAIN").unwrap_or_else(|_| "regtest".into());
        let (rpc_url, rpc_user, rpc_password) = match chain.as_str() {
            "mainnet" => (
                std::env::var("LIQUID_MAINNET_RPC_URL").unwrap_or_else(|_| "http://localhost:7041".into()),
                std::env::var("LIQUID_MAINNET_RPC_USER").unwrap_or_else(|_| "liquid".into()),
                std::env::var("LIQUID_MAINNET_RPC_PASS").unwrap_or_else(|_| "liquid".into()),
            ),
            "testnet" => (
                std::env::var("LIQUID_TESTNET_RPC_URL").unwrap_or_else(|_| "http://localhost:7041".into()),
                std::env::var("LIQUID_TESTNET_RPC_USER").unwrap_or_else(|_| "liquid".into()),
                std::env::var("LIQUID_TESTNET_RPC_PASS").unwrap_or_else(|_| "liquid".into()),
            ),
            _ => (
                std::env::var("LIQUID_RPC_URL").unwrap_or_else(|_| "http://localhost:7041".into()),
                std::env::var("LIQUID_RPC_USER").unwrap_or_else(|_| "liquid".into()),
                std::env::var("LIQUID_RPC_PASS").unwrap_or_else(|_| "liquid".into()),
            ),
        };
        Ok(Self {
            rpc_url,
            rpc_user,
            rpc_password,
            client: reqwest::Client::new(),
            chain,
        })
    }

    pub fn chain(&self) -> &str { &self.chain }

    pub async fn call(&self, method: &str, params: Vec<Value>) -> anyhow::Result<Value> {
        let body = json!({
            "jsonrpc": "1.0",
            "id": "agbara",
            "method": method,
            "params": params,
        });
        let resp = self
            .client
            .post(&self.rpc_url)
            .basic_auth(&self.rpc_user, Some(&self.rpc_password))
            .json(&body)
            .send()
            .await
            .context("elementsd RPC request failed")?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            anyhow::bail!("elementsd returned {}: {}", status, text);
        }
        let v: Value = serde_json::from_str(&text).context("invalid JSON from elementsd")?;
        if let Some(err) = v.get("error").and_then(|e| e.as_object()) {
            let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("unknown");
            anyhow::bail!("elementsd error: {}", msg);
        }
        v.get("result").cloned().context("missing result in elementsd response")
    }
}
