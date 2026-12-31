//! Opens databases of version 0.1.1 and of later builds, which have rows in every table, and checks that nothing is lost.

use std::path::Path;
use std::time::Instant;

use rusqlite::Connection;

use crate::all_sources::BUILT_IN;
use crate::library::history::{HistoryFilter, HistoryQuery};
use crate::library::statistics::StatisticsPeriod;
use crate::store::MIGRATIONS;
use crate::store::migration_progress::is_migration_pending;
use super::*;

/// The number of migrations that version 0.1.1 had.
const MIGRATIONS_IN_0_1_1: usize = 20;

/// An empty database, as version 0.1.1 created it.
pub fn database(path: &Path) -> Connection {
    let db = Connection::open(path).unwrap();
    db.pragma_update(None, "journal_mode", "WAL").unwrap();
    // In one transaction, because each commit waits for the disk.
    db.execute_batch(&format!("BEGIN; {} COMMIT;", MIGRATIONS[..MIGRATIONS_IN_0_1_1].join(";\n"))).unwrap();
    db.pragma_update(None, "user_version", MIGRATIONS_IN_0_1_1 as i64).unwrap();
    db
}

/// Adds two trackers that share a tenth of their series, and a history with this number of chapters.
fn fill(db: &Connection, series: u32, chapters: u32) {
    db.execute_batch(&format!(r#"
        BEGIN;
        INSERT INTO trackers VALUES ('one', '1.0.0', '', 1, ''), ('two', '1.0.0', '', 2, '');
        INSERT INTO settings VALUES ('account:one', '{{"id":"1","name":"One"}}'), ('account:two', '{{"id":"2","name":"Two"}}');
        CREATE TEMP TABLE n AS WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i + 1 < {most}) SELECT i FROM n;
        CREATE TEMP TABLE s AS SELECT i, iif(i % 2, 'one', 'two') AS tracker, 's' || i AS id, json_object('id', 's' || i, 'title', 'The long way of number ' || i,
            'otherTitles', json_array('Another name for ' || i, 'And one more, ' || i), 'cover', 'https://covers.example/' || i || '.jpg',
            'genres', json_array('Action', 'Drama', 'Fantasy', 'Romance'), 'chapter', '' || (i % 300), 'updatedAt', '2026-01-01T00:00:00Z') AS item
            FROM n WHERE i < {series};
        INSERT INTO library SELECT tracker, id, json_object('item', json(item), 'tracking', json_object('status', 'reading', 'chapter', '' || (i % 100), 'score', 7),
            'updatedAt', '2026-01-01T00:00:00Z', 'readAt', '2026-01-01T00:00:00Z', 'addedAt', '2025-01-01T00:00:00Z') FROM s;
        INSERT INTO twins SELECT iif(k, tracker, iif(i % 2, 'two', 'one')), iif(k, id, 't' || i), 'c' || i, iif(k, item, json_set(item, '$.id', 't' || i))
            FROM s, (SELECT 0 AS k UNION SELECT 1) WHERE i % 10 = 0;
        INSERT INTO links SELECT tracker, id, '7', '/m/' || i, json_object('source', '7', 'source_name', 'Some Source', 'manga', '/m/' || i, 'title', 'Number ' || i), 1 FROM s;
        INSERT INTO history SELECT tracker, id, 'c' || (n.i / {series}), item, json_object('chapter', 'c' || (n.i / {series}), 'name', 'Chapter ' || (n.i / {series}),
            'page', 9, 'offset', 0.0, 'pages', 10, 'finished', json('true'), 'read_at', 1700000000 + n.i * 60), 1, 60, 1700000000 + n.i * 60, 1700000000 + n.i * 60
            FROM n JOIN s ON s.i = n.i % {series} WHERE n.i < {chapters};
        INSERT INTO reading_times SELECT tracker, series, read_at / 3600, sum(seconds), sum(finished) FROM history GROUP BY tracker, series, read_at / 3600;
        DROP TABLE n;
        DROP TABLE s;
        COMMIT;
    "#, most = series.max(chapters))).unwrap();
}

/// Rows for every table of version 0.1.1. The series "a" of tracker one is linked to "x" of tracker two.
const LIBRARY_0_1_1: &str = r##"
    BEGIN;
    INSERT INTO trackers VALUES ('one', '1.0.0', '', 1, ''), ('two', '1.0.0', '', 2, '');
    INSERT INTO settings VALUES ('account:one', '{"id":"1","name":"One"}'), ('mature', 'true'), ('theme:one', 'dark'),
        ('options', '{"columns":4,"locks":true,"librarySort":"title","afterReading":"keep3","libraryFilters":{"one":{}}}'),
        ('reader', '{"all":{"dim":0.25,"showsTurns":false},"own":{"a":{"mode":"strip"},"x":{"warmth":0.5}},"modes":{"b":"vertical"}}');
    INSERT INTO library VALUES
        ('one', 'a', '{"item":{"id":"a","title":"A"},"tracking":{"status":"reading","chapter":"5","score":8},"updatedAt":"2026-01-01T00:00:00Z","addedAt":"2025-01-01T00:00:00Z"}'),
        ('one', 'b', '{"item":{"id":"b","title":"B"},"tracking":{"status":"completed","chapter":"9"}}'),
        ('two', 'x', '{"item":{"id":"x","title":"A of two"},"tracking":{"status":"reading","chapter":"4"}}');
    INSERT INTO outbox VALUES ('two', 'x', '{"status":"reading","chapter":"3"}', '{"status":"reading","chapter":"4"}');
    INSERT INTO twins VALUES ('one', 'a', 'k', '{"id":"a","title":"A"}'), ('two', 'x', 'k', '{"id":"x","title":"A of two"}');
    INSERT INTO links VALUES
        ('one', 'a', '7', '/m/1', '{"source":"7","source_name":"S","manga":"/m/1","title":"T"}', 1),
        ('one', 'a', '7', '/m/2', '{"source":"7","source_name":"S","manga":"/m/2","title":"T"}', 2),
        ('two', 'x', '8', '/m/3', '{"source":"8","source_name":"S","manga":"/m/3","title":"T"}', 1);
    INSERT INTO choices VALUES ('one', 'a', '7', '/m/1', 'c3', 'p3', '3', '3', 100);
    INSERT INTO history VALUES
        ('one', 'a', 'c1', '{"id":"a","title":"A"}', '{"chapter":"c1","name":"Chapter 1","page":8,"offset":0.0,"pages":9,"finished":true,"read_at":1700000000}', 1, 60, 1700000000, 1699999000),
        ('two', 'x', 'c1', '{"id":"x","title":"A of two"}', '{"chapter":"c1","name":"Chapter 1","page":4,"offset":0.5,"pages":9,"finished":false,"read_at":1700090000}', 0, 30, 1700090000, 1700090000),
        ('one', 'a', 'c2', '{"id":"a","title":"A"}', '{"chapter":"c2","name":"Chapter 2","page":0,"offset":0.0,"pages":0,"finished":true,"read_at":1700000500}', 1, 0, 1700000500, 1700000500),
        ('two', 'left', 'c7', '{"id":"left","title":"Left"}', '{"chapter":"c7","name":"Chapter 7","page":2,"offset":0.0,"pages":9,"finished":false,"read_at":1700200000}', 0, 20, 1700200000, 1700200000);
    INSERT INTO unread VALUES ('one', 'a', 'c3', 1700000600), ('one', 'b', 'c9', 1700000600);
    INSERT INTO reading_times VALUES ('one', 'a', 472222, 60, 1), ('one', 'a', 470000, 600, 7), ('two', 'x', 472247, 30, 0), ('two', 'left', 472277, 20, 0);
    INSERT INTO categories VALUES ('one', 'Best', 1, '"hidden"'), ('one', 'Later', 2, '"shown"');
    INSERT INTO category_series VALUES ('one', 'Best', 'a');
    INSERT INTO group_rules VALUES ('one', '', 'G', '"hide"'), ('one', 'a', 'H', '"hide"');
    INSERT INTO bookmarks VALUES
        ('one', 'a', 'c1', '{"item":{"id":"a","title":"A"},"chapter":"c1","name":"Chapter 1","added_at":5}', 5),
        ('two', 'other', 'c2', '{"item":{"id":"other","title":"Other"},"chapter":"c2","name":"Chapter 2","added_at":6}', 6);
    INSERT INTO covers VALUES ('one', 'a', 'https://covers.example/own.jpg', 'https://covers.example/a.jpg');
    INSERT INTO series_options VALUES ('two', 'x', '{"isQuiet":true,"note":"Mine"}');
    INSERT INTO unwanted VALUES ('one', 'no', '{"id":"no","title":"No"}', 7);
    INSERT INTO hidden_pages VALUES (x'0102', 0.5, x'03', 8, x'');
    INSERT INTO comment_series VALUES ('somewhere', 'one', 'a', '{"id":"z","title":"Z"}');
    INSERT INTO downloads (tracker, series, chapter, waits, download) VALUES ('one', 'a', 'c1', 0,
        '{"tracker":"one","item":{"id":"a","title":"A"},"chapter":{"id":"c1","number":"1","volume":null,"title":null,"name":"Chapter 1","subtitle":null,"released_at":null,"uploads":[]},"from":[{"source":"7","source_name":"S","manga":"/m/1","title":"T"},{"id":"1","name":"1"}],"pages":1,"size":4,"is_done":true}');
    COMMIT;
"##;

/// Rows for the tables and options that were added after 0.1.1, before series had numbers.
const ROWS_AFTER_0_1_1: &str = r##"
    BEGIN;
    UPDATE settings SET value = json_set(value, '$.kinds', json('{"manhwa":{"contrast":1.25}}')) WHERE key = 'reader';
    INSERT INTO settings VALUES ('viewed:one', '[{"item":{"id":"seen","title":"Seen"},"viewed_at":9}]');
    INSERT INTO favorite_pages VALUES
        ('p1', 'one', 'a', 'c1', '{"id":"p1","item":{"id":"a","title":"A"},"chapter":"c1","name":"Chapter 1","page":3,"pages":9,"middle":null,"picture":null,"added_at":5}', 5),
        ('p2', 'two', 'x', 'c1', '{"id":"p2","item":{"id":"x","title":"A of two"},"chapter":"c1","name":"Chapter 1","page":4,"pages":9,"middle":0.5,"picture":null,"added_at":6}', 6),
        ('p3', 'two', 'only', 'c1', '{"id":"p3","item":{"id":"only","title":"Only a page"},"chapter":"c1","name":"Chapter 1","page":4,"pages":9,"middle":null,"picture":null,"added_at":7}', 7);
    INSERT INTO page_marks VALUES ('one', 'a', 'c1', 0, 9, '"leftOut"'), ('two', 'x', 'c1', 0, 9, '"leftOut"'), ('two', 'x', 'c1', 3, 9, '"alone"');
    INSERT INTO settings VALUES ('comments', '{"words":["ending"],"people":["Someone"]}'),
        ('authors:one', '[{"page":{"id":"person","title":"Someone","params":{}},"section":"works","known":["k"],"new":[],"askedAt":9}]');
    UPDATE settings SET value = json_set(value, '$.trackers', json('{"one":{"changesStatus":false,"linksNew":true}}')) WHERE key = 'options';
    -- A reread that is at chapter 1.
    INSERT INTO library VALUES ('two', 'z', '{"item":{"id":"z","title":"Z"},"tracking":{"status":"rereading","chapter":"1"},"before":{"status":"completed","chapter":"9"}}');
    INSERT INTO history SELECT 'two', 'z', 'c' || n, '{"id":"z","title":"Z"}', json_object('chapter', 'c' || n, 'name', '' || n, 'page', 0, 'offset', 0.0, 'pages', 0, 'finished', json('true'), 'read_at', 1600000000), 1, 0, 1600000000, 1600000000
        FROM (SELECT 1 AS n UNION SELECT 2 UNION SELECT 3);
    INSERT INTO unread VALUES ('two', 'z', 'c2', 1700000000), ('two', 'z', 'c3', 1700000000);
    INSERT INTO series_options VALUES ('one', 'a', '{"isQuiet":false,"note":"","ready":"usual","staysOut":false,"firstChapter":3,"ahead":100,"unsureOn":["three"],"staysOff":[]}');
    INSERT INTO visits VALUES ('one', 'a', 4);
    INSERT INTO release_lists VALUES (1, 'tracker', 'one', 'a', 9, NULL);
    INSERT INTO jobs (kind, tracker, series, key, position, data) SELECT 'download', tracker, series, 'c2', 1, json_set(download, '$.chapter.id', 'c2', '$.is_done', json('false')) FROM downloads;
    COMMIT;
"##;

/// A backup of such a database, as version 0.1.1 wrote it.
fn backup(db: &Connection) -> Vec<u8> {
    let rows = |sql: &str| -> Vec<serde_json::Value> {
        let mut q = db.prepare(sql).unwrap();
        q.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|text| serde_json::from_str(&text.unwrap()).unwrap()).collect()
    };
    let file = json!({
        "format": "vendetta-backup", "version": 1, "made_at": 1, "trackers": [], "repositories": [], "extension_repositories": [], "extensions": [],
        "settings": rows("SELECT json_array(key, value) FROM settings WHERE key NOT LIKE 'account%'"),
        "library": rows("SELECT json_object('tracker', tracker, 'entry', json(entry), 'waits', iif(base IS NULL, json('false'), json('true')), 'base', json(base)) FROM library LEFT JOIN outbox USING (tracker, series)"),
        "links": rows("SELECT json_object('tracker', tracker, 'series', series, 'link', json(link)) FROM links ORDER BY tracker, series, priority"),
        "choices": rows("SELECT json_object('tracker', tracker, 'series', series, 'source', source, 'manga', manga, 'chapter', chapter, 'picked', picked,
            'tracker_number', tracker_number, 'source_number', source_number, 'chosen_at', chosen_at) FROM choices"),
        "history": rows("SELECT json_object('tracker', tracker, 'item', json(item), 'reading', json(reading), 'seconds', seconds, 'first_read_at', first_read_at) FROM history"),
        "categories": rows("SELECT json_object('tracker', c.tracker, 'name', c.name, 'series', json(iif(s.series IS NULL, '[]', json_array(s.series))), 'rule', json(rule))
            FROM categories c LEFT JOIN category_series s USING (tracker, name) ORDER BY position"),
        "group_rules": rows("SELECT json_object('tracker', tracker, 'series', series, 'group', name, 'choice', json(choice)) FROM group_rules"),
        "bookmarks": rows("SELECT json_object('tracker', tracker, 'bookmark', json(bookmark)) FROM bookmarks"),
        "covers": rows("SELECT json_object('tracker', tracker, 'series', series, 'cover', cover, 'original', original) FROM covers"),
        "unread": rows("SELECT json_object('tracker', tracker, 'series', series, 'chapter', chapter, 'marked_at', marked_at) FROM unread"),
        "twins": rows("SELECT json_object('cluster', cluster, 'tracker', tracker, 'item', json(item)) FROM twins"),
        "series_options": rows("SELECT json_object('tracker', tracker, 'series', series, 'options', json(options)) FROM series_options"),
        "unwanted": rows("SELECT json_object('tracker', tracker, 'item', json(item), 'added_at', added_at) FROM unwanted"),
        "times": rows("SELECT json_object('tracker', tracker, 'series', series, 'hour', hour, 'seconds', seconds, 'chapters', chapters) FROM reading_times"),
        "comment_series": rows("SELECT json_object('provider', provider, 'tracker', tracker, 'series', series, 'item', json(item)) FROM comment_series"),
    });
    let mut pack = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
    pack.write_all(file.to_string().as_bytes()).unwrap();
    pack.finish().unwrap()
}

/// Checks that the library has everything from `LIBRARY_0_1_1`.
fn assert_library_is_complete(core: &Vendetta) {
    let (one, two, all) = (|| "one".to_owned(), || "two".to_owned(), || BUILT_IN.to_owned());
    let library = core.library(one()).unwrap();
    assert_eq!(library.len(), 2);
    let a = library.iter().find(|e| e.item.id == "a").unwrap();
    assert_eq!((a.tracking.chapter.as_deref(), a.tracking.score, a.added_at.as_deref()), (Some("5"), Some(8.0), Some("2025-01-01T00:00:00Z")));
    assert!(core.library(two()).unwrap()[0].is_pending, "the unsent change is still pending");
    let twins = core.store.linked_series("one", "a").unwrap();
    assert_eq!(twins.iter().map(|t| (t.tracker.as_str(), t.item.id.as_str())).collect::<Vec<_>>(), [("two", "x")]);

    // Linked series share the data of both.
    for (tracker, id) in [(one(), "a"), (two(), "x")] {
        let links = core.source_links(tracker.clone(), id.into()).unwrap();
        assert_eq!(links.iter().filter(|l| l.source == "7").map(|l| l.manga.as_str()).collect::<Vec<_>>(), ["/m/2", "/m/1"], "the preferred source stays first");
        assert_eq!(links.len(), 3);
        let (marks, unread) = core.store.chapter_marks(&tracker, id).unwrap();
        let first = marks.iter().find(|r| r.chapter == "c1").unwrap();
        assert_eq!((first.is_finished, first.page, first.page_offset, first.read_at), (true, 4, 0.5, 1_700_090_000), "read, and later opened again");
        assert!(marks.iter().any(|r| r.chapter == "c2" && r.is_finished));
        assert!(unread.contains("c3"));
        assert_eq!(core.bookmarks(tracker.clone(), Some(id.into())).unwrap().len(), 1);
        let options = core.series_options(tracker.clone(), id.into()).unwrap();
        assert!(options.is_muted && options.note == "Mine");
        assert_eq!(core.store.comment_series("somewhere", &tracker, id).unwrap().unwrap().id, "z");
        let reader = core.reader_options(ReaderScope::Series { tracker, id: id.into() }).unwrap();
        assert_eq!((reader.mode, reader.dimming, reader.warmth), (crate::ReaderMode::LongStrip, 0.25, 0.5));
        assert_eq!(reader.chapter_transitions, crate::reader::chapter_transitions::ChapterTransitionStyle::Off, "this was a switch in version 0.1.1");
    }
    let link = |manga: &str| core.source_links(one(), "a".into()).unwrap().into_iter().find(|l| l.manga == manga).unwrap();
    assert_eq!(core.store.chapter_match("one", "a", &link("/m/1"), "c3").unwrap().as_deref(), Some("p3"));
    assert!(core.store.chapter_marks("one", "b").unwrap().1.contains("c9"));
    assert_eq!(core.reader_options(ReaderScope::Series { tracker: one(), id: "b".into() }).unwrap().mode, crate::ReaderMode::Vertical);
    assert_eq!(core.store.custom_covers("one").unwrap().len(), 1);
    assert_eq!(core.store.group_rules("one", Some("a")).unwrap().len(), 2);
    let categories = core.categories(one()).unwrap();
    assert_eq!(categories.iter().map(|c| (c.name.as_str(), c.series.len())).collect::<Vec<_>>(), [("Best", 1), ("Later", 0)]);
    assert_eq!(categories[0].rule, crate::CategoryRule::Hidden);
    assert_eq!(core.bookmarks(two(), None).unwrap().len(), 2);
    assert_eq!(core.store.ignored_series("one").unwrap().len(), 1);

    let history = core.history(all(), String::new(), HistoryFilter::All, 0, 10).unwrap();
    assert_eq!(history.iter().map(|h| (h.item.title.as_str(), h.progress.chapter.as_str())).collect::<Vec<_>>(), [("Left", "c7"), ("A of two", "c1"), ("A", "c1")], "chapter 1 was read on both trackers");
    let spent = core.reading_statistics(all(), StatisticsPeriod::All, 0, vec![]).unwrap();
    assert_eq!((spent.seconds, spent.chapter_count), (710, 8));

    let options = core.app_options().unwrap();
    assert_eq!((options.columns, options.after_reading), (4, crate::AfterReading::Keep3));
}

#[test]
fn migrates_library_of_0_1_1() {
    let (f, one) = (Fixture::new(), || "one".to_owned());
    let (folder, backup) = (f.data(), {
        std::fs::create_dir_all(f.data()).unwrap();
        let db = database(&Path::new(&f.data()).join("vendetta.db"));
        db.execute_batch(LIBRARY_0_1_1).unwrap();
        backup(&db)
    });
    {
        let core = f.open();
        assert_library_is_complete(&core);
        assert!(core.app_options().unwrap().uses_app_lock);
        assert_eq!(core.hidden_pages().unwrap().len(), 1);
        // The folder that version 0.1.1 used for this chapter.
        let folder = Path::new(&folder).join("downloads/eb2181bc740e1d1b09a3d285697b4bd0");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("0000"), "page").unwrap();
        assert_eq!(core.downloaded_chapter(one(), "a".into(), "c1".into()).unwrap().unwrap().files.len(), 1);
        assert_eq!(core.store.setting("mature").unwrap().as_deref(), Some("true"));
    }
    assert_library_is_complete(&f.open());

    // The copy from before the update still works with version 0.1.1.
    assert!(crate::backup::local_backups::pre_update_library_date(folder.clone()).is_some());
    crate::backup::local_backups::restore_pre_update_library(folder.clone()).unwrap();
    let db = Connection::open(Path::new(&folder).join("vendetta.db")).unwrap();
    assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), MIGRATIONS_IN_0_1_1 as i64);
    assert_eq!(db.query_row("SELECT count(*) FROM history", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
    drop(db);
    assert_library_is_complete(&f.open());

    // Backups of 0.1.1 can be restored, also twice and into a library that has data.
    let other = Fixture::new();
    let to = other.open();
    let install = |core: &Vendetta| ["one", "two"].iter().for_each(|t| core.store.save_tracker(t, "1.0.0", "", "", "").unwrap());
    install(&to);
    for _ in 0..2 {
        futures::executor::block_on(to.restore_backup(backup.clone(), None)).unwrap();
        assert_library_is_complete(&to);
    }
    assert!(!to.app_options().unwrap().uses_app_lock, "a backup must not change the app lock");
    // The same goes for backups of this version.
    let new = Fixture::new();
    let last = new.open();
    install(&last);
    for _ in 0..2 {
        futures::executor::block_on(last.restore_backup(to.create_backup().unwrap(), None)).unwrap();
        assert_library_is_complete(&last);
    }
    assert_eq!(last.store.export_tables().unwrap(), to.store.export_tables().unwrap());
    let here = f.open();
    let before = here.store.export_tables().unwrap();
    futures::executor::block_on(here.restore_backup(backup, None)).unwrap();
    let after = here.store.export_tables().unwrap();
    assert_eq!((after.readings.len(), after.chapter_marks), (before.readings.len(), before.chapter_marks), "restoring must not add anything twice");
}

#[test]
fn library_from_before_an_update_knows_its_backups() {
    let f = Fixture::new();
    let data = std::path::PathBuf::from(f.data());
    std::fs::create_dir_all(data.join("backups")).unwrap();
    database(&data.join("vendetta.db")).execute_batch(LIBRARY_0_1_1).unwrap();
    // Names had no id then.
    std::fs::write(data.join(format!("backups/{}.gz", crate::store::now() - 60)), "a backup").unwrap();
    f.open().create_local_backup_if_due().unwrap();
    crate::backup::local_backups::restore_pre_update_library(f.data()).unwrap();
    let core = f.open();
    assert_eq!(core.local_backups().into_iter().map(|b| b.label).collect::<Vec<_>>(), [None]);
    assert!(core.latest_regular_backup().is_some());
}

/// It is the only file of that library, and the copy from before an update belongs to the open one.
#[test]
fn export_of_an_older_library_changes_nothing() {
    let f = Fixture::new();
    let core = f.open();
    let (path, copy) = (core.data_dir().join("aside-5.db"), core.data_dir().join("before-5.db"));
    let db = database(&path);
    db.execute_batch(LIBRARY_0_1_1).unwrap();
    std::fs::write(&copy, "of the open library").unwrap();
    assert!(!core.export_set_aside_library(5).unwrap().is_empty());
    assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), MIGRATIONS_IN_0_1_1 as i64);
    assert_eq!(std::fs::read(&copy).unwrap(), b"of the open library");
    drop(db);
    // Once it is the open one, that copy would bring back the wrong library.
    core.open_set_aside_library(5).unwrap();
    assert!(!copy.exists());
}

