//! How the database came to look the way it does.


/// One entry per schema version; never edit one that has shipped.
pub(super) const MIGRATIONS: &[&str] = &[r"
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
"];
