//! Signing in to a tracker. Tokens live in the platform's secure storage and never reach plugin JavaScript.

use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use futures_channel::oneshot;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;
use url::form_urlencoded::{self, Serializer};

use crate::error::{CoreError, Result};
use crate::net::{HttpRequest, HttpResponse, Platform};
use crate::store::now;
use crate::t;
use crate::trackers::manifest::{Auth, ChallengeMethod, OAuth, PasswordFormat};

/// Refresh this long before the token really expires.
const MARGIN_SECONDS: i64 = 60;
/// For tokens that can't be renewed and don't say how long they last. The site refuses them once they are over.
const YEAR_SECONDS: i64 = 365 * 24 * 3600;
/// The standard name of the permission that comes with a refresh token.
const OFFLINE: &str = "offline_access";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: Option<String>,
    expires_at: i64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    expires_at: Option<i64>,
    scope: Option<String>,
}

pub struct Session {
    platform: Arc<dyn Platform>,
    oauth: OAuth,
    auth: Auth,
    is_implicit: bool,
    key: String,
    /// Refresh tokens work once, so only one caller may refresh at a time.
    turn: Turn,
}

/// Outlives the plugin, because an update can replace that while the old one is renewing.
pub type Turn = Arc<async_lock::Mutex<()>>;

/// Like for texts, but a `*` stands for one part of the path, such as an id.
fn starts_with(url: &str, start: &str) -> bool {
    let Some((before, after)) = start.split_once('*') else { return url.starts_with(start) };
    url.strip_prefix(before).is_some_and(|rest| {
        let part = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        part > 0 && starts_with(&rest[part..], after)
    })
}

impl Session {
    pub fn new(platform: Arc<dyn Platform>, tracker: &str, auth: Auth, turn: Turn) -> Self {
        let is_implicit = matches!(auth, Auth::Implicit(_));
        Self { platform, oauth: auth.oauth().clone(), auth, is_implicit, key: format!("login:{tracker}"), turn }
    }

    /// Whether requests to `url` carry the login.
    pub fn covers(&self, url: &str) -> bool {
        self.oauth.attach_to.iter().any(|start| starts_with(url, start))
    }

    /// The name and content of the header that carries `token`.
    pub fn header(&self, token: &str) -> (String, String) {
        match &self.oauth.token_header {
            Some(name) => (name.clone(), token.to_owned()),
            None => ("Authorization".into(), format!("Bearer {token}")),
        }
    }