#[test]
fn migrates_library_of_later_builds() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.data()).unwrap();
    let db = database(&Path::new(&f.data()).join("vendetta.db"));
    db.execute_batch(LIBRARY_0_1_1).unwrap();
    let migration_count = MIGRATIONS.iter().position(|sql| sql.contains("CREATE TABLE members")).unwrap();
    db.execute_batch(&format!("BEGIN; {} COMMIT;", MIGRATIONS[MIGRATIONS_IN_0_1_1..migration_count].join(";\n"))).unwrap();
    db.pragma_update(None, "user_version", migration_count as i64).unwrap();
    db.execute_batch(ROWS_AFTER_0_1_1).unwrap();
    drop(db);

    let core = f.open();
    assert_library_is_complete(&core);
    let assert_later_rows_are_complete = |core: &Vendetta| {
        let favorites = |tracker: &str, series: Option<&str>| -> Vec<_> {
            let found = core.favorite_pages(tracker.into(), series.map(str::to_owned), String::new()).unwrap();
            found.into_iter().map(|f| (f.item.title, f.pages.into_iter().map(|p| p.id).collect::<Vec<_>>().concat())).collect()
        };
        for (tracker, id, title) in [("one", "a", "A"), ("two", "x", "A of two")] {
            assert_eq!(favorites(tracker, Some(id)), [(title.to_owned(), "p2p1".to_owned())]);
            let marks = core.page_marks(tracker.into(), id.into(), "c1".into(), 9).unwrap();
            assert_eq!((marks.skipped, marks.unpaired), (vec![0], vec![3]));
        }
        assert_eq!(favorites("two", None).len(), 2);
        let all = favorites(BUILT_IN, None);
        assert_eq!((all[0].0.as_str(), all[1].1.as_str(), all.len()), ("Only a page", "p2p1", 2), "linked series are one series");
        assert_eq!(core.reader_options(ReaderScope::Kind { kind: crate::SeriesKind::Manhwa }).unwrap().contrast, 1.25);
        // Each tracker counts chapters in its own way.
        let options = |tracker: &str, id: &str| core.series_options(tracker.into(), id.into()).unwrap();
        let counts = |tracker: &str, id: &str| (options(tracker, id).first_chapter, options(tracker, id).chapter_offset);
        assert_eq!((counts("one", "a"), counts("two", "x"), options("two", "x").ambiguous_trackers), ((3, 100), (0, 0), vec!["three".to_owned()]));
        let person = crate::PageRef { id: "person".into(), title: None, params: Default::default() };
        assert!(core.is_following("one".into(), person).unwrap());
        assert_eq!(core.comment_filters().unwrap().hidden_authors, ["Someone"]);
        let of_one = core.app_options().unwrap().for_tracker("one");
        assert_eq!((of_one.changes_status, of_one.links_new_series), (Some(false), Some(true)));
        let read = || core.store.chapter_marks("two", "z").unwrap().0.into_iter().filter(|r| r.is_finished).count();
        assert_eq!(read(), 1);
        let undo = core.stop_rereading("two".into(), "z".into()).unwrap().unwrap();
        assert_eq!((read(), core.tracking_of("two", "z").unwrap().unwrap().chapter.as_deref()), (3, Some("9")));
        core.undo(undo).unwrap();
        assert_eq!(read(), 1);
    };
    assert_later_rows_are_complete(&core);
    assert_eq!(core.store.jobs(Some(("one", "a"))).unwrap().len(), 1);
    assert_eq!(core.viewed_series("one".into()).unwrap()[0].item.id, "seen");
    let count = |table: &str| core.store.db().query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!((count("visits"), count("release_lists")), (1, 1));

    let other = Fixture::new();
    let to = other.open();
    ["one", "two"].iter().for_each(|t| to.store.save_tracker(t, "1.0.0", "", "", "").unwrap());
    futures::executor::block_on(to.restore_backup(core.create_backup().unwrap(), None)).unwrap();
    assert_library_is_complete(&to);
    assert_later_rows_are_complete(&to);
}

