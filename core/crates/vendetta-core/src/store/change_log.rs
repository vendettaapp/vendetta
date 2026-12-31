//! A log of the user's recent changes with the previous contents of each row, so that they can be undone days later. Triggers in the
//! database write it for all code that changes a row. Changes by trackers and by the app itself aren't logged. See docs/STORAGE.md.

use std::cell::Cell;
use std::collections::HashMap;
use std::marker::PhantomData;

use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::error::Result;
use super::library::ChangedSeries;
use super::members::random_id;
use super::{Store, from_json, now, or_update, to_json};

const RETENTION_DAYS: i64 = 30;

/// The logged tables, with the columns of their keys and their other columns.
const LOGGED_TABLES: [(&str, &[&str], &[&str]); 11] = [
    ("library", &["tracker", "series"], &["entry"]),
    ("marks", &["series", "chapter"], &["name", "page", "offset", "pages", "finished", "unread", "read_at"]),
    ("categories", &["tracker", "name"], &["position", "rule", "options"]),
    ("category_series", &["tracker", "name", "series"], &[]),
    ("bookmarks", &["series", "chapter"], &["name", "added_at"]),
    ("favorite_pages", &["id"], &["series", "tracker", "chapter", "page", "added_at"]),
    ("unwanted", &["tracker", "series"], &["item", "added_at"]),
    ("links", &["series", "source", "manga"], &["link", "priority"]),
    ("group_rules", &["tracker", "series", "name"], &["choice"]),
    ("series_options", &["series"], &["options"]),
    ("counting", &["tracker", "series"], &["first_chapter", "ahead"]),
];

/// In the column for the table, for chapters that were marked as read on the user's server without a change in `marks`.
const SERVER_MARKS: &str = "server_marks";

thread_local! {
    static CURRENT_ACTION: Cell<Option<i64>> = const { Cell::new(None) };
}

/// While a scope exists, all changes on this thread are logged as one action of the user. Scopes inside another one belong to its action.
pub struct ActionScope {
    pub id: i64,
    is_outer: bool,
    /// Keeps the scope on its thread, because the current action is per thread.
    _is_not_send: PhantomData<*const ()>,
}

pub fn begin_action() -> Result<ActionScope> {
    let outer = CURRENT_ACTION.get();
    let id = outer.map_or_else(random_id, Ok)?;
    CURRENT_ACTION.set(Some(id));
    Ok(ActionScope { id, is_outer: outer.is_none(), _is_not_send: PhantomData })
}

impl Drop for ActionScope {
    fn drop(&mut self) {
        if self.is_outer {
            CURRENT_ACTION.set(None);
        }
    }
}

