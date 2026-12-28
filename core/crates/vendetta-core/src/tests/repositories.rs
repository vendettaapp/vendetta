//! Adding, updating and trusting repositories, against a mock web server.

use std::sync::Mutex;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use ed25519_dalek::{Signer, SigningKey};
use futures::executor::block_on;
use serde_json::{Value, json};

use crate::*;
use crate::tests::package_with;
use crate::trackers::install;

const PLUGIN: &str = "export default { page: () => ({ title: 'x', sections: [] }) };";
const URL: &str = "https://repo.example/trackers/index.json";

#[derive(Default)]
struct MockServer {
    files: Mutex<HashMap<String, Vec<u8>>>,
    secrets: Mutex<HashMap<String, String>>,
}

#[async_trait::async_trait]
impl Platform for MockServer {
    async fn http(&self, r: HttpRequest) -> Result<HttpResponse> {
        assert!(!r.uses_cookies && r.allowed_hosts == ["repo.example"]);
        let body = self.files.lock().unwrap().get(&r.url).cloned();
        Ok(HttpResponse { status: if body.is_some() { 200 } else { 404 }, headers: HashMap::new(), body: body.unwrap_or_default() })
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
            Some(v) => secrets.insert(key, v),
            None => secrets.remove(&key),
        };
        Ok(())
    }
    fn log(&self, _: LogLevel, _: LogArea, _: String) {}
}

fn login_at(host: &str) -> Value {
    json!({ "auth": {
        "type": "oauth2-pkce", "clientId": "me", "redirectUri": "app:/x", "authorizeUrl": format!("https://{host}/a"),
        "tokenUrl": format!("https://{host}/t"), "scopes": [], "attachTo": [format!("https://{host}/me/")],
    } })
}

impl MockServer {
    /// Publishes the `versions` of a plugin, each with the app version that it needs.
    fn publish(&self, versions: &[(&str, &str)], key: Option<&SigningKey>, extra: Value) {
        let mut files = self.files.lock().unwrap();
        let versions: Vec<_> = versions
            .iter()
            .map(|(version, min_app_version)| {
                let data = package_with(version, PLUGIN, extra.clone());
                let sha256 = install::sha256(&data);
                files.insert(format!("https://repo.example/trackers/{version}.vtracker"), data);
                let message = format!("vendetta-plugin\ntest\n{version}\n{sha256}");
                let signature = key.map(|k| BASE64_STANDARD.encode(k.sign(message.as_bytes()).to_bytes()));
                json!({ "version": version, "minAppVersion": min_app_version, "url": format!("{version}.vtracker"), "sha256": sha256, "signature": signature })
            })
            .collect();
        let public_key = key.map(|k| format!("ed25519:{}", BASE64_STANDARD.encode(k.verifying_key().to_bytes())));
        let plugin = json!({ "id": "test", "name": "Test", "icon": "i.png", "versions": versions });
        let index = json!({ "formatVersion": 1, "name": "Mine", "publicKey": public_key, "plugins": [plugin] });
        files.insert(URL.into(), index.to_string().into_bytes());
    }
}

fn start() -> (tempfile::TempDir, Arc<MockServer>, Arc<Vendetta>) {
    let dir = tempfile::tempdir().unwrap();
    let server = Arc::new(MockServer::default());
    let config = Config { data_dir: dir.path().to_string_lossy().into(), bundled_repository: None, locale: "en".into(), demo: false };
    let core = Vendetta::new(server.clone(), config, None).unwrap();
    (dir, server, core)
}
fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}
fn installed_version(core: &Vendetta) -> String {
    core.trackers().unwrap()[0].version.clone()
}

#[test]
fn an_older_app_gets_an_older_version_and_later_updates() {
    let (_dir, server, core) = start();
    block_on(async {
        server.publish(&[("1.0.0", "0.1.0"), ("2.0.0", "99.0.0")], Some(&key(1)), json!({}));
        let repository = core.add_repository("repo.example/trackers/".into()).await.unwrap();
        assert_eq!((repository.url.as_str(), repository.name.as_str(), repository.is_signed, repository.tracker_count), (URL, "Mine", true, 1));
        assert!(core.add_repository(URL.into()).await.is_err());

        let available = core.fetch_available_trackers().unwrap().remove(0);
        assert_eq!((available.version.as_deref(), available.needs_app_version.as_deref()), (Some("1.0.0"), Some("99.0.0")));
        assert_eq!(available.icon_url.as_deref(), Some("https://repo.example/trackers/i.png"));
        core.install_tracker("test".into(), available.repository).await.unwrap();
        assert_eq!(installed_version(&core), "1.0.0");

        server.publish(&[("1.0.0", "0.1.0"), ("1.1.0", "0.1.0")], Some(&key(1)), json!({}));
        assert!(core.update_trackers(false).await.unwrap().is_empty(), "it only checks once a day");
        assert_eq!(core.update_trackers(true).await.unwrap(), ["Test"]);
        assert_eq!(installed_version(&core), "1.1.0");

        core.remove_repository(URL.into()).unwrap();
        assert!(core.update_trackers(true).await.unwrap().is_empty());
        assert_eq!(installed_version(&core), "1.1.0");
    });
}