/// The app can be closed, or the battery can run out, during the migration.
#[test]
fn interrupted_migration_can_be_repeated() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.data()).unwrap();
    let path = Path::new(&f.data()).join("vendetta.db");
    let db = database(&path);
    db.execute_batch(LIBRARY_0_1_1).unwrap();
    // With a small cache, SQLite writes changes to the log before the commit.
    db.pragma_update(None, "cache_size", 1).unwrap();
    let log = || std::fs::metadata(path.with_extension("db-wal")).unwrap().len();
    let missing = &MIGRATIONS[MIGRATIONS_IN_0_1_1..];
    for steps in [missing.len() / 2, missing.len()] {
        let before = log();
        db.execute_batch("BEGIN").unwrap();
        missing[..steps].iter().for_each(|sql| db.execute_batch(sql).unwrap());
        assert!(steps < missing.len() || log() > before, "uncommitted changes are in the log");
        let stopped = Fixture::new();
        std::fs::create_dir_all(stopped.data()).unwrap();
        for name in ["vendetta.db", "vendetta.db-wal"] {
            std::fs::copy(path.with_file_name(name), Path::new(&stopped.data()).join(name)).unwrap();
        }
        db.execute_batch("ROLLBACK").unwrap();
        assert_library_is_complete(&stopped.open());
    }
}