    /// Takes `quiet` once the reader is done, and hands it back: nothing may use the old account's edits with the new login.
    pub async fn login<'a>(&self, quiet: &'a async_lock::Mutex<()>) -> Result<async_lock::MutexGuard<'a, ()>> {
        match self.auth {
            Auth::Implicit(_) => return self.login_implicitly(quiet).await,
            Auth::Reference(_) => return self.login_by_reference(quiet).await,
            Auth::Password(_) | Auth::Token(_) => return failed("this tracker asks for it in the app"),
            Auth::OAuth(_) => {}
        }
        let verifier = random()?;
        let state = random()?;
        let (challenge, method) = match self.oauth.code_challenge_method {
            ChallengeMethod::S256 => (BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier)), "S256"),
            ChallengeMethod::Plain => (verifier.clone(), "plain"),
        };
        let scopes = self.oauth.scopes.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(" ");
        let mut url = Url::parse(&self.oauth.authorize_url).map_err(CoreError::plugin)?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.oauth.client_id)
            .append_pair("redirect_uri", &self.oauth.redirect_uri)
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", method)
            .extend_pairs((!scopes.is_empty()).then_some(("scope", &scopes)))
            .extend_pairs(&self.oauth.extra_params);

        let code = self.code(&self.ask(url).await?, &state)?;
        let response = self
            .post(&self.oauth.token_url, &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &self.oauth.redirect_uri),
                ("code_verifier", &verifier),
            ])
            .await?;
        let granted: TokenResponse = parse(&response)?;
        let missing = self.missing(&granted);
        let still = quiet.lock().await;
        let _turn = self.turn.lock().await;
        self.save(granted, None)?;
        if !missing.is_empty() {
            self.discard().await?;
            return Err(CoreError::MissingPermission { names: missing });
        }
        Ok(still)
    }

    async fn login_implicitly<'a>(&self, quiet: &'a async_lock::Mutex<()>) -> Result<async_lock::MutexGuard<'a, ()>> {
        let state = random()?;
        let mut url = Url::parse(&self.oauth.authorize_url).map_err(CoreError::plugin)?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.oauth.client_id)
            .append_pair("response_type", "token")
            .append_pair("state", &state)
            .extend_pairs(&self.oauth.extra_params);
        let answer = self.answer(&self.ask(url).await?)?;
        // Not every site sends it back.
        if answer.get("state").is_some_and(|s| *s != state) {
            return failed("the answer belongs to another attempt");
        }
        let access_token = granted(&answer, "access_token")?;
        let expires_in = answer.get("expires_in").and_then(|s| s.parse().ok()).unwrap_or(YEAR_SECONDS);
        let still = quiet.lock().await;
        let _turn = self.turn.lock().await;
        self.save(TokenResponse { access_token, refresh_token: None, expires_in: Some(expires_in), expires_at: None, scope: None }, None)?;
        Ok(still)
    }

    async fn login_by_reference<'a>(&self, quiet: &'a async_lock::Mutex<()>) -> Result<async_lock::MutexGuard<'a, ()>> {
        #[derive(Deserialize)]
        struct Granted {
            secret: String,
        }
        let scopes = self.oauth.scopes.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(",");
        let mut url = Url::parse(&self.oauth.authorize_url).map_err(CoreError::plugin)?;
        url.query_pairs_mut().append_pair("reference", &self.oauth.client_id).append_pair("scope", &scopes);
        let request = granted(&self.answer(&self.ask(url).await?)?, "reference")?;
        let body = serde_json::json!({ "request_reference": request, "client_secret": self.oauth.client_secret }).to_string();
        let url = &self.oauth.token_url;
        let response = self.send(url, "POST", "application/json", body).await?.check(url)?;
        let Granted { secret } = serde_json::from_slice(&response.body)
            .map_err(|_| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))?;
        let still = quiet.lock().await;
        let _turn = self.turn.lock().await;
        // It says when it ends, but every use puts that off. The site refuses it once it is over.
        self.save(TokenResponse { access_token: secret, refresh_token: None, expires_in: Some(YEAR_SECONDS), expires_at: None, scope: None }, None)?;
        Ok(still)
    }

    /// With what someone typed. The password is gone after this.
    pub async fn login_with<'a>(&self, name: &str, secret: &str, quiet: &'a async_lock::Mutex<()>) -> Result<async_lock::MutexGuard<'a, ()>> {
        let forever = |access_token: String| TokenResponse { access_token, refresh_token: None, expires_in: Some(YEAR_SECONDS), expires_at: None, scope: None };
        let granted = match self.auth {
            Auth::Token(_) => {
                let token = secret.trim();
                if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
                    return Err(CoreError::plugin(t::sign_in::THIS_ISNT_A_TOKEN.get()));
                }
                forever(token.to_owned())
            }
            Auth::Password(_) => {
                let url = &self.oauth.token_url;
                let response = match self.oauth.password_format {
                    PasswordFormat::Form => self.request(url, &[("grant_type", "password"), ("username", name), ("password", secret)]).await?,
                    PasswordFormat::Json => {
                        let body = serde_json::json!({ "username": name, "password": secret }).to_string();
                        self.send(url, "PUT", "application/json", body).await?
                    }
                };
                // A bot check answers 403 too, with a page.
                let says_no = response.status == 403 && serde_json::from_slice::<serde_json::Value>(&response.body).is_ok();
                if matches!(response.status, 400 | 401) || says_no {
                    return Err(CoreError::plugin(t::sign_in::THE_NAME_OR_THE_PASSWORD_IS.get()));
                }
                let response = response.check(url)?;
                match &self.oauth.token_at {
                    None => parse(&response)?,
                    Some(path) => {
                        let answer: serde_json::Value = serde_json::from_slice(&response.body).unwrap_or_default();
                        let token = path.split('.').fold(&answer, |at, key| &at[key]).as_str();
                        forever(token.ok_or_else(|| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))?.to_owned())
                    }
                }
            }
            _ => return failed("this tracker has a page for it"),
        };
        let still = quiet.lock().await;
        let _turn = self.turn.lock().await;
        self.save(granted, None)?;
        Ok(still)
    }

    async fn ask(&self, url: Url) -> Result<String> {
        let scheme = self.oauth.redirect_uri.split(':').next().unwrap_or_default().to_owned();
        self.platform.authorize(url.into(), scheme).await
    }

    /// What the site sent back, after `?` or `#`.
    fn answer(&self, callback: &str) -> Result<HashMap<String, String>> {
        if callback.split(['?', '#']).next() != Some(&self.oauth.redirect_uri) {
            return failed("the answer came to the wrong address");
        }
        let url = Url::parse(callback).map_err(|_| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))?;
        let fragment = form_urlencoded::parse(url.fragment().filter(|_| self.is_implicit).unwrap_or_default().as_bytes());
        Ok(url.query_pairs().chain(fragment).map(|(k, v)| (k.into_owned(), v.into_owned())).collect())
    }

    fn code(&self, callback: &str, state: &str) -> Result<String> {
        let answer = self.answer(callback)?;
        if answer.get("state").map(String::as_str) != Some(state) {
            return failed("the answer belongs to another attempt");
        }
        granted(&answer, "code")
    }

    /// Sites can let people untick permissions, and without all of them tracking breaks in confusing ways.
    fn missing(&self, granted: &TokenResponse) -> Vec<String> {
        // The answer may leave `scope` out when everything was granted.
        let has = granted.scope.as_ref().map(|s| s.split_whitespace().collect::<Vec<_>>());
        let lacks = |id: &str| {
            has.as_ref().is_some_and(|has| !has.contains(&id)) || (id == OFFLINE && granted.refresh_token.is_none())
        };
        self.oauth.scopes.iter().filter(|s| lacks(&s.id)).map(|s| s.name.clone()).collect()
    }

    /// A usable access token. `rejected` is one the server just refused.
    pub async fn token(self: &Arc<Self>, rejected: Option<&str>) -> Result<String> {
        let turn = self.turn.lock_arc().await;
        let tokens = self.load().ok_or(CoreError::LoginRequired)?;
        if tokens.expires_at - MARGIN_SECONDS > now() && rejected != Some(&tokens.access) {
            return Ok(tokens.access);
        }
        let Some(refresh) = tokens.refresh else {
            self.platform.log("the login ended: the site gave no way to renew it".into());
            self.forget()?;
            return Err(CoreError::LoginRequired);
        };
        // The old token is spent once the site has it. So this has to finish and save the new one, even when whoever
        // asked is gone by then.
        let (done, renewed) = oneshot::channel();
        let me = self.clone();
        std::thread::Builder::new().name("login".into()).spawn(move || {
            let result = futures_executor::block_on(me.renew(refresh));
            drop(turn);
            let _ = done.send(result);
        })?;
        renewed.await.map_err(CoreError::internal)?
    }

    async fn renew(&self, refresh: String) -> Result<String> {
        let fields = [("grant_type", "refresh_token"), ("refresh_token", refresh.as_str())];
        let response = self.request(&self.oauth.token_url, &fields).await.inspect_err(|e| {
            self.platform.log(format!("no answer when renewing the login, which may end it: {e}"));
        })?;
        if let Some(code) = refusal(&response) {
            self.platform.log(format!("the site refused to renew the login: {} {code}", response.status));
        }
        match response.check(&self.oauth.token_url) {
            Ok(r) => {
                let access = self.save(parse(&r)?, Some(refresh))?;
                self.platform.log("renewed the login".into());
                Ok(access)
            }
            Err(CoreError::Http { status: 400 | 401 }) => {
                self.forget()?;
                Err(CoreError::LoginRequired)
            }
            // The site may have replaced the token without us hearing of it. Trying the old one again is harmless then:
            // its replacement is lost anyway.
            Err(e) => Err(e),
        }
    }

    pub async fn logout(&self) -> Result<()> {
        let _turn = self.turn.lock().await;
        self.discard().await
    }

    /// Being offline must not keep anyone signed in here.
    async fn discard(&self) -> Result<()> {
        let tokens = self.load();
        self.forget()?;
        if let (Some(url), Some(tokens)) = (&self.oauth.revoke_url, tokens) {
            let refresh = tokens.refresh.iter().map(|t| (t, "refresh_token"));
            for (token, kind) in refresh.chain([(&tokens.access, "access_token")]) {
                if let Err(e) = self.post(url, &[("token", token), ("token_type_hint", kind)]).await {
                    self.platform.log(format!("couldn't revoke the login: {e}"));
                }
            }
        }
        Ok(())
    }

    fn load(&self) -> Option<Tokens> {
        serde_json::from_str(&self.platform.secret(self.key.clone())?).ok()
    }
    fn forget(&self) -> Result<()> {
        self.platform.set_secret(self.key.clone(), None)
    }
    fn save(&self, r: TokenResponse, previous_refresh: Option<String>) -> Result<String> {
        let tokens = Tokens {
            access: r.access_token,
            refresh: r.refresh_token.or(previous_refresh),
            expires_at: r.expires_in.map(|s| now() + s).or(r.expires_at).unwrap_or(now() + 600),
        };
        let text = serde_json::to_string(&tokens).map_err(CoreError::internal)?;
        self.platform.set_secret(self.key.clone(), Some(text))?;
        Ok(tokens.access)
    }

    async fn post(&self, url: &str, fields: &[(&str, &str)]) -> Result<HttpResponse> {
        self.request(url, fields).await?.check(url)
    }

    async fn request(&self, url: &str, fields: &[(&str, &str)]) -> Result<HttpResponse> {
        let body = Serializer::new(String::new())
            .extend_pairs(fields)
            .extend_pairs((!self.oauth.client_id.is_empty()).then_some(("client_id", &self.oauth.client_id)))
            .extend_pairs(&self.oauth.extra_params)
            .finish();
        self.send(url, "POST", "application/x-www-form-urlencoded", body).await
    }
    async fn send(&self, url: &str, method: &str, kind: &str, body: String) -> Result<HttpResponse> {
        let headers = [("content-type", kind), ("accept", "application/json")];
        self.platform
            .http(HttpRequest {
                url: url.to_owned(),
                method: method.into(),
                headers: headers.map(|(k, v)| (k.to_owned(), v.to_owned())).into(),
                body: Some(body.into_bytes()),
                allowed_hosts: vec![],
                cookies: false,
                // While this waits, so does everything that needs the login.
                timeout_seconds: 30,
            })
            .await
    }
}

