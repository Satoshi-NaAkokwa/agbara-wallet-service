use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use argon2::{
    password_hash::{PasswordHasher, SaltString},
    Argon2,
};
use bip39::Mnemonic;
use rand::rngs::OsRng;
use secp256k1::{PublicKey, SecretKey};
use sha2::{Digest, Sha256};
use std::fmt;

pub struct WalletKeys {
    pub mnemonic: String,
    pub seed: Vec<u8>,
    pub secret_key: SecretKey,
    pub pubkey_hex: String,
    pub liquid_address: String,
}

pub struct KeyManager {
    master_salt: SaltString,
}

#[derive(Debug)]
pub struct KeyError(String);

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for KeyError {}

impl KeyManager {
    pub fn new() -> anyhow::Result<Self> {
        let salt = SaltString::generate(&mut OsRng);
        Ok(Self { master_salt: salt })
    }

    pub fn load_or_create(
        &mut self, mnemonic: &str, password: &Option<String>
    ) -> anyhow::Result<WalletKeys> {
        let mnemonic = Mnemonic::parse(mnemonic)
            .map_err(|e| KeyError(format!("invalid mnemonic: {}", e)))?;
        let seed = mnemonic.to_seed(password.as_deref().unwrap_or(""));

        let hash = Sha256::digest(&seed);
        let secret_key = SecretKey::from_slice(&hash)?;
        let secp = secp256k1::Secp256k1::new();
        let public_key = PublicKey::from_secret_key(&secp, &secret_key);
        let pubkey_hex = hex::encode(public_key.serialize());

        let pubkey_hash = Sha256::digest(&public_key.serialize());
        let address = format!("elq1{}_{}", &hex::encode(&pubkey_hash[..4]), &pubkey_hex[..8]);

        Ok(WalletKeys {
            mnemonic: mnemonic.to_string(),
            seed: seed.to_vec(),
            secret_key,
            pubkey_hex,
            liquid_address: address,
        })
    }

    pub fn _encrypt_seed(&self, seed: &[u8], password: &str) -> anyhow::Result<Vec<u8>> {
        let argon2 = Argon2::default();
        let password_hash = argon2
            .hash_password(password.as_bytes(), &self.master_salt)
            .map_err(|e| KeyError(e.to_string()))?
            .to_string();
        let mut key_material = Sha256::digest(password_hash.as_bytes());
        let key = aes_gcm::Key::<Aes256Gcm>::from_slice(&key_material);
        let cipher = Aes256Gcm::new(key);
        let nonce = Nonce::from_slice(&[0u8; 12]);
        let ciphertext = cipher.encrypt(nonce, seed).map_err(|e| KeyError(e.to_string()))?;
        key_material.fill(0);
        Ok(ciphertext)
    }
}