/// A row before and after an action. `None` means that there was no row.
#[derive(Debug, Clone, PartialEq)]
pub struct RowChange {
    pub table: String,
    key: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

impl RowChange {
    pub fn is_insert(&self) -> bool {
        self.before.is_none()
    }
    pub fn is_delete(&self) -> bool {
        self.after.is_none()
    }
    /// The row before the action, or after it if the action added the row.
    pub fn row(&self) -> &Value {
        self.before.as_ref().or(self.after.as_ref()).unwrap_or(&Value::Null)
    }
}

/// Creates the temporary triggers that log the user's changes and note the changed series of each library.
pub(super) fn install_triggers(db: &Connection, changed_series: ChangedSeries) -> Result<()> {
    db.create_scalar_function("current_action", 0, FunctionFlags::SQLITE_UTF8, |_| Ok(CURRENT_ACTION.get()))?;
    db.create_scalar_function("library_changed", 2, FunctionFlags::SQLITE_UTF8, move |c| {
        changed_series.lock().unwrap().entry(c.get(0)?).or_default().add(c.get(1)?);
        Ok(0)
    })?;
    // Without this, REPLACE deletes the old row without a DELETE trigger. The synced tables don't use it, see `or_update`.
    db.pragma_update(None, "recursive_triggers", true)?;
    // `INSERT OR IGNORE` doesn't work in a trigger: SQLite uses the conflict clause of the statement that fired it instead.
    let mut sql = String::new();
    for table in ["library", "outbox", "source_chapters", "released_volumes"] {
        for (event, rows) in [("INSERT", &["new"][..]), ("UPDATE", &["old", "new"]), ("DELETE", &["old"])] {
            let notes: String = rows.iter().map(|row| format!("SELECT library_changed({row}.tracker, {row}.series); ")).collect();
            sql += &format!("CREATE TEMP TRIGGER library_changed_{table}_{event} AFTER {event} ON main.{table} BEGIN {notes}END;\n");
        }
    }
    // What was read of series whose chapters have dates as numbers is part of their entries, see `last_read_date`.
    let is_read = |row: &str| format!("{row}.finished AND NOT {row}.unread");
    let (is_read_now, was_read) = (is_read("new"), is_read("old"));
    let read_changes = format!("({was_read}) != ({is_read_now}) OR {is_read_now} AND old.read_at != new.read_at");
    for (table, event, row, condition) in [
        ("marks", "INSERT", "new", is_read_now), ("marks", "UPDATE", "new", read_changes), ("marks", "DELETE", "old", was_read),
        ("series_options", "INSERT", "new", "true".into()), ("series_options", "UPDATE", "new", "true".into()), ("series_options", "DELETE", "old", "true".into()),
        // The series got the marks of another one, or its own ones back.
        ("members", "UPDATE OF series", "new", "old.series != new.series".into()),
    ] {
        let name = event.split(' ').next().unwrap_or_default();
        sql += &format!(
            "CREATE TEMP TRIGGER library_changed_{table}_{name} AFTER {event} ON main.{table} WHEN {condition}
                BEGIN SELECT library_changed(tracker, id) FROM main.members WHERE series = {row}.series AND NOT former; END;\n"
        );
    }
    for (table, key, others) in LOGGED_TABLES {
        let row_json = |row: &str| {
            let fields: Vec<_> = key.iter().chain(others).map(|c| format!("'{c}', {row}.{c}")).collect();
            let key: Vec<_> = key.iter().map(|c| format!("{row}.{c}")).collect();
            (format!("json_array({})", key.join(", ")), format!("json_object({})", fields.join(", ")))
        };
        let ((old_key, old), (new_key, new)) = (row_json("old"), row_json("new"));
        let log_delete = format!("INSERT INTO changes (action, place, key, before, after) VALUES (current_action(), '{table}', {old_key}, {old}, NULL);");
        let log_insert = format!("INSERT INTO changes (action, place, key, before, after) VALUES (current_action(), '{table}', {new_key}, NULL, {new});");
        for (event, rows) in [("INSERT", log_insert.clone()), ("UPDATE", format!("{log_delete} {log_insert}")), ("DELETE", log_delete)] {
            sql += &format!(
                "CREATE TEMP TRIGGER log_{table}_{event} AFTER {event} ON main.{table} WHEN current_action() IS NOT NULL BEGIN
                    INSERT INTO actions SELECT current_action(), CAST(strftime('%s', 'now') AS INTEGER), coalesce((SELECT value FROM settings WHERE scope = '' AND key = 'device'), '')
                        WHERE NOT EXISTS (SELECT 1 FROM actions WHERE id = current_action());
                    {rows}
                 END;\n"
            );
        }
    }
    db.execute_batch(&sql)?;
    db.execute("INSERT OR IGNORE INTO settings VALUES ('', 'device', ?1, ?2)", params![crate::trackers::auth::random_token()?, now()])?;
    db.execute("DELETE FROM changes WHERE action IN (SELECT id FROM actions WHERE at < ?1)", [now() - RETENTION_DAYS * 86_400])?;
    db.execute("DELETE FROM actions WHERE at < ?1", [now() - RETENTION_DAYS * 86_400])?;
    Ok(())
}

impl Store {
    /// The ids and times of the latest actions, newest first.
    pub fn actions(&self, limit: u32) -> Result<Vec<(i64, i64)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id, at FROM actions a ORDER BY at DESC, (SELECT max(id) FROM changes WHERE action = a.id) DESC LIMIT ?1")?;
        Ok(q.query_map([limit], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }
    /// The rows that an action changed. A row that it changed several times is listed once.
    pub fn action_changes(&self, action: i64) -> Result<Vec<RowChange>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT place, key, before, after FROM changes WHERE action = ?1 AND place != 'server_marks' ORDER BY id")?;
        let json = |r: &rusqlite::Row, i: usize| Ok::<_, rusqlite::Error>(r.get::<_, Option<String>>(i)?.and_then(|text| serde_json::from_str(&text).ok()));
        let rows = q.query_map([action], |r| Ok(RowChange { table: r.get(0)?, key: r.get(1)?, before: json(r, 2)?, after: json(r, 3)? }))?;
        let mut changes: Vec<RowChange> = vec![];
        let mut indexes = HashMap::new();
        for row in rows {
            let row = row?;
            let index: usize = *indexes.entry((row.table.clone(), row.key.clone())).or_insert(changes.len());
            match changes.get_mut(index) {
                Some(change) => change.after = row.after,
                None => changes.push(row),
            }
        }
        changes.retain(|c| c.before != c.after);
        Ok(changes)
    }
    /// Notes the chapters that the current action marked as read on the server. Does nothing if the action changed nothing here.
    pub fn log_server_marks(&self, tracker: &str, series: &str, chapters: &[String]) -> Result<()> {
        if !chapters.is_empty() {
            let after = to_json(&json!({ "tracker": tracker, "series": series, "chapters": chapters }))?;
            let sql = "INSERT INTO changes (action, place, key, before, after) SELECT id, ?1, '[]', NULL, ?2 FROM actions WHERE id = current_action()";
            self.db().execute(sql, params![SERVER_MARKS, after])?;
        }
        Ok(())
    }
    /// The chapters that an action marked as read on the server, with their tracker and series.
    pub fn logged_server_marks(&self, action: i64) -> Result<Vec<(String, String, Vec<String>)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT after ->> '$.tracker', after ->> '$.series', after -> '$.chapters' FROM changes WHERE action = ?1 AND place = ?2")?;
        let rows = q.query_map(params![action, SERVER_MARKS], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|row| row.map_err(Into::into).and_then(|(tracker, series, chapters)| Ok((tracker, series, from_json(&chapters)?)))).collect()
    }
    /// The changes whose rows still are as the action left them, so that they can be undone.
    pub fn unmodified_since(&self, changes: Vec<RowChange>) -> Result<Vec<RowChange>> {
        let db = self.db();
        let mut unmodified = vec![];
        for c in changes.iter() {
            if load_current_row(&db, c)? == c.after {
                unmodified.push(c.clone());
            }
        }
        // Adding, removing or renaming a category is only undone together with all its series.
        let categories: Vec<_> = changes.iter().filter(|c| c.table == "categories" && c.is_insert() != c.is_delete()).collect();
        let is_same = |a: &Value, b: &Value| (&a["tracker"], &a["name"]) == (&b["tracker"], &b["name"]);
        let count = |c: &RowChange| {
            let row = c.row();
            db.query_row("SELECT count(*) FROM category_series WHERE tracker = ?1 AND name = ?2", [row["tracker"].as_str(), row["name"].as_str()], |r| r.get::<_, i64>(0))
        };
        let mut is_whole = categories.iter().all(|c| unmodified.contains(c));
        if categories.iter().all(|c| c.is_insert()) {
            for category in &categories {
                is_whole &= count(category)? == unmodified.iter().filter(|c| c.table == "category_series" && c.is_insert() && is_same(c.row(), category.row())).count() as i64;
            }
        }
        let mut result = vec![];
        for c in unmodified {
            let row = c.row();
            let exists = || categories.iter().any(|category| category.is_delete() && is_same(category.row(), row))
                || db.query_row("SELECT 1 FROM categories WHERE tracker = ?1 AND name = ?2", [row["tracker"].as_str(), row["name"].as_str()], |_| Ok(())).is_ok();
            let can_undo = match c.table.as_str() {
                "categories" => is_whole,
                // The category can have been removed since.
                "category_series" => is_whole && (c.is_insert() || exists()),
                _ => true,
            };
            if can_undo {
                result.push(c);
            }
        }
        Ok(result)
    }
    /// Restores the previous rows of `changes`, which have to come from `unmodified_since`.
    pub fn revert(&self, changes: &[RowChange]) -> Result<()> {
        self.write_transaction(|tx| {
            for c in changes {
                let (key, other_columns) = columns(&c.table);
                match &c.before {
                    Some(before) => {
                        let names: Vec<_> = key.iter().chain(other_columns).copied().collect();
                        let values: Vec<_> = names.iter().map(|c| format!("json_extract(?1, '$.{c}')")).collect();
                        tx.execute(&format!("INSERT INTO {} ({}) VALUES ({}) {}", c.table, names.join(", "), values.join(", "), or_update(key, other_columns)), [before.to_string()])?;
                    }
                    None => drop(tx.execute(&format!("DELETE FROM {} WHERE {}", c.table, key_condition(key)), [&c.key])?),
                }
            }
            Ok(())
        })
    }
    pub fn delete_action(&self, action: i64) -> Result<()> {
        self.write_transaction(|tx| {
            tx.execute("DELETE FROM changes WHERE action = ?1", [action])?;
            tx.execute("DELETE FROM actions WHERE id = ?1", [action])?;
            Ok(())
        })
    }
}

