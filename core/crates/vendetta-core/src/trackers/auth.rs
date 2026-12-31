//! Signing in to a tracker. Tokens are kept in the platform's secure storage and are never passed to a plugin's JavaScript.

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
use crate::log::LogArea;
use crate::net::{HttpRequest, HttpResponse, Platform};
use crate::store::now;
use crate::t;
use crate::trackers::manifest::{Auth, ChallengeMethod, OAuth, PasswordFormat};

/// Tokens are refreshed this long before they expire.
const REFRESH_MARGIN_SECONDS: i64 = 60;
/// For tokens that can't be refreshed and don't say when they expire. The site refuses them once they have expired.
const YEAR_SECONDS: i64 = 365 * 24 * 3600;
/// The standard scope for getting a refresh token.
const OFFLINE_SCOPE: &str = "offline_access";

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
    /// Every refresh token works only once, so only one caller may refresh at a time.
    refresh_lock: RefreshLock,
}

/// Shared by all sessions of a tracker, because an update can replace the plugin while the old session is still refreshing.
pub type RefreshLock = Arc<async_lock::Mutex<()>>;

/// Like `str::starts_with`, but `*` in `prefix` matches one part of the path, such as an id.
fn matches_prefix(url: &str, prefix: &str) -> bool {
    let Some((start, end)) = prefix.split_once('*') else { return url.starts_with(prefix) };
    url.strip_prefix(start).is_some_and(|remainder| {
        let part_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
        part_end > 0 && matches_prefix(&remainder[part_end..], end)
    })
}

impl Session {
    pub fn new(platform: Arc<dyn Platform>, tracker: &str, auth: Auth, refresh_lock: RefreshLock) -> Self {
        let is_implicit = matches!(auth, Auth::Implicit(_));
        Self { platform, oauth: auth.oauth().clone(), auth, is_implicit, key: format!("login:{tracker}"), refresh_lock }
    }

    /// Whether requests to `url` are sent with the login.
    pub fn sends_login_to(&self, url: &str) -> bool {
        self.oauth.attach_to.iter().any(|prefix| matches_prefix(url, prefix))
    }

    /// The name and value of the header for `token`.
    pub fn header(&self, token: &str) -> (String, String) {
        match &self.oauth.token_header {
            Some(name) => (name.clone(), token.to_owned()),
            None => ("Authorization".into(), format!("Bearer {token}")),
        }
    }

