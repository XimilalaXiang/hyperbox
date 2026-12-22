//! Account secrets in the macOS Keychain ([`Keychain`]): all secrets of one profile live in one
//! generic password item (`service` = [`hyperbox_core::profile::APP_ID`], `account` = `secrets`),
//! so an update to an unsigned or ad-hoc-signed app asks the person for Keychain access at most
//! once instead of once per account.
//!
//! Existing per-secret items from older builds (`account` = `<account id>/<kind>`) are read on
//! demand, saved into the single consolidated item first, and removed only after that write
//! succeeds. Every Security framework call runs off the async runtime's threads.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use hyperbox_core::contract::model::AccountId;
use hyperbox_core::contract::{BoxFuture, Error, Result};
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::secrets::{SecretKind, Secrets};

/// The service of every item: the app ID of this profile (a dev profile has its own, so it never
/// reads the release app's secrets).
const SERVICE: &str = hyperbox_core::profile::APP_ID;
/// The account name of the single consolidated Keychain item. Legacy per-secret items always
/// contain `/` (`<account id>/<kind>`), so this name never collides with them.
const VAULT_ACCOUNT: &str = "secrets";
/// Schema version of the consolidated Keychain payload.
const VAULT_VERSION: u32 = 1;
/// The Security framework's "item not found".
const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

pub struct Keychain {
    vault: VaultKeychain<OsKeychain>,
}

