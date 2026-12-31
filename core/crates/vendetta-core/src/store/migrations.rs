//! How the database came to look the way it does.

/// One entry per schema version; never edit one that has shipped.
pub(crate) const MIGRATIONS: &[&str] = &[r"
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE trackers (
        id TEXT PRIMARY KEY,
        version TEXT NOT NULL,
        sha256 TEXT NOT NULL,
        installed_at INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE http_cache (
        tracker TEXT NOT NULL,
        url TEXT NOT NULL,
        body BLOB NOT NULL,
        expires_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, url)
    );
    CREATE TABLE page_cache (
        tracker TEXT NOT NULL,
        key TEXT NOT NULL,
        value TEXT NOT NULL,
        stored_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, key)
    );
", r"
    CREATE TABLE library (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        entry TEXT NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
    -- Edits the tracker doesn't have yet. NULL means not in the library.
    CREATE TABLE outbox (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        base TEXT,
        wanted TEXT,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
", r"
    -- Empty for trackers that ship with the app.
    ALTER TABLE trackers ADD COLUMN repository TEXT NOT NULL DEFAULT '';
    CREATE TABLE repositories (
        url TEXT PRIMARY KEY,
        -- The last index that was signed with, or came with, the trusted key.
        contents TEXT NOT NULL,
        key TEXT,
        -- A different key that the reader hasn't approved. Empty when the repository dropped its key.
        offered_key TEXT,
        checked_at INTEGER NOT NULL
    );
", r"
    CREATE TABLE links (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        source TEXT NOT NULL,
        manga TEXT NOT NULL,
        link TEXT NOT NULL,
        -- The highest is the preferred one.
        priority INTEGER NOT NULL,
        PRIMARY KEY (tracker, series, source, manga)
    ) WITHOUT ROWID;
    -- Chapters that the reader matched by hand.
    CREATE TABLE choices (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        source TEXT NOT NULL,
        manga TEXT NOT NULL,
        chapter TEXT NOT NULL,
        picked TEXT NOT NULL,
        tracker_number TEXT,
        source_number TEXT,
        chosen_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, series, source, manga, chapter)
    );
    CREATE TABLE positions (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT NOT NULL,
        page INTEGER NOT NULL,
        pages INTEGER NOT NULL,
        PRIMARY KEY (tracker, series, chapter)
    ) WITHOUT ROWID;
", r"
    -- Mihon extensions that run on this device.
    CREATE TABLE extension_repositories (
        url TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        key TEXT NOT NULL,
        contents BLOB NOT NULL,
        checked_at INTEGER NOT NULL
    );
    CREATE TABLE extensions (package TEXT PRIMARY KEY, extension TEXT NOT NULL) WITHOUT ROWID;
", r"
    -- Positions and choices were kept under ids that could change.
    DROP TABLE positions;
    DELETE FROM choices;
    CREATE TABLE history (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT NOT NULL,
        item TEXT NOT NULL,
        reading TEXT NOT NULL,
        finished INTEGER NOT NULL,
        seconds INTEGER NOT NULL,
        read_at INTEGER NOT NULL,
        first_read_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, series, chapter)
    ) WITHOUT ROWID;
    CREATE INDEX history_by_time ON history (tracker, read_at);
", r"
    CREATE TABLE categories (
        tracker TEXT NOT NULL,
        name TEXT NOT NULL,
        position INTEGER NOT NULL,
        PRIMARY KEY (tracker, name)
    ) WITHOUT ROWID;
    CREATE TABLE category_series (
        tracker TEXT NOT NULL,
        name TEXT NOT NULL,
        series TEXT NOT NULL,
        PRIMARY KEY (tracker, name, series)
    ) WITHOUT ROWID;
    CREATE TABLE group_rules (
        tracker TEXT NOT NULL,
        -- Empty for all of them.
        series TEXT NOT NULL,
        name TEXT NOT NULL,
        choice TEXT NOT NULL,
        PRIMARY KEY (tracker, series, name)
    ) WITHOUT ROWID;
    CREATE TABLE bookmarks (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT NOT NULL,
        bookmark TEXT NOT NULL,
        added_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, series, chapter)
    ) WITHOUT ROWID;