    /// Locks `edit_lock` when the user has finished signing in and returns the guard: edits of the previous account must not be sent with the
    /// new login. `before_saving` is called before the new login takes the place of the previous one, which stays if that fails.
    pub async fn login<'a>(&self, edit_lock: &'a async_lock::Mutex<()>, before_saving: &(dyn Fn() -> Result<()> + Sync)) -> Result<async_lock::MutexGuard<'a, ()>> {
        match self.auth {
            Auth::Implicit(_) => return self.login_implicitly(edit_lock, before_saving).await,
            Auth::Reference(_) => return self.login_by_reference(edit_lock, before_saving).await,
            Auth::Password(_) | Auth::Token(_) => return login_error("this tracker asks for it in the app"),
            Auth::OAuth(_) => {}
        }
        let verifier = random_token()?;
        let state = random_token()?;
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

        let code = self.authorization_code(&self.open_login_page(url).await?, &state)?;
        let response = self
            .post(&self.oauth.token_url, &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &self.oauth.redirect_uri),
                ("code_verifier", &verifier),
            ])
            .await?;
        let tokens: TokenResponse = parse_tokens(&response)?;
        let missing_scopes = self.missing_scopes(&tokens);
        let edit_guard = edit_lock.lock().await;
        let _refresh_guard = self.refresh_lock.lock().await;
        before_saving()?;
        self.save_tokens(tokens, None)?;
        if !missing_scopes.is_empty() {
            self.remove_login().await?;
            return Err(CoreError::MissingPermission { names: missing_scopes });
        }
        Ok(edit_guard)
    }

    async fn login_implicitly<'a>(&self, edit_lock: &'a async_lock::Mutex<()>, before_saving: &(dyn Fn() -> Result<()> + Sync)) -> Result<async_lock::MutexGuard<'a, ()>> {
        let state = random_token()?;
        let mut url = Url::parse(&self.oauth.authorize_url).map_err(CoreError::plugin)?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.oauth.client_id)
            .append_pair("response_type", "token")
            .append_pair("state", &state)
            .extend_pairs(&self.oauth.extra_params);
        let parameters = self.callback_parameters(&self.open_login_page(url).await?)?;
        // Some sites don't send `state` back.
        if parameters.get("state").is_some_and(|s| *s != state) {
            return login_error("the answer belongs to another attempt");
        }
        let access_token = granted_value(&parameters, "access_token")?;
        let expires_in = parameters.get("expires_in").and_then(|s| s.parse().ok()).unwrap_or(YEAR_SECONDS);
        let edit_guard = edit_lock.lock().await;
        let _refresh_guard = self.refresh_lock.lock().await;
        before_saving()?;
        self.save_tokens(TokenResponse { access_token, refresh_token: None, expires_in: Some(expires_in), expires_at: None, scope: None }, None)?;
        Ok(edit_guard)
    }

    async fn login_by_reference<'a>(&self, edit_lock: &'a async_lock::Mutex<()>, before_saving: &(dyn Fn() -> Result<()> + Sync)) -> Result<async_lock::MutexGuard<'a, ()>> {
        #[derive(Deserialize)]
        struct Granted {
            secret: String,
        }
        let scopes = self.oauth.scopes.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(",");
        let mut url = Url::parse(&self.oauth.authorize_url).map_err(CoreError::plugin)?;
        url.query_pairs_mut().append_pair("reference", &self.oauth.client_id).append_pair("scope", &scopes);
        let reference = granted_value(&self.callback_parameters(&self.open_login_page(url).await?)?, "reference")?;
        let body = serde_json::json!({ "request_reference": reference, "client_secret": self.oauth.client_secret }).to_string();
        let url = &self.oauth.token_url;
        let response = self.send(url, "POST", "application/json", body).await?.check(url)?;
        let Granted { secret } = serde_json::from_slice(&response.body)
            .map_err(|_| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))?;
        let edit_guard = edit_lock.lock().await;
        let _refresh_guard = self.refresh_lock.lock().await;
        before_saving()?;
        // The site sends an expiry date, but moves it with every use. It refuses the token once it has expired.
        self.save_tokens(TokenResponse { access_token: secret, refresh_token: None, expires_in: Some(YEAR_SECONDS), expires_at: None, scope: None }, None)?;
        Ok(edit_guard)
    }

    /// Signs in with what the user typed. The password isn't stored.
    pub async fn login_with<'a>(&self, username: &str, password: &str, edit_lock: &'a async_lock::Mutex<()>, before_saving: &(dyn Fn() -> Result<()> + Sync)) -> Result<async_lock::MutexGuard<'a, ()>> {
        let long_lived = |access_token: String| TokenResponse { access_token, refresh_token: None, expires_in: Some(YEAR_SECONDS), expires_at: None, scope: None };
        let tokens = match self.auth {
            Auth::Token(_) => {
                let token = password.trim();
                if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
                    return Err(CoreError::plugin(t::sign_in::THIS_ISNT_A_TOKEN.get()));
                }
                long_lived(token.to_owned())
            }
            Auth::Password(_) => {
                let url = &self.oauth.token_url;
                let response = match self.oauth.password_format {
                    PasswordFormat::Form => self.request(url, &[("grant_type", "password"), ("username", username), ("password", password)]).await?,
                    PasswordFormat::Json => {
                        let body = serde_json::json!({ "username": username, "password": password }).to_string();
                        self.send(url, "PUT", "application/json", body).await?
                    }
                };
                // A bot check also answers 403, but with an HTML page.
                let is_wrong_password = response.status == 403 && serde_json::from_slice::<serde_json::Value>(&response.body).is_ok();
                if matches!(response.status, 400 | 401) || is_wrong_password {
                    return Err(CoreError::plugin(t::sign_in::THE_NAME_OR_THE_PASSWORD_IS.get()));
                }
                let response = response.check(url)?;
                match &self.oauth.token_at {
                    None => parse_tokens(&response)?,
                    Some(path) => {
                        let response_body: serde_json::Value = serde_json::from_slice(&response.body).unwrap_or_default();
                        let token = path.split('.').fold(&response_body, |value, key| &value[key]).as_str();
                        long_lived(token.ok_or_else(|| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))?.to_owned())
                    }
                }
            }
            _ => return login_error("this tracker has a page for it"),
        };
        let edit_guard = edit_lock.lock().await;
        let _refresh_guard = self.refresh_lock.lock().await;
        before_saving()?;
        self.save_tokens(tokens, None)?;
        Ok(edit_guard)
    }

    async fn open_login_page(&self, url: Url) -> Result<String> {
        let scheme = self.oauth.redirect_uri.split(':').next().unwrap_or_default().to_owned();
        self.platform.authorize(url.into(), scheme).await
    }

    /// The parameters of the callback address, after `?` or `#`.
    fn callback_parameters(&self, callback: &str) -> Result<HashMap<String, String>> {
        if callback.split(['?', '#']).next() != Some(&self.oauth.redirect_uri) {
            return login_error("the answer came to the wrong address");
        }
        let url = Url::parse(callback).map_err(|_| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))?;
        let fragment = form_urlencoded::parse(url.fragment().filter(|_| self.is_implicit).unwrap_or_default().as_bytes());
        Ok(url.query_pairs().chain(fragment).map(|(k, v)| (k.into_owned(), v.into_owned())).collect())
    }

    fn authorization_code(&self, callback: &str, state: &str) -> Result<String> {
        let parameters = self.callback_parameters(callback)?;
        if parameters.get("state").map(String::as_str) != Some(state) {
            return login_error("the answer belongs to another attempt");
        }
        granted_value(&parameters, "code")
    }

    /// The names of the scopes that the site didn't grant. Some sites let the user untick them, and tracking fails in confusing ways without
    /// all of them.
    fn missing_scopes(&self, granted: &TokenResponse) -> Vec<String> {
        // Sites may leave `scope` out when they granted everything.
        let granted_scopes = granted.scope.as_ref().map(|s| s.split_whitespace().collect::<Vec<_>>());
        let is_missing = |id: &str| {
            granted_scopes.as_ref().is_some_and(|granted_scopes| !granted_scopes.contains(&id)) || (id == OFFLINE_SCOPE && granted.refresh_token.is_none())
        };
        self.oauth.scopes.iter().filter(|s| is_missing(&s.id)).map(|s| s.name.clone()).collect()
    }

    /// A valid access token. `rejected` is a token that the server just refused.
    pub async fn token(self: &Arc<Self>, rejected: Option<&str>) -> Result<String> {
        let refresh_lock = self.refresh_lock.lock_arc().await;
        let tokens = self.load_tokens().ok_or(CoreError::LoginRequired)?;
        if tokens.expires_at - REFRESH_MARGIN_SECONDS > now() && rejected != Some(&tokens.access) {
            return Ok(tokens.access);
        }
        let Some(refresh_token) = tokens.refresh else {
            self.platform.log_problem(LogArea::Trackers, "The login ended: the site gave no way to renew it");
            self.delete_tokens()?;
            return Err(CoreError::LoginRequired);
        };
        // The refresh token is used up once the site receives it. So the refresh runs on its own thread, which saves the new token even when
        // the caller was cancelled.
        let (sender, receiver) = oneshot::channel();
        let session = self.clone();
        std::thread::Builder::new().name("login".into()).spawn(move || {
            let result = futures_executor::block_on(session.refresh(refresh_token));
            drop(refresh_lock);
            let _ = sender.send(result);
        })?;
        receiver.await.map_err(CoreError::internal)?
    }

    async fn refresh(&self, refresh_token: String) -> Result<String> {
        let fields = [("grant_type", "refresh_token"), ("refresh_token", refresh_token.as_str())];
        let response = self.request(&self.oauth.token_url, &fields).await.inspect_err(|e| {
            self.platform.log_problem(LogArea::Trackers, format!("No answer when renewing the login, which may end it: {}", e.log_text()));
        })?;
        if let Some(code) = refusal_reason(&response) {
            self.platform.log_problem(LogArea::Trackers, format!("The site refused to renew the login: status {}, {code}", response.status));
        }
        match response.check(&self.oauth.token_url) {
            Ok(r) => {
                let access = self.save_tokens(parse_tokens(&r)?, Some(refresh_token))?;
                self.platform.log_note(LogArea::Trackers, "Renewed a login");
                Ok(access)
            }
            Err(CoreError::Http { status: 400 | 401 }) => {
                self.delete_tokens()?;
                Err(CoreError::LoginRequired)
            }
            // The site may have replaced the token although its answer was lost. Trying the old one again does no harm then, because the new
            // one can't be recovered.
            Err(e) => Err(e),
        }
    }

    pub async fn logout(&self) -> Result<()> {
        let _refresh_guard = self.refresh_lock.lock().await;
        self.remove_login().await
    }

    /// Removes the login from this device, even when the site can't be reached to revoke it.
    async fn remove_login(&self) -> Result<()> {
        let tokens = self.load_tokens();
        self.delete_tokens()?;
        if let (Some(url), Some(tokens)) = (&self.oauth.revoke_url, tokens) {
            let refresh_token = tokens.refresh.iter().map(|t| (t, "refresh_token"));
            for (token, kind) in refresh_token.chain([(&tokens.access, "access_token")]) {
                if let Err(e) = self.post(url, &[("token", token), ("token_type_hint", kind)]).await {
                    self.platform.log_warning(LogArea::Trackers, format!("The site couldn't be told that the login ended: {}", e.log_text()));
                }
            }
        }
        Ok(())
    }

    fn load_tokens(&self) -> Option<Tokens> {
        serde_json::from_str(&self.platform.secret(self.key.clone())?).ok()
    }
    fn delete_tokens(&self) -> Result<()> {
        self.platform.set_secret(self.key.clone(), None)
    }
    fn save_tokens(&self, response: TokenResponse, previous_refresh: Option<String>) -> Result<String> {
        let tokens = Tokens {
            access: response.access_token,
            refresh: response.refresh_token.or(previous_refresh),
            expires_at: response.expires_in.map(|s| now() + s).or(response.expires_at).unwrap_or(now() + 600),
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
    async fn send(&self, url: &str, method: &str, content_type: &str, body: String) -> Result<HttpResponse> {
        let headers = [("content-type", content_type), ("accept", "application/json")];
        self.platform
            .http(HttpRequest {
                method: method.into(),
                headers: headers.map(|(k, v)| (k.to_owned(), v.to_owned())).into(),
                body: Some(body.into_bytes()),
                // Every request that needs the login waits for this one.
                timeout_seconds: 30,
                ..HttpRequest::get(url)
            })
            .await
    }
}

fn login_error<T>(reason: &str) -> Result<T> {
    Err(CoreError::internal(format!("Signing in failed: {reason}")))
}

/// The value of `name` in the callback, or the site's reason for not granting it.
fn granted_value(parameters: &HashMap<String, String>, name: &str) -> Result<String> {
    match (parameters.get(name), parameters.get("error").map(String::as_str)) {
        (Some(value), None) => Ok(value.clone()),
        (_, Some("access_denied")) => Err(CoreError::Cancelled),
        (_, error) => login_error(parameters.get("error_description").map_or(error.unwrap_or("nothing was granted"), String::as_str)),
    }
}

fn parse_tokens(response: &HttpResponse) -> Result<TokenResponse> {
    // The parser's error isn't passed on, because it could quote the body, which contains tokens.
    serde_json::from_slice(&response.body).map_err(|_| CoreError::internal(t::sign_in::SIGNING_IN_FAILED_UNEXPECTED_ANSWER.get()))
}

/// The reason for a refused request, if it is safe to log: servers may quote a token in the description.
fn refusal_reason(response: &HttpResponse) -> Option<String> {
    if !matches!(response.status, 400 | 401 | 403) {
        return None;
    }
    let body: Option<serde_json::Value> = serde_json::from_slice(&response.body).ok();
    let error_code = body.as_ref().and_then(|b| b["error"].as_str()).unwrap_or_default();
    let is_code = !error_code.is_empty() && error_code.len() <= 40 && error_code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    let description = body.as_ref().and_then(|b| b["error_description"].as_str()).unwrap_or_default();
    let is_safe = !description.is_empty() && description.len() <= 120 && description.split_whitespace().all(|word| word.len() <= 20);
    let error_code = if is_code { error_code } else { "without a reason" };
    Some(if is_safe { format!("{error_code} ({description})") } else { error_code.to_owned() })
}

pub(crate) fn random_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(CoreError::internal)?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::matches_prefix;

    #[test]
    fn a_star_matches_one_part_of_the_path() {
        let pattern = "https://api.example/manga/*/status";
        assert!(matches_prefix("https://api.example/manga/12/status", pattern));
        assert!(!matches_prefix("https://api.example/manga/12", pattern));
        assert!(!matches_prefix("https://api.example/manga//status", pattern));
        assert!(!matches_prefix("https://api.example/manga/12/more/status", pattern));
        assert!(matches_prefix("https://api.example/manga/12?mine=1", "https://api.example/manga/*?mine"));
        assert!(!matches_prefix("https://api.example/manga/12?all=1", "https://api.example/manga/*?mine"));
        assert!(!matches_prefix("https://evil.example/manga/12/status", pattern));
    }
}
