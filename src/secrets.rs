//! Secure storage for third-party credentials and encrypted account data.
use anyhow::{Context, Result, bail};
use keyring_core::{Entry, Error as KeyringError};
use std::sync::OnceLock;
use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};

const SERVICE: &str = "com.waddon1.modpack-launcher";
const NEXUS_SERVICE: &str = "io.github.waddon1.FerrumLauncher";
const CURSEFORGE_USER: &str = "curseforge-api-key";
const NEXUS_API_KEY_USER: &str = "nexus-api-key";
const ACCOUNT_KEY_USER: &str = "account-encryption-key";
const ACCOUNT_MAGIC: &[u8; 8] = b"W1ACCT01";
const ACCOUNT_AAD: &[u8] = b"waddon1-launcher/account/v1";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

fn initialize_credential_store() -> Result<()> {
    static INITIALIZED: OnceLock<std::result::Result<(), String>> = OnceLock::new();
    match INITIALIZED.get_or_init(|| {
            #[cfg(target_os = "linux")]
            let store = dbus_secret_service_keyring_store::Store::new()
                .map_err(|error| format!("initializing the D-Bus Secret Service credential store: {error}"))?;
            #[cfg(target_os = "windows")]
            let store = windows_native_keyring_store::Store::new()
                .map_err(|error| format!("initializing the Windows credential store: {error}"))?;
            keyring_core::set_default_store(store);
            Ok(())
        }) {
        Ok(()) => Ok(()),
        Err(error) => Err(anyhow::anyhow!(error.clone())),
    }
}

pub(crate) fn entry_for(service: &str, user: &str) -> Result<Entry> {
    initialize_credential_store()?;
    Entry::new(service, user).context("opening the operating-system credential store")
}

fn entry(user: &str) -> Result<Entry> {
    entry_for(SERVICE, user)
}

fn account_key(create: bool) -> Result<[u8; KEY_LEN]> {
    let entry = entry(ACCOUNT_KEY_USER)?;
    match entry.get_password() {
        Ok(encoded) => {
            use base64::Engine as _;
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .context("the account-encryption key in the credential store is invalid")?;
            decoded.try_into().map_err(|_| anyhow::anyhow!("the account-encryption key has an invalid length"))
        }
        Err(KeyringError::NoEntry) if create => {
            let mut key = [0u8; KEY_LEN];
            SystemRandom::new().fill(&mut key)
                .map_err(|_| anyhow::anyhow!("could not generate a secure account-encryption key"))?;
            use base64::Engine as _;
            entry.set_password(&base64::engine::general_purpose::STANDARD.encode(key))
                .context("saving the account-encryption key to the operating-system credential store")?;
            Ok(key)
        }
        Err(KeyringError::NoEntry) => bail!("the account-encryption key is missing from the operating-system credential store; sign in again"),
        Err(error) => Err(error).context("reading the account-encryption key from the operating-system credential store"),
    }
}

/// Encrypt account tokens with AES-256-GCM. The random key is held in the OS credential store.
pub fn encrypt_account(plaintext: &[u8]) -> Result<Vec<u8>> {
    let key_bytes = account_key(true)?;
    let key = LessSafeKey::new(
        UnboundKey::new(&aead::AES_256_GCM, &key_bytes)
            .map_err(|_| anyhow::anyhow!("could not initialise AES-256-GCM"))?,
    );
    let mut nonce_bytes = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce_bytes)
        .map_err(|_| anyhow::anyhow!("could not generate an account-encryption nonce"))?;
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut ciphertext = plaintext.to_vec();
    key.seal_in_place_append_tag(nonce, Aad::from(ACCOUNT_AAD), &mut ciphertext)
        .map_err(|_| anyhow::anyhow!("account encryption failed"))?;

    let mut output = Vec::with_capacity(ACCOUNT_MAGIC.len() + NONCE_LEN + ciphertext.len());
    output.extend_from_slice(ACCOUNT_MAGIC);
    output.extend_from_slice(&nonce_bytes);
    output.extend_from_slice(&ciphertext);
    Ok(output)
}

/// Decrypt an account file. Authentication failure is treated as corruption, never as plaintext.
pub fn decrypt_account(data: &[u8]) -> Result<Vec<u8>> {
    if !is_encrypted_account(data) || data.len() < ACCOUNT_MAGIC.len() + NONCE_LEN + 16 {
        bail!("account.json is not a valid encrypted account file");
    }
    let key_bytes = account_key(false)?;
    let key = LessSafeKey::new(
        UnboundKey::new(&aead::AES_256_GCM, &key_bytes)
            .map_err(|_| anyhow::anyhow!("could not initialise AES-256-GCM"))?,
    );
    let nonce_bytes: [u8; NONCE_LEN] = data[ACCOUNT_MAGIC.len()..ACCOUNT_MAGIC.len() + NONCE_LEN]
        .try_into().expect("nonce slice has a fixed length");
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut ciphertext = data[ACCOUNT_MAGIC.len() + NONCE_LEN..].to_vec();
    let plaintext = key.open_in_place(nonce, Aad::from(ACCOUNT_AAD), &mut ciphertext)
        .map_err(|_| anyhow::anyhow!("account.json failed AES-GCM authentication; the file or its key may have been changed"))?;
    Ok(plaintext.to_vec())
}

pub fn is_encrypted_account(data: &[u8]) -> bool {
    data.starts_with(ACCOUNT_MAGIC)
}

/// Save the CurseForge API key in the OS credential manager / Secret Service.
pub fn set_curseforge_api_key(value: &str) -> Result<()> {
    let value = value.trim();
    if value.is_empty() {
        bail!("enter a CurseForge API key first");
    }
    entry(CURSEFORGE_USER)?.set_password(value)
        .context("saving the CurseForge API key to the secure credential store")
}

/// Read the saved CurseForge API key. An absent credential is not an error.
pub fn get_curseforge_api_key() -> Result<Option<String>> {
    match entry(CURSEFORGE_USER)?.get_password() {
        Ok(value) if !value.trim().is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(error) => Err(error).context("reading the CurseForge API key from the secure credential store"),
    }
}

pub fn has_curseforge_api_key() -> bool {
    matches!(get_curseforge_api_key(), Ok(Some(_)))
}

pub fn delete_curseforge_api_key() -> Result<()> {
    match entry(CURSEFORGE_USER)?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(error) => Err(error).context("removing the CurseForge API key from the secure credential store"),
    }
}


/// Store a validated Nexus API key (review personal key or registered SSO key).
pub fn set_nexus_api_key(value: &str) -> Result<()> {
    let value = value.trim();
    if value.is_empty() {
        bail!("enter a Nexus Mods personal API key first");
    }
    entry_for(NEXUS_SERVICE, NEXUS_API_KEY_USER).context("opening the Nexus credential store")?
        .set_password(value)
        .context("saving the Nexus API key to the secure credential store")
}

/// Read the locally stored Nexus API key.
pub fn get_nexus_api_key() -> Result<Option<String>> {
    match Entry::new(NEXUS_SERVICE, NEXUS_API_KEY_USER).context("opening the Nexus credential store")?.get_password() {
        Ok(value) if !value.trim().is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(error) => Err(error).context("reading the Nexus API key from the secure credential store"),
    }
}

/// Remove the Nexus API key from the operating-system credential store.
pub fn delete_nexus_api_key() -> Result<()> {
    match Entry::new(NEXUS_SERVICE, NEXUS_API_KEY_USER).context("opening the Nexus credential store")?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(error) => Err(error).context("removing the Nexus API key from the secure credential store"),
    }
}