", r"
    -- Covers that the reader picked.
    CREATE TABLE covers (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        cover TEXT NOT NULL,
        original TEXT,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
", r"
    -- Chapters to read again, although the tracker's number or the history says that they were read.
    CREATE TABLE unread (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT NOT NULL,
        marked_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, series, chapter)
    ) WITHOUT ROWID;
", r"
    CREATE TABLE downloads (
        -- In the order they were asked for.
        position INTEGER PRIMARY KEY AUTOINCREMENT,
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT NOT NULL,
        waits INTEGER NOT NULL,
        download TEXT NOT NULL,
        UNIQUE (tracker, series, chapter)
    );
", r"
    -- What sources want back about the series they listed. The app's own tracker knows them by their source.
    CREATE TABLE source_series (
        series TEXT PRIMARY KEY,
        link TEXT NOT NULL,
        seen_at INTEGER NOT NULL,
        checked_at INTEGER NOT NULL DEFAULT 0
    ) WITHOUT ROWID;
", r"
    -- The same series on several trackers. A change to one of a cluster goes to all.
    CREATE TABLE twins (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        cluster TEXT NOT NULL,
        item TEXT NOT NULL,
        PRIMARY KEY (tracker, series),
        UNIQUE (cluster, tracker)
    ) WITHOUT ROWID;
