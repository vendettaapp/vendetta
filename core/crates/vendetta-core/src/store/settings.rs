//! Settings and accounts. Each setting is a row, either global or in a scope. See docs/STORAGE.md.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};

use crate::error::Result;
use crate::trackers::manifest::Account;
use super::{Store, from_json, now, to_json};

pub(super) fn load_setting(db: &Connection, scope: &str, key: &str) -> Result<Option<String>> {
    Ok(db.prepare_cached("SELECT value FROM settings WHERE scope = ?1 AND key = ?2")?.query_row([scope, key], |r| r.get(0)).optional()?)
}
pub(super) fn save_setting(db: &Connection, scope: &str, key: &str, value: Option<&str>) -> Result<()> {
    match value {
        Some(v) => db.execute(
            "INSERT INTO settings VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET value = ?3, changed_at = ?4 WHERE value != ?3",
            params![scope, key, v, now()],
        )?,
        None => db.execute("DELETE FROM settings WHERE scope = ?1 AND key = ?2", [scope, key])?,
    };
    Ok(())
}

impl Store {
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        load_setting(&self.db(), "", key)
    }
    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        save_setting(&self.db(), "", key, value)
    }
    /// The settings in a scope whose keys start with `prefix`, such as `reader.`. The returned keys are without the prefix.
    pub fn settings(&self, scope: &str, prefix: &str) -> Result<Map<String, Value>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT substr(key, length(?2) + 1), value FROM settings WHERE scope = ?1 AND substr(key, 1, length(?2)) = ?2")?;
        let rows = q.query_map([scope, prefix], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let rows = rows.collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().filter_map(|(key, value)| Some((key, from_json(&value).ok()?))).collect())
    }
    /// Saves these settings and deletes those without a value.
    pub fn update_settings(&self, prefix: &str, changes: &[(&str, &str, Option<&Value>)]) -> Result<()> {
        self.write_transaction(|tx| {
            changes.iter().try_for_each(|(scope, key, value)| save_setting(tx, scope, &format!("{prefix}{key}"), value.map(to_json).transpose()?.as_deref()))
        })
    }
    /// Deletes the settings with this prefix in all scopes that match a pattern such as `series:*`.
    pub fn clear_settings(&self, scopes: &str, prefix: &str) -> Result<()> {
        self.db().execute("DELETE FROM settings WHERE scope GLOB ?1 AND substr(key, 1, length(?2)) = ?2", [scopes, prefix])?;
        Ok(())
    }
    pub fn has_settings(&self, scopes: &str, prefix: &str) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM settings WHERE scope GLOB ?1 AND substr(key, 1, length(?2)) = ?2)";
        Ok(self.db().query_row(sql, [scopes, prefix], |r| r.get(0))?)
    }
    /// The scope, name and value of the settings with these names in all scopes, ordered by the time of their last change.
    pub fn settings_by_name(&self, prefix: &str, names: &[&str]) -> Result<Vec<(String, String, Value)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT scope, substr(key, length(?1) + 1), value FROM settings WHERE key IN (SELECT ?1 || value FROM json_each(?2)) ORDER BY changed_at, scope")?;
        let rows = q.query_map([prefix, &to_json(&names)?], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().filter_map(|(scope, name, value)| Some((scope, name, from_json(&value).ok()?))).collect())
    }
    #[cfg(test)]
    pub fn set_setting_at(&self, scope: &str, key: &str, value: &str, at: i64) {
        self.db().execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2, ?3, ?4)", params![scope, key, value, at]).unwrap();
    }
    /// The scope, key and value of all settings in the scopes that match a pattern.
    pub fn settings_in_scopes(&self, scopes: &str) -> Result<Vec<(String, String, String)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT scope, key, value FROM settings WHERE scope GLOB ?1 ORDER BY scope, key")?;
        let rows = q.query_map([scopes], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// The scope for the settings of a series, which gets a number if it has none yet.
    pub fn get_or_create_series_scope(&self, tracker: &str, series: &str) -> Result<String> {
        Ok(format!("series:{}", super::members::get_or_create_series(&self.db(), tracker, series)?))
    }
    /// The scope for the settings of a series, or nothing if the series has no number.
    pub fn series_scope(&self, tracker: &str, series: &str) -> Result<Option<String>> {
        Ok(super::members::find_series_number(&self.db(), tracker, series)?.map(|series| format!("series:{series}")))
    }
    /// Our own number of the series, or nothing if nothing is stored about it.
    pub fn series_number(&self, tracker: &str, series: &str) -> Result<Option<i64>> {
        super::members::find_series_number(&self.db(), tracker, series)
    }
    pub fn account(&self, tracker: &str) -> Result<Option<Account>> {
        self.setting(&format!("account:{tracker}"))?.as_deref().map(from_json).transpose()
    }
    pub fn save_account(&self, tracker: &str, account: &Account) -> Result<()> {
        self.set_setting(&format!("account:{tracker}"), Some(&to_json(account)?))?;
        self.set_setting(&format!("last-account:{tracker}"), Some(&account.id))
    }
    pub fn remove_account(&self, tracker: &str) -> Result<()> {
        self.set_setting(&format!("account:{tracker}"), None)
    }
    /// The id of the account whose library is on this device, even after its login expired.
    pub fn last_account(&self, tracker: &str) -> Result<Option<String>> {
        self.setting(&format!("last-account:{tracker}"))
    }
}