#[test]
fn migration_is_pending_until_the_library_opens() {
    let f = Fixture::new();
    let is_pending = || is_migration_pending(f.data());
    assert!(!is_pending(), "there is no library yet");
    std::fs::create_dir_all(f.data()).unwrap();
    database(&Path::new(&f.data()).join("vendetta.db"));
    assert!(is_pending());
    let core = f.open();
    assert!(!is_pending());
    drop(core);
    assert!(!is_pending());
}

/// Another process of the app can still be writing to a slow disk.
#[test]
fn migration_waits_for_locked_library() {
    let f = Fixture::new();
    drop(f.open());
    let db = Connection::open(Path::new(&f.data()).join("vendetta.db")).unwrap();
    db.execute_batch("BEGIN IMMEDIATE; INSERT INTO settings VALUES ('', 'last', 'thing', 0)").unwrap();
    let writes = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(7));
        db.execute_batch("COMMIT").unwrap();
    });
    assert_eq!(f.open().store.setting("last").unwrap().as_deref(), Some("thing"));
    writes.join().unwrap();
}

#[test]
fn failed_migration_leaves_library_unchanged() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.data()).unwrap();
    let path = Path::new(&f.data()).join("vendetta.db");
    let db = database(&path);
    db.execute_batch(LIBRARY_0_1_1).unwrap();
    // Version 0.1.1 stored an invalid offset as null, which must not make the migration fail.
    db.execute_batch("UPDATE history SET reading = json_set(reading, '$.offset', json('null')) WHERE chapter = 'c2'").unwrap();
    // This table makes a migration fail.
    db.execute_batch("CREATE TABLE actions (a)").unwrap();
    drop(db);
    assert!(f.try_open().is_err());
    let db = Connection::open(&path).unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM history", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
    db.execute_batch("DROP TABLE actions").unwrap();
    drop(db);
    assert_library_is_complete(&f.open());
}

