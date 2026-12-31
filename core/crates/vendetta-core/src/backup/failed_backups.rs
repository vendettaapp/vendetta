//! Remembers since when the automatic backups or their copies in the user's folder fail, so that Settings can say so.

use serde::{Deserialize, Serialize};

use crate::log::LogArea;
use crate::Vendetta;
use crate::error::{CoreError, Result};
use crate::settings::options::BackupInterval;
use crate::store::now;
use crate::t;

// These are only there while something fails.
const AUTOMATIC_FAILURE_KEY: &str = "backup-failure";
const COPY_FAILURE_KEY: &str = "backup-copy-failure";
const SERVER_FAILURE_KEY: &str = "backup-server-failure";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum BackupFailureReason {
    /// The device has no space for the automatic backup.
    DeviceFull,
    /// Any other error with the automatic backup.
    Unexpected,
    /// The copies need the password.
    PasswordMissing,
    /// The folder is gone, or the app may not write to it anymore.
    FolderUnavailable,
    /// The folder has no space for the copy.
    StorageFull,
    /// The server doesn't answer, or only with an error.
    ServerUnreachable,
    ServerFull,
    LoginRefused,
    /// The secure storage lost the login of the server, or the library is from another device.
    LoginMissing,
    /// The folder isn't on the server and can't be created.
    ServerFolderMissing,
    /// Whatever is at the address can't save files.
    NoWebdav,
}
impl BackupFailureReason {
    pub fn text(self) -> &'static str {
        match self {
            Self::DeviceFull => t::backup::NO_SPACE_FOR_BACKUPS,
            Self::Unexpected => t::backup::BACKUP_FAILS_UNEXPECTEDLY,
            Self::PasswordMissing => t::backup::COPIES_NEED_PASSWORD,
            Self::FolderUnavailable => t::backup::FOLDER_IS_UNAVAILABLE,
            Self::StorageFull => t::backup::NO_SPACE_FOR_COPIES,
            Self::ServerUnreachable => t::backup::SERVER_IS_UNREACHABLE,
            Self::ServerFull => t::backup::SERVER_IS_FULL,
            Self::LoginRefused => t::backup::SERVER_REFUSES_LOGIN,
            Self::LoginMissing => t::backup::SERVER_LOGIN_IS_MISSING,
            Self::ServerFolderMissing => t::backup::SERVER_FOLDER_IS_MISSING,
            Self::NoWebdav => t::backup::NO_WEBDAV,
        }
        .get()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct StoredBackupFailure {
    since: i64,
    reason: BackupFailureReason,
}

/// Shown in the backup settings until it works again.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BackupFailure {
    /// The time of the first failure, in seconds since 1970.
    pub since: i64,
    /// A sentence that says why the last attempt failed, and what the user can do about it.
    pub reason: String,
}
impl From<StoredBackupFailure> for BackupFailure {
    fn from(f: StoredBackupFailure) -> Self {
        Self { since: f.since, reason: f.reason.text().to_owned() }
    }
}

#[uniffi::export]
impl Vendetta {
    /// The apps copy the files, because only they have access to the folder. They call this after each copy with the error if it failed, and
    /// without one if the user selects another folder or none.
    pub fn record_backup_copy(&self, error: Option<CoreError>) -> Result<()> {
        let Some(error) = error else { return self.store_backup_failure(COPY_FAILURE_KEY, None) };
        self.platform.log_problem(LogArea::Backups, format!("Backups couldn't be copied to the folder of the user: {}", error.log_text()));
        let reason = match error {
            CoreError::StorageFull => BackupFailureReason::StorageFull,
            _ if self.is_backup_password_missing()? => BackupFailureReason::PasswordMissing,
            _ => BackupFailureReason::FolderUnavailable,
        };
        self.record_copy_failure(COPY_FAILURE_KEY, reason, now())
    }
    pub fn backup_copy_failure(&self) -> Result<Option<BackupFailure>> {
        Ok(self.stored_backup_failure(COPY_FAILURE_KEY)?.map(Into::into))
    }
    /// Nothing while automatic backups are turned off.
    pub fn automatic_backup_failure(&self) -> Result<Option<BackupFailure>> {
        if self.app_options()?.backup_interval == BackupInterval::Never {
            return Ok(None);
        }
        Ok(self.last_automatic_failure()?.map(Into::into))
    }
}

