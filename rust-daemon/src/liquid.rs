use anyhow::Context;
use serde_json::{json, Value};

pub struct LiquidClient {
    rpc_url: String,
    rpc_user: String,
    rpc_password: String,
    client: reqwest::Client,
}

impl LiquidClient {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            rpc_url: std::env::var("LIQUID_RPC_URL")
                .unwrap_or_else(|_| "http://localhost:7041".into()),
            rpc_user: std::env::var("LIQUID_RPC_USER").unwrap_or_else(|_| "liquid".into()),
            rpc_password: std::env::var("LIQUID_RPC_PASSWORD").unwrap_or_else(|_| "liquid".into()),
            client: reqwest::Client::new(),
        })
    }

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