/// `nb test --release timings -- --ignored`. It fails on purpose, so that the numbers show.
#[test]
#[ignore = "only to look at the numbers"]
fn timings() {
    let mut report = String::new();
    for (series, chapters) in [(1000, 20_000), (2000, 200_000), (5000, 100_000)] {
        let f = Fixture::new();
        std::fs::create_dir_all(f.data()).unwrap();
        fill(&database(&Path::new(&f.data()).join("vendetta.db")), series, chapters);
        report += &format!("\n{series} series, {chapters} chapters\n");
        let mut time = |what: &str, times: u32, work: &dyn Fn()| {
            let start = Instant::now();
            (0..times).for_each(|_| work());
            report += &format!("{what:<34}{:>9.2} ms\n", start.elapsed().as_secs_f64() * 1000.0 / f64::from(times));
        };
        time("open, the first time", 1, &|| drop(f.open()));
        time("open again", 5, &|| drop(f.open()));
        let core = f.open();
        let (one, all) = (|| "one".to_owned(), || BUILT_IN.to_owned());
        let reading = |page| ChapterProgress { chapter: "c999".into(), name: "Chapter 999".into(), page, page_offset: 0.0, page_count: 10, is_finished: false, read_at: 0 };
        time("library of one tracker", 10, &|| drop(core.library(one()).unwrap()));
        time("library of all trackers", 10, &|| drop(core.library(all()).unwrap()));
        time("find one series", 20, &|| assert!(core.tracking_of("one", "s1").unwrap().is_some()));
        time("history of one, first page", 10, &|| assert_eq!(core.history(one(), String::new(), HistoryFilter::All, 0, 100).unwrap().len(), 100));
        time("history of all, first page", 10, &|| assert_eq!(core.history(all(), String::new(), HistoryFilter::All, 0, 100).unwrap().len(), 100));
        time("history of all, each series once", 5, &|| assert_eq!(core.store.history(&[one()], &HistoryQuery { latest_only: true, ..Default::default() }, 0, 100).unwrap().len(), 100));
        time("chapters read of one series", 20, &|| assert!(!core.series_history(one(), "s1".into()).unwrap().is_empty()));
        time("remember a page", 20, &|| core.record_reading(one(), SeriesItem { id: "s1".into(), title: "S".into(), ..Default::default() }, reading(3), 5).unwrap());
        time("statistics of all", 5, &|| drop(core.reading_statistics(all(), StatisticsPeriod::Year, 0, vec![]).unwrap()));
        time("make a backup", 2, &|| drop(core.create_backup().unwrap()));
        let backup = core.create_backup().unwrap();
        report += &format!("{:<34}{:>9.2} MB\n", "size of the backup", backup.len() as f64 / 1e6);
        let other = Fixture::new();
        let to = other.open();
        let start = Instant::now();
        futures::executor::block_on(to.restore_backup(backup, None)).unwrap();
        report += &format!("{:<34}{:>9.2} ms\n", "restore it", start.elapsed().as_secs_f64() * 1000.0);
        let size = std::fs::metadata(Path::new(&f.data()).join("vendetta.db")).unwrap().len();
        report += &format!("{:<34}{:>9.2} MB\n", "size of the database", size as f64 / 1e6);
    }
    panic!("{report}");
}

