//! Copies of the backups on a WebDAV server of the user, such as a Nextcloud.
//!
//! A backup is uploaded under another name first, and only gets its own once the server has all of it. Nothing on the server is ever replaced,
//! and old copies are deleted last, so an interrupted upload leaves every earlier backup as it was. The names have an id of this library,
//! because several devices can use one folder and each deletes only its own backups.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use flate2::{Compression, write::GzEncoder};
use percent_encoding::percent_decode_str;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::Vendetta;
use crate::backup::failed_backups::{BackupFailure, BackupFailureReason};
use crate::backup::max_backup_file_bytes;
use crate::backup::sealing::is_sealed;
use crate::dates::{format_iso, parse_http_date};
use crate::error::{CoreError, Result};
use crate::library::days::{UtcOffsetChange, local_seconds};
use crate::log::{LogArea, hide_host_of, hide_name, hide_secret};
use crate::net::{HttpRequest, HttpResponse, Platform};
use crate::sources::servers::parse_server_url;
use crate::store::{is_within, now, random_id};
use crate::t;

/// The name of the setting, and of the login in the secure storage. Neither is a part of backups.
const SERVER_KEY: &str = "backup-server";
/// The name of the setting with the id in the names of this library's backups, and the device that it is for. It stays without a server, so that
/// the backups there are recognized later.
const WRITER_KEY: &str = "backup-writer";
/// The name of this device's id in the secure storage. That isn't copied to a new device, unlike the library, so that the two can be told apart
/// and don't delete each other's backups.
const DEVICE_KEY: &str = "device-id";
const ADDRESS_EXAMPLE: &str = "https://cloud.example/remote.php/dav/files/me/Vendetta";
/// Where Nextcloud and ownCloud have the files of whoever signs in, for an address without a path.
const NEXTCLOUD_FOLDER: &str = "/remote.php/webdav/Vendetta";
/// How long automatic copies wait after one that failed.
const RETRY_SECONDS: i64 = 3600;
const MAX_LISTING_BYTES: u64 = 8 << 20;
const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?><propfind xmlns="DAV:"><prop><resourcetype/><getcontentlength/><getlastmodified/></prop></propfind>"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedServer {
    /// Without a slash at the end.
    url: String,
    /// Empty if the server needs no login.
    user: String,
    /// What the server asks a login with, if the address isn't encrypted. Something else at the same address, such as in another network, asks
    /// with something else, and must not get the password.
    realm: Option<String>,
    /// The backup that was copied last, by its time.
    #[serde(default)]
    copied: Option<i64>,
    /// The backup that couldn't be copied, and when that was tried.
    #[serde(default)]
    failed: Option<(i64, i64)>,
}
/// With the address, so that a password never goes to one that it wasn't typed for, such as after another library was opened.
#[derive(Serialize, Deserialize)]
struct SavedLogin {
    url: String,
    user: String,
    password: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BackupServer {
    pub url: String,
    /// Empty without a login.
    pub user_name: String,
    /// The time of the latest backup of this library that is on the server.
    pub last_copied: Option<i64>,
    pub failure: Option<BackupFailure>,
}
/// What the user has typed into the form.
#[derive(Debug, Clone, uniffi::Record)]
pub struct BackupServerInput {
    pub url: String,
    pub user_name: String,
    /// Empty to keep the saved password, if the server and the user are still the same.
    pub password: String,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ServerBackup {
    pub name: String,
    /// Seconds since 1970. For a file that another app copied there, this can be the time of the copy.
    pub created_at: i64,
    pub size: Option<u64>,
}

/// Why something with the server failed: for the line in the settings, and for a user who waits for it.
type ServerResult<T> = std::result::Result<T, (BackupFailureReason, CoreError)>;

fn fail<T>(reason: BackupFailureReason) -> ServerResult<T> {
    Err((reason, CoreError::plugin(reason.text())))
}
/// What to say to a user who waits for it.
fn user_error((_, error): (BackupFailureReason, CoreError)) -> CoreError {
    match error {
        CoreError::Network { is_offline: false, .. } | CoreError::Http { .. } => CoreError::plugin(BackupFailureReason::ServerUnreachable.text()),
        error => error,
    }
}
fn internal(error: CoreError) -> (BackupFailureReason, CoreError) {
    (BackupFailureReason::Unexpected, error)
}
/// For answers that mean the same for all requests.
fn check_status(response: &HttpResponse) -> ServerResult<()> {
    match response.status {
        200..=299 => Ok(()),
        401 | 403 => fail(BackupFailureReason::LoginRefused),
        413 | 507 => fail(BackupFailureReason::ServerFull),
        404 | 409 => fail(BackupFailureReason::ServerFolderMissing),
        // Something that isn't a WebDAV server, or not at this address.
        300..=399 | 400 | 405 | 501 => fail(BackupFailureReason::NoWebdav),
        status => Err((BackupFailureReason::ServerUnreachable, CoreError::Http { status })),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct RemoteFile {
    name: String,
    size: Option<u64>,
    changed_at: Option<i64>,
}
#[derive(Deserialize)]
struct Multistatus {
    #[serde(default)]
    response: Vec<Response>,
}
#[derive(Deserialize)]
struct Response {
    href: String,
    /// One for the properties that the file has, and usually another one for those that it doesn't have.
    #[serde(default)]
    propstat: Vec<Propstat>,
}
#[derive(Deserialize)]
struct Propstat {
    #[serde(default)]
    prop: Props,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Props {
    resourcetype: ResourceType,
    getcontentlength: Option<String>,
    getlastmodified: Option<String>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct ResourceType {
    collection: Option<IgnoredAny>,
}

/// The files in an answer to PROPFIND, without folders. `None` if it is something else, such as the start page of a website.
fn parse_listing(response: &HttpResponse) -> Option<Vec<RemoteFile>> {
    let text = String::from_utf8_lossy(&response.body);
    if response.status != 207 || !text.contains("multistatus") {
        return None;
    }
    let listing: Multistatus = quick_xml::de::from_str(&text).ok()?;
    let files = listing.response.into_iter().filter_map(|file| {
        let props = || file.propstat.iter().map(|p| &p.prop);
        // The address can be absolute or not, and encoded in different ways.
        let href = file.href.trim();
        if href.ends_with('/') || props().any(|p| p.resourcetype.collection.is_some()) {
            return None;
        }
        Some(RemoteFile {
            name: percent_decode_str(href.rsplit('/').next()?).decode_utf8_lossy().into_owned(),
            size: props().find_map(|p| p.getcontentlength.as_ref()?.trim().parse().ok()),
            changed_at: props().find_map(|p| parse_http_date(p.getlastmodified.as_ref()?)),
        })
    });
    Some(files.collect())
}

/// Such as "2026-12-28 10.30", in local time.
pub(super) fn date_in_name(at: i64, clock: &[UtcOffsetChange]) -> String {
    format_iso(local_seconds(clock, at)).replace('T', " ").replace(':', ".")[..16].to_owned()
}
/// Such as "Vendetta 2026-12-28 10.30 a3f9c21b6951a0c4.gz". The date is for people, in local time. The app reads the id at the end, which is the
/// writer and the exact time, because local time depends on where the device is.
fn backup_name(created_at: i64, clock: &[UtcOffsetChange], writer: &str, number: u32) -> String {
    let number = if number > 1 { format!("-{number}") } else { String::new() };
    format!("Vendetta {} {writer}{created_at:08x}{number}.gz", date_in_name(created_at, clock))
}
/// The time and the writer in a name from `backup_name`.
fn parse_backup_name(name: &str) -> Option<(i64, &str)> {
    let id = name.strip_prefix("Vendetta ")?.strip_suffix(".gz")?.split(' ').nth(2)?;
    let (writer, time) = id.split_once('-').map_or(id, |(id, _)| id).split_at_checked(8)?;
    Some((i64::from_str_radix(time, 16).ok().filter(|_| time.len() == 8)?, writer))
}
/// Also takes the copies that the apps make in a folder, because that can be a folder of the same server.
fn is_backup_name(name: &str) -> bool {
    name.starts_with("Vendetta ") && name.ends_with(".gz") && !name.contains(['/', '\\'])
}

/// A folder on the server.
struct Folder {
    platform: Arc<dyn Platform>,
    url: String,
    authorization: Option<String>,
}
impl Folder {
    fn new(platform: Arc<dyn Platform>, url: String, user: &str, password: &str) -> Self {
        let authorization = (!user.is_empty()).then(|| format!("Basic {}", BASE64_STANDARD.encode(format!("{user}:{password}"))));
        Self { platform, url, authorization }
    }
    fn file_url(&self, name: &str) -> ServerResult<String> {
        let mut url = Url::parse(&self.url).map_err(|e| internal(CoreError::internal(e)))?;
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().push(name);
        }
        Ok(url.into())
    }
    async fn send(&self, method: &str, url: String, headers: &[(&str, &str)], body: Option<Vec<u8>>, max_bytes: u64) -> ServerResult<HttpResponse> {
        let headers = headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        let request = HttpRequest {
            method: method.into(),
            headers: headers.chain(self.authorization.clone().map(|a| ("authorization".to_owned(), a))).collect(),
            body,
            timeout_seconds: 60,
            max_bytes,
            ..HttpRequest::get(url)
        };
        self.platform.http(request).await.map_err(|e| (BackupFailureReason::ServerUnreachable, e))
    }
    async fn find(&self, url: String, depth: &str) -> ServerResult<HttpResponse> {
        self.send("PROPFIND", url, &[("depth", depth), ("content-type", "application/xml; charset=utf-8")], Some(PROPFIND_BODY.into()), MAX_LISTING_BYTES).await
    }
    /// How the server asks for a login, if it does.
    async fn realm(&self) -> ServerResult<Option<String>> {
        let unknown = Self { platform: self.platform.clone(), url: self.url.clone(), authorization: None };
        Ok(unknown.find(format!("{}/", self.url), "0").await?.headers.remove("www-authenticate"))
    }
    /// The files in the folder, or `None` if there is no such folder.
    async fn list(&self) -> ServerResult<Option<Vec<RemoteFile>>> {
        let response = self.find(format!("{}/", self.url), "1").await?;
        if response.status == 404 {
            return Ok(None);
        }
        check_status(&response)?;
        parse_listing(&response).map_or_else(|| fail(BackupFailureReason::NoWebdav), |files| Ok(Some(files)))
    }
    /// The files in the folder, which is created if it isn't there.
    async fn open(&self) -> ServerResult<Vec<RemoteFile>> {
        if let Some(files) = self.list().await? {
            return Ok(files);
        }
        let response = self.send("MKCOL", format!("{}/", self.url), &[], None, MAX_LISTING_BYTES).await?;
        // Without the right for it, some servers say that there is no such method.
        if response.status == 405 { fail(BackupFailureReason::ServerFolderMissing) } else { check_status(&response).map(|()| vec![]) }
    }
    async fn read(&self, name: &str) -> ServerResult<Vec<u8>> {
        let response = self.send("GET", self.file_url(name)?, &[("accept-encoding", "identity")], None, max_backup_file_bytes()).await?;
        check_status(&response)?;
        Ok(response.body)
    }
    async fn delete(&self, name: &str) -> ServerResult<()> {
        let response = self.send("DELETE", self.file_url(name)?, &[], None, MAX_LISTING_BYTES).await?;
        if response.status == 404 { Ok(()) } else { check_status(&response) }
    }
    /// Writes a file that wasn't there. It only appears under a name of its own when the server has all of it. Returns the first of the names
    /// that was free.
    async fn write(&self, writer: &str, names: impl Iterator<Item = String>, data: &[u8]) -> ServerResult<String> {
        let draft = format!("Vendetta {writer}.part");
        let response = self.send("PUT", self.file_url(&draft)?, &[("content-type", "application/octet-stream")], Some(data.to_vec()), MAX_LISTING_BYTES).await?;
        check_status(&response)?;
        // Some servers also say that it worked when the connection broke off.
        let found = self.find(self.file_url(&draft)?, "0").await?;
        let size = parse_listing(&found).and_then(|files| files.first()?.size);
        let is_complete = match size {
            Some(size) => size == data.len() as u64,
            None => self.read(&draft).await? == data,
        };
        if !is_complete {
            let _ = self.delete(&draft).await;
            return Err((BackupFailureReason::ServerUnreachable, CoreError::internal("The server only has a part of the file")));
        }
        for name in names {
            let target = self.file_url(&name)?;
            let response = self.send("MOVE", self.file_url(&draft)?, &[("destination", &target), ("overwrite", "F")], None, MAX_LISTING_BYTES).await?;
            match response.status {
                412 => {}
                // An answer for each file means that it didn't work for all.
                207 => break,
                _ => return check_status(&response).map(|()| name),
            }
        }
        fail(BackupFailureReason::NoWebdav)
    }
    /// Whether files can be written, read and deleted.
    async fn check(&self, writer: &str) -> ServerResult<()> {
        self.open().await?;
        let data = b"Vendetta checks whether it can save backups here.".as_slice();
        let name = self.write(writer, (1..5).map(|n| format!("Vendetta test {writer} {n}.txt")), data).await?;
        let is_same = self.read(&name).await? == data;
        self.delete(&name).await?;
        if is_same { Ok(()) } else { fail(BackupFailureReason::NoWebdav) }
    }
}

#[uniffi::export]
impl Vendetta {
    pub fn backup_server(&self) -> Result<Option<BackupServer>> {
        let Some(server) = self.saved_backup_server()? else { return Ok(None) };
        Ok(Some(BackupServer { url: server.url, user_name: server.user, last_copied: server.copied, failure: self.server_copy_failure()? }))
    }

    /// Connects to a folder on a server and saves it if files can be written there. Copies go there from now on.
    pub async fn connect_backup_server(&self, entry: BackupServerInput) -> Result<()> {
        let mut url = parse_server_url(&entry.url).ok_or_else(|| CoreError::plugin(t::sources::no_server_address(ADDRESS_EXAMPLE)))?;
        let user = entry.user_name.trim().to_owned();
        // Before anything is sent to it.
        hide_login(&url, &user, &entry.password);
        let previous = self.saved_backup_server()?;
        let is_typed = !entry.password.is_empty();
        let password = if is_typed || user.is_empty() {
            entry.password
        } else {
            let saved = previous.as_ref().and_then(|p| self.backup_server_password(p)).filter(|_| previous.as_ref().is_some_and(|p| p.user == user && has_same_origin(&p.url, &url)));
            saved.ok_or_else(|| CoreError::plugin(t::servers::LOGIN_AGAIN.get()))?
        };
        let folder = |url: &str| Folder::new(self.platform.clone(), url.to_owned(), &user, &password);
        let writer = self.writer_of_this_device()?.map_or_else(|| self.new_backup_writer(), Ok)?;
        // Each address can ask for the login in another way, so it is saved for the one that works.
        let connect = async |url: &str| {
            let mut realm = None;
            if url.starts_with("http:") {
                realm = folder(url).realm().await?;
                if !is_typed && previous.as_ref().is_some_and(|p| p.realm != realm) {
                    return Err((BackupFailureReason::NoWebdav, CoreError::plugin(t::servers::GATE.get())));
                }
            }
            folder(url).check(&writer).await.map(|()| realm)
        };
        let mut result = connect(&url).await;
        if let Err((BackupFailureReason::NoWebdav | BackupFailureReason::ServerFolderMissing, _)) = result && Url::parse(&url).is_ok_and(|u| u.path() == "/") {
            let nextcloud = format!("{url}{NEXTCLOUD_FOLDER}");
            if let Ok(realm) = connect(&nextcloud).await {
                (url, result) = (nextcloud, Ok(realm));
            }
        }
        let realm = result.map_err(|error| match error.1 {
            CoreError::Network { is_offline: false, .. } if !entry.url.contains("://") && url.starts_with("https:") => CoreError::plugin(t::servers::NO_HTTPS.get()),
            _ => user_error(error),
        })?;

        let copied = previous.filter(|p| p.url == url && p.user == user).and_then(|p| p.copied);
        let login = serde_json::to_string(&SavedLogin { url: url.clone(), user: user.clone(), password }).map_err(CoreError::internal)?;
        self.save_backup_server(Some(&SavedServer { url, user, realm, copied, failed: None }))?;
        self.platform.set_secret(SERVER_KEY.into(), Some(login))?;
        self.record_server_copy(None)?;
        self.platform.log_note(LogArea::Backups, "Connected to a server for backups");
        Ok(())
    }
    /// Writes, reads and deletes a small file.
    pub async fn check_backup_server(&self) -> Result<()> {
        let Some(server) = self.saved_backup_server()? else { return Ok(()) };
        let result = async { self.open_backup_folder(&server).await?.check(&self.backup_writer()?).await }.await;
        result.map_err(user_error)
    }
    /// The backups on the server stay.
    pub fn disconnect_backup_server(&self) -> Result<()> {
        self.platform.set_secret(SERVER_KEY.into(), None)?;
        self.save_backup_server(None)?;
        self.record_server_copy(None)?;
        self.platform.log_note(LogArea::Backups, "Disconnected from the server for backups");
        Ok(())
    }

    /// Copies the latest regular backup to the server if it isn't there yet. The apps call this at every start and after each backup. If it
    /// fails, `backup_server` says why, and it is tried again an hour later or with the next backup. The name gets its local time by `clock`.
    pub async fn copy_backup_to_server(&self, clock: Vec<UtcOffsetChange>) -> Result<()> {
        let _guard = self.server_copy_lock.lock().await;
        let password_changes = self.backup_password_changes.load(Ordering::SeqCst);
        let (Some(server), Some(newest)) = (self.saved_backup_server()?, self.latest_regular_backup()) else { return Ok(()) };
        let at = newest.created_at;
        if server.copied == Some(at) || server.failed.is_some_and(|(failed, tried_at)| failed == at && is_within(tried_at, RETRY_SECONDS)) {
            return Ok(());
        }
        let result = self.write_server_backup(&server, at, &clock).await;
        // Meanwhile, the user may have connected to another one or changed the login. After a new password, this copy has the old one, or none.
        let current = self.saved_backup_server()?.filter(|s| s.url == server.url && s.user == server.user);
        let Some(mut server) = current.filter(|_| self.backup_password_changes.load(Ordering::SeqCst) == password_changes) else { return Ok(()) };
        match &result {
            Ok(()) => (server.copied, server.failed) = (Some(at), None),
            Err((_, e)) => {
                server.failed = Some((at, now()));
                self.platform.log_problem(LogArea::Backups, format!("The backup couldn't be copied to the server: {}", e.log_text()));
            }
        }
        self.save_backup_server(Some(&server))?;
        self.record_server_copy(result.err().map(|(reason, _)| reason))
    }

    /// The backups in the folder on the server, also those of other devices. Newest first.
    pub async fn fetch_server_backups(&self) -> Result<Vec<ServerBackup>> {
        let Some(server) = self.saved_backup_server()? else { return Ok(vec![]) };
        let result = async { self.open_backup_folder(&server).await?.list().await }.await;
        let files = result.map_err(user_error)?.unwrap_or_default();
        let mut backups: Vec<_> = files.into_iter().filter(|f| is_backup_name(&f.name)).map(|f| ServerBackup {
            created_at: parse_backup_name(&f.name).map(|(at, _)| at).or(f.changed_at).unwrap_or_default(),
            name: f.name,
            size: f.size,
        }).collect();
        backups.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.name.cmp(&a.name)));
        Ok(backups)
    }
    pub async fn fetch_server_backup(&self, name: String) -> Result<Vec<u8>> {
        let server = self.saved_backup_server()?.filter(|_| is_backup_name(&name)).ok_or_else(|| CoreError::internal("There is no such backup"))?;
        let result = async { self.open_backup_folder(&server).await?.read(&name).await }.await;
        let data = result.map_err(user_error)?;
        // Some servers say that the file is a compressed answer, and the system unpacks it.
        if data.starts_with(&[0x1f, 0x8b]) {
            return Ok(data);
        }
        let mut file = GzEncoder::new(vec![], Compression::fast());
        file.write_all(&data)?;
        Ok(file.finish()?)
    }
}

fn hide_login(url: &str, user: &str, password: &str) {
    hide_host_of(url);
    hide_name(user);
    hide_secret(password);
    hide_secret(&BASE64_STANDARD.encode(format!("{user}:{password}")));
}
fn has_same_origin(a: &str, b: &str) -> bool {
    matches!((Url::parse(a), Url::parse(b)), (Ok(a), Ok(b)) if a.origin() == b.origin())
}

impl Vendetta {
    fn saved_backup_server(&self) -> Result<Option<SavedServer>> {
        Ok(self.store.setting(SERVER_KEY)?.and_then(|text| serde_json::from_str(&text).ok()))
    }
    /// `None` before the first connection, and if this library came from another device, such as with a backup of the system.
    fn writer_of_this_device(&self) -> Result<Option<String>> {
        let Some((setting, device)) = self.store.setting(WRITER_KEY)?.zip(self.platform.secret(DEVICE_KEY.into())) else { return Ok(None) };
        Ok(setting.split_once(' ').filter(|(_, of_device)| *of_device == device).map(|(writer, _)| writer.to_owned()))
    }
    fn new_backup_writer(&self) -> Result<String> {
        let device = match self.platform.secret(DEVICE_KEY.into()) {
            Some(device) => device,
            None => {
                let device = random_id()?;
                self.platform.set_secret(DEVICE_KEY.into(), Some(device.clone()))?;
                device
            }
        };
        let writer = random_id()?;
        self.store.set_setting(WRITER_KEY, Some(&format!("{writer} {device}")))?;
        Ok(writer)
    }
    fn backup_writer(&self) -> ServerResult<String> {
        self.writer_of_this_device().map_err(internal)?.map_or_else(|| fail(BackupFailureReason::LoginMissing), Ok)
    }
    fn save_backup_server(&self, server: Option<&SavedServer>) -> Result<()> {
        let text = server.map(serde_json::to_string).transpose().map_err(CoreError::internal)?;
        self.store.set_setting(SERVER_KEY, text.as_deref())
    }
    /// After the password of the backups changed, the copy on the server is replaced by one with the new password.
    pub(super) fn forget_server_copy(&self) -> Result<()> {
        let Some(server) = self.saved_backup_server()? else { return Ok(()) };
        self.save_backup_server(Some(&SavedServer { copied: None, failed: None, ..server }))
    }
    pub(crate) fn hide_backup_server(&self) -> Result<()> {
        if let Some(server) = self.saved_backup_server()? {
            hide_login(&server.url, &server.user, &self.backup_server_password(&server).unwrap_or_default());
        }
        Ok(())
    }
    fn backup_server_password(&self, server: &SavedServer) -> Option<String> {
        let login: SavedLogin = serde_json::from_str(&self.platform.secret(SERVER_KEY.into())?).ok()?;
        (login.url == server.url && login.user == server.user).then_some(login.password)
    }
    async fn open_backup_folder(&self, server: &SavedServer) -> ServerResult<Folder> {
        let password = if server.user.is_empty() { Some(String::new()) } else { self.backup_server_password(server) };
        let Some(password) = password else { return fail(BackupFailureReason::LoginMissing) };
        let folder = Folder::new(self.platform.clone(), server.url.clone(), &server.user, &password);
        if server.url.starts_with("http:") && folder.realm().await? != server.realm {
            return fail(BackupFailureReason::ServerUnreachable);
        }
        Ok(folder)
    }
    /// Whether a file on the server is this backup and needs the current password, or none if there is none. Sealed files are never the same twice.
    fn is_same_backup(&self, file: &[u8], created_at: i64) -> Result<bool> {
        let is_sealed = is_sealed(file);
        Ok(is_sealed == self.has_backup_password()? && self.unseal_backup(file.to_vec(), None).unwrap_or_default() == Some(self.read_local_backup(created_at)?))
    }
    async fn write_server_backup(&self, server: &SavedServer, created_at: i64, clock: &[UtcOffsetChange]) -> ServerResult<()> {
        let data = self.export_backup(Some(created_at)).map_err(|e| {
            let is_missing = self.is_backup_password_missing().unwrap_or_default();
            (if is_missing { BackupFailureReason::PasswordMissing } else { BackupFailureReason::Unexpected }, e)
        })?;
        let max_count = self.app_options().map_err(internal)?.max_backup_count as usize;
        let folder = self.open_backup_folder(server).await?;
        let files = folder.open().await?;
        let writer = self.backup_writer()?;
        // It can be there from before the server was disconnected, or when an answer of the server got lost.
        let mut name = None;
        for file in files.iter().filter(|f| parse_backup_name(&f.name) == Some((created_at, &writer))) {
            if self.is_same_backup(&folder.read(&file.name).await?, created_at).map_err(internal)? {
                name = Some(file.name.clone());
                break;
            }
        }
        // Another one with this time can have another password, so this one gets a free name.
        let name = match name {
            Some(name) => name,
            None => folder.write(&writer, (1..100).map(|n| backup_name(created_at, clock, &writer, n)), &data).await?,
        };

        let now = now();
        let mut old: Vec<_> = files.into_iter().filter_map(|f| {
            let (at, by) = parse_backup_name(&f.name)?;
            (by == writer && f.name != name).then_some((at, f.name))
        }).collect();
        // Those with a time in the future are from when the clock was wrong.
        old.sort_by_key(|(at, _)| std::cmp::Reverse((*at <= now, *at)));
        let mut kept = 1;
        for (at, name) in old {
            if at != created_at && kept < max_count {
                kept += 1;
            } else if let Err((_, e)) = folder.delete(&name).await {
                self.platform.log_warning(LogArea::Backups, format!("An old backup on the server couldn't be deleted: {}", e.log_text()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Mutex;

    use futures::executor::block_on;

    use super::*;
    use crate::dates::parse_timestamp;
    use crate::log::LogLevel;
    use crate::{Config, SeriesItem, Tracking};

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Style {
        /// Encoded paths, and a second list with the properties that a folder doesn't have.
        Nextcloud,
        /// Another prefix for each namespace, and spaces that aren't encoded.
        Apache,
        /// Whole addresses, no prefixes and no sizes.
        Minimal,
    }
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Fault {
        /// The connection ends in the middle of an upload, and the server says so.
        Interrupted,
        /// The same, but the server keeps what it got and says that it worked.
        Truncated,
        /// The file was renamed, but the answer got lost.
        LostAnswer,
        Down,
        /// A network where every address leads to a page of its own.
        LoginPage,
    }
    /// A WebDAV server in memory. The paths of its files aren't encoded.
    struct FakeServer {
        files: Mutex<BTreeMap<String, Vec<u8>>>,
        folders: Mutex<Vec<String>>,
        secrets: Mutex<HashMap<String, String>>,
        logs: Mutex<Vec<String>>,
        /// The method, the path and whether the request had a login.
        requests: Mutex<Vec<(String, String, bool)>>,
        fault: Mutex<Option<Fault>>,
        style: Mutex<Style>,
        realm: Mutex<&'static str>,
        max_bytes: Mutex<usize>,
        /// What the user does while the next backup is uploaded.
        during_upload: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }
    impl FakeServer {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                files: Mutex::default(), folders: Mutex::new(vec!["/dav".into()]), secrets: Mutex::default(), logs: Mutex::default(), requests: Mutex::default(),
                fault: Mutex::default(), style: Mutex::new(Style::Nextcloud), realm: Mutex::new(r#"Basic realm="cloud""#), max_bytes: Mutex::new(usize::MAX), during_upload: Mutex::default(),
            })
        }
        fn set_fault(&self, fault: Option<Fault>) {
            *self.fault.lock().unwrap() = fault;
        }
        fn names(&self) -> Vec<String> {
            self.files.lock().unwrap().keys().map(|path| path.rsplit('/').next().unwrap().to_owned()).collect()
        }
        fn entry(&self, path: &str, size: Option<usize>) -> String {
            let encoded = path.replace(' ', "%20");
            match (*self.style.lock().unwrap(), size) {
                (Style::Nextcloud, Some(size)) => format!(
                    "<d:response><d:href>{encoded}</d:href><d:propstat><d:prop><d:resourcetype/><d:getcontentlength>{size}</d:getcontentlength><d:getlastmodified>Mon, 28 Dec 2026 10:00:00 GMT</d:getlastmodified></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
                ),
                (Style::Nextcloud, None) => format!(
                    "<d:response><d:href>{encoded}/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat><d:propstat><d:prop><d:getcontentlength/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat></d:response>"
                ),
                (Style::Apache, size) => {
                    let kind = if size.is_none() { "<D:collection/>" } else { "" };
                    let size = size.map(|s| format!("<lp1:getcontentlength>{s}</lp1:getcontentlength>")).unwrap_or_default();
                    format!("<D:response xmlns:lp1=\"DAV:\">\n<D:href>{path}</D:href>\n<D:propstat>\n<D:prop>\n<lp1:resourcetype>{kind}</lp1:resourcetype>\n{size}</D:prop>\n</D:propstat>\n</D:response>\n")
                }
                (Style::Minimal, size) => {
                    let kind = if size.is_none() { "<resourcetype><collection/></resourcetype>" } else { "" };
                    format!("<response><href>https://cloud.example{encoded}</href><propstat><prop>{kind}</prop></propstat></response>")
                }
            }
        }
        fn respond(&self, r: HttpRequest) -> Result<HttpResponse> {
            let path = |url: &str| percent_decode_str(Url::parse(url).unwrap().path().trim_end_matches('/')).decode_utf8_lossy().into_owned();
            let (url, method) = (path(&r.url), r.method.as_str());
            let login = r.headers.get("authorization").cloned();
            self.requests.lock().unwrap().push((method.into(), url.clone(), login.is_some()));
            let fault = *self.fault.lock().unwrap();
            let answer = |status: u16, body: Vec<u8>| Ok(HttpResponse { status, headers: HashMap::from([("www-authenticate".to_owned(), (*self.realm.lock().unwrap()).to_owned())]), body });
            match fault {
                Some(Fault::Down) => return Err(CoreError::Network { reason: "no answer".into(), is_offline: false }),
                Some(Fault::LoginPage) => return answer(200, b"<html><body>Welcome to our multistatus Wi-Fi</body></html>".into()),
                _ => {}
            }
            if !url.starts_with("/dav") && !url.starts_with("/remote.php/webdav") {
                // The start page of a Nextcloud doesn't ask for a login.
                return Ok(HttpResponse { status: 405, headers: HashMap::new(), body: b"<html></html>".into() });
            }
            if login.as_deref() != Some(&format!("Basic {}", BASE64_STANDARD.encode("reader:correct horse"))) {
                return answer(401, vec![]);
            }
            if method == "PUT" && let Some(action) = self.during_upload.lock().unwrap().take() {
                action();
            }
            let (mut files, mut folders) = (self.files.lock().unwrap(), self.folders.lock().unwrap());
            let parent = |path: &str| path.rsplit_once('/').unwrap().0.to_owned();
            match method {
                "PROPFIND" => {
                    let inside: String = if folders.contains(&url) {
                        let files = files.iter().filter(|(p, _)| parent(p) == url).map(|(p, d)| self.entry(p, Some(d.len())));
                        let folders = folders.iter().filter(|p| parent(p) == url).map(|p| self.entry(p, None));
                        let children: Vec<_> = if r.headers["depth"] == "1" { files.chain(folders).collect() } else { vec![] };
                        [self.entry(&url, None)].into_iter().chain(children).collect()
                    } else if let Some(data) = files.get(&url) {
                        self.entry(&url, Some(data.len()))
                    } else {
                        return answer(404, vec![]);
                    };
                    answer(207, match *self.style.lock().unwrap() {
                        Style::Nextcloud => format!("<?xml version=\"1.0\"?>\n<d:multistatus xmlns:d=\"DAV:\" xmlns:oc=\"http://site.example/ns\">{inside}</d:multistatus>"),
                        Style::Apache => format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<D:multistatus xmlns:D=\"DAV:\">\n{inside}</D:multistatus>\n"),
                        Style::Minimal => format!("<multistatus xmlns=\"DAV:\">{inside}</multistatus>"),
                    }.into_bytes())
                }
                "MKCOL" if !folders.contains(&parent(&url)) => answer(409, vec![]),
                "MKCOL" => {
                    folders.push(url);
                    answer(201, vec![])
                }
                "PUT" => {
                    let mut data = r.body.unwrap();
                    if files.values().map(Vec::len).sum::<usize>() + data.len() > *self.max_bytes.lock().unwrap() {
                        return answer(507, vec![]);
                    }
                    if matches!(fault, Some(Fault::Interrupted | Fault::Truncated)) {
                        data.truncate(data.len() / 2);
                    }
                    files.insert(url, data);
                    if fault == Some(Fault::Interrupted) { Err(CoreError::Network { reason: "connection lost".into(), is_offline: false }) } else { answer(201, vec![]) }
                }
                "MOVE" => {
                    let target = path(&r.headers["destination"]);
                    if files.contains_key(&target) {
                        assert_eq!(r.headers["overwrite"], "F", "nothing may be replaced");
                        return answer(412, vec![]);
                    }
                    let data = files.remove(&url).unwrap();
                    files.insert(target, data);
                    if fault == Some(Fault::LostAnswer) { Err(CoreError::Network { reason: "connection lost".into(), is_offline: false }) } else { answer(201, vec![]) }
                }
                "GET" => files.get(&url).map_or_else(|| answer(404, vec![]), |data| answer(200, data.clone())),
                "DELETE" => answer(if files.remove(&url).is_some() { 204 } else { 404 }, vec![]),
                other => panic!("{other}"),
            }
        }
    }
    #[async_trait::async_trait]
    impl Platform for FakeServer {
        async fn http(&self, request: HttpRequest) -> Result<HttpResponse> {
            assert!(!request.uses_cookies && request.allowed_hosts.is_empty());
            self.respond(request)
        }
        async fn authorize(&self, _: String, _: String) -> Result<String> {
            Err(CoreError::Cancelled)
        }
        fn secret(&self, key: String) -> Option<String> {
            self.secrets.lock().unwrap().get(&key).cloned()
        }
        fn set_secret(&self, key: String, value: Option<String>) -> Result<()> {
            let mut secrets = self.secrets.lock().unwrap();
            match value {
                Some(value) => secrets.insert(key, value),
                None => secrets.remove(&key),
            };
            Ok(())
        }
        fn log(&self, _: LogLevel, _: LogArea, message: String) {
            self.logs.lock().unwrap().push(message);
        }
    }

    struct Device {
        core: Arc<Vendetta>,
        _dir: tempfile::TempDir,
    }
    impl Device {
        fn new(server: &Arc<FakeServer>) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let config = Config { data_dir: dir.path().to_string_lossy().into_owned(), bundled_repository: None, locale: "en".into(), demo: false };
            let core = Vendetta::new(server.clone(), config, None).unwrap();
            let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
            core.set_tracking("test".into(), item, Some(Tracking::default())).unwrap();
            Self { core, _dir: dir }
        }
        fn connect(&self, url: &str, user_name: &str, password: &str) -> Result<()> {
            block_on(self.core.connect_backup_server(BackupServerInput { url: url.into(), user_name: user_name.into(), password: password.into() }))
        }
        fn connected(server: &Arc<FakeServer>) -> Self {
            let device = Self::new(server);
            device.connect("cloud.example/dav/Backups", "reader", "correct horse").unwrap();
            device
        }
        /// Creates a backup and copies it.
        fn back_up(&self, at: i64) {
            self.core.write_backup(at, None).unwrap();
            self.copy();
        }
        fn copy(&self) {
            block_on(self.core.copy_backup_to_server(clock())).unwrap();
        }
        fn failure(&self) -> Option<&'static str> {
            let failure = self.core.backup_server().unwrap()?.failure?;
            use BackupFailureReason::*;
            [ServerUnreachable, ServerFull, LoginRefused, LoginMissing, ServerFolderMissing, NoWebdav, PasswordMissing, Unexpected].iter().map(|r| r.text()).find(|t| *t == failure.reason)
        }
        fn dates(&self) -> Vec<i64> {
            block_on(self.core.fetch_server_backups()).unwrap().into_iter().map(|b| b.created_at).collect()
        }
        /// Copies again without waiting for an hour.
        fn retry(&self) {
            let saved = self.core.saved_backup_server().unwrap().unwrap();
            self.core.save_backup_server(Some(&SavedServer { failed: None, ..saved })).unwrap();
            self.copy();
        }
    }
    const DAY: i64 = 86_400;
    /// One hour ahead of UTC, all year.
    fn clock() -> Vec<UtcOffsetChange> {
        vec![UtcOffsetChange { starts_at: 0, offset_seconds: 3600 }]
    }

    #[test]
    fn backups_are_copied_and_restored_on_another_device() {
        for style in [Style::Nextcloud, Style::Apache, Style::Minimal] {
            let server = FakeServer::new();
            *server.style.lock().unwrap() = style;
            let old = Device::connected(&server);
            assert_eq!(server.names(), Vec::<String>::new(), "nothing is left of the test");
            old.copy();
            assert!(old.dates().is_empty(), "there is no backup yet");
            let at = now() - 60;
            old.back_up(at);
            old.copy();
            assert_eq!(old.dates(), [at], "{style:?}");
            let state = old.core.backup_server().unwrap().unwrap();
            assert_eq!((state.last_copied, state.failure, state.url.as_str()), (Some(at), None, "https://cloud.example/dav/Backups"));

            // Nothing else in the folder is a backup, and the date of a copy from the other way to have them comes from the server.
            for name in ["Vendetta x.part", "photo.gz", "Vendetta 2026-12-28 09.30.gz"] {
                server.files.lock().unwrap().insert(format!("/dav/Backups/{name}"), vec![1]);
            }
            let new = Device::connected(&server);
            let found = block_on(new.core.fetch_server_backups()).unwrap();
            assert_eq!(found.len(), 2, "{found:?}");
            let copy = found.iter().find(|b| b.created_at == at).unwrap();
            let data = block_on(new.core.fetch_server_backup(copy.name.clone())).unwrap();
            assert_eq!(data, old.core.read_local_backup(at).unwrap());
            if style == Style::Nextcloud {
                assert_eq!(copy.size, Some(data.len() as u64));
                assert!(found.iter().any(|b| b.created_at == parse_timestamp("2026-12-28T10:00:00Z").unwrap()));
            }
        }
    }

    #[test]
    fn wrong_logins_and_addresses_are_not_saved() {
        let server = FakeServer::new();
        let device = Device::new(&server);
        let error = |url: &str, password: &str| device.connect(url, "reader", password).unwrap_err().to_string();
        assert_eq!(error("cloud.example/dav/Backups", "wrong"), BackupFailureReason::LoginRefused.text());
        assert_eq!(error("cloud.example/dav/a/b", "correct horse"), BackupFailureReason::ServerFolderMissing.text());
        assert_eq!(error("cloud.example/shop", "correct horse"), BackupFailureReason::NoWebdav.text());
        assert_eq!(error("cloud.example/dav/Backups", ""), t::servers::LOGIN_AGAIN.get());
        assert!(device.connect("not an address", "", "").is_err());
        server.set_fault(Some(Fault::LoginPage));
        assert_eq!(error("cloud.example/dav/Backups", "correct horse"), BackupFailureReason::NoWebdav.text());
        server.set_fault(Some(Fault::Down));
        assert_eq!(error("https://cloud.example/dav", "correct horse"), BackupFailureReason::ServerUnreachable.text());
        assert_eq!(error("cloud.example/dav", "correct horse"), t::servers::NO_HTTPS.get());
        server.set_fault(None);
        *server.max_bytes.lock().unwrap() = 10;
        assert_eq!(error("cloud.example/dav", "correct horse"), BackupFailureReason::ServerFull.text());
        assert_eq!(device.core.backup_server().unwrap(), None);
        assert_eq!(server.secret(SERVER_KEY.into()), None);
    }

    #[test]
    fn a_nextcloud_is_found_without_its_path() {
        let server = FakeServer::new();
        server.folders.lock().unwrap().push("/remote.php/webdav".into());
        let device = Device::new(&server);
        device.connect("cloud.example", "reader", "correct horse").unwrap();
        assert_eq!(device.core.backup_server().unwrap().unwrap().url, "https://cloud.example/remote.php/webdav/Vendetta");
        block_on(device.core.check_backup_server()).unwrap();
    }

    #[test]
    fn interrupted_upload_never_replaces_a_backup() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        let first = now() - 5 * DAY;
        device.back_up(first);
        let good = server.files.lock().unwrap().clone();
        for (n, fault) in [Fault::Interrupted, Fault::Truncated].into_iter().enumerate() {
            server.set_fault(Some(fault));
            let at = first + (n as i64 + 1) * DAY;
            device.back_up(at);
            assert_eq!(device.failure(), Some(BackupFailureReason::ServerUnreachable.text()), "{fault:?}");
            assert_eq!(device.dates(), [first], "a part of a file isn't in the list");
            assert!(good.iter().all(|(path, data)| server.files.lock().unwrap().get(path) == Some(data)));

            let count = server.requests.lock().unwrap().len();
            device.copy();
            assert_eq!(server.requests.lock().unwrap().len(), count, "it isn't tried again at once");
        }
        server.set_fault(None);
        device.retry();
        assert_eq!((device.failure(), device.dates()), (None, vec![first + 2 * DAY, first]));
        assert!(!server.names().iter().any(|n| n.ends_with(".part")), "nothing is left of the failed ones");
    }

    #[test]
    fn upload_with_a_lost_answer_is_not_there_twice() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        server.set_fault(Some(Fault::LostAnswer));
        let at = now() - 60;
        device.back_up(at);
        assert!(device.failure().is_some());
        server.set_fault(None);
        device.retry();
        assert_eq!((device.failure(), device.dates()), (None, vec![at]));
    }

