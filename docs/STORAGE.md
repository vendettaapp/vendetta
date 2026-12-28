# Storage

Vendetta stores its data in one SQLite database, `vendetta.db`. Only the code in `core/crates/vendetta-core/src/store` accesses it.
Images and downloaded chapters are separate files in the same folder.

## Series and their IDs

Trackers and sources have their own IDs for a series. These IDs can change, trackers can shut down, and a series can be on several
trackers. For that reason, each series with stored data gets a random number of our own. The table `members` links it to the IDs of the
trackers:

| tracker | id | series | former |
| --- | --- | --- | --- |
| `one` | `a` | 5021… | |
| `two` | `x` | 5021… | |
| `two` | `x-old` | 5021… | yes |

- Data that belongs to the user refers to the series number: read chapters, reading sessions, bookmarks, favorite pages, settings for
  single pages, linked sources and selected chapters, the cover, options, scanlation groups, reader settings, and the series ID on
  comment sites. This data stays when the user changes to another tracker.
- Data that belongs to a tracker refers to the tracker's ID: the library (`library`), changes that haven't been sent yet (`outbox`),
  categories, the chapter numbering (`counting`), hidden series, chapters that were new at the last visit, and release dates. Downloads
  and the job queue also use the tracker's ID, because it is part of the folder names.
- When two series are merged, all data moves to the smaller number, so that two devices that merge the same series get the same result.
  A series can't contain two entries of the same tracker, except that the built-in library can join its own. The ID that doesn't stay is
  then marked as `former`, and downloads move to the other ID. Options that are set for only one of the two series apply to the merged one.
- Joining on the Tidy Up page is one transaction for all trackers. It is refused if a tracker has both as different series.
- When a series is split, the entry of one tracker gets a new number. The reading sessions and favorite pages from that tracker move with
  it, and all other data is copied, so no progress is lost.
- When a tracker replaces an ID with a new one for the same title, the new ID takes its place, and the old one is marked as `former`.
  If both are linked to different series of another tracker, these links stay, and the data is copied to the new ID's series.
- The built-in library has no tracker, so `outbox` never contains its changes.

The numbers are random instead of sequential, so that two devices don't use the same number for different series. Backups contain them.

## Reading progress and history

There are two tables, for the current state and for past events:

- `marks` contains the current state of each chapter: whether it is read, the last page, and whether it is marked for rereading. The
  reader, the chapter list and "Continue" only use this table. When the user starts to reread a series, its chapters are only marked for
  rereading, so the old state can be restored if the user stops.
- `readings` contains the reading sessions: when the user started and stopped reading a chapter, the reading time, and the last page.
  Returning to a chapter within an hour continues the same session. Returning to an unfinished chapter later creates a new row, and the
  previous one is marked as `continued`, so that the history shows the chapter only once. Rereading a finished chapter adds an entry.

The statistics use the reading time and the chapters in `readings`. When an entry is removed from the history, its chapter is cleared but
its reading time stays. The `marks` also stay, because the history doesn't affect the reading progress.

## Settings

Each setting is a row with a `scope`, a `key`, a `value` in JSON, and the time of the last change.

| scope | Applies to |
| --- | --- |
| *(empty)* | everything |
| `device` | this device only, such as the number of columns in the library |
| `kind:manhwa` | the reader, for all series of this type |
| `series:5021…` | the reader, for one series |

The most specific scope takes precedence. A setting without a row has its default value, so a new default applies to all users who haven't
changed the setting. A new scope, for example for a source or a category, needs no migration. Keys start with `app.` or `reader.`. Other
prefixes belong to one feature and are followed by the ID of a tracker, such as `account:`, `order:` (the custom order of the library) or
`gone:` (series that were removed on the tracker).

## Undo

The table `actions` contains the actions of the user, and `changes` contains the rows that each action changed, before and after. Triggers
in the database write them, so that no code can forget to. They only record changes while an action is active (see `store/change_log.rs`).
Data from trackers and automatic changes aren't recorded. Actions are deleted after 30 days.

An action can therefore be undone days later. Rows that have been changed again since then aren't restored, and neither are rows that
depend on them:

- An added series stays in the library if it has progress, a note or a score.
- Chapters that were marked as unread for rereading stay unread if the user has started rereading.
- A category is only restored with all of its series. If it was renamed, series that were added later stay in it, and settings that
  contain its name are updated.

When two series are merged, their actions refer to the remaining number.

Undoing a change to the library is sent to the tracker as a new change. Settings, including followed authors and hidden comments, and
entries removed from the history can't be undone this way.

## Syncing devices (planned)

The app doesn't sync devices yet, but the stored data is designed for it:

- Rows in `readings` have random IDs and are never changed by another device, so both devices keep all of them. If both have the same
  session, the longer one is used. Restoring a backup already works this way.
- For `marks`, the row with the later `read_at` is used, and a read chapter stays read unless it was marked as unread later. Restoring a
  backup already works this way.
- Settings have `changed_at`, and the latest change is used. Settings with the scope `device` aren't synced.
- `actions` contain the device on which the action was performed.

## The library cache

The library of each tracker is cached in memory with an index by series ID (`store/library.rs`). Triggers in the database count the changes
for each tracker, and the cache is reloaded when this count has changed. Looking up a series is therefore fast, and code that writes to the
library doesn't have to update the cache.

## Checkpoints

Commits go to the write-ahead log, `vendetta.db-wal`, and a checkpoint copies the log into the database later. By default SQLite runs the
checkpoint inside the commit that reaches 1000 pages, and this commit and all calls after it wait for the disk. `store/checkpoint.rs` runs
checkpoints on a separate thread with separate connections, just as often, so a power failure can't lose more than before. The log restarts when the
user leaves the app, because the first commit after a restart syncs the log's header. A log of more than 10,000 pages (40 MB) restarts at once.
A restart holds the write lock while it waits for open read transactions, so it gives up after 50 ms.

Queries that take seconds, such as those for a backup, use a separate connection (`Store::open_snapshot`) and don't block other calls.

The ignored test `page_times_on_a_slow_disk` measures how long it takes to save a page if each sync of the disk takes a second longer.

## The first start after an update

A migration can take many seconds with a large library on an old phone. After half a second, both apps show a progress bar
(`store/migration_progress.rs`). Links and everything else that opens the app wait for the same start. Widgets, notification buttons and the
background check on iOS only get a few seconds from the system. They call `is_migration_pending` first and skip their work until the user has
opened the app and the migration is complete. The notification button on Android continues in a worker.

## Migrations

- Add an entry to `MIGRATIONS` in `store/migrations.rs`. Never change a migration that has been released.
- All pending migrations run in one transaction. If one fails or the app is closed, the database stays unchanged, and the app tries again at
  the next start.
- Before a migration, the app copies the database to `before-<time>.db`. The latest copy is kept for 30 days. If the library can't be
  opened, the app offers to restore it.
- `tests/migration.rs` creates the database of version 0.1.1 with data in every table, and checks that everything is migrated, both from the
  file and from a backup of that version. It does the same for the last builds before series had numbers. Extend it when you add a
  migration.
- Backups have a separate version number in `backup/mod.rs`. Increase it when the meaning of a field changes, but not for new fields. All
  older versions must stay supported.
- Files that leave the app can be sealed with a password (`backup/sealing.rs`, which describes the format). The automatic backups on the
  device are never sealed, because they have to open when the library is damaged.