/// The options of categories came later than the log.
#[test]
fn logged_changes_of_categories_can_still_be_undone() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.data()).unwrap();
    let db = database(&Path::new(&f.data()).join("vendetta.db"));
    let migration_count = MIGRATIONS.iter().position(|sql| sql.contains("ALTER TABLE categories ADD COLUMN options")).unwrap();
    db.execute_batch(&format!("BEGIN; {} COMMIT;", MIGRATIONS[MIGRATIONS_IN_0_1_1..migration_count].join(";\n"))).unwrap();
    db.pragma_update(None, "user_version", migration_count as i64).unwrap();
    db.execute_batch(r#"
        INSERT INTO categories VALUES ('one', 'Later', 2, '"hidden"');
        INSERT INTO actions VALUES (1, unixepoch() - 60, ''), (2, unixepoch() - 30, '');
        INSERT INTO changes (action, place, key, before, after) VALUES
            (1, 'categories', '["one","Best"]', '{"tracker":"one","name":"Best","position":1,"rule":"\"locked\""}', NULL),
            (2, 'categories', '["one","Later"]', '{"tracker":"one","name":"Later","position":2,"rule":"\"shown\""}', NULL),
            (2, 'categories', '["one","Later"]', NULL, '{"tracker":"one","name":"Later","position":2,"rule":"\"hidden\""}');
    "#).unwrap();
    drop(db);
    let core = f.open();
    for change in core.recent_changes().unwrap() {
        assert!(change.can_undo, "{}", change.label);
        core.undo_change(change.id).unwrap();
    }
    let categories: Vec<_> = core.categories("one".into()).unwrap().into_iter().map(|c| (c.name, c.rule)).collect();
    assert_eq!(categories, [("Best".to_owned(), crate::CategoryRule::Locked), ("Later".to_owned(), crate::CategoryRule::Shown)]);
}

