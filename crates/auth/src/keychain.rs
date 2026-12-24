//! Account secrets in the macOS Keychain ([`Keychain`]): the Security framework calls. How the
//! secrets are kept in one item, and the move from older items, is in `keychain_vault.rs`.

use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use hyperbox_core::contract::model::AccountId;
use hyperbox_core::contract::{BoxFuture, Error, Result};
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use zeroize::Zeroizing;

use crate::keychain_vault::{
    KeychainStore, SERVICE, VaultKeychain, VaultState, acquire_file_lock, lock_path_in,
};
use crate::secrets::{SecretKind, Secrets};

/// The Security framework's "item not found".
const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

static SHARED_VAULT: OnceLock<Arc<Mutex<VaultState<OsKeychain>>>> = OnceLock::new();

pub struct Keychain {
    vault: VaultKeychain<OsKeychain>,
}

impl Keychain {
    /// The Keychain is part of macOS: connecting cannot fail. Connections in one process share
    /// one state so writes through one are immediately visible to the others.
    pub async fn connect() -> Result<Self> {
        let state = SHARED_VAULT
            .get_or_init(|| VaultKeychain::new_state(OsKeychain::new()))
            .clone();
        Ok(Self {
            vault: VaultKeychain::from_state(state),
        })
    }

    /// The login keychain unlocks with the session; nothing to check.
    pub async fn ready(&self) -> Result<()> {
        Ok(())
    }
}

impl Secrets for Keychain {
    fn store<'a>(
        &'a self,
        account: AccountId,
        kind: SecretKind,
        secret: &'a str,
    ) -> BoxFuture<'a, Result<()>> {
        self.vault.store(account, kind, secret)
    }

    fn load(&self, account: AccountId, kind: SecretKind) -> BoxFuture<'_, Result<Option<String>>> {
        self.vault.load(account, kind)
    }

    fn delete(&self, account: AccountId, kind: SecretKind) -> BoxFuture<'_, Result<()>> {
        self.vault.delete(account, kind)
    }
}

fn keychain_error(what: &str, e: security_framework::base::Error) -> Error {
    Error::Storage(format!("the Keychain could not {what}: {e}"))
}

fn default_lock_path() -> PathBuf {
    lock_path_in(std::env::home_dir(), std::env::temp_dir())
}

struct OsKeychain {
    lock_path: PathBuf,
}

impl OsKeychain {
    fn new() -> Self {
        Self {
            lock_path: default_lock_path(),
        }
    }
}

impl KeychainStore for OsKeychain {
    type LockGuard = File;

    fn lock(&self) -> Result<File> {
        acquire_file_lock(&self.lock_path)
    }

    fn get(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match get_generic_password(SERVICE, account) {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(keychain_error("read the secret", e)),
        }
    }

    fn set(&self, account: &str, bytes: &[u8]) -> Result<()> {
        set_generic_password(SERVICE, account, bytes)
            .map_err(|e| keychain_error("save the secret", e))
    }

    fn delete(&self, account: &str) -> Result<()> {
        match delete_generic_password(SERVICE, account) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(()),
            Err(e) => Err(keychain_error("remove the secret", e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round trip through the login keychain of this Mac, under the dev profile's app ID.
    /// Ignored: it writes to the person's keychain. Run it once by hand on a Mac:
    /// `cargo test -p hyperbox-auth keychain -- --ignored`.
    #[test]
    #[ignore]
    fn a_secret_goes_in_and_comes_out_of_the_keychain() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let keychain = Keychain::connect().await.unwrap();
            let account = AccountId(999_999);
            let load = || keychain.load(account, SecretKind::Password);
            keychain
                .delete(account, SecretKind::Password)
                .await
                .unwrap();
            assert_eq!(load().await.unwrap(), None);
            keychain
                .store(account, SecretKind::Password, "not-a-real-password")
                .await
                .unwrap();
            keychain
                .store(account, SecretKind::Password, "replaced")
                .await
                .unwrap();
            assert_eq!(load().await.unwrap(), Some("replaced".into()));
            keychain
                .delete(account, SecretKind::Password)
                .await
                .unwrap();
            keychain
                .delete(account, SecretKind::Password)
                .await
                .unwrap();
            assert_eq!(load().await.unwrap(), None);
        });
    }

    #[tokio::test]
    async fn process_connections_share_one_state() {
        // Real Keychain::connect() does not touch the OS Keychain until a secret is accessed, and
        // every connection in the process shares the same state handle.
        let k1 = Keychain::connect().await.unwrap();
        let k2 = Keychain::connect().await.unwrap();
        assert!(Arc::ptr_eq(&k1.vault.state, &k2.vault.state));
    }
}
