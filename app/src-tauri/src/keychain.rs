// SPDX-License-Identifier: LicenseRef-Proprietary
//! The device's own keychain, where the app keeps the keys of model
//! providers (`PROV-key`). No test runs this file's adapter: a test uses the
//! fake, and never the keychain of the person whose device it is.

use std::sync::Arc;
use thread_flow_server::keys::Keychain;

/// The keychain of this device, or none where thread-flow knows no keychain.
#[must_use]
pub fn of_the_device() -> Option<Arc<dyn Keychain>> {
    #[cfg(target_os = "macos")]
    return Some(Arc::new(macos::Login));
    #[cfg(not(target_os = "macos"))]
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use security_framework::base::Error;
    use security_framework::item::{ItemClass, ItemSearchOptions};
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    use std::io;
    use thread_flow_protocol::Secret;
    use thread_flow_server::keys::Keychain;

    /// The name every item of this program has in the keychain.
    const SERVICE: &str = "Thread Flow";

    /// `errSecItemNotFound`.
    const NOT_FOUND: i32 = -25300;

    /// The login keychain of the person who is signed in.
    pub struct Login;

    /// `done`, with an item that is not there as none.
    fn found<T>(done: Result<T, Error>) -> io::Result<Option<T>> {
        match done {
            Ok(value) => Ok(Some(value)),
            Err(err) if err.code() == NOT_FOUND => Ok(None),
            Err(err) => Err(io::Error::other(format!("the keychain refused: {err}"))),
        }
    }

    impl Keychain for Login {
        fn read(&self, account: &str) -> io::Result<Option<Secret>> {
            found(get_generic_password(SERVICE, account))?
                .map(|bytes| {
                    String::from_utf8(bytes).map(Secret::new).map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidData, "the kept key is not text")
                    })
                })
                .transpose()
        }

        fn holds(&self, account: &str) -> io::Result<bool> {
            let items = ItemSearchOptions::new()
                .class(ItemClass::generic_password())
                .service(SERVICE)
                .account(account)
                .load_attributes(true)
                .search();
            Ok(found(items)?.is_some_and(|items| !items.is_empty()))
        }

        fn keep(&self, account: &str, secret: &Secret) -> io::Result<()> {
            set_generic_password(SERVICE, account, secret.reveal().as_bytes())
                .map_err(|err| io::Error::other(format!("the keychain refused: {err}")))
        }

        fn remove(&self, account: &str) -> io::Result<()> {
            found(delete_generic_password(SERVICE, account)).map(|_| ())
        }
    }
}
