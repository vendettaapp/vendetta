//! Imports the library from the user's account on a website or in another app. Nothing is changed there.
//!
//! An importer only knows what its sign-in needs and what to request. Everything else is here: the login, the pace of the requests, and
//! keeping every answer for a day, so that an interrupted import continues where it stopped. The apps build their screen from
//! `AccountImporterInfo`, so a new importer needs its own file, its texts and an entry in `IMPORTERS`.

mod mangadex;

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::backup::import::ImportFile;
use crate::backup::other_apps::ImportedLibrary;
use crate::net::{HttpRequest, HttpResponse};
use crate::store::now;
use crate::t;
use crate::trackers::install::sha256;
use crate::{CoreError, Platform, Result, Vendetta, log};

/// In the order of the Backup page.
pub(crate) const IMPORTERS: &[&dyn AccountImporter] = &[&mangadex::MangaDex];

const KEPT_SECONDS: u32 = 86_400;
/// Whose answers are in the cache.
const ACCOUNT_KEY: &str = "account";
/// In the cache for as long as the first answer.
const STARTED_KEY: &str = "started";
const TIMEOUT_SECONDS: u32 = 30;
/// How often a request waits because of a limit before the user has to continue by hand, and for how long at most.
const MAX_WAITS: u32 = 3;
const MAX_WAIT_SECONDS: i64 = 120;
/// How long a canceled import goes on waiting at most.
const CANCELLATION_INTERVAL: Duration = Duration::from_secs(1);
/// Logins are renewed this long before they expire.
const RENEWAL_MARGIN_SECONDS: i64 = 60;

/// A website or app whose accounts can be imported.
#[async_trait::async_trait]
pub(crate) trait AccountImporter: Send + Sync {
    /// Logins and answers are stored under it, so it never changes.
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    /// What is imported, at the top of the screen.
    fn explanation(&self) -> String {
        t::import::account_text(self.name())
    }
    /// What the user has to do before signing in, such as creating an API key.
    fn steps(&self) -> Vec<String> {
        vec![]
    }
    /// The page where the user does that.
    fn link(&self) -> Option<ImportLink> {
        None
    }
    fn fields(&self) -> Vec<SignInField>;
    /// Below the fields.
    fn sign_in_note(&self) -> String {
        t::import::account_privacy(self.name())
    }
    /// Below the progress of loading.
    fn loading_note(&self) -> String {
        t::import::loading_takes_time(self.name())
    }

