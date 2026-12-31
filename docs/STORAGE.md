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
- What a category decides about new chapters is stored with the category (`options`), and backups contain it. A series' own options have
  precedence, and the settings for all series come last. If a series is in several categories, also on linked trackers, Off wins, and
  otherwise the highest number. `library/category_options.rs` has the details.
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
`changes` also has the chapters that "read up to here" marked on the user's server, as `server_marks`. No table here contains them.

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

The library of each tracker is cached in memory with an index by series ID (`store/library.rs`). Triggers in the database note the series
that change, and only those are loaded again. Looking up a series is therefore fast, and code that writes to the library doesn't have to
update the cache. A table that entries of the library are made of needs such triggers as well (`store/change_log.rs`). A test makes random
changes through everything that writes, and compares the cache with what a newly opened core loads (`tests/changes.rs`).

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

## Libraries that were set aside

- "Start with an Empty Library", restoring the copy from before an update, and opening another library all rename the current one to
  `aside-<time>.db`. Nothing deletes these files but the user, under Settings › Backup (`backup/set_aside.rs`).
- SQLite takes an empty file for a new database. If there are backups next to it, `open_store` treats it as a damaged library instead, so that
  the user is asked and can restore one.
- A library is only renamed after its write-ahead log was written into the file, and after all connections are closed. SQLite deletes the log
  by its path when the last connection closes, which could be the log of the library that has the name by then. So `Store::close` waits for
  calls that still run.
- While two libraries are exchanged, the other one is called `next-<time>.db`. If the app is closed in the middle of it, `finish_replacing`
  completes the exchange at the next start, or takes it back if the current library is still in its place.
- Downloads, own files, custom covers and plugins aren't in the database, so all libraries share them. A library that is opened again forgets
  trackers and extensions that aren't installed anymore. While a library is set aside, unused custom covers aren't deleted.
- There is one login for each tracker and one password for each server. `device.json` next to the libraries says whose they are
  (`device_state.rs`). Each library is compared with it whenever it is opened, also after a rescue: where the login is for another account it is
  signed out, and its waiting changes stay until the right account signs in. Whether backups are sealed is in that file too.
- Nothing is sent to a tracker unless the library has an account and the file says that the login is for the same one. A new login is only saved
  once the file no longer names the previous account. If the file is damaged, all logins count as somebody else's.
- The files in `backups/` are named after their time and the id of their library. A library only counts, copies and deletes its own. The same goes
  for the copies in a folder that the user chose (`backup/folder_copies.rs`). Those without an id are from before 0.1.3 and belong to the library
  that was open at the first start of that version. A library gets its id before the copy that is made for a migration, so that the copy has it.
- To export a library, its file is copied first, because opening it can convert it.

## Copies on a server

- `backup/webdav.rs` copies the latest regular backup to a WebDAV folder at each start, after "Back Up Now" and after the backup password
  changed. The apps only call `copy_backup_to_server`.
- A backup is uploaded as `Vendetta <id>.part`, its size on the server is checked, and only then it is renamed. Nothing is ever replaced:
  the server is told not to overwrite, and another number is added to the name instead. Old copies are deleted last.
- Names are like `Vendetta 2026-12-28 10.30 <id>.gz`. The date is local time, for people. The app only reads the id, which is an id of the
  library and the exact time of the backup, so that a device never deletes the backups of another one. The library keeps its id without a
  server. If one is connected again, a backup that is already there is compared with the one here, and isn't uploaded a second time. On another
  device, such as after a backup of the system was restored there, the library gets a new id (`device-id` in the secure storage tells them
  apart).
- The address is a setting and the login is in the secure storage, together with the address that it was typed for. Neither is in backups.
  With plain http, the server first has to ask for the login in the same way as when the user connected, because something else can have
  the same address in another network.
