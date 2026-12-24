//! Settings and accounts.

use rusqlite::OptionalExtension;

use crate::error::Result;
use crate::trackers::manifest::Account;
use super::{Store, parse, text};

impl Store {
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }
    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(v) => self.db().execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2)", [key, v])?,
            None => self.db().execute("DELETE FROM settings WHERE key = ?1", [key])?,
        };
        Ok(())
    }
    pub fn account(&self, tracker: &str) -> Result<Option<Account>> {
        self.setting(&format!("account:{tracker}"))?.as_deref().map(parse).transpose()
    }
    pub fn save_account(&self, tracker: &str, account: &Account) -> Result<()> {
        self.set_setting(&format!("account:{tracker}"), Some(&text(account)?))?;
        self.set_setting(&format!("last-account:{tracker}"), Some(&account.id))
    }
    pub fn forget_account(&self, tracker: &str) -> Result<()> {
        self.set_setting(&format!("account:{tracker}"), None)
    }
    /// Whose library is on this device, even after a login ran out.
    pub fn last_account(&self, tracker: &str) -> Result<Option<String>> {
        self.setting(&format!("last-account:{tracker}"))
    }
}