    #[test]
    fn backup_that_is_already_there_is_not_copied_again() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        let at = now() - 60;
        let connect_again = || {
            device.core.disconnect_backup_server().unwrap();
            device.connect("cloud.example/dav/Backups", "reader", "correct horse").unwrap();
            assert_eq!(device.core.backup_server().unwrap().unwrap().last_copied, None);
            device.copy();
            assert_eq!(device.core.backup_server().unwrap().unwrap().last_copied, Some(at));
        };
        device.back_up(at);
        for password in [None, Some("horse"), Some("battery"), None] {
            device.core.set_backup_password(password.map(str::to_owned)).unwrap();
            device.copy();
            let files = server.files.lock().unwrap().clone();
            assert_eq!(files.len(), 1, "the one with another password is gone");
            connect_again();
            assert_eq!(*server.files.lock().unwrap(), files, "{password:?}");
        }
        // A damaged one is replaced.
        server.files.lock().unwrap().values_mut().for_each(|data| data.truncate(50));
        connect_again();
        assert_eq!(device.dates(), [at]);
        assert_eq!(server.files.lock().unwrap().values().next().unwrap(), &device.core.read_local_backup(at).unwrap());
    }

    #[test]
    fn copy_from_before_a_new_password_does_not_count() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        let core = device.core.clone();
        *server.during_upload.lock().unwrap() = Some(Box::new(move || core.set_backup_password(Some("horse".into())).unwrap()));
        device.back_up(now() - 60);
        assert_eq!(device.core.backup_server().unwrap().unwrap().last_copied, None);
        device.copy();
        let files = server.files.lock().unwrap();
        assert!(files.len() == 1 && files.values().all(|data| is_sealed(data)), "the one that anybody can read is gone");
    }

    #[test]
    fn library_on_a_new_device_never_deletes_backups_of_the_old_one() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        device.back_up(now() - 60);
        let old = server.names();
        // The system copies the library, but not the secure storage.
        server.secrets.lock().unwrap().clear();
        device.back_up(now() - 30);
        assert_eq!(device.failure(), Some(BackupFailureReason::LoginMissing.text()));
        device.connect("cloud.example/dav/Backups", "reader", "correct horse").unwrap();
        device.core.set_app_options(crate::AppOptions { max_backup_count: 1, ..device.core.app_options().unwrap() }).unwrap();
        device.copy();
        let names = server.names();
        assert!(names.len() == 2 && names.contains(&old[0]), "{names:?}");
    }

    #[test]
    fn names_have_the_local_date() {
        let at = parse_timestamp("2026-12-28T23:30:12Z").unwrap();
        let name = backup_name(at, &clock(), "a3f9c21b", 1);
        assert_eq!(name, format!("Vendetta 2026-12-29 00.30 a3f9c21b{at:08x}.gz"));
        for name in [name, backup_name(at, &[], "a3f9c21b", 2)] {
            assert_eq!(parse_backup_name(&name), Some((at, "a3f9c21b")), "{name}");
        }
        for name in ["Vendetta 2026-12-28 09.30.gz", "Vendetta 2026-12-28 09.30 a3f9.gz", "Vendetta 2026-12-28 09.30 a3f9c21bé.gz", "Vendetta x.part"] {
            assert_eq!(parse_backup_name(name), None);
        }
    }

    #[test]
    fn full_or_missing_folder_is_shown_until_it_works() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        let at = now() - DAY;
        device.back_up(at);
        *server.max_bytes.lock().unwrap() = 100;
        device.back_up(at + 60);
        assert_eq!((device.failure(), device.dates()), (Some(BackupFailureReason::ServerFull.text()), vec![at]));
        *server.max_bytes.lock().unwrap() = usize::MAX;

        // Somebody deleted the folder. It is created again.
        server.files.lock().unwrap().clear();
        server.folders.lock().unwrap().retain(|f| f == "/dav");
        assert!(device.dates().is_empty());
        device.retry();
        assert_eq!((device.failure(), device.dates()), (None, vec![at + 60]));

        server.folders.lock().unwrap().clear();
        server.files.lock().unwrap().clear();
        device.back_up(at + 120);
        assert_eq!(device.failure(), Some(BackupFailureReason::ServerFolderMissing.text()));
    }

    #[test]
    fn old_backups_of_this_device_are_deleted() {
        let server = FakeServer::new();
        let (device, other) = (Device::connected(&server), Device::connected(&server));
        let options = device.core.app_options().unwrap();
        device.core.set_app_options(crate::AppOptions { max_backup_count: 3, ..options }).unwrap();
        let start = now() - 20 * DAY;
        other.back_up(start - DAY);
        server.files.lock().unwrap().insert("/dav/Backups/Vendetta 2020-01-01 10.00.gz".into(), vec![1]);
        // From when the clock was wrong. It must not take the place of a real one forever.
        let writer = device.core.writer_of_this_device().unwrap().unwrap();
        server.files.lock().unwrap().insert(format!("/dav/Backups/{}", backup_name(now() + 300 * DAY, &clock(), &writer, 1)), vec![1]);
        (0..5).for_each(|n| device.back_up(start + n * DAY));
        let own: Vec<_> = server.names().iter().filter_map(|n| parse_backup_name(n).filter(|(_, w)| *w == writer).map(|(at, _)| at)).collect();
        assert_eq!(own, [start + 2 * DAY, start + 3 * DAY, start + 4 * DAY]);
        assert_eq!(server.names().len(), 5, "those of others stay");
    }

    #[test]
    fn new_backup_password_applies_to_the_latest_copy() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        let at = now() - 60;
        device.back_up(at);
        let open = |password: Option<&str>| {
            let name = block_on(device.core.fetch_server_backups()).unwrap().remove(0).name;
            device.core.unseal_backup(block_on(device.core.fetch_server_backup(name)).unwrap(), password.map(str::to_owned))
        };
        assert!(open(None).unwrap().is_some());
        device.core.set_backup_password(Some("horse".into())).unwrap();
        device.copy();
        assert_eq!(device.dates(), [at], "the readable one is gone");
        server.secrets.lock().unwrap().remove("backup-password");
        assert!(open(None).unwrap().is_none());
        assert!(open(Some("horse")).unwrap().is_some());

        device.back_up(at + 30);
        assert_eq!((device.failure(), device.dates()), (Some(BackupFailureReason::PasswordMissing.text()), vec![at]), "no readable backup gets out");
    }

    #[test]
    fn login_stays_with_its_server_and_out_of_backups_and_logs() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        device.back_up(now() - 60);
        // The saved password is only used for the same server and user.
        device.connect("cloud.example/dav/Other", "reader", "").unwrap();
        assert_eq!(device.connect("second.example/dav", "reader", "").unwrap_err().to_string(), t::servers::LOGIN_AGAIN.get());
        assert_eq!(device.connect("cloud.example/dav", "somebody", "").unwrap_err().to_string(), t::servers::LOGIN_AGAIN.get());

        let backup = device.core.create_backup().unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&backup[..]), &mut text).unwrap();
        assert!(!text.contains("correct horse") && !text.contains("cloud.example"));
        assert!(!server.logs.lock().unwrap().iter().any(|l| l.contains("correct horse") || l.contains("cloud.example")));

        // Another library was opened, or the system deleted the login.
        server.set_secret(SERVER_KEY.into(), None).unwrap();
        device.back_up(now() - 30);
        assert_eq!(device.failure(), Some(BackupFailureReason::LoginMissing.text()));
        device.core.disconnect_backup_server().unwrap();
        assert_eq!(device.core.backup_server().unwrap(), None);
        assert_eq!(block_on(device.core.fetch_server_backups()).unwrap(), []);
    }

    #[test]
    fn login_is_not_sent_to_something_else_at_an_address_without_encryption() {
        let server = FakeServer::new();
        let device = Device::new(&server);
        device.connect("192.168.0.2/dav", "reader", "correct horse").unwrap();
        assert_eq!(device.core.backup_server().unwrap().unwrap().url, "http://192.168.0.2/dav");
        device.back_up(now() - 60);
        assert_eq!(device.failure(), None);

        *server.realm.lock().unwrap() = r#"Basic realm="Router""#;
        server.requests.lock().unwrap().clear();
        device.back_up(now() - 30);
        assert_eq!(device.failure(), Some(BackupFailureReason::ServerUnreachable.text()));
        assert_eq!(device.connect("192.168.0.2/dav", "reader", "").unwrap_err().to_string(), t::servers::GATE.get());
        assert!(!server.requests.lock().unwrap().iter().any(|(_, _, has_login)| *has_login));
    }

    #[test]
    fn folder_found_from_an_address_without_encryption_gets_copies() {
        let server = FakeServer::new();
        server.folders.lock().unwrap().push("/remote.php/webdav".into());
        let device = Device::new(&server);
        device.connect("192.168.0.2", "reader", "correct horse").unwrap();
        assert_eq!(device.core.backup_server().unwrap().unwrap().url, "http://192.168.0.2/remote.php/webdav/Vendetta");
        device.back_up(now() - 60);
        assert_eq!((device.failure(), server.names().len()), (None, 1));
        // The saved password is for the folder, not for the start page.
        server.requests.lock().unwrap().clear();
        device.connect("192.168.0.2", "reader", "").unwrap();
        assert!(!server.requests.lock().unwrap().iter().any(|(_, path, has_login)| *has_login && !path.starts_with("/remote.php")));
    }

    #[test]
    fn unpacked_backup_is_packed_again() {
        let server = FakeServer::new();
        let device = Device::connected(&server);
        server.files.lock().unwrap().insert("/dav/Backups/Vendetta 2026-12-28 09.30.gz".into(), b"{}".into());
        let data = block_on(device.core.fetch_server_backup("Vendetta 2026-12-28 09.30.gz".into())).unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&data[..]), &mut text).unwrap();
        assert_eq!(text, "{}");
        assert!(block_on(device.core.fetch_server_backup("../secret.gz".into())).is_err());
    }
}