    /// The shortest time between two requests.
    fn request_interval(&self) -> Duration;
    /// How long the server wants to be left alone after it refused a request, in seconds.
    fn retry_after(&self, response: &HttpResponse) -> Option<i64> {
        response.headers.get("retry-after").and_then(|v| v.trim().parse().ok())
    }
    /// The header that signs a request in.
    fn login_header(&self, access: &str) -> (String, String) {
        ("authorization".into(), format!("Bearer {access}"))
    }
    /// `values` has the values of `fields`. Passwords aren't stored, so they must not be in the result.
    async fn sign_in(&self, platform: &dyn Platform, values: &[String]) -> Result<SignedIn>;
    /// Replaces a login that is expired or was refused. `LoginRequired` if the user has to sign in again.
    async fn renew(&self, _platform: &dyn Platform, _login: Login) -> Result<Login> {
        Err(CoreError::LoginRequired)
    }
    /// `app` and `created_at` of the result are set afterwards. Sends the same requests in the same order when it continues.
    async fn load(&self, loader: &mut AccountLoader<'_>) -> Result<ImportedLibrary>;
}

pub(crate) struct SignedIn {
    /// Identifies the account. Answers for another account are deleted.
    account: String,
    login: Login,
}

/// Never logged. Deleted once everything was loaded.
#[derive(Serialize, Deserialize)]
pub(crate) struct Login {
    /// Such as an access token or an API key.
    access: String,
    /// In seconds since 1970, if it expires.
    expires_at: Option<i64>,
    /// What the importer needs to renew the login.
    renewal: Value,
}

/// Everything that the screen of an importer shows.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountImporterInfo {
    pub id: String,
    pub name: String,
    pub explanation: String,
    pub steps: Vec<String>,
    pub link: Option<ImportLink>,
    pub fields: Vec<SignInField>,
    pub sign_in_note: String,
    pub loading_note: String,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportLink {
    pub label: String,
    pub url: String,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SignInField {
    pub label: String,
    pub kind: SignInFieldKind,
}
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum SignInFieldKind {
    Text,
    /// Hidden while typing.
    Secret,
    /// The system may fill it in.
    Username,
    /// Hidden while typing, and the system may fill it in.
    Password,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountImportState {
    pub is_signed_in: bool,
    /// An import was interrupted and can continue.
    pub can_continue: bool,
}

/// Hears how far loading a library is, and can end it.
#[uniffi::export(with_foreign)]
pub trait ImportProgress: Send + Sync {
    fn advance(&self, loaded: u32, total: u32);
    /// Asked before every request and while waiting, because Swift can't cancel the call itself.
    fn is_cancelled(&self) -> bool;
}

fn importers() -> impl Iterator<Item = &'static dyn AccountImporter> {
    let all = IMPORTERS.iter().copied();
    #[cfg(test)]
    let all = all.chain([&tests::Shelfie as &dyn AccountImporter]);
    all
}
fn importer(id: &str) -> Result<&'static dyn AccountImporter> {
    importers().find(|i| i.id() == id).ok_or_else(|| CoreError::internal(format!("There is no importer {id}")))
}
/// The name of the login in the secure storage, and of the answers in the cache.
fn storage_key(importer: &dyn AccountImporter) -> String {
    format!("import:{}", importer.id())
}

/// The websites and apps whose accounts can be imported.
#[uniffi::export]
pub fn account_importers() -> Vec<AccountImporterInfo> {
    importers().map(|i| AccountImporterInfo {
        id: i.id().into(), name: i.name().into(), explanation: i.explanation(), steps: i.steps(), link: i.link(), fields: i.fields(), sign_in_note: i.sign_in_note(),
        loading_note: i.loading_note(),
    }).collect()
}

#[uniffi::export]
impl Vendetta {
    pub fn account_import_state(&self, importer: String) -> Result<AccountImportState> {
        let key = storage_key(self::importer(&importer)?);
        Ok(AccountImportState { is_signed_in: self.import_login(&key).is_some(), can_continue: self.store.cached_response(&key, STARTED_KEY)?.is_some() })
    }

    /// `values` has what the user typed into the fields of the importer.
    pub async fn sign_in_for_import(&self, importer: String, mut values: Vec<String>) -> Result<()> {
        let importer = self::importer(&importer)?;
        for (field, value) in importer.fields().iter().zip(&mut values) {
            if field.kind != SignInFieldKind::Password {
                *value = value.trim().to_owned();
            }
            match field.kind {
                SignInFieldKind::Secret | SignInFieldKind::Password => log::hide_secret(value),
                SignInFieldKind::Username => log::hide_name(value),
                SignInFieldKind::Text => {}
            }
        }
        // Answers of a canceled import must not mix with those for another account.
        let _loading = self.account_import_lock.lock().await;
        let SignedIn { account, login } = importer.sign_in(self.platform.as_ref(), &values).await?;
        let key = storage_key(importer);
        if self.store.cached_response(&key, ACCOUNT_KEY)?.as_deref() != Some(account.as_bytes()) {
            self.store.clear_cache(Some(&key))?;
        }
        self.store.cache_response(&key, ACCOUNT_KEY, account.as_bytes(), KEPT_SECONDS)?;
        self.save_import_login(&key, &login)
    }

    /// Loads the library. If it is cancelled or fails, the next call continues where it stopped. Deletes the login at the end.
    pub async fn load_account_library(&self, importer: String, progress: Arc<dyn ImportProgress>) -> Result<Arc<ImportFile>> {
        let importer = self::importer(&importer)?;
        let _loading = self.account_import_lock.lock().await;
        let library = importer.load(&mut AccountLoader { core: self, importer, progress: progress.as_ref(), last_request: None }).await?;
        // Whoever left during the last request continues later, and may need the login then.
        if progress.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        self.platform.set_secret(storage_key(importer), None)?;
        if library.series.is_empty() {
            self.forget_account_import(importer.id().into())?;
            return Err(CoreError::plugin(t::import::no_series(importer.name())));
        }
        let library = ImportedLibrary { app: importer.name(), created_at: Some(now()), ..library };
        Ok(Arc::new(ImportFile { library, importer: Some(importer.id()) }))
    }