impl Keychain {
    /// The Keychain is part of macOS: connecting cannot fail.
    pub async fn connect() -> Result<Self> {
        Ok(Self {
            vault: VaultKeychain::new(OsKeychain),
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

/// The key of one secret inside the consolidated vault, and the legacy item's account name.
/// Never change it: stored secrets use it.
fn account_name(account: AccountId, kind: SecretKind) -> String {
    format!("{}/{}", account.0, kind.name())
}

fn keychain_error(what: &str, e: security_framework::base::Error) -> Error {
    Error::Storage(format!("the Keychain could not {what}: {e}"))
}

/// Low-level generic-password operations, abstracted for deterministic unit tests that never touch
/// the developer's login keychain.
trait KeychainStore: Send + Sync + 'static {
    /// Reads one item; `Ok(None)` when the item does not exist.
    fn get(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>>;
    /// Creates or replaces one item in place.
    fn set(&self, account: &str, bytes: &[u8]) -> Result<()>;
    /// Deletes one item; missing item is `Ok(())`.
    fn delete(&self, account: &str) -> Result<()>;
}

struct OsKeychain;

impl KeychainStore for OsKeychain {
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

#[derive(Default)]
struct Vault {
    entries: BTreeMap<String, String>,
}

impl Drop for Vault {
    fn drop(&mut self) {
        for value in self.entries.values_mut() {
            value.zeroize();
        }
    }
}

#[derive(Serialize)]
struct WireVault<'a> {
    v: u32,
    secrets: &'a BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct ParsedVault {
    v: u32,
    secrets: BTreeMap<String, String>,
}

fn encode_vault(entries: &BTreeMap<String, String>) -> Result<Zeroizing<Vec<u8>>> {
    let bytes = serde_json::to_vec(&WireVault {
        v: VAULT_VERSION,
        secrets: entries,
    })
    .map_err(|e| Error::Storage(format!("the Keychain payload could not be encoded: {e}")))?;
    Ok(Zeroizing::new(bytes))
}

fn decode_vault(bytes: &[u8]) -> Result<Vault> {
    let parsed: ParsedVault = serde_json::from_slice(bytes).map_err(|_| {
        Error::Storage("the consolidated secrets item in the Keychain is not readable".into())
    })?;
    if parsed.v != VAULT_VERSION {
        return Err(Error::Storage(
            "the consolidated secrets item in the Keychain uses an unsupported version".into(),
        ));
    }
    Ok(Vault {
        entries: parsed.secrets,
    })
}

struct VaultState<S: KeychainStore> {
    store: S,
    /// Cached consolidated vault after the first successful read, so loading multiple accounts
    /// reads the Keychain item at most once per session.
    cache: Option<Vault>,
    /// Legacy `<account id>/<kind>` keys already confirmed absent in this session.
    absent_legacy: HashSet<String>,
}

impl<S: KeychainStore> VaultState<S> {
    /// Loads the consolidated vault into `self.cache` if not yet cached. Any error other than
    /// item-not-found (for example denied access, locked keychain, or corrupt JSON) fails without
    /// populating an empty cache, so a later write never overwrites unreadable secrets.
    fn ensure_loaded(&mut self) -> Result<&mut Vault> {
        if self.cache.is_none() {
            let vault = match self.store.get(VAULT_ACCOUNT)? {
                Some(bytes) => decode_vault(&bytes)?,
                None => Vault::default(),
            };
            self.cache = Some(vault);
        }
        Ok(self.cache.as_mut().expect("vault cache populated"))
    }

    fn persist_entries(&self, entries: &BTreeMap<String, String>) -> Result<()> {
        if entries.is_empty() {
            self.store.delete(VAULT_ACCOUNT)
        } else {
            let encoded = encode_vault(entries)?;
            self.store.set(VAULT_ACCOUNT, &encoded)
        }
    }

    /// Writes one entry to the consolidated item and updates the in-memory cache only on success.
    fn put(&mut self, key: &str, secret: &str) -> Result<()> {
        let mut next = Vault {
            entries: self.ensure_loaded()?.entries.clone(),
        };
        next.entries.insert(key.to_owned(), secret.to_owned());
        let encoded = encode_vault(&next.entries)?;
        self.store.set(VAULT_ACCOUNT, &encoded)?;
        if let Some(mut old) = self
            .cache
            .as_mut()
            .expect("vault cache populated")
            .entries
            .insert(key.to_owned(), secret.to_owned())
        {
            old.zeroize();
        }
        Ok(())
    }

    fn store_secret(&mut self, key: String, secret: Zeroizing<String>) -> Result<()> {
        self.put(&key, &secret)?;
        // Remove any stale legacy per-secret item now that the consolidated item holds the new
        // secret. Failure here is non-fatal because reads always prefer the consolidated item.
        if !self.absent_legacy.contains(&key) {
            match self.store.delete(&key) {
                Ok(()) => {
                    self.absent_legacy.insert(key);
                }
                Err(e) => {
                    log::warn!("could not remove a legacy Keychain item after saving: {e}");
                }
            }
        }
        Ok(())
    }

    fn load_secret(&mut self, key: String, kind: SecretKind) -> Result<Option<String>> {
        if let Some(found) = self.ensure_loaded()?.entries.get(&key).cloned() {
            return Ok(Some(found));
        }
        if self.absent_legacy.contains(&key) {
            return Ok(None);
        }
        let Some(bytes) = self.store.get(&key)? else {
            self.absent_legacy.insert(key);
            return Ok(None);
        };
        let secret = Zeroizing::new(String::from_utf8(bytes.to_vec()).map_err(|_| {
            Error::Storage(format!("the {} in the Keychain is not text", kind.name()))
        })?);
        // Save into the consolidated item BEFORE deleting the legacy item so an interrupted write
        // never loses the secret.
        self.put(&key, &secret)?;
        match self.store.delete(&key) {
            Ok(()) => {
                self.absent_legacy.insert(key);
            }
            Err(e) => {
                log::warn!("could not remove a migrated Keychain item: {e}");
            }
        }
        Ok(Some((*secret).clone()))
    }

    fn delete_secret(&mut self, key: String) -> Result<()> {
        let present = self.ensure_loaded()?.entries.contains_key(&key);
        if present {
            let mut next = self
                .cache
                .as_ref()
                .expect("vault cache populated")
                .entries
                .clone();
            next.remove(&key);
            let result = self.persist_entries(&next);
            for value in next.values_mut() {
                value.zeroize();
            }
            result?;
            if let Some(mut old) = self
                .cache
                .as_mut()
                .expect("vault cache populated")
                .entries
                .remove(&key)
            {
                old.zeroize();
            }
        }
        // Always delete any unmigrated legacy item too, propagating real errors so a deleted
        // secret cannot silently come back on the next load.
        if !self.absent_legacy.contains(&key) {
            self.store.delete(&key)?;
            self.absent_legacy.insert(key);
        }
        Ok(())
    }
}

struct VaultKeychain<S: KeychainStore> {
    state: Arc<Mutex<VaultState<S>>>,
}

impl<S: KeychainStore> VaultKeychain<S> {
    fn new(store: S) -> Self {
        Self {
            state: Arc::new(Mutex::new(VaultState {
                store,
                cache: None,
                absent_legacy: HashSet::new(),
            })),
        }
    }

    async fn blocking<T: Send + 'static>(
        state: Arc<Mutex<VaultState<S>>>,
        work: impl FnOnce(&mut VaultState<S>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        tokio::task::spawn_blocking(move || {
            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            work(&mut guard)
        })
        .await
        .map_err(|e| Error::Storage(format!("the Keychain call did not finish: {e}")))?
    }
}

impl<S: KeychainStore> Secrets for VaultKeychain<S> {
    fn store<'a>(
        &'a self,
        account: AccountId,
        kind: SecretKind,
        secret: &'a str,
    ) -> BoxFuture<'a, Result<()>> {
        let state = Arc::clone(&self.state);
        let key = account_name(account, kind);
        let secret = Zeroizing::new(secret.to_owned());
        Box::pin(Self::blocking(state, move |vault| {
            vault.store_secret(key, secret)
        }))
    }

    fn load(&self, account: AccountId, kind: SecretKind) -> BoxFuture<'_, Result<Option<String>>> {
        let state = Arc::clone(&self.state);
        let key = account_name(account, kind);
        Box::pin(Self::blocking(state, move |vault| {
            vault.load_secret(key, kind)
        }))
    }

    fn delete(&self, account: AccountId, kind: SecretKind) -> BoxFuture<'_, Result<()>> {
        let state = Arc::clone(&self.state);
        let key = account_name(account, kind);
        Box::pin(Self::blocking(state, move |vault| vault.delete_secret(key)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::secrets::INSTALL_SECRETS;

    #[derive(Default)]
    struct FakeInner {
        items: BTreeMap<String, Vec<u8>>,
        fail_get: HashSet<String>,
        fail_set: HashSet<String>,
        fail_delete: HashSet<String>,
    }

    #[derive(Clone, Default)]
    struct FakeStore {
        inner: Arc<Mutex<FakeInner>>,
        gets: Arc<AtomicUsize>,
        sets: Arc<AtomicUsize>,
        deletes: Arc<AtomicUsize>,
    }

    impl FakeStore {
        fn insert_raw(&self, account: &str, bytes: &[u8]) {
            self.inner
                .lock()
                .unwrap()
                .items
                .insert(account.to_owned(), bytes.to_vec());
        }

        fn keys(&self) -> Vec<String> {
            self.inner.lock().unwrap().items.keys().cloned().collect()
        }

        fn raw(&self, account: &str) -> Option<Vec<u8>> {
            self.inner.lock().unwrap().items.get(account).cloned()
        }

        fn gets(&self) -> usize {
            self.gets.load(Ordering::SeqCst)
        }

        fn reset_counts(&self) {
            self.gets.store(0, Ordering::SeqCst);
            self.sets.store(0, Ordering::SeqCst);
            self.deletes.store(0, Ordering::SeqCst);
        }
    }

    impl KeychainStore for FakeStore {
        fn get(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
            self.gets.fetch_add(1, Ordering::SeqCst);
            let guard = self.inner.lock().unwrap();
            if guard.fail_get.contains(account) {
                return Err(Error::Storage("simulated keychain read failure".into()));
            }
            Ok(guard.items.get(account).cloned().map(Zeroizing::new))
        }

        fn set(&self, account: &str, bytes: &[u8]) -> Result<()> {
            self.sets.fetch_add(1, Ordering::SeqCst);
            let mut guard = self.inner.lock().unwrap();
            if guard.fail_set.contains(account) {
                return Err(Error::Storage("simulated keychain write failure".into()));
            }
            guard.items.insert(account.to_owned(), bytes.to_vec());
            Ok(())
        }

        fn delete(&self, account: &str) -> Result<()> {
            self.deletes.fetch_add(1, Ordering::SeqCst);
            let mut guard = self.inner.lock().unwrap();
            if guard.fail_delete.contains(account) {
                return Err(Error::Storage("simulated keychain delete failure".into()));
            }
            guard.items.remove(account);
            Ok(())
        }
    }

    #[tokio::test]
    async fn all_secrets_live_in_one_item_and_load_with_one_read_after_restart() {
        let store = FakeStore::default();
        let first = VaultKeychain::new(store.clone());

        for id in 1..=4 {
            first
                .store(AccountId(id), SecretKind::Password, &format!("pw-{id}"))
                .await
                .unwrap();
        }
        first
            .store(INSTALL_SECRETS, SecretKind::BookingKey, "booking-key")
            .await
            .unwrap();

        // Exactly one item in the Keychain for all five secrets.
        assert_eq!(store.keys(), [VAULT_ACCOUNT]);

        // Cold restart (new Keychain instance): reading all five secrets reads the Keychain once.
        store.reset_counts();
        let reopened = VaultKeychain::new(store.clone());
        for id in 1..=4 {
            assert_eq!(
                reopened
                    .load(AccountId(id), SecretKind::Password)
                    .await
                    .unwrap()
                    .as_deref(),
                Some(format!("pw-{id}").as_str())
            );
        }
        assert_eq!(
            reopened
                .load(INSTALL_SECRETS, SecretKind::BookingKey)
                .await
                .unwrap()
                .as_deref(),
            Some("booking-key")
        );
        assert_eq!(store.gets(), 1);
    }

    #[tokio::test]
    async fn legacy_items_migrate_on_load_without_losing_data_on_interrupted_write() {
        let store = FakeStore::default();
        store.insert_raw("1/password", b"legacy-pw-1");
        store.insert_raw("2/refresh-token", b"legacy-rt-2");
        store.insert_raw("0/booking-api-key", b"legacy-booking");

        // Inject a write failure on the consolidated item during the first migration attempt.
        store
            .inner
            .lock()
            .unwrap()
            .fail_set
            .insert(VAULT_ACCOUNT.to_owned());
        let kc = VaultKeychain::new(store.clone());
        let err = kc.load(AccountId(1), SecretKind::Password).await;
        assert!(matches!(err, Err(Error::Storage(_))));
        // The legacy item must still be intact.
        assert_eq!(
            store.raw("1/password").as_deref(),
            Some(b"legacy-pw-1".as_slice())
        );
        assert_eq!(store.raw(VAULT_ACCOUNT), None);

        // Clear the write fault and retry: all three migrate cleanly and legacy items are removed.
        store.inner.lock().unwrap().fail_set.clear();
        assert_eq!(
            kc.load(AccountId(1), SecretKind::Password)
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-pw-1")
        );
        assert_eq!(
            kc.load(AccountId(2), SecretKind::RefreshToken)
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-rt-2")
        );
        assert_eq!(
            kc.load(INSTALL_SECRETS, SecretKind::BookingKey)
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-booking")
        );
        assert_eq!(store.keys(), [VAULT_ACCOUNT]);

        // After restart, all migrated secrets come from one read of the single item.
        store.reset_counts();
        let reopened = VaultKeychain::new(store.clone());
        assert_eq!(
            reopened
                .load(AccountId(1), SecretKind::Password)
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-pw-1")
        );
        assert_eq!(
            reopened
                .load(AccountId(2), SecretKind::RefreshToken)
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-rt-2")
        );
        assert_eq!(
            reopened
                .load(INSTALL_SECRETS, SecretKind::BookingKey)
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-booking")
        );
        assert_eq!(store.gets(), 1);
    }

    #[tokio::test]
    async fn store_and_delete_clean_up_legacy_items_and_delete_empty_vault() {
        let store = FakeStore::default();
        store.insert_raw("1/password", b"old-legacy");
        store.insert_raw("2/password", b"other-legacy");
        let kc = VaultKeychain::new(store.clone());

        // Overwriting an unmigrated legacy secret removes the legacy item.
        kc.store(AccountId(1), SecretKind::Password, "new-pw")
            .await
            .unwrap();
        assert_eq!(store.raw("1/password"), None);
        assert_eq!(
            kc.load(AccountId(1), SecretKind::Password)
                .await
                .unwrap()
                .as_deref(),
            Some("new-pw")
        );

        // Deleting an unmigrated legacy secret removes it even when not in the vault.
        kc.delete(AccountId(2), SecretKind::Password).await.unwrap();
        assert_eq!(store.raw("2/password"), None);
        assert_eq!(
            kc.load(AccountId(2), SecretKind::Password).await.unwrap(),
            None
        );

        // Deleting the last secret removes the consolidated item too.
        kc.delete(AccountId(1), SecretKind::Password).await.unwrap();
        assert!(store.keys().is_empty());
        assert_eq!(
            kc.load(AccountId(1), SecretKind::Password).await.unwrap(),
            None
        );
        // Deleting again is idempotent.
        kc.delete(AccountId(1), SecretKind::Password).await.unwrap();
    }

    #[tokio::test]
    async fn failed_legacy_delete_is_reported_so_deleted_secret_cannot_resurrect() {
        let store = FakeStore::default();
        store.insert_raw("3/password", b"stale");
        store
            .inner
            .lock()
            .unwrap()
            .fail_delete
            .insert("3/password".to_owned());
        let kc = VaultKeychain::new(store.clone());

        let err = kc.delete(AccountId(3), SecretKind::Password).await;
        assert!(matches!(err, Err(Error::Storage(_))));
    }

    #[tokio::test]
    async fn corrupt_or_denied_vault_is_never_overwritten_by_store_or_delete() {
        let store = FakeStore::default();
        store.insert_raw(VAULT_ACCOUNT, b"{not valid json");
        let kc = VaultKeychain::new(store.clone());

        assert!(matches!(
            kc.load(AccountId(1), SecretKind::Password).await,
            Err(Error::Storage(_))
        ));
        assert!(matches!(
            kc.store(AccountId(1), SecretKind::Password, "pw").await,
            Err(Error::Storage(_))
        ));
        assert!(matches!(
            kc.delete(AccountId(1), SecretKind::Password).await,
            Err(Error::Storage(_))
        ));
        assert_eq!(
            store.raw(VAULT_ACCOUNT).as_deref(),
            Some(b"{not valid json".as_slice())
        );

        // A denied read (user clicked Deny) also never overwrites the existing vault.
        let denied = FakeStore::default();
        let valid = encode_vault(&BTreeMap::from([("1/password".into(), "keep".into())])).unwrap();
        denied.insert_raw(VAULT_ACCOUNT, &valid);
        denied
            .inner
            .lock()
            .unwrap()
            .fail_get
            .insert(VAULT_ACCOUNT.to_owned());
        let kc = VaultKeychain::new(denied.clone());
        assert!(matches!(
            kc.store(AccountId(2), SecretKind::Password, "pw2").await,
            Err(Error::Storage(_))
        ));
        assert_eq!(denied.raw(VAULT_ACCOUNT).as_deref(), Some(valid.as_slice()));
    }

    #[tokio::test]
    async fn concurrent_stores_do_not_lose_updates() {
        let store = FakeStore::default();
        let kc = Arc::new(VaultKeychain::new(store.clone()));
        let mut tasks = Vec::new();
        for id in 1..=12 {
            let kc = Arc::clone(&kc);
            tasks.push(tokio::spawn(async move {
                kc.store(AccountId(id), SecretKind::Password, &format!("pw-{id}"))
                    .await
                    .unwrap();
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }
        let reopened = VaultKeychain::new(store);
        for id in 1..=12 {
            assert_eq!(
                reopened
                    .load(AccountId(id), SecretKind::Password)
                    .await
                    .unwrap()
                    .as_deref(),
                Some(format!("pw-{id}").as_str())
            );
        }
    }

    #[test]
    fn hostile_vault_bytes_never_panic_and_reject_unknown_versions() {
        for bad in [
            b"".as_slice(),
            b"null",
            b"{}",
            b"{\"v\":2,\"secrets\":{}}",
            b"{\"v\":1,\"secrets\":\"nope\"}",
            b"\xff\xfe\xfd",
        ] {
            assert!(matches!(decode_vault(bad), Err(Error::Storage(_))));
        }
    }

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

    #[test]
    fn the_item_names_the_account_and_the_kind() {
        assert_eq!(
            account_name(AccountId(7), SecretKind::Password),
            "7/password"
        );
        assert_eq!(
            account_name(AccountId(7), SecretKind::RefreshToken),
            "7/refresh-token"
        );
        assert_eq!(SERVICE, hyperbox_core::profile::APP_ID);
        assert!(!VAULT_ACCOUNT.contains('/'));
    }
}