impl Vendetta {
    /// Called with the error when an automatic backup fails, and without one after each regular backup that works.
    pub(super) fn record_automatic_backup(&self, error: Option<&CoreError>, at: i64) {
        let failure = error.map(|e| StoredBackupFailure {
            since: self.last_automatic_failure().ok().flatten().map_or(at, |f| f.since),
            reason: if *e == CoreError::StorageFull { BackupFailureReason::DeviceFull } else { BackupFailureReason::Unexpected },
        });
        // On a full device this can fail as well, so the failure is also kept in memory.
        if let Err(e) = self.store_backup_failure(AUTOMATIC_FAILURE_KEY, failure) {
            self.platform.log_warning(LogArea::Backups, format!("The result of the backup couldn't be stored: {}", e.log_text()));
        }
        *self.automatic_backup_failure.lock().unwrap() = failure;
    }
    fn last_automatic_failure(&self) -> Result<Option<StoredBackupFailure>> {
        let recent = *self.automatic_backup_failure.lock().unwrap();
        if recent.is_some() { Ok(recent) } else { self.stored_backup_failure(AUTOMATIC_FAILURE_KEY) }
    }
    /// The same for the copies on the server. Without a reason, the last one worked.
    pub(super) fn record_server_copy(&self, reason: Option<BackupFailureReason>) -> Result<()> {
        reason.map_or_else(|| self.store_backup_failure(SERVER_FAILURE_KEY, None), |reason| self.record_copy_failure(SERVER_FAILURE_KEY, reason, now()))
    }
    pub(super) fn server_copy_failure(&self) -> Result<Option<BackupFailure>> {
        Ok(self.stored_backup_failure(SERVER_FAILURE_KEY)?.map(Into::into))
    }
    fn record_copy_failure(&self, key: &str, reason: BackupFailureReason, at: i64) -> Result<()> {
        let since = self.stored_backup_failure(key)?.map_or(at, |f| f.since);
        self.store_backup_failure(key, Some(StoredBackupFailure { since, reason }))
    }
    fn stored_backup_failure(&self, key: &str) -> Result<Option<StoredBackupFailure>> {
        Ok(self.store.setting(key)?.and_then(|text| serde_json::from_str(&text).ok()))
    }
    fn store_backup_failure(&self, key: &str, failure: Option<StoredBackupFailure>) -> Result<()> {
        let text = failure.map(|f| serde_json::to_string(&f)).transpose().map_err(CoreError::internal)?;
        self.store.set_setting(key, text.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::sealing::PASSWORD_KEY;
    use crate::AppOptions;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn failed_copies_are_shown_until_one_works() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let failure = || core.backup_copy_failure().unwrap();
        assert_eq!(failure(), None);
        core.record_copy_failure(COPY_FAILURE_KEY, BackupFailureReason::StorageFull, 1000).unwrap();
        assert_eq!(failure(), Some(BackupFailure { since: 1000, reason: t::backup::NO_SPACE_FOR_COPIES.get().into() }));

        // The time of the first failure stays, with the reason of the last one.
        core.record_backup_copy(Some(CoreError::internal("The provider is gone"))).unwrap();
        assert_eq!(failure(), Some(BackupFailure { since: 1000, reason: t::backup::FOLDER_IS_UNAVAILABLE.get().into() }));
        assert_eq!(fixture.open().backup_copy_failure().unwrap(), failure(), "it survives a restart");

        core.record_backup_copy(None).unwrap();
        assert_eq!(failure(), None);
        core.record_backup_copy(Some(CoreError::StorageFull)).unwrap();
        assert!(failure().unwrap().since > 1000, "copying worked in between");
    }

    #[test]
    fn missing_password_is_the_reason() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.set_backup_password(Some("horse".into())).unwrap();
        let reason = |error| {
            core.record_backup_copy(Some(error)).unwrap();
            core.backup_copy_failure().unwrap().unwrap().reason
        };
        assert_eq!(reason(CoreError::internal("denied")), t::backup::FOLDER_IS_UNAVAILABLE.get(), "the password is there");
        core.platform.set_secret(PASSWORD_KEY.into(), None).unwrap();
        assert_eq!(reason(core.export_backup(None).unwrap_err()), t::backup::COPIES_NEED_PASSWORD.get());
    }

    #[test]
    fn failed_automatic_backups_are_shown_until_one_works() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = serde_json::from_value(json!({ "id": "a", "title": "A" })).unwrap();
        core.set_tracking("test".into(), item, serde_json::from_value(json!({ "status": "reading" })).unwrap()).unwrap();
        let failure = || core.automatic_backup_failure().unwrap();
        // A file is in the place of the folder.
        std::fs::write(&core.backups_dir, "").unwrap();
        assert_eq!(failure(), None);
        core.write_backup_if_due(1000).unwrap_err();
        core.write_backup_if_due(2000).unwrap_err();
        assert_eq!(failure(), Some(BackupFailure { since: 1000, reason: t::backup::BACKUP_FAILS_UNEXPECTEDLY.get().into() }));
        assert_eq!(fixture.open().automatic_backup_failure().unwrap(), failure(), "it survives a restart");
        core.record_automatic_backup(Some(&CoreError::StorageFull), 3000);
        assert_eq!(failure(), Some(BackupFailure { since: 1000, reason: t::backup::NO_SPACE_FOR_BACKUPS.get().into() }));

        let set_interval = |backup_interval| core.set_app_options(AppOptions { backup_interval, ..core.app_options().unwrap() }).unwrap();
        set_interval(BackupInterval::Never);
        assert_eq!(failure(), None, "there are no automatic backups");
        set_interval(BackupInterval::Week);
        assert!(failure().is_some());

        std::fs::remove_file(&core.backups_dir).unwrap();
        core.create_local_backup().unwrap();
        assert_eq!(failure(), None);
        assert_eq!(fixture.open().automatic_backup_failure().unwrap(), None);
    }

    #[test]
    fn failure_is_shown_even_if_it_cannot_be_stored() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.store.db().pragma_update(None, "query_only", true).unwrap();
        core.record_automatic_backup(Some(&CoreError::StorageFull), 1000);
        assert_eq!(core.stored_backup_failure(AUTOMATIC_FAILURE_KEY).unwrap().map(|f| f.since), None);
        assert_eq!(core.automatic_backup_failure().unwrap().unwrap().since, 1000);
    }
}
