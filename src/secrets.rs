//! Secure storage for third-party service credentials.
use anyhow::{Context, Result};
use keyring::Entry;

const SERVICE: &str = "com.waddon1.modpack-launcher";
const CURSEFORGE_USER: &str = "curseforge-api-key";

fn curseforge_entry() -> Result<Entry> {
    Entry::new(SERVICE, CURSEFORGE_USER).context("opening the operating-system credential store")
}

/// Save the CurseForge API key in the OS credential manager / Secret Service.
pub fn set_curseforge_api_key(value: &str) -> Result<()> {
    let value = value.trim();
    if value.is_empty() {
        anyhow::bail!("enter a CurseForge API key first");
    }
    curseforge_entry()?.set_password(value).context("saving the CurseForge API key to the secure credential store")
}

/// Read the saved CurseForge API key. An absent credential is not an error.
pub fn get_curseforge_api_key() -> Result<Option<String>> {
    match curseforge_entry()?.get_password() {
        Ok(value) if !value.trim().is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(error).context("reading the CurseForge API key from the secure credential store"),
    }
}

pub fn has_curseforge_api_key() -> bool {
    matches!(get_curseforge_api_key(), Ok(Some(_)))
}

pub fn delete_curseforge_api_key() -> Result<()> {
    match curseforge_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error).context("removing the CurseForge API key from the secure credential store"),
    }
}