/// A development version kept these in the cache, which an update of the plugin clears.
#[test]
fn pages_changed_by_hand_leave_the_cache() {
    let f = Fixture::new();
    std::fs::create_dir_all(f.data()).unwrap();
    let db = database(&Path::new(&f.data()).join("vendetta.db"));
    let migration_count = MIGRATIONS.iter().position(|sql| sql.contains("CREATE TABLE rebuilt_pages")).unwrap();
    db.execute_batch(&format!("BEGIN; {} COMMIT;", MIGRATIONS[MIGRATIONS_IN_0_1_1..migration_count].join(";\n"))).unwrap();
    db.pragma_update(None, "user_version", migration_count as i64).unwrap();
    db.execute_batch(r#"
        INSERT INTO members (tracker, id, series, item) VALUES ('one', 'a/b_', 1, '{}'), ('one', 'a', 2, '{}');
        INSERT INTO page_cache VALUES
            ('one', 'pages/a/b_/v1 c1', '{"images":2,"is_by_hand":true,"heights":[9,9],"pages":[[[0,0,9],[1,0,9]]],"next":[2,0]}', unixepoch()),
            ('one', 'pages/a/c2', '{"images":2,"is_searched":true,"heights":[9,9],"pages":[[[0,0,9]],[[1,0,9]]],"next":[2,0]}', unixepoch()),
            ('one', 'pages/a/c3', 'broken', unixepoch()), ('one', '["chapters",["a"]]', '[]', unixepoch());
    "#).unwrap();
    drop(db);
    let core = f.open();
    core.clear_cache().unwrap();
    let pages = |series: &str, chapter: &str| core.store.rebuilt_pages("one", series, chapter).unwrap().into_iter().map(|saved| saved.images).collect::<Vec<_>>();
    assert_eq!((pages("a/b_", "v1 c1"), pages("a", "c2")), (vec![2], vec![]));
}
