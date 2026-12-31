//! What an older build stored opens unchanged, whatever the names in the code are by now.
//! `stored/` has a library with something in every table and every setting changed, a backup of it, and what that build read from them.

use futures::executor::block_on;
use serde_json::{Value, json};

use super::*;

const LIBRARY: &[u8] = include_bytes!("stored/vendetta.db.gz");
const BACKUP: &[u8] = include_bytes!("stored/backup.vendetta");
const CONTENTS: &str = include_str!("stored/contents.json");

fn t() -> String {
    "test".into()
}

fn contents(core: &Vendetta) -> Value {
    let series = ReaderScope::Series { tracker: t(), id: "a".into() };
    json!({
        "tables": core.store.export_tables().unwrap(),
        "app": core.app_options().unwrap(),
        "reader": core.reader_options(ReaderScope::All).unwrap(),
        "readerOfSeries": core.reader_options(series).unwrap(),
        "series": core.series_options(t(), "a".into()).unwrap(),
        "library": core.library(t()).unwrap(),
        "categories": core.categories(t()).unwrap(),
        "links": core.source_links(t(), "a".into()).unwrap(),
        "searches": core.search_history(t()).unwrap(),
        "themes": core.custom_themes().unwrap(),
        "buttons": core.reader_buttons().unwrap(),
        "tabs": core.tab_bar(t()).unwrap().into_iter().filter(|b| b.is_visible).map(|b| b.id).collect::<Vec<_>>(),
        "sections": core.editable_sections(t(), home()).unwrap().into_iter().map(|p| p.title).collect::<Vec<_>>(),
        "changes": core.recent_changes().unwrap().into_iter().map(|c| (c.label, c.detail, c.can_undo)).collect::<Vec<_>>(),
        "unsent": core.pending_changes(t()).unwrap().into_iter().map(|c| c.text).collect::<Vec<_>>(),
    })
}

/// What was added since doesn't matter.
fn assert_same(name: &str, found: &Value, expected: &Value) {
    match (found, expected) {
        (Value::Object(found), Value::Object(expected)) => expected.iter().for_each(|(key, value)| assert_same(&format!("{name}.{key}"), &found[key], value)),
        (Value::Array(found), Value::Array(expected)) if found.len() == expected.len() => found.iter().zip(expected).for_each(|(found, expected)| assert_same(name, found, expected)),
        _ => assert_eq!(found, expected, "{name}"),
    }
}

#[test]
fn opens_the_library_of_an_older_build() {
    let f = Fixture::new();
    fs::create_dir_all(f.data()).unwrap();
    let file = Path::new(&f.data()).join("vendetta.db");
    std::io::copy(&mut flate2::read::GzDecoder::new(LIBRARY), &mut fs::File::create(&file).unwrap()).unwrap();
    // As if it was today: changes and the open chapter are forgotten after a while.
    rusqlite::Connection::open(file).unwrap().execute_batch(
        "UPDATE actions SET at = unixepoch(); UPDATE settings SET value = json_replace(value, '$[0]', unixepoch()) WHERE key = 'open-chapter';",
    ).unwrap();
    let core = f.open();
    let (expected, found): (Value, _) = (serde_json::from_str(CONTENTS).unwrap(), contents(&core));
    assert_same("library", &found, &expected);
    assert_eq!(core.take_open_chapter().unwrap().unwrap().chapter.as_deref(), Some("c2"));
}

#[test]
fn restores_a_backup_of_an_older_build() {
    let f = Fixture::new();
    let core = f.open();
    block_on(core.restore_backup(BACKUP.to_vec(), None)).unwrap();
    let (expected, found): (Value, _) = (serde_json::from_str(CONTENTS).unwrap(), contents(&core));
    // The rest stays with the device or its history.
    for name in ["tables", "reader", "readerOfSeries", "series", "categories", "links", "searches", "themes", "sections", "buttons"] {
        assert_same(name, &found[name], &expected[name]);
    }
}

/// Those of 0.1.1 and 0.1.2 have all of their parts under the names that they still have.
#[test]
fn each_part_of_an_older_backup_can_be_restored_alone() {
    use crate::BackupPart::*;
    let count = |tables: &Value, names: &[&str]| names.iter().map(|name| tables[name].as_array().map_or(0, Vec::len)).sum::<usize>();
    let tables: [(_, &[&str]); 5] = [
        (Library, &["library", "categories"]), (History, &["marks", "readings"]), (Bookmarks, &["bookmarks", "favorite_pages"]), (Sources, &["links"]), (Settings, &["own_settings"]),
    ];
    let found: Vec<_> = Fixture::new().open().describe_backup(BACKUP.to_vec()).unwrap().parts.into_iter().map(|p| p.part).collect();
    assert_eq!(found, tables.map(|(part, _)| part));
    for (chosen, _) in tables {
        let f = Fixture::new();
        let core = f.open();
        block_on(core.restore_backup(BACKUP.to_vec(), Some(vec![chosen]))).unwrap();
        let restored = serde_json::to_value(core.store.export_tables().unwrap()).unwrap();
        for (part, names) in tables {
            assert_eq!(count(&restored, names) > 0, part == chosen, "{names:?} with only {chosen:?}");
        }
        let has_settings = core.app_options().unwrap() != AppOptions::default();
        assert_eq!(has_settings, chosen == Settings);
    }
}