#[test]
fn a_new_key_installs_nothing_until_it_is_trusted() {
    let (_dir, server, core) = start();
    block_on(async {
        server.publish(&[("1.0.0", "0.1.0")], Some(&key(1)), json!({}));
        core.add_repository(URL.into()).await.unwrap();
        core.install_tracker("test".into(), Some(URL.into())).await.unwrap();

        for new_key in [Some(key(2)), None] {
            server.publish(&[("1.1.0", "0.1.0")], new_key.as_ref(), json!({}));
            assert!(core.update_trackers(true).await.unwrap().is_empty());
            assert!(core.repositories().unwrap()[0].has_changed_key);
            assert!(core.fetch_available_trackers().unwrap().is_empty());
            assert!(core.install_tracker("test".into(), Some(URL.into())).await.is_err());
        }
        server.publish(&[("1.1.0", "0.1.0")], Some(&key(2)), json!({}));
        core.update_trackers(true).await.unwrap();
        core.trust_repository_key(URL.into()).await.unwrap();
        assert!(!core.repositories().unwrap()[0].has_changed_key);
        assert_eq!(core.update_trackers(false).await.unwrap(), ["Test"]);
    });
}

#[test]
fn files_without_a_valid_signature_are_refused() {
    let (_dir, server, core) = start();
    block_on(async {
        server.publish(&[("1.0.0", "0.1.0")], Some(&key(1)), json!({}));
        // An attacker who controls the server but not the key replaces the file and its checksum.
        let manipulated = package_with("1.0.0", "export default {}", json!({}));
        {
            let mut files = server.files.lock().unwrap();
            let mut index: Value = serde_json::from_slice(&files[URL]).unwrap();
            index["plugins"][0]["versions"][0]["sha256"] = install::sha256(&manipulated).into();
            files.insert(URL.into(), index.to_string().into_bytes());
            files.insert("https://repo.example/trackers/1.0.0.vtracker".into(), manipulated);
        }
        core.add_repository(URL.into()).await.unwrap();
        let error = core.install_tracker("test".into(), Some(URL.into())).await.unwrap_err();
        assert!(error.to_string().contains("signed"), "{error}");
        assert_eq!(core.trackers().unwrap().len(), 1, "only the built-in tracker");
    });
}

#[test]
fn an_update_with_another_login_server_logs_out() {
    let (_dir, server, core) = start();
    block_on(async {
        server.publish(&[("1.0.0", "0.1.0")], None, login_at("good.example"));
        assert!(!core.add_repository(URL.into()).await.unwrap().is_signed);
        core.install_tracker("test".into(), Some(URL.into())).await.unwrap();
        server.set_secret("login:test".into(), Some("tokens".into())).unwrap();

        server.publish(&[("1.1.0", "0.1.0")], None, login_at("good.example"));
        core.update_trackers(true).await.unwrap();
        assert!(server.secret("login:test".into()).is_some());
        server.publish(&[("1.2.0", "0.1.0")], None, login_at("evil.example"));
        core.update_trackers(true).await.unwrap();
        assert_eq!(installed_version(&core), "1.2.0");
        assert!(server.secret("login:test".into()).is_none());
    });
}

#[test]
fn addresses_must_use_https_and_lead_to_a_repository() {
    let (_dir, server, core) = start();
    server.files.lock().unwrap().insert("https://repo.example/page/index.json".into(), b"<html>".to_vec());
    for address in ["http://repo.example/", "", "ftp://x", "repo.example/missing", "repo.example/page"] {
        assert!(block_on(core.add_repository(address.into())).is_err(), "{address}");
    }
    assert!(core.repositories().unwrap().is_empty());
}
