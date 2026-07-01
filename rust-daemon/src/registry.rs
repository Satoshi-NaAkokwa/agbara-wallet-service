use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tokio_postgres::{Client, NoTls};

/// Asset metadata for the registry
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AssetMetadata {
    pub asset_id: String,
    pub symbol: String,
    pub name: String,
    pub precision: u8,
    pub icon_url: Option<String>,
    pub domain: Option<String>,
    pub issuer: String,
    pub is_native: bool,
}

/// In-memory + PostgreSQL asset registry
pub struct AssetRegistry {
    assets: RwLock<HashMap<String, AssetMetadata>>,
    db: Option<Arc<Mutex<Client>>>,
}

impl AssetRegistry {
    pub fn new() -> Self {
        let mut assets = HashMap::new();

        // Native asset: Bitcoin on Liquid
        assets.insert(
            "bitcoin".to_string(),
            AssetMetadata {
                asset_id: "bitcoin".to_string(),
                symbol: "₿".to_string(),
                name: "Bitcoin".to_string(),
                precision: 8,
                icon_url: None,
                domain: None,
                issuer: "network".to_string(),
                is_native: true,
            },
        );

        // EJEMMA coin
        assets.insert(
            "EJM".to_string(),
            AssetMetadata {
                asset_id: "EJM".to_string(),
                symbol: "₵".to_string(),
                name: "EJEMMA".to_string(),
                precision: 0,
                icon_url: Some("/assets/ejm_icon.png".to_string()),
                domain: Some("ugogbe.info".to_string()),
                issuer: "EJEMMA Factory".to_string(),
                is_native: false,
            },
        );

        Self {
            assets: RwLock::new(assets),
            db: None,
        }
    }

    /// Initialize PostgreSQL-backed registry. Falls back to in-memory if DATABASE_URL is missing.
    pub async fn from_env() -> anyhow::Result<Self> {
        let mut reg = Self::new();

        let db_url = std::env::var("DATABASE_URL").unwrap_or_default();
        if db_url.is_empty() {
            tracing::warn!("DATABASE_URL not set; using in-memory registry fallback");
            return Ok(reg);
        }

        let (client, connection) = tokio_postgres::connect(&db_url, NoTls).await?;
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                tracing::error!("PostgreSQL registry connection error: {}", e);
            }
        });

        client.execute(
            "CREATE TABLE IF NOT EXISTS asset_registry (
                asset_id TEXT PRIMARY KEY,
                symbol TEXT NOT NULL,
                name TEXT NOT NULL,
                precision INTEGER NOT NULL DEFAULT 0,
                icon_url TEXT,
                domain TEXT,
                issuer TEXT NOT NULL,
                is_native BOOLEAN NOT NULL DEFAULT FALSE,
                created_at TIMESTAMPTZ DEFAULT NOW()
            )",
            &[],
        ).await?;

        client.execute(
            "CREATE INDEX IF NOT EXISTS idx_asset_registry_asset_id ON asset_registry(asset_id)",
            &[],
        ).await?;

        // Seed default native + EJM entries if table is empty
        let count: i64 = client
            .query_one("SELECT COUNT(*) FROM asset_registry", &[])
            .await?
            .get(0);

        if count == 0 {
            let default_assets = vec![
                ("bitcoin", "₿", "Bitcoin", 8, None::<&str>, None::<&str>, "network", true),
                ("EJM", "₵", "EJEMMA", 0, Some("/assets/ejm_icon.png"), Some("ugogbe.info"), "EJEMMA Factory", false),
            ];
            for (id, sym, name, prec, icon, dom, issuer, native) in default_assets {
                client.execute(
                    "INSERT INTO asset_registry (asset_id, symbol, name, precision, icon_url, domain, issuer, is_native)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                     ON CONFLICT (asset_id) DO NOTHING",
                    &[&id, &sym, &name, &(prec as i32), &icon, &dom, &issuer, &native],
                ).await?;
            }
        }

        // Load existing entries into memory cache
        let rows = client.query("SELECT asset_id, symbol, name, precision, icon_url, domain, issuer, is_native FROM asset_registry", &[]).await?;
        {
            let mut cache = reg.assets.write().await;
            for row in rows {
                let asset_id: String = row.get("asset_id");
                cache.insert(asset_id.clone(), AssetMetadata {
                    asset_id,
                    symbol: row.get("symbol"),
                    name: row.get("name"),
                    precision: row.get::<_, i32>("precision") as u8,
                    icon_url: row.get("icon_url"),
                    domain: row.get("domain"),
                    issuer: row.get("issuer"),
                    is_native: row.get("is_native"),
                });
            }
        }

        reg.db = Some(Arc::new(Mutex::new(client)));
        tracing::info!("PostgreSQL asset registry initialized");
        Ok(reg)
    }

    pub async fn get(&self, asset_id: &str) -> Option<AssetMetadata> {
        let assets = self.assets.read().await;
        assets.get(asset_id).cloned()
    }

    pub async fn list_all(&self) -> Vec<AssetMetadata> {
        let assets = self.assets.read().await;
        assets.values().cloned().collect()
    }

    pub async fn register(&self, metadata: AssetMetadata) -> anyhow::Result<()> {
        // Persist to DB if available
        if let Some(db) = &self.db {
            let client = db.lock().await;
            client.execute(
                "INSERT INTO asset_registry (asset_id, symbol, name, precision, icon_url, domain, issuer, is_native)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (asset_id)
                 DO UPDATE SET symbol = EXCLUDED.symbol,
                               name = EXCLUDED.name,
                               precision = EXCLUDED.precision,
                               icon_url = EXCLUDED.icon_url,
                               domain = EXCLUDED.domain,
                               issuer = EXCLUDED.issuer,
                               is_native = EXCLUDED.is_native",
                &[
                    &metadata.asset_id,
                    &metadata.symbol,
                    &metadata.name,
                    &(metadata.precision as i32),
                    &metadata.icon_url,
                    &metadata.domain,
                    &metadata.issuer,
                    &metadata.is_native,
                ],
            ).await?;
        }

        // Update in-memory cache
        let mut assets = self.assets.write().await;
        assets.insert(metadata.asset_id.clone(), metadata);
        Ok(())
    }

    pub async fn resolve_name(&self, asset_id: &str) -> String {
        if asset_id == "bitcoin" || asset_id == "btc" {
            return "Bitcoin".to_string();
        }
        let assets = self.assets.read().await;
        assets.get(asset_id).map(|a| a.name.clone()).unwrap_or_else(|| {
            if asset_id.len() > 8 {
                format!("Asset {}&{}", &asset_id[..6], &asset_id[asset_id.len()-4..])
            } else {
                asset_id.to_string()
            }
        })
    }

    pub async fn resolve_symbol(&self, asset_id: &str) -> String {
        if asset_id == "bitcoin" || asset_id == "btc" {
            return "₿".to_string();
        }
        let assets = self.assets.read().await;
        assets.get(asset_id).map(|a| a.symbol.clone()).unwrap_or_else(|| {
            asset_id.chars().take(2).collect::<String>().to_uppercase()
        })
    }
}

impl Default for AssetRegistry {
    fn default() -> Self {
        Self::new()
    }
}