    /// Deletes the login and everything that was loaded.
    pub fn forget_account_import(&self, importer: String) -> Result<()> {
        let key = storage_key(self::importer(&importer)?);
        self.platform.set_secret(key.clone(), None)?;
        self.store.clear_cache(Some(&key))
    }
}

impl Vendetta {
    /// Deletes the logins of imports that nobody continued within the day that their answers are kept.
    pub(super) fn forget_abandoned_imports(&self) -> Result<()> {
        for key in importers().map(storage_key) {
            if self.store.cached_response(&key, ACCOUNT_KEY)?.is_none() {
                self.platform.set_secret(key, None)?;
            }
        }
        Ok(())
    }
    fn import_login(&self, key: &str) -> Option<Login> {
        serde_json::from_str(&self.platform.secret(key.to_owned())?).ok()
    }
    fn save_import_login(&self, key: &str, login: &Login) -> Result<()> {
        self.platform.set_secret(key.to_owned(), Some(serde_json::to_string(login).map_err(CoreError::internal)?))
    }
}

/// Sends the requests of an importer.
pub(crate) struct AccountLoader<'a> {
    core: &'a Vendetta,
    importer: &'static dyn AccountImporter,
    progress: &'a dyn ImportProgress,
    last_request: Option<Instant>,
}

impl AccountLoader<'_> {
    /// Tells the user how many series are loaded.
    fn advance(&self, loaded: usize, total: usize) {
        self.progress.advance(loaded as u32, total as u32);
    }

    /// Sends a request once a day at most, and keeps what `reduce` makes of the JSON in the answer. Public requests should go without the
    /// login, because many servers can answer those from a cache.
    async fn fetch<T: Serialize + DeserializeOwned>(&mut self, request: &HttpRequest, needs_login: bool, reduce: impl FnOnce(Value) -> T) -> Result<T> {
        let kept = self.core.store.cached_response(&storage_key(self.importer), &answer_key(request))?;
        if let Some(known) = kept.and_then(|kept| serde_json::from_slice(&kept).ok()) {
            return Ok(known);
        }
        let response = self.send(request, needs_login).await?;
        let answer = reduce(serde_json::from_slice(&response.body).map_err(CoreError::internal)?);
        self.keep(request, &answer)?;
        Ok(answer)
    }

    /// Stores the answer to a request, so that it isn't sent again.
    fn keep(&self, request: &HttpRequest, answer: &impl Serialize) -> Result<()> {
        let (store, key) = (&self.core.store, storage_key(self.importer));
        if store.cached_response(&key, STARTED_KEY)?.is_none() {
            store.cache_response(&key, STARTED_KEY, b"", KEPT_SECONDS)?;
        }
        store.cache_response(&key, &answer_key(request), &serde_json::to_vec(answer).map_err(CoreError::internal)?, KEPT_SECONDS)
    }

    async fn send(&mut self, request: &HttpRequest, needs_login: bool) -> Result<HttpResponse> {
        let (mut waits, mut is_rejected, mut was_rejected) = (0, false, false);
        loop {
            if self.progress.is_cancelled() {
                return Err(CoreError::Cancelled);
            }
            let mut request = HttpRequest { timeout_seconds: TIMEOUT_SECONDS, ..request.clone() };
            if needs_login {
                let access = self.access(std::mem::take(&mut is_rejected)).await?;
                request.headers.extend([self.importer.login_header(&access)]);
            }
            if let Some(early) = self.last_request.and_then(|at| self.importer.request_interval().checked_sub(at.elapsed())) {
                futures_timer::Delay::new(early).await;
            }
            self.last_request = Some(Instant::now());
            let url = request.url.clone();
            let response = self.core.platform.http(request).await?;
            match response.status {
                429 => {
                    let seconds = self.importer.retry_after(&response).unwrap_or(60).max(1);
                    waits += 1;
                    if waits > MAX_WAITS || seconds > MAX_WAIT_SECONDS {
                        return Err(CoreError::RateLimited { retry_after: seconds as u32 });
                    }
                    let resumes_at = Instant::now() + Duration::from_secs(seconds as u64);
                    while let Some(left) = resumes_at.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) && !self.progress.is_cancelled() {
                        futures_timer::Delay::new(left.min(CANCELLATION_INTERVAL)).await;
                    }
                }
                401 if needs_login && !was_rejected => (is_rejected, was_rejected) = (true, true),
                401 if needs_login => return Err(self.require_login()?),
                _ => return response.check(&url),
            }
        }
    }

    /// The `access` of a valid login. `is_rejected` if the server just refused the stored one.
    async fn access(&self, is_rejected: bool) -> Result<String> {
        let key = storage_key(self.importer);
        let login = self.core.import_login(&key).ok_or(CoreError::LoginRequired)?;
        if !is_rejected && login.expires_at.is_none_or(|at| at - RENEWAL_MARGIN_SECONDS > now()) {
            return Ok(login.access);
        }
        let login = match self.importer.renew(self.core.platform.as_ref(), login).await {
            Err(CoreError::LoginRequired) => return Err(self.require_login()?),
            login => login?,
        };
        self.core.save_import_login(&key, &login)?;
        Ok(login.access)
    }
    /// Deletes the login. What was loaded stays, so that the import continues after signing in again.
    fn require_login(&self) -> Result<CoreError> {
        self.core.platform.set_secret(storage_key(self.importer), None)?;
        Ok(CoreError::LoginRequired)
    }
}

