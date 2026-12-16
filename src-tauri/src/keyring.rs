use crate::error::{Error, Result};
use keyring_core::{api::CredentialStoreApi, Entry};

/// Application service name used as the "service" parameter in keyring entries.
const SERVICE: &str = "in.kushaldas.chithi";

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))]
pub(crate) fn entry(service: &str, account_id: &str) -> keyring_core::Result<Entry> {
    use dbus_secret_service_keyring_store::Store;
    use std::collections::HashMap;

    // Each retry needs a fresh D-Bus session. Match the default target used by keyring v3.
    let store = Store::new_with_configuration(&HashMap::from([("connect-timeout", "5")]))?;
    let attributes = HashMap::from([("target", "default")]);
    store.build(service, account_id, Some(&attributes))
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd")))]
pub(crate) fn entry(service: &str, account_id: &str) -> keyring_core::Result<Entry> {
    #[cfg(target_os = "android")]
    use android_native_keyring_store::Store;
    #[cfg(target_os = "macos")]
    use apple_native_keyring_store::keychain::Store;
    #[cfg(target_os = "ios")]
    use apple_native_keyring_store::protected::Store;
    #[cfg(target_os = "windows")]
    use windows_native_keyring_store::Store;

    Store::new()?.build(service, account_id, None)
}

/// Store a password for the given account ID in the system keyring.
pub fn set_password(account_id: &str, password: &str) -> Result<()> {
    entry(SERVICE, account_id)
        .and_then(|entry| entry.set_password(password))
        .map_err(|e| Error::Keyring(format!("Failed to store password: {}", e)))?;
    log::info!("Stored password in keyring for account {}", account_id);
    Ok(())
}

/// Retrieve the password for the given account ID from the system keyring.
/// Returns `Ok(None)` when no entry exists (expected for OIDC/OAuth accounts
/// whose credential material lives under a different service name), and
/// `Err` only for real keyring failures (locked, IPC broken, etc.).
pub fn get_password(account_id: &str) -> Result<Option<String>> {
    read(SERVICE, account_id)
}

pub(crate) fn read(service: &str, account_id: &str) -> Result<Option<String>> {
    match entry(service, account_id).and_then(|entry| entry.get_password()) {
        Ok(pw) => Ok(Some(pw)),
        Err(keyring_core::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::Keyring(format!("Failed to read credential: {e}"))),
    }
}

/// Delete the password for the given account ID from the system keyring.
pub fn delete_password(account_id: &str) -> Result<()> {
    delete(SERVICE, account_id)
}

pub(crate) fn delete(service: &str, account_id: &str) -> Result<()> {
    match entry(service, account_id).and_then(|entry| entry.delete_credential()) {
        Ok(()) => {
            log::info!("Deleted credential for {account_id} from {service}");
            Ok(())
        }
        Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(e) => Err(Error::Keyring(format!("Failed to delete credential: {e}"))),
    }
}