fn failed<T>(why: &str) -> Result<T> {
    Err(CoreError::internal(format!("Signing in failed: {why}")))
}

/// What was asked for, or why the site didn't give it.
fn granted(answer: &HashMap<String, String>, name: &str) -> Result<String> {
    match (answer.get(name), answer.get("error").map(String::as_str)) {
        (Some(value), None) => Ok(value.clone()),
        (_, Some("access_denied")) => Err(CoreError::Cancelled),
        (_, error) => failed(answer.get("error_description").map_or(error.unwrap_or("nothing was granted"), String::as_str)),
    }
}

fn parse(response: &HttpResponse) -> Result<TokenResponse> {
    // The error could quote the body, which holds tokens.
    serde_json::from_slice(&response.body).map_err(|_| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))
}

/// Why a request was refused, as far as that can be written down: servers may quote a token in their explanation.
fn refusal(response: &HttpResponse) -> Option<String> {
    if !matches!(response.status, 400 | 401 | 403) {
        return None;
    }
    let body: Option<serde_json::Value> = serde_json::from_slice(&response.body).ok();
    let code = body.as_ref().and_then(|b| b["error"].as_str()).unwrap_or_default();
    let is_code = !code.is_empty() && code.len() <= 40 && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    let detail = body.as_ref().and_then(|b| b["error_description"].as_str()).unwrap_or_default();
    let is_harmless = !detail.is_empty() && detail.len() <= 120 && detail.split_whitespace().all(|word| word.len() <= 20);
    let code = if is_code { code } else { "without a reason" };
    Some(if is_harmless { format!("{code} ({detail})") } else { code.to_owned() })
}

pub(crate) fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(CoreError::internal)?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::starts_with;

    #[test]
    fn a_star_stands_for_one_part_of_the_path() {
        let entry = "https://api.example/manga/*/status";
        assert!(starts_with("https://api.example/manga/12/status", entry));
        assert!(!starts_with("https://api.example/manga/12", entry));
        assert!(!starts_with("https://api.example/manga//status", entry));
        assert!(!starts_with("https://api.example/manga/12/more/status", entry));
        assert!(starts_with("https://api.example/manga/12?mine=1", "https://api.example/manga/*?mine"));
        assert!(!starts_with("https://api.example/manga/12?all=1", "https://api.example/manga/*?mine"));
        assert!(!starts_with("https://evil.example/manga/12/status", entry));
    }
}
