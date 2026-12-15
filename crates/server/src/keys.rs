// SPDX-License-Identifier: LicenseRef-Proprietary
//! The keys of model providers (`PROV-key`): the port to the device's
//! keychain, its fake, and which key a provider's calls use. The person
//! writes a key in the app's own field and it goes straight to the keychain;
//! the model door alone reads it back. The app brings the keychain; the hub,
//! which a browser reaches over HTTP, has none.

use crate::registry::{Env, wire_profile};
use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use thread_flow_protocol::{KeyState, Secret};
use thread_flow_service::resources::ProviderProfile;

/// Where a device keeps secrets: one for each account's name.
pub trait Keychain: Send + Sync {
    /// The secret `account` has, or none.
    ///
    /// # Errors
    ///
    /// When the keychain refuses.
    fn read(&self, account: &str) -> io::Result<Option<Secret>>;

    /// Whether `account` has a secret. It does not read the secret, so the
    /// device asks the person nothing.
    ///
    /// # Errors
    ///
    /// When the keychain refuses.
    fn holds(&self, account: &str) -> io::Result<bool>;

    /// Keeps `secret` for `account`, in place of the one it had.
    ///
    /// # Errors
    ///
    /// When the keychain refuses.
    fn keep(&self, account: &str, secret: &Secret) -> io::Result<()>;

    /// Removes the secret of `account`; nothing when it has none.
    ///
    /// # Errors
    ///
    /// When the keychain refuses.
    fn remove(&self, account: &str) -> io::Result<()>;
}

/// The fake keychain: it keeps secrets in memory, and can be told to refuse.
#[derive(Debug, Default)]
pub struct MemoryKeychain {
    held: Mutex<BTreeMap<String, Secret>>,
    refuses: bool,
}

impl MemoryKeychain {
    /// An empty keychain.
    #[must_use]
    pub fn new() -> MemoryKeychain {
        MemoryKeychain::default()
    }

    /// A keychain that refuses everything, as a locked one does.
    #[must_use]
    pub fn refusing() -> MemoryKeychain {
        MemoryKeychain {
            refuses: true,
            ..MemoryKeychain::default()
        }
    }

    /// The accounts that have a secret, in the order of their names.
    #[must_use]
    pub fn accounts(&self) -> Vec<String> {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }

    fn with<T>(&self, work: impl FnOnce(&mut BTreeMap<String, Secret>) -> T) -> io::Result<T> {
        if self.refuses {
            return Err(io::Error::other("the keychain refused: it is locked"));
        }
        Ok(work(
            &mut self.held.lock().unwrap_or_else(PoisonError::into_inner),
        ))
    }
}

impl Keychain for MemoryKeychain {
    fn read(&self, account: &str) -> io::Result<Option<Secret>> {
        self.with(|held| held.get(account).cloned())
    }

    fn holds(&self, account: &str) -> io::Result<bool> {
        self.with(|held| held.contains_key(account))
    }

    fn keep(&self, account: &str, secret: &Secret) -> io::Result<()> {
        self.with(|held| {
            held.insert(account.to_owned(), secret.clone());
        })
    }

    fn remove(&self, account: &str) -> io::Result<()> {
        self.with(|held| {
            held.remove(account);
        })
    }
}

/// Which key each provider's calls use: the first variable its profile names
/// that is set, else the one kept in the keychain.
#[derive(Clone)]
pub struct Keys {
    env: Env,
    chain: Option<Arc<dyn Keychain>>,
}

impl Keys {
    /// The keys of `env`, and of `chain` when the program has a keychain.
    #[must_use]
    pub fn new(env: Env, chain: Option<Arc<dyn Keychain>>) -> Keys {
        Keys { env, chain }
    }

    /// The environment the keys come from, for the address a profile names.
    #[must_use]
    pub fn env(&self) -> &Env {
        &self.env
    }

    /// The key for the calls of `profile`, or none.
    ///
    /// # Errors
    ///
    /// When the keychain refuses.
    pub(crate) fn of(&self, profile: &ProviderProfile) -> io::Result<Option<Secret>> {
        match (self.named(profile), &self.chain) {
            (Some(key), _) => Ok(Some(Secret::new(key))),
            (None, Some(chain)) => chain.read(&self.account(profile)),
            (None, None) => Ok(None),
        }
    }

    /// What there is for `profile`, for the person to see. A keychain that
    /// does not answer holds nothing a call could use.
    #[must_use]
    pub fn state(&self, profile: &ProviderProfile) -> KeyState {
        if !profile.hosted && profile.key_env.is_empty() {
            KeyState::NotNeeded
        } else if self.named(profile).is_some() {
            KeyState::Environment
        } else if let Some(chain) = &self.chain {
            if chain.holds(&self.account(profile)).unwrap_or(false) {
                KeyState::Kept
            } else {
                KeyState::None
            }
        } else {
            KeyState::NoKeychain
        }
    }

    /// The words for a person whose provider has no key: what to do.
    #[must_use]
    pub fn missing(&self, profile: &ProviderProfile) -> String {
        if self.chain.is_some() {
            format!("no key for {}: enter it in Settings", profile.id)
        } else {
            format!(
                "no key for {}: set {}",
                profile.id,
                profile.key_env.join(" or ")
            )
        }
    }

    /// Keeps `key` for `profile`, in place of the one it had.
    ///
    /// # Errors
    ///
    /// When the keychain refuses, or the program has none.
    pub fn keep(&self, profile: &ProviderProfile, key: &Secret) -> io::Result<()> {
        self.keychain()?.keep(&self.account(profile), key)
    }

    /// Removes the key kept for `profile`.
    ///
    /// # Errors
    ///
    /// When the keychain refuses, or the program has none.
    pub fn remove(&self, profile: &ProviderProfile) -> io::Result<()> {
        self.keychain()?.remove(&self.account(profile))
    }

    fn keychain(&self) -> io::Result<&Arc<dyn Keychain>> {
        self.chain.as_ref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                "this program has no keychain; the app keeps keys",
            )
        })
    }

    /// The key the environment holds for `profile`.
    fn named(&self, profile: &ProviderProfile) -> Option<String> {
        profile
            .key_env
            .iter()
            .find_map(|name| (self.env)(name).filter(|key| !key.is_empty()))
    }

    /// The name a profile's key has in the keychain. It holds the address,
    /// so a key is sent only to the host it was entered for: a profile that
    /// is pointed at another host has no key until the person enters one.
    fn account(&self, profile: &ProviderProfile) -> String {
        let at = wire_profile(profile, self.env.as_ref()).base_url;
        format!("{} at {at}", profile.id)
    }
}
