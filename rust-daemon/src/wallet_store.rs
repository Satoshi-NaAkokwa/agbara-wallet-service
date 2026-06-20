use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_postgres::{Client, NoTls};

#[derive(Debug)]
pub struct StoreError(String);

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for StoreError {}

/// Derive an encryption key from the daemon master secret.
fn derive_key(secret: &str) -> [u8; 32] {
    let hash = Sha256::digest(secret.as_bytes());
    let mut key = [0u8; 32];
    key.copy_from_slice(&hash[..32]);
    key
}

/// Encrypt a mnemonic using AES-256-GCM.
fn encrypt(data: &str, secret: &str) -> anyhow::Result<String> {
    let key = derive_key(secret);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| anyhow::anyhow!("cipher init: {}", e))?;

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, data.as_bytes())
        .map_err(|e| anyhow::anyhow!("encryption failed: {}", e))?;

    let mut result = nonce_bytes.to_vec();
    result.extend_from_slice(&ciphertext);
    Ok(hex::encode(result))
}

/// Decrypt a mnemonic using AES-256-GCM.
fn decrypt(hex_data: &str, secret: &str) -> anyhow::Result<String> {
    let key = derive_key(secret);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| anyhow::anyhow!("cipher init: {}", e))?;

    let data = hex::decode(hex_data).map_err(|e| anyhow::anyhow!("hex decode: {}", e))?;
    if data.len() < 12 {
        anyhow::bail!("encrypted data too short");
    }

    let (nonce_bytes, ciphertext) = data.split_at(12);
    let nonce = Nonce::from_slice(nonce_bytes);

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| anyhow::anyhow!("decryption failed: {}", e))?;

    String::from_utf8(plaintext).map_err(|e| anyhow::anyhow!("utf8: {}", e))
}

pub struct WalletStore {
    db: Option<Arc<Mutex<Client>>>,
    encryption_secret: String,
    /// In-memory fallback if DB is unreachable (dev mode)
    fallback: std::collections::HashMap<String, String>,
}

impl WalletStore {
    pub async fn from_env() -> anyhow::Result<Self> {
        let secret = std::env::var("WALLET_ENCRYPTION_SECRET")
            .unwrap_or_else(|_| "default-secret-rotate-in-production".to_string());

        let db_url = std::env::var("DATABASE_URL").unwrap_or_default();

        if db_url.is_empty() {
            tracing::warn!("DATABASE_URL not set; using in-memory fallback");
            return Ok(Self {
                db: None,
                encryption_secret: secret,
                fallback: std::collections::HashMap::new(),
            });
        }

        let (client, connection) = tokio_postgres::connect(&db_url, NoTls).await?;

        // Spawn connection in background
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                tracing::error!("PostgreSQL connection error: {}", e);
            }
        });

        // Ensure table exists
        client.execute(
            "CREATE TABLE IF NOT EXISTS wallets (
                address TEXT PRIMARY KEY,
                encrypted_mnemonic TEXT NOT NULL,
                created_at TIMESTAMPTZ DEFAULT NOW()
            )",
            &[],
        ).await?;

        // Ensure index on address
        client.execute(
            "CREATE INDEX IF NOT EXISTS idx_wallets_address ON wallets(address)",
            &[],
        ).await?;

        tracing::info!("PostgreSQL wallet store initialized");

        Ok(Self {
            db: Some(Arc::new(Mutex::new(client))),
            encryption_secret: secret,
            fallback: std::collections::HashMap::new(),
        })
    }

    pub async fn save(&mut self, address: &str, mnemonic: &str) -> anyhow::Result<()> {
        let encrypted = encrypt(mnemonic, &self.encryption_secret)?;

        if let Some(db) = &self.db {
            let client = db.lock().await;
            client.execute(
                "INSERT INTO wallets (address, encrypted_mnemonic)
                 VALUES ($1, $2)
                 ON CONFLICT (address)
                 DO UPDATE SET encrypted_mnemonic = EXCLUDED.encrypted_mnemonic",
                &[&address, &encrypted],
            ).await?;
        } else {
            self.fallback.insert(address.to_string(), encrypted);
        }
        Ok(())
    }

    pub async fn get_mnemonic(&self, address: &str) -> anyhow::Result<String> {
        let encrypted = if let Some(db) = &self.db {
            let client = db.lock().await;
            let row = client
                .query_opt(
                    "SELECT encrypted_mnemonic FROM wallets WHERE address = $1",
                    &[&address],
                )
                .await?;
            match row {
                Some(r) => r.get::<_, String>("encrypted_mnemonic"),
                None => anyhow::bail!("wallet not found for address {}", address),
            }
        } else {
            self.fallback
                .get(address)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("wallet not found for address {}", address))?
        };

        decrypt(&encrypted, &self.encryption_secret)
    }

    /// List all tracked addresses (for admin/debug)
    pub async fn list_addresses(&self) -> anyhow::Result<Vec<String>> {
        if let Some(db) = &self.db {
            let client = db.lock().await;
            let rows = client
                .query("SELECT address FROM wallets ORDER BY created_at DESC", &[])
                .await?;
            Ok(rows.iter().map(|r| r.get(0)).collect())
        } else {
            Ok(self.fallback.keys().cloned().collect())
        }
    }
}