", r"
    -- The newest chapter by the linked source, for trackers that don't know it.
    CREATE TABLE source_chapters (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT,
        updated_at TEXT,
        checked_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
", r"
    -- What is different for one series, other than in the reader.
    CREATE TABLE series_options (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        options TEXT NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
    -- Series that the reader doesn't want to come across.
    CREATE TABLE unwanted (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        item TEXT NOT NULL,
        added_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
", r"
    -- When how much was read. `history` only knows the last time of each chapter.
    CREATE TABLE reading_times (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        hour INTEGER NOT NULL,
        seconds INTEGER NOT NULL,
        chapters INTEGER NOT NULL,
        PRIMARY KEY (tracker, series, hour)
    ) WITHOUT ROWID;
    INSERT INTO reading_times SELECT tracker, series, read_at / 3600, sum(seconds), sum(finished) FROM history
        WHERE json_extract(reading, '$.pages') > 0 GROUP BY tracker, series, read_at / 3600;
    CREATE TABLE hidden_pages (
        bits BLOB PRIMARY KEY,
        aspect REAL NOT NULL,
        picture BLOB NOT NULL,
        added_at INTEGER NOT NULL
    ) WITHOUT ROWID;
", r"
    -- What a series is called where its comments come from.
    CREATE TABLE comment_series (
        provider TEXT NOT NULL,
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        item TEXT NOT NULL,
        PRIMARY KEY (provider, tracker, series)
    ) WITHOUT ROWID;
", r#"
    -- Whether its series show everywhere, as `CategoryRule` writes it.
    ALTER TABLE categories ADD COLUMN rule TEXT NOT NULL DEFAULT '"shown"';
"#, r"
    -- Comics that the reader added as files, as the core writes them.
    CREATE TABLE own_series (
        id TEXT PRIMARY KEY,
        data TEXT NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE own_chapters (
        id TEXT PRIMARY KEY,
        series TEXT NOT NULL,
        data TEXT NOT NULL
    ) WITHOUT ROWID;
", r"
    -- Series that a tracker calls mature somewhere, because its library may not say it.
    CREATE TABLE mature (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
", r"
    -- What to look for on pages, as the core writes it. Empty for whole pages from before.
    ALTER TABLE hidden_pages ADD COLUMN piece BLOB NOT NULL DEFAULT x'';
", r"
    -- The checksum of a tracker's files as they were installed. Empty for those from before this was kept.
    ALTER TABLE trackers ADD COLUMN files TEXT NOT NULL DEFAULT '';
", r"
    -- What each source had of a series, and since when. `place` is where the source is, or `tracker` for what a tracker said.
    CREATE TABLE release_lists (
        id INTEGER PRIMARY KEY,
        place TEXT NOT NULL,
        source TEXT NOT NULL,
        manga TEXT NOT NULL,
        checked_at INTEGER NOT NULL,
        -- Since when the source has much less than before, which isn't believed at once.
        doubted_at INTEGER,
        UNIQUE (place, source, manga)
    );
    CREATE TABLE releases (
        list INTEGER NOT NULL,
        id TEXT NOT NULL,
        -- As the source arranges them. Nothing for what it no longer has.
        position INTEGER,
        -- 0 for what was there when the list was seen for the first time.
        found_at INTEGER NOT NULL,
        out_at INTEGER NOT NULL,
        chapter TEXT NOT NULL,
        PRIMARY KEY (list, id)
    ) WITHOUT ROWID;
    CREATE INDEX releases_by_time ON releases (out_at);
", r"
    -- What has to be done yet, whoever asked for it.
    CREATE TABLE jobs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL,
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        -- Such as the chapter. Each thing is only wanted once.
        key TEXT NOT NULL,
        position INTEGER NOT NULL,
        tries INTEGER NOT NULL DEFAULT 0,
        -- Why it is over without being done.
        failure TEXT,
        -- For those whose outcome is looked at later.
        done_at INTEGER,
        data TEXT NOT NULL,
        UNIQUE (kind, tracker, series, key)
    );
    CREATE INDEX jobs_in_order ON jobs (position);
    -- Sources that are left alone for a while. Without a time until the reader did something.
    CREATE TABLE resting (
        lane TEXT PRIMARY KEY,
        tries INTEGER NOT NULL,
        until INTEGER,
        why TEXT NOT NULL
    ) WITHOUT ROWID;
    -- Those that failed get another chance, as a full disk made all of them fail.
    INSERT INTO jobs (kind, tracker, series, key, position, data)
        SELECT 'download', tracker, series, chapter, position, download FROM downloads WHERE json_extract(download, '$.is_done') IS NOT 1;
    DELETE FROM downloads WHERE json_extract(download, '$.is_done') IS NOT 1;
    ALTER TABLE downloads DROP COLUMN waits;
", r"
    -- The newest chapter that was known when a series was last opened.
    CREATE TABLE visits (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter REAL NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
    -- It meant that nothing was chosen. Now it means never.
    UPDATE series_options SET options = json_remove(options, '$.ready') WHERE json_extract(options, '$.ready') = 'off';
", r"
    -- The one that a job waits for although it isn't the first that it could take.
    ALTER TABLE jobs ADD COLUMN lane TEXT;
", r"
    -- There can be several servers. Their pictures no longer say where the server is, as that can change.
    CREATE TEMP TABLE moving AS SELECT iif(key = 'komga-server', 'komga', 'suwayomi') AS id, value, json_extract(value, '$.url') || '/api/' AS was,
        'extension://' || iif(key = 'komga-server', 'komga', 'suwayomi') || '/api/' AS now
        FROM settings WHERE key IN ('source-server', 'komga-server') AND json_valid(value) AND json_extract(value, '$.url') IS NOT NULL;
    INSERT INTO settings SELECT 'servers', json_group_array(json(json_set(value, '$.id', id, '$.kind', id))) FROM moving HAVING count(*) > 0;
    DELETE FROM settings WHERE key IN ('source-server', 'komga-server');
    UPDATE links SET link = replace(link, was, now) FROM moving WHERE instr(link, was);
    UPDATE source_series SET link = replace(link, was, now) FROM moving WHERE instr(link, was);
    UPDATE library SET entry = replace(entry, was, now) FROM moving WHERE instr(entry, was);
    UPDATE history SET item = replace(item, was, now) FROM moving WHERE instr(item, was);
    UPDATE bookmarks SET bookmark = replace(bookmark, was, now) FROM moving WHERE instr(bookmark, was);
    UPDATE downloads SET download = replace(download, was, now) FROM moving WHERE instr(download, was);
    UPDATE jobs SET data = replace(data, was, now) FROM moving WHERE instr(data, was);
    UPDATE unwanted SET item = replace(item, was, now) FROM moving WHERE instr(item, was);
    UPDATE twins SET item = replace(item, was, now) FROM moving WHERE instr(item, was);
    UPDATE comment_series SET item = replace(item, was, now) FROM moving WHERE instr(item, was);
    UPDATE page_cache SET value = replace(page_cache.value, was, now) FROM moving WHERE instr(page_cache.value, was);
    DROP TABLE moving;
", r"
    -- Pages to see again. Their pictures are files.
    CREATE TABLE favorite_pages (
        id TEXT PRIMARY KEY,
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT NOT NULL,
        page TEXT NOT NULL,
        added_at INTEGER NOT NULL
    ) WITHOUT ROWID;
    -- What was decided about single pages by hand, in a chapter that has that many of them.
    CREATE TABLE page_marks (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        chapter TEXT NOT NULL,
        page INTEGER NOT NULL,
        pages INTEGER NOT NULL,
        mark TEXT NOT NULL,
        PRIMARY KEY (tracker, series, chapter, page, mark)
    ) WITHOUT ROWID;
", r"
    -- A series of our own, whatever trackers call it. Its number is made up, so that two devices never give the same one to two series.
    CREATE TABLE members (
        tracker TEXT NOT NULL,
        id TEXT NOT NULL,
        series INTEGER NOT NULL,
        -- As the tracker described it last. Without a title nobody has asked yet.
        item TEXT NOT NULL,
        -- Whether another id took its place there.
        former INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (tracker, id)
    ) WITHOUT ROWID;
    CREATE UNIQUE INDEX members_by_series ON members (series, tracker) WHERE NOT former;
    CREATE TEMP TABLE clusters AS SELECT cluster, random() & 0x7fffffffffffffff AS series FROM twins GROUP BY cluster;
    INSERT INTO members SELECT t.tracker, t.series, c.series, t.item, 0 FROM twins t JOIN clusters c USING (cluster);
    INSERT OR IGNORE INTO members SELECT tracker, series, random() & 0x7fffffffffffffff, json_object('id', series, 'title', ''), 0 FROM (
        SELECT tracker, series FROM history UNION SELECT tracker, series FROM unread UNION SELECT tracker, series FROM reading_times
        UNION SELECT tracker, series FROM bookmarks UNION SELECT tracker, series FROM covers UNION SELECT tracker, series FROM series_options
        UNION SELECT tracker, series FROM links UNION SELECT tracker, series FROM choices UNION SELECT tracker, series FROM comment_series
        UNION SELECT tracker, series FROM favorite_pages UNION SELECT tracker, series FROM page_marks
        UNION SELECT tracker, series FROM group_rules WHERE series != '');
    -- With the plus it looks at one series and not, by time, at all of them.
    UPDATE members SET item = coalesce(
        (SELECT json_extract(entry, '$.item') FROM library l WHERE l.tracker = members.tracker AND l.series = id),
        (SELECT h.item FROM history h WHERE h.tracker = members.tracker AND h.series = id ORDER BY +read_at DESC LIMIT 1),
        (SELECT json_extract(bookmark, '$.item') FROM bookmarks b WHERE b.tracker = members.tracker AND b.series = id LIMIT 1),
        (SELECT json_extract(page, '$.item') FROM favorite_pages p WHERE p.tracker = members.tracker AND p.series = members.id LIMIT 1),
        item);

    -- What is known about each chapter now: where it was stopped, and whether it counts as read.
    CREATE TABLE marks (
        series INTEGER NOT NULL,
        chapter TEXT NOT NULL,
        name TEXT NOT NULL,
        page INTEGER NOT NULL,
        offset REAL NOT NULL,
        -- 0 when it was never opened.
        pages INTEGER NOT NULL,
        finished INTEGER NOT NULL,
        -- To read again, although it was finished or the tracker's number says so.
        unread INTEGER NOT NULL,
        read_at INTEGER NOT NULL,
        PRIMARY KEY (series, chapter)
    ) WITHOUT ROWID;
    -- In the order of the table, here and below. Otherwise each row changes another part of the file, which takes minutes with many.
    INSERT INTO marks SELECT m.series, h.chapter, json_extract(reading, '$.name'), json_extract(reading, '$.page'), coalesce(json_extract(reading, '$.offset'), 0),
            json_extract(reading, '$.pages'), finished, 0, read_at
        FROM history h JOIN members m ON m.tracker = h.tracker AND m.id = h.series WHERE true ORDER BY m.series, h.chapter, read_at
        ON CONFLICT DO UPDATE SET name = excluded.name, page = iif(excluded.pages > 0, excluded.page, page), offset = iif(excluded.pages > 0, excluded.offset, offset),
            pages = iif(excluded.pages > 0, excluded.pages, pages), finished = max(finished, excluded.finished), read_at = excluded.read_at;
    INSERT INTO marks SELECT m.series, u.chapter, '', 0, 0, 0, 0, 1, marked_at
        FROM unread u JOIN members m ON m.tracker = u.tracker AND m.id = u.series WHERE true ORDER BY m.series, u.chapter, marked_at
        ON CONFLICT DO UPDATE SET unread = NOT (finished AND read_at > excluded.read_at),
            page = iif(read_at > excluded.read_at, page, 0), offset = iif(read_at > excluded.read_at, offset, 0),
            pages = iif(read_at > excluded.read_at, pages, 0), read_at = max(read_at, excluded.read_at);

    -- Every time that somebody read, which nothing overwrites.
    CREATE TABLE readings (
        id INTEGER PRIMARY KEY,
        series INTEGER NOT NULL,
        -- Whose list it was opened from.
        tracker TEXT NOT NULL,
        -- NULL once it was taken out of the history. Then only the time is left, for the statistics.
        chapter TEXT,
        name TEXT NOT NULL,
        page INTEGER NOT NULL,
        offset REAL NOT NULL,
        pages INTEGER NOT NULL,
        finished INTEGER NOT NULL,
        -- Whether a later one goes on from where this one stopped.
        continued INTEGER NOT NULL,
        -- 1 when the chapter was read to the end and hadn't been before. Those from before this table are sums of an hour.
        chapters INTEGER NOT NULL,
        seconds INTEGER NOT NULL,
        started_at INTEGER NOT NULL,
        ended_at INTEGER NOT NULL
    );
    INSERT INTO readings SELECT random() & 0x7fffffffffffffff AS made_up, m.series, h.tracker, h.chapter, json_extract(reading, '$.name'), json_extract(reading, '$.page'),
            coalesce(json_extract(reading, '$.offset'), 0), json_extract(reading, '$.pages'), finished, 0, 0, 0, min(first_read_at, read_at), read_at
        FROM history h JOIN members m ON m.tracker = h.tracker AND m.id = h.series WHERE json_extract(reading, '$.pages') > 0
    UNION ALL SELECT random() & 0x7fffffffffffffff, m.series, t.tracker, NULL, '', 0, 0, 0, 0, 0, chapters, seconds, hour * 3600, hour * 3600
        FROM reading_times t JOIN members m ON m.tracker = t.tracker AND m.id = t.series
    ORDER BY made_up;
    -- Also with what the statistics add up, so that they needn't look at anything else.
    CREATE INDEX readings_by_series ON readings (series, ended_at, seconds, chapters);
    CREATE INDEX readings_by_time ON readings (ended_at) WHERE chapter IS NOT NULL AND NOT continued;

    ALTER TABLE bookmarks RENAME TO old_bookmarks;
    CREATE TABLE bookmarks (
        series INTEGER NOT NULL,
        chapter TEXT NOT NULL,
        name TEXT NOT NULL,
        added_at INTEGER NOT NULL,
        PRIMARY KEY (series, chapter)
    ) WITHOUT ROWID;
    INSERT OR IGNORE INTO bookmarks SELECT m.series, chapter, json_extract(bookmark, '$.name'), added_at
        FROM old_bookmarks b JOIN members m ON m.tracker = b.tracker AND m.id = b.series ORDER BY added_at;

    ALTER TABLE favorite_pages RENAME TO old_favorite_pages;
    CREATE TABLE favorite_pages (
        id TEXT PRIMARY KEY,
        series INTEGER NOT NULL,
        -- Whose list it was opened from.
        tracker TEXT NOT NULL,
        chapter TEXT NOT NULL,
        page TEXT NOT NULL,
        added_at INTEGER NOT NULL
    ) WITHOUT ROWID;
    INSERT INTO favorite_pages SELECT p.id, m.series, p.tracker, chapter, json_remove(page, '$.item'), added_at
        FROM old_favorite_pages p JOIN members m ON m.tracker = p.tracker AND m.id = p.series;

    ALTER TABLE page_marks RENAME TO old_page_marks;
    CREATE TABLE page_marks (
        series INTEGER NOT NULL,
        chapter TEXT NOT NULL,
        page INTEGER NOT NULL,
        pages INTEGER NOT NULL,
        mark TEXT NOT NULL,
        PRIMARY KEY (series, chapter, page, mark)
    ) WITHOUT ROWID;
    INSERT OR IGNORE INTO page_marks SELECT m.series, chapter, page, pages, mark FROM old_page_marks p JOIN members m ON m.tracker = p.tracker AND m.id = p.series;

    ALTER TABLE covers RENAME TO old_covers;
    CREATE TABLE covers (
        series INTEGER PRIMARY KEY,
        cover TEXT NOT NULL,
        -- What it had there instead.
        tracker TEXT NOT NULL,
        original TEXT
    );
    INSERT OR IGNORE INTO covers SELECT m.series, cover, c.tracker, original FROM old_covers c JOIN members m ON m.tracker = c.tracker AND m.id = c.series;

    ALTER TABLE series_options RENAME TO old_series_options;
    CREATE TABLE series_options (series INTEGER PRIMARY KEY, options TEXT NOT NULL);
    -- Where trackers had different ones, whatever isn't as usual counts.
    INSERT INTO series_options SELECT series, json_group_object(key, json(value)) FROM (
        SELECT m.series, e.key, o.options -> e.fullkey AS value FROM old_series_options o JOIN members m ON m.tracker = o.tracker AND m.id = o.series, json_each(o.options) e
        WHERE e.key NOT IN ('firstChapter', 'ahead') AND e.value NOT IN (0, '', '[]', 'usual') GROUP BY m.series, e.key) GROUP BY series;
    -- How each tracker counts the chapters: where the reader began, or 0, and how far its numbers are ahead of the source's.
    CREATE TABLE counting (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        first_chapter INTEGER NOT NULL,
        ahead INTEGER NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
    INSERT INTO counting SELECT tracker, series, coalesce(json_extract(options, '$.firstChapter'), 0) AS first, coalesce(json_extract(options, '$.ahead'), 0) AS ahead
        FROM old_series_options WHERE first != 0 OR ahead != 0;

    ALTER TABLE links RENAME TO old_links;
    CREATE TABLE links (
        series INTEGER NOT NULL,
        source TEXT NOT NULL,
        manga TEXT NOT NULL,
        link TEXT NOT NULL,
        -- The highest is the preferred one.
        priority INTEGER NOT NULL,
        PRIMARY KEY (series, source, manga)
    ) WITHOUT ROWID;
    CREATE INDEX links_by_source ON links (source, manga);
    INSERT OR IGNORE INTO links SELECT m.series, source, manga, link, priority
        FROM old_links l JOIN members m ON m.tracker = l.tracker AND m.id = l.series ORDER BY priority DESC;

    ALTER TABLE choices RENAME TO old_choices;
    CREATE TABLE choices (
        series INTEGER NOT NULL,
        source TEXT NOT NULL,
        manga TEXT NOT NULL,
        chapter TEXT NOT NULL,
        picked TEXT NOT NULL,
        tracker_number TEXT,
        source_number TEXT,
        chosen_at INTEGER NOT NULL,
        PRIMARY KEY (series, source, manga, chapter)
    );
    INSERT OR REPLACE INTO choices SELECT m.series, source, manga, chapter, picked, tracker_number, source_number, chosen_at
        FROM old_choices c JOIN members m ON m.tracker = c.tracker AND m.id = c.series ORDER BY chosen_at, c.rowid;

    ALTER TABLE group_rules RENAME TO old_group_rules;
    CREATE TABLE group_rules (
        -- One for all series has a tracker and series 0. One for a series has no tracker.
        tracker TEXT NOT NULL,
        series INTEGER NOT NULL,
        name TEXT NOT NULL,
        choice TEXT NOT NULL,
        PRIMARY KEY (tracker, series, name)
    ) WITHOUT ROWID;
    INSERT INTO group_rules SELECT tracker, 0, name, choice FROM old_group_rules WHERE series = '';
    INSERT OR IGNORE INTO group_rules SELECT '', m.series, name, choice FROM old_group_rules r JOIN members m ON m.tracker = r.tracker AND m.id = r.series;

    ALTER TABLE comment_series RENAME TO old_comment_series;
    CREATE TABLE comment_series (
        provider TEXT NOT NULL,
        series INTEGER NOT NULL,
        item TEXT NOT NULL,
        PRIMARY KEY (provider, series)
    ) WITHOUT ROWID;
    INSERT OR IGNORE INTO comment_series SELECT provider, m.series, c.item FROM old_comment_series c JOIN members m ON m.tracker = c.tracker AND m.id = c.series;

    -- One row for each, so that a device or a series can differ in one of them.
    ALTER TABLE settings RENAME TO old_settings;
    CREATE TABLE settings (
        -- Empty for everywhere. See docs/STORAGE.md for the others.
        scope TEXT NOT NULL,
        key TEXT NOT NULL,
        value TEXT NOT NULL,
        changed_at INTEGER NOT NULL,
        PRIMARY KEY (scope, key)
    ) WITHOUT ROWID;
    INSERT INTO settings SELECT '', key, value, 0 FROM old_settings;

    -- What the reader did lately, filled by triggers. See store/change_log.rs.
    CREATE TABLE actions (
        id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL,
        device TEXT NOT NULL
    );
    CREATE INDEX actions_by_time ON actions (at);
    CREATE TABLE changes (
        id INTEGER PRIMARY KEY,
        action INTEGER NOT NULL,
        place TEXT NOT NULL,
        key TEXT NOT NULL,
        -- The whole row. NULL when there was none.
        before TEXT,
        after TEXT
    );
    CREATE INDEX changes_by_action ON changes (action);

    DROP TABLE clusters;
    DROP TABLE twins;
    DROP TABLE history;
    DROP TABLE unread;
    DROP TABLE reading_times;
    DROP TABLE old_bookmarks;
    DROP TABLE old_favorite_pages;
    DROP TABLE old_page_marks;
    DROP TABLE old_covers;
    DROP TABLE old_series_options;
    DROP TABLE old_links;
    DROP TABLE old_choices;
    DROP TABLE old_group_rules;
    DROP TABLE old_comment_series;
    DROP TABLE old_settings;
", "
    -- For the chapters that were opened last.
    CREATE INDEX marks_by_time ON marks (read_at) WHERE pages > 0;
    -- With the series, so that readings on other trackers are skipped without reading the table.
    DROP INDEX readings_by_time;
    CREATE INDEX readings_by_time ON readings (ended_at, series) WHERE chapter IS NOT NULL AND NOT continued;
", "
    -- For syncing devices, which the app cannot do yet. Nothing uses these four tables.
    CREATE TABLE linked_group (
        one INTEGER PRIMARY KEY CHECK (one = 1),
        server TEXT NOT NULL,
        device BLOB NOT NULL,
        -- What `Member::save` returns. The keys are in the system's secure storage.
        state BLOB NOT NULL,
        -- The sealed entry that is on its way.
        sending BLOB,
        -- By device, when it last wrote something, in milliseconds.
        heard TEXT NOT NULL DEFAULT '{}',
        backs_up INTEGER NOT NULL DEFAULT 0,
        backed_up_at INTEGER NOT NULL DEFAULT 0
    );
    -- What is known about synced rows besides their values. Rows and fields that nobody changed since they were linked aren't in it.
    CREATE TABLE sync_rows (
        place TEXT NOT NULL,
        key TEXT NOT NULL,
        -- Odd while the row exists.
        life INTEGER NOT NULL,
        deleted_at INTEGER NOT NULL DEFAULT 0,
        -- The first snapshot that knows that it is deleted.
        deleted_in INTEGER NOT NULL DEFAULT 0,
        -- 1 for something to send, 2 while it is on its way.
        pending INTEGER NOT NULL,
        PRIMARY KEY (place, key)
    ) WITHOUT ROWID;
    CREATE TABLE sync_fields (
        place TEXT NOT NULL,
        key TEXT NOT NULL,
        field TEXT NOT NULL,
        generation INTEGER NOT NULL DEFAULT 0,
        position INTEGER NOT NULL DEFAULT 0,
        time INTEGER NOT NULL,
        device BLOB NOT NULL,
        -- The value, while it has no place in its own table.
        waiting TEXT,
        pending INTEGER NOT NULL,
        PRIMARY KEY (place, key, field)
    ) WITHOUT ROWID;
    -- Series that one device sent to another one.
    CREATE TABLE sent_series (
        id TEXT PRIMARY KEY,
        recipient TEXT NOT NULL,
        sender TEXT NOT NULL,
        -- As each of its trackers calls it, and the chapter.
        content TEXT NOT NULL,
        sent_at INTEGER NOT NULL
    ) WITHOUT ROWID;
", r"
    -- What a category decides about new chapters. The default is always '{}'.
    ALTER TABLE categories ADD COLUMN options TEXT NOT NULL DEFAULT '{}';
    -- Undo writes whole rows, so the logged ones need the column too. NULL stays NULL.
    UPDATE changes SET before = json_set(before, '$.options', '{}'), after = json_set(after, '$.options', '{}') WHERE place = 'categories';
", r"
    -- Series whose source didn't answer when it was last asked for chapters.
    CREATE TABLE failed_checks (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        source_name TEXT NOT NULL,
        error TEXT NOT NULL,
        failed_at INTEGER NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
    -- How the last requests to each source went.
    CREATE TABLE source_records (
        place TEXT NOT NULL,
        source TEXT NOT NULL,
        -- One bit for each of the last requests, the newest first. 1 is a failure.
        failures INTEGER NOT NULL,
        request_count INTEGER NOT NULL,
        -- A moving average of those that were answered, in milliseconds.
        response_time INTEGER,
        PRIMARY KEY (place, source)
    ) WITHOUT ROWID;
", r"
    -- What is out of each volume, for series whose chapter numbers start again in every volume.
    CREATE TABLE released_volumes (
        tracker TEXT NOT NULL,
        series TEXT NOT NULL,
        volumes TEXT NOT NULL,
        PRIMARY KEY (tracker, series)
    ) WITHOUT ROWID;
    ALTER TABLE visits ADD COLUMN volume REAL;
    -- Series that weren't checked since then are only known by their highest number, see `save_released`.
    INSERT OR REPLACE INTO settings (scope, key, value, changed_at) VALUES ('', 'volumes-since', strftime('%s', 'now'), 0);
", r"
    -- The chapter numbers that are dates, for series that have some. The latest one doesn't say how many there are.
    ALTER TABLE released_volumes ADD COLUMN dates TEXT NOT NULL DEFAULT '[]';
", r"
    -- Pages that the user joined or split. Those that were only found are cached. Uploads of a chapter have different numbers of images.
    CREATE TABLE rebuilt_pages (
        series INTEGER NOT NULL,
        chapter TEXT NOT NULL,
        images INTEGER NOT NULL,
        pages TEXT NOT NULL,
        PRIMARY KEY (series, chapter, images)
    ) WITHOUT ROWID;
    -- A development version cached them, too.
    INSERT OR IGNORE INTO rebuilt_pages SELECT m.series, substr(key, length('pages/' || m.id || '/') + 1), value ->> '$.images', value
        FROM page_cache p JOIN members m ON m.tracker = p.tracker AND instr(key, 'pages/' || m.id || '/') = 1
        WHERE key GLOB 'pages/*' AND iif(json_valid(value), value ->> '$.is_by_hand', 0);
"];