/// The name of an answer in the cache.
fn answer_key(request: &HttpRequest) -> String {
    sha256(&[request.url.as_bytes(), b"\n", request.body.as_deref().unwrap_or_default()].concat())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use futures::executor::block_on;
    use serde_json::json;

    use super::*;
    use crate::backup::other_apps::ImportedSeries;
    use crate::{Config, ImportPick, LogArea, LogLevel, SeriesItem};

    const INTERVAL: Duration = Duration::from_millis(40);

    /// A made-up app with an API key that never expires. It has nothing in common with the real importers.
    pub(super) struct Shelfie;
    #[async_trait::async_trait]
    impl AccountImporter for Shelfie {
        fn id(&self) -> &'static str {
            "shelfie"
        }
        fn name(&self) -> &'static str {
            "Shelfie"
        }
        fn fields(&self) -> Vec<SignInField> {
            vec![SignInField { label: "Shelf".into(), kind: SignInFieldKind::Text }, SignInField { label: "Key".into(), kind: SignInFieldKind::Secret }]
        }
        fn request_interval(&self) -> Duration {
            INTERVAL
        }
        fn login_header(&self, access: &str) -> (String, String) {
            ("x-shelf-key".into(), access.into())
        }
        async fn sign_in(&self, _: &dyn Platform, values: &[String]) -> Result<SignedIn> {
            Ok(SignedIn { account: values[0].clone(), login: Login { access: values[1].clone(), expires_at: None, renewal: Value::Null } })
        }
        async fn load(&self, loader: &mut AccountLoader<'_>) -> Result<ImportedLibrary> {
            let mut series = vec![];
            for page in 1..=3 {
                let request = HttpRequest { method: "POST".into(), body: Some(format!("page {page}").into_bytes()), ..HttpRequest::get("https://shelfie.example/books") };
                let title: String = loader.fetch(&request, true, |body| body["title"].as_str().unwrap_or_default().to_owned()).await?;
                loader.advance(page, 3);
                series.extend(Some(ImportedSeries { title, tracker_chapter: Some(page as f64), ..Default::default() }).filter(|s| !s.title.is_empty()));
            }
            Ok(ImportedLibrary { series, ..Default::default() })
        }
    }

    #[derive(Default)]
    struct MockShelfie {
        /// The bodies of the requests, and when they came.
        requests: Mutex<Vec<(String, Instant)>>,
        /// The status and `retry-after` of the next answers.
        failures: Mutex<Vec<(u16, &'static str)>>,
        is_empty: Mutex<bool>,
        secrets: Mutex<HashMap<String, String>>,
        logs: Mutex<Vec<String>>,
    }
    impl MockShelfie {
        fn take_requests(&self) -> Vec<String> {
            std::mem::take(&mut *self.requests.lock().unwrap()).into_iter().map(|(body, _)| body).collect()
        }
        fn fail(&self, status: u16, retry_after: &'static str) {
            self.failures.lock().unwrap().push((status, retry_after));
        }
    }
    #[async_trait::async_trait]
    impl Platform for MockShelfie {
        async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
            assert_eq!((r.url.as_str(), r.headers["x-shelf-key"].as_str()), ("https://shelfie.example/books", "shelf-key-1"));
            let body = String::from_utf8(r.body.unwrap()).unwrap();
            self.requests.lock().unwrap().push((body.clone(), Instant::now()));
            let failure = { let mut all = self.failures.lock().unwrap(); if all.is_empty() { None } else { Some(all.remove(0)) } };
            let (status, retry_after) = failure.unwrap_or((200, ""));
            let title = if *self.is_empty.lock().unwrap() { String::new() } else { format!("Book on {body}") };
            Ok(HttpResponse { status, headers: HashMap::from([("retry-after".into(), retry_after.into())]), body: json!({ "title": title }).to_string().into_bytes() })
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

    /// Leaves once this many series are loaded.
    struct LeavingAt(u32, Mutex<u32>);
    impl ImportProgress for LeavingAt {
        fn advance(&self, loaded: u32, total: u32) {
            assert_eq!(total, 3);
            *self.1.lock().unwrap() = loaded;
        }
        fn is_cancelled(&self) -> bool {
            *self.1.lock().unwrap() >= self.0
        }
    }

    fn open() -> (Arc<MockShelfie>, Arc<Vendetta>, tempfile::TempDir) {
        let (site, dir) = (Arc::new(MockShelfie::default()), tempfile::tempdir().unwrap());
        let config = Config { data_dir: dir.path().to_string_lossy().into_owned(), bundled_repository: None, locale: "en".into(), demo: false };
        (site.clone(), Vendetta::new(site, config, None).unwrap(), dir)
    }
    fn id() -> String {
        "shelfie".into()
    }
    fn sign_in(core: &Vendetta, shelf: &str) {
        block_on(core.sign_in_for_import(id(), vec![shelf.into(), " shelf-key-1 ".into()])).unwrap();
    }
    fn load_until(core: &Vendetta, count: u32) -> Result<Arc<ImportFile>> {
        block_on(core.load_account_library(id(), Arc::new(LeavingAt(count, Mutex::default()))))
    }
    fn load(core: &Vendetta) -> Result<Arc<ImportFile>> {
        load_until(core, u32::MAX)
    }
    fn state(core: &Vendetta, importer: &str) -> (bool, bool) {
        let state = core.account_import_state(importer.into()).unwrap();
        (state.is_signed_in, state.can_continue)
    }

    #[test]
    fn the_list_has_everything_that_a_screen_shows() {
        let all = account_importers();
        assert_eq!(all.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["mangadex", "shelfie"]);
        let shelfie = &all[1];
        assert_eq!((shelfie.name.as_str(), shelfie.steps.len(), &shelfie.link), ("Shelfie", 0, &None));
        assert_eq!(shelfie.fields.iter().map(|f| (f.label.as_str(), f.kind)).collect::<Vec<_>>(), [("Shelf", SignInFieldKind::Text), ("Key", SignInFieldKind::Secret)]);
        for text in [&shelfie.explanation, &shelfie.sign_in_note, &shelfie.loading_note] {
            assert!(text.contains("Shelfie") && !text.contains("MangaDex"), "{text}");
        }
        let core = open().1;
        assert!(core.account_import_state("elsewhere".into()).is_err());
    }

    #[test]
    fn an_account_is_imported_at_the_pace_of_its_importer() {
        let (site, core, _dir) = open();
        sign_in(&core, "mine");
        assert_eq!((state(&core, "shelfie"), state(&core, "mangadex")), ((true, false), (false, false)));
        let file = load(&core).unwrap();
        let times: Vec<_> = site.requests.lock().unwrap().iter().map(|(_, at)| *at).collect();
        assert!(times.len() == 3 && times.windows(2).all(|t| t[1] - t[0] >= INTERVAL - Duration::from_millis(5)), "{times:?}");
        let summary = file.summary();
        assert_eq!((summary.app.as_str(), summary.series_count, summary.note, summary.created_at.is_some()), ("Shelfie", 3, None, true));
        assert_eq!(state(&core, "shelfie"), (false, true), "the login is deleted, but the review can be opened again");
        assert!(site.logs.lock().unwrap().iter().all(|l| !l.contains("shelf-key")));

        let picks = file.series().into_iter().map(|r| ImportPick { index: r.index, item: SeriesItem { id: r.title.clone(), title: r.title, ..Default::default() } }).collect();
        assert_eq!(core.finish_import("test".into(), file, picks).unwrap().series_count, 3);
        assert_eq!(state(&core, "shelfie"), (false, false), "nothing is left to continue");
    }

    #[test]
    fn a_cancelled_import_continues_for_the_same_account_only() {
        let (site, core, _dir) = open();
        sign_in(&core, "mine");
        assert_eq!(load_until(&core, 1).unwrap_err(), CoreError::Cancelled);
        assert_eq!((site.take_requests(), state(&core, "shelfie")), (vec!["page 1".to_owned()], (true, true)));
        core.forget_account_import("mangadex".into()).unwrap();
        sign_in(&core, "mine");
        load(&core).unwrap();
        assert_eq!(site.take_requests(), ["page 2", "page 3"]);
        sign_in(&core, "another");
        assert_eq!(state(&core, "shelfie"), (true, false));
        core.forget_account_import(id()).unwrap();
        assert_eq!((state(&core, "shelfie"), site.secrets.lock().unwrap().len()), ((false, false), 0));
    }

    #[test]
    fn a_refused_request_waits_or_needs_a_new_login() {
        let (site, core, _dir) = open();
        sign_in(&core, "mine");
        site.fail(429, "1");
        assert_eq!(load_until(&core, 1).unwrap_err(), CoreError::Cancelled);
        assert_eq!(site.take_requests(), ["page 1", "page 1"], "waits and tries again");
        site.fail(429, "900");
        assert_eq!(load(&core).unwrap_err(), CoreError::RateLimited { retry_after: 900 });
        // The key can't be renewed.
        site.fail(401, "");
        assert_eq!(load(&core).unwrap_err(), CoreError::LoginRequired);
        assert_eq!(state(&core, "shelfie"), (false, true));
    }

    #[test]
    fn only_one_import_runs_at_a_time() {
        let (site, core, _dir) = open();
        sign_in(&core, "mine");
        let start = || core.load_account_library(id(), Arc::new(LeavingAt(u32::MAX, Mutex::default())));
        let (first, second) = block_on(futures::future::join(start(), start()));
        assert!(first.is_ok() && second.is_ok());
        assert_eq!(site.take_requests(), ["page 1", "page 2", "page 3"], "the second one waited and had all answers");
    }

    #[test]
    fn an_empty_library_leaves_nothing_behind() {
        let (site, core, _dir) = open();
        *site.is_empty.lock().unwrap() = true;
        sign_in(&core, "mine");
        assert!(load(&core).unwrap_err().to_string().contains("Shelfie"));
        assert_eq!(state(&core, "shelfie"), (false, false));
    }

    #[test]
    fn the_login_of_an_abandoned_import_is_deleted() {
        let (_site, core, _dir) = open();
        sign_in(&core, "mine");
        core.create_local_backup_if_due().unwrap();
        assert_eq!(state(&core, "shelfie"), (true, false), "it was only just stored");
        core.store.cache_response("import:shelfie", ACCOUNT_KEY, b"mine", 0).unwrap();
        core.create_local_backup_if_due().unwrap();
        assert_eq!(state(&core, "shelfie"), (false, false));
    }
}
