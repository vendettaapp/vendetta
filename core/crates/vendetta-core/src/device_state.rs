//! What belongs to the device and not to a library: who the stored logins belong to, and whether backups are sealed.
//!
//! The device has one login for each tracker and one password for each server, but it can have several libraries. When another library is
//! opened, in whatever way, its changes must not go to somebody else's account, and a password must not go to another address. So this file next
//! to the libraries says whose they are, and each library is compared with it when it is opened.

use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::Vendetta;
use crate::backup::sealing::IS_SEALED_SETTING;
use crate::error::{CoreError, Result};
use crate::log::LogArea;
use crate::sources::servers::SourceServer;

const FILE_NAME: &str = "device.json";
/// A login that belongs to nobody known. Differs from every id.
const UNKNOWN: &str = "";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct DeviceState {
    /// The id of the account that is signed in, by tracker.
    logins: BTreeMap<String, String>,
    /// The addresses and the user that the password of a server was entered for, by the server's id.
    servers: BTreeMap<String, String>,
    /// `None` before the first library was opened.
    seals_backups: Option<bool>,
    /// The id of the library that was opened last, for when it can't be opened.
    pub library: Option<String>,
    /// The library that the copies in a folder of the user belong to if their names have no id, which is how they were called before 0.1.3.
    pub unnamed_copies: Option<String>,
}

/// `None` if the file is damaged. Without a file, this is the first start of a version that has one.
fn load(folder: &Path) -> Result<Option<DeviceState>> {
    match fs::read(folder.join(FILE_NAME)) {
        Ok(text) => Ok(serde_json::from_slice(&text).ok()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Some(DeviceState::default())),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn read_device_state(folder: &Path) -> DeviceState {
    load(folder).ok().flatten().unwrap_or_default()
}

fn access_of(server: &SourceServer) -> String {
    [Some(&server.url), server.remote_url.as_ref(), server.user_name.as_ref()].map(|part| part.map_or("", String::as_str)).join("\n")
}

impl Vendetta {
    /// `change` also gets whether the file was damaged, so that nothing is known.
    fn change_device_state(&self, change: impl FnOnce(&mut DeviceState, bool) -> Result<()>) -> Result<()> {
        static LOCK: Mutex<()> = Mutex::new(());
        let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old = load(self.data_dir())?;
        let mut state = old.clone().unwrap_or_default();
        change(&mut state, old.is_none())?;
        if Some(&state) != old.as_ref() {
            let (file, draft) = (self.data_dir().join(FILE_NAME), self.data_dir().join(format!("{FILE_NAME}.draft")));
            // Otherwise, the file could be empty after the battery ran out.
            let mut writer = fs::File::create(&draft)?;
            writer.write_all(&serde_json::to_vec(&state).map_err(CoreError::internal)?)?;
            writer.sync_all()?;
            fs::rename(draft, file)?;
        }
        Ok(())
    }
    /// Called before a new login is saved, with `None` as long as it isn't known whose it is.
    pub(crate) fn record_login(&self, tracker: &str, account: Option<&str>) -> Result<()> {
        self.change_device_state(|state, _| {
            state.logins.insert(tracker.to_owned(), account.unwrap_or(UNKNOWN).to_owned());
            Ok(())
        })
    }
    /// After its login was deleted.
    pub(crate) fn forget_login(&self, tracker: &str) -> Result<()> {
        self.change_device_state(|state, _| {
            state.logins.remove(tracker);
            Ok(())
        })
    }
    pub(crate) fn record_server_access(&self, server: &SourceServer) -> Result<()> {
        self.change_device_state(|state, _| {
            state.servers.insert(server.id.clone(), if server.is_disconnected { UNKNOWN.to_owned() } else { access_of(server) });
            Ok(())
        })
    }
    pub(crate) fn record_backup_sealing(&self, is_sealed: bool) -> Result<()> {
        self.change_device_state(|state, _| {
            state.seals_backups = Some(is_sealed);
            Ok(())
        })
    }
    /// Whether the login on this device is certainly for the account of this library. Without that, nothing may be sent.
    pub(crate) fn has_own_login(&self, tracker: &str) -> Result<bool> {
        let account = self.store.account(tracker)?;
        Ok(account.is_some_and(|account| read_device_state(self.data_dir()).logins.get(tracker) == Some(&account.id)))
    }
    /// The password of a server, unless it was entered for another address or user.
    pub(crate) fn server_password(&self, server: &SourceServer) -> Option<String> {
        let access = read_device_state(self.data_dir()).servers.remove(&server.id);
        self.platform.secret(server.secret_key()).filter(|_| access.is_none_or(|access| access == access_of(server)))
    }

    /// Makes this library fit the device after it was opened: signs out where somebody else is signed in, and disconnects servers whose
    /// password is for another address.
    pub(crate) fn match_device_state(&self) -> Result<()> {
        self.change_device_state(|state, was_damaged| {
            for tracker in self.store.trackers()? {
                let account = self.store.account(&tracker.id)?;
                // There can be a login that this library knows nothing of.
                let of_login = state.logins.entry(tracker.id.clone()).or_insert_with(|| account.as_ref().filter(|_| !was_damaged).map_or(UNKNOWN.to_owned(), |a| a.id.clone()));
                if account.is_some_and(|account| account.id != *of_login) {
                    self.platform.log_note(LogArea::Trackers, format!("Signed out of {} in this library, because the login is for another account", tracker.id));
                    self.store.remove_account(&tracker.id)?;
                }
            }
            for server in self.saved_servers()?.into_iter().filter(|s| !s.is_disconnected) {
                let access = access_of(&server);
                if *state.servers.entry(server.id.clone()).or_insert_with(|| if was_damaged { UNKNOWN.to_owned() } else { access.clone() }) != access {
                    self.save_server(SourceServer { is_disconnected: true, ..server })?;
                }
            }
            let is_sealed = self.has_backup_password()?;
            if *state.seals_backups.get_or_insert(is_sealed) != is_sealed {
                self.store.set_setting(IS_SEALED_SETTING, (!is_sealed).then_some("1"))?;
            }
            // Last, because it can be written for the first time here, and that must not keep the rest from being compared.
            match self.library_id() {
                Ok(library) => {
                    if state.unnamed_copies.is_none() && !self.store.is_empty()? {
                        state.unnamed_copies = Some(library.clone());
                    }
                    state.library = Some(library);
                }
                Err(e) => self.platform.log_problem(LogArea::Library, format!("The library has no id: {}", e.log_text())),
            }
            Ok(())
        })
    }
    /// Before `other` is opened instead of this library. A login that isn't known by now can be anybody's.
    pub(crate) fn prepare_device_state_for(&self, other: &Vendetta) -> Result<()> {
        self.change_device_state(|state, _| {
            for tracker in self.store.trackers()? {
                if let Some(account) = self.store.account(&tracker.id)? {
                    state.logins.entry(tracker.id).or_insert(account.id);
                }
            }
            for server in self.saved_servers()?.into_iter().filter(|s| !s.is_disconnected) {
                state.servers.entry(server.id.clone()).or_insert_with(|| access_of(&server));
            }
            for tracker in other.store.trackers()? {
                state.logins.entry(tracker.id).or_default();
            }
            for server in other.saved_servers()? {
                state.servers.entry(server.id).or_default();
            }
            Ok(())
        })
    }
}