fn columns(table: &str) -> (&'static [&'static str], &'static [&'static str]) {
    LOGGED_TABLES.iter().find(|(name, ..)| *name == table).map_or((&[], &[]), |(_, key, others)| (key, others))
}
/// A condition for the row whose key is the JSON list `?1`.
fn key_condition(key: &[&str]) -> String {
    key.iter().enumerate().map(|(i, c)| format!("{c} = json_extract(?1, '$[{i}]')")).collect::<Vec<_>>().join(" AND ")
}
fn load_current_row(db: &Connection, change: &RowChange) -> Result<Option<Value>> {
    let (key, other_columns) = columns(&change.table);
    let fields: Vec<_> = key.iter().chain(other_columns).map(|c| format!("'{c}', {c}")).collect();
    let sql = format!("SELECT json_object({}) FROM {} WHERE {}", fields.join(", "), change.table, key_condition(key));
    let row: Option<String> = db.prepare_cached(&sql)?.query_row([&change.key], |r| r.get(0)).optional()?;
    Ok(row.and_then(|text| serde_json::from_str(&text).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{SeriesItem, Vendetta};

    fn logged_tables(core: &Vendetta) -> Vec<Vec<String>> {
        core.store.actions(10).unwrap().into_iter().map(|(id, _)| core.store.action_changes(id).unwrap().into_iter().map(|c| c.table).collect()).collect()
    }

    #[test]
    fn only_user_actions_are_logged() {
        let core = Fixture::new().open();
        let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.store.add_bookmark("one", &crate::Bookmark { item, chapter: "c1".into(), name: "1".into(), added_at: 1 }).unwrap();
        assert!(logged_tables(&core).is_empty(), "nothing is logged outside of an action");
        {
            let _action = begin_action().unwrap();
            let _inner = begin_action().unwrap();
            core.store.add_category("one", "Best").unwrap();
            core.store.set_category_membership("one", "Best", &["a".into()], true).unwrap();
        }
        core.store.add_category("one", "Later").unwrap();
        assert_eq!(logged_tables(&core), [["categories", "category_series"]]);
        // An action is undone completely or not at all.
        let action = core.store.actions(1).unwrap()[0].0;
        let changes = core.store.action_changes(action).unwrap();
        core.store.set_category_rule("one", "Best", crate::CategoryRule::Hidden).unwrap();
        assert!(core.store.unmodified_since(changes.clone()).unwrap().is_empty(), "the category was changed since, so its series stay in it");
        core.store.set_category_rule("one", "Best", crate::CategoryRule::Shown).unwrap();
        core.store.revert(&core.store.unmodified_since(changes).unwrap()).unwrap();
        assert_eq!(core.store.categories("one").unwrap().iter().map(|c| (c.name.as_str(), c.series.len())).collect::<Vec<_>>(), [("Later", 0)]);
    }

    /// The triggers that note changes for other devices would take a row that is replaced for a deleted one.
    #[test]
    fn edits_update_rows_in_place() {
        let core = Fixture::new().open();
        let store = &core.store;
        for table in ["library", "outbox", "visits", "links", "choices", "comment_series", "group_rules", "bookmarks", "covers", "series_options", "unwanted", "hidden_pages", "settings"] {
            let trigger = format!("CREATE TEMP TRIGGER keep_{table} BEFORE DELETE ON main.{table} BEGIN SELECT raise(ABORT, 'a row of {table} was deleted'); END");
            store.db().execute_batch(&trigger).unwrap();
        }
        let item = |title: &str| SeriesItem { id: "a".into(), title: title.into(), ..Default::default() };
        let link = crate::SourceLink { backend: crate::sources::SourceBackend::Device, source: "1".into(), source_name: "S".into(), manga: "x".into(), title: "T".into(), cover: None, detail: None };
        let tracking = |chapter: &str| crate::Tracking { chapter: Some(chapter.into()), ..Default::default() };
        store.save_edit("t", item("A"), Some(tracking("1"))).unwrap();
        for text in ["1", "2"] {
            let _action = begin_action().unwrap();
            store.save_edit("t", item("A"), Some(tracking(&format!("1{text}")))).unwrap();
            store.save_last_seen_chapter("t", "a", crate::library::volumes::KnownChapter::Number(text.parse().unwrap())).unwrap();
            store.add_source_link("t", "a", &link).unwrap();
            store.save_chapter_match("t", "a", &link, "c1", text, None, 1).unwrap();
            store.save_comment_series("p", "t", "a", Some(&item(text))).unwrap();
            store.set_group_rule("t", None, "G", Some(if text == "1" { crate::GroupChoice::Hide } else { crate::GroupChoice::Prefer })).unwrap();
            store.add_bookmark("t", &crate::Bookmark { item: item("A"), chapter: "c1".into(), name: text.into(), added_at: 1 }).unwrap();
            store.save_custom_cover(&crate::series::custom_covers::CustomCover { tracker: "t".into(), series: "a".into(), cover: text.into(), original: None }).unwrap();
            store.save_series_options("t", "a", &crate::series::options::SeriesOptions { is_pinned: true, first_chapter: text.parse().unwrap(), ..Default::default() }).unwrap();
            store.add_ignored_series("t", &item(text)).unwrap();
            let hash = crate::reader::hidden_pages::ImageHash { bits: vec![1], aspect_ratio: 1.0 };
            store.add_hidden_page(&crate::reader::hidden_pages::HiddenPage { hash, thumbnail: vec![], pattern: text.into() }, 1).unwrap();
            store.set_setting("key", Some(text)).unwrap();
        }
        assert_eq!(store.library("t").unwrap()[0].tracking.chapter.as_deref(), Some("12"));
        assert_eq!(store.bookmarks(&["t".into()], None).unwrap()[0].1.name, "2");
        let action = store.actions(1).unwrap()[0].0;
        store.revert(&store.unmodified_since(store.action_changes(action).unwrap()).unwrap()).unwrap();
        assert_eq!(store.library("t").unwrap()[0].tracking.chapter.as_deref(), Some("11"));
        assert_eq!(store.bookmarks(&["t".into()], None).unwrap()[0].1.name, "1");
    }

    #[test]
    fn reverted_changes_leave_no_action() {
        let core = Fixture::new().open();
        let _action = begin_action().unwrap();
        core.store.add_category("one", "Best").unwrap();
        core.store.remove_category("one", "Best").unwrap();
        assert!(core.store.action_changes(_action.id).unwrap().is_empty());
    }
}
