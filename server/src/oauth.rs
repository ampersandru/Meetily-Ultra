//! Single trusted OAuth provider. Identity comes only from authenticated UserInfo.
//! No ID token, email, display name or provider role is trusted for account linking.
use super::*;
use axum::{extract::Query, response::Redirect};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::Url;
use std::collections::HashMap;

fn endpoint<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Url, D::Error> {
    Url::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}
#[derive(Deserialize)]
struct Config {
    #[serde(deserialize_with = "endpoint")]
    authorize: Url,
    #[serde(deserialize_with = "endpoint")]
    token: Url,
    #[serde(deserialize_with = "endpoint")]
    userinfo: Url,
    client_id: String,
    client_secret: String,
    subjects: HashMap<String, String>,
}
struct Flow {
    verifier: String,
    binding: String,
    desktop: Option<(u16, String)>,
}
struct Ticket {
    id: String,
    challenge: String,
}
#[derive(Default)]
struct Pending<T>(Mutex<HashMap<String, (Instant, T)>>);
impl<T> Pending<T> {
    fn put(&self, key: String, value: T, seconds: u64) -> Result<(), ApiError> {
        let mut entries = self.0.lock().map_err(internal)?;
        entries.retain(|_, (expires, _)| *expires > Instant::now());
        if entries.len() >= 256 {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "oauth_busy"));
        }
        entries.insert(key, (Instant::now() + Duration::from_secs(seconds), value));
        Ok(())
    }
    fn take(&self, key: &str) -> Result<T, ApiError> {
        self.0
            .lock()
            .map_err(internal)?
            .remove(key)
            .filter(|(expires, _)| *expires > Instant::now())
            .map(|(_, v)| v)
            .ok_or_else(unauthorized)
    }
}
pub(super) struct Broker {
    revision: String,
    file: bool,
    config: Option<(Config, String, reqwest::Client)>,
    flows: Pending<Flow>,
    tickets: Pending<Ticket>,
}
fn invalid() -> ApiError {
    ApiError(
        StatusCode::BAD_GATEWAY,
        "oauth_configuration_or_provider_error",
    )
}
impl Broker {
    pub async fn load(db: &SqlitePool) -> Result<Self, ApiError> {
        sqlx::query("CREATE TABLE IF NOT EXISTS oauth_settings (id INTEGER PRIMARY KEY CHECK(id=1), revision TEXT NOT NULL, payload TEXT NOT NULL)").execute(db).await.map_err(internal)?;
        if let Some((revision, payload)) = sqlx::query_as::<_, (String, String)>(
            "SELECT revision,payload FROM oauth_settings WHERE id=1",
        )
        .fetch_optional(db)
        .await
        .map_err(internal)?
        {
            return Self::build(
                serde_json::from_str(&payload).map_err(|_| invalid())?,
                revision,
                false,
            );
        }
        let path = std::env::var_os("MEETILY_OAUTH_CONFIG");
        let mut data = if let Some(path) = &path {
            serde_json::from_slice::<serde_json::Value>(
                &tokio::fs::read(path).await.map_err(|_| invalid())?,
            )
            .map_err(|_| invalid())?
        } else {
            serde_json::Value::Null
        };
        if path.is_some() {
            if !data.is_object() {
                return Err(invalid());
            }
            data["origin"] =
                serde_json::json!(std::env::var("MEETILY_PUBLIC_ORIGIN").map_err(|_| invalid())?);
        }
        Self::build(data, random(), path.is_some())
    }
    fn build(data: serde_json::Value, revision: String, file: bool) -> Result<Self, ApiError> {
        let config = if data.is_null() {
            None
        } else {
            let bad = || ApiError(StatusCode::BAD_REQUEST, "invalid_oauth_settings");
            let origin = data["origin"].as_str().ok_or_else(bad)?.to_owned();
            let c: Config = serde_json::from_value(data).map_err(|_| bad())?;
            let url = Url::parse(&origin).map_err(|_| bad())?;
            if url.origin().ascii_serialization() != origin
                || c.subjects.is_empty()
                || c.subjects.keys().any(|s| s.trim().is_empty())
                || c.client_id.trim().is_empty()
                || c.client_secret.trim().is_empty()
                || [&url, &c.authorize, &c.token, &c.userinfo].iter().any(|u| {
                    u.scheme() != "https"
                        || u.host_str().is_none()
                        || !u.username().is_empty()
                        || u.password().is_some()
                        || u.fragment().is_some()
                        || u.query().is_some()
                })
            {
                return Err(bad());
            }
            let http = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(12))
                .build()
                .map_err(|_| invalid())?;
            Some((c, format!("{origin}/api/v1/oauth/callback"), http))
        };
        Ok(Self {
            revision,
            file,
            config,
            flows: Pending(Mutex::default()),
            tickets: Pending(Mutex::default()),
        })
    }
    fn public(&self) -> serde_json::Value {
        use serde_json::json;
        let mut out =
            json!({"enabled":self.config.is_some(),"revision":self.revision,"file":self.file});
        if let Some((c, callback, _)) = &self.config {
            out["provider"] = json!({"origin":callback.trim_end_matches("/api/v1/oauth/callback"),"authorize":c.authorize.as_str(),"token":c.token.as_str(),"userinfo":c.userinfo.as_str(),"client_id":c.client_id,"subjects":c.subjects});
        }
        out
    }
}
pub(super) async fn settings(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    app.admin(&headers).await?;
    let current = app.oauth.read().await;
    Ok(Json(current.public()))
}
pub(super) async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut input): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, ApiError> {
    app.admin(&headers).await?;
    let mut current = app.oauth.write().await;
    if input["revision"] != current.revision {
        return Err(ApiError(StatusCode::CONFLICT, "oauth_settings_changed"));
    }
    let data = match input["enabled"].as_bool() {
        Some(false) => serde_json::Value::Null,
        Some(true) => {
            let mut data = input["provider"].take();
            if !data.is_object() {
                return Err(ApiError(StatusCode::BAD_REQUEST, "missing_provider"));
            }
            if data["client_secret"].as_str().unwrap_or("").is_empty() {
                // Never forward a saved secret to a changed provider or copy a mounted secret into SQLite.
                let old = current.public();
                if current.file
                    || current.config.is_none()
                    || ["client_id", "authorize", "token", "userinfo"]
                        .iter()
                        .any(|&k| old["provider"][k] != data[k])
                {
                    return Err(ApiError(StatusCode::BAD_REQUEST, "enter_client_secret"));
                }
                if let Some((c, _, _)) = &current.config {
                    data["client_secret"] = serde_json::json!(c.client_secret);
                }
            }
            data
        }
        _ => return Err(ApiError(StatusCode::BAD_REQUEST, "missing_enabled")),
    };
    let next = Broker::build(data.clone(), random(), false)?;
    if let Some((c, _, _)) = &next.config {
        for id in c.subjects.values() {
            account(&app, id)
                .await
                .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "unknown_or_disabled_account"))?;
        }
    }
    sqlx::query("INSERT OR REPLACE INTO oauth_settings(id,revision,payload) VALUES(1,?,?)")
        .bind(&next.revision)
        .bind(data.to_string())
        .execute(&app.db)
        .await
        .map_err(internal)?;
    // Replacing the broker also invalidates pending codes from the old provider.
    *current = next;
    Ok(Json(current.public()))
}
fn random() -> String {
    let mut b = [0; 32];
    OsRng.fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}
pub(super) async fn status(State(app): State<App>) -> Json<bool> {
    Json(app.oauth.read().await.config.is_some())
}
#[derive(Deserialize)]
pub(super) struct Start {
    port: Option<u16>,
    challenge: Option<String>,
}
fn redirect(target: &str) -> Response {
    let mut r = Redirect::to(target).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    r.headers_mut()
        .insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    r
}
pub(super) async fn start(
    State(app): State<App>,
    Query(q): Query<Start>,
) -> Result<Response, ApiError> {
    let broker = app.oauth.read().await;
    let (c, callback, _) = broker.config.as_ref().ok_or_else(invalid)?;
    let desktop = match (q.port, q.challenge) {
        (None, None) => None,
        (Some(port), Some(ch))
            if port >= 1024 && ch.len() == 64 && ch.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            Some((port, ch))
        }
        _ => return Err(unauthorized()),
    };
    let state = random();
    let binding = random();
    let verifier = random();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = c.authorize.clone();
    url.query_pairs_mut().extend_pairs([
        ("client_id", c.client_id.as_str()),
        ("response_type", "code"),
        ("scope", "openid profile"),
        ("redirect_uri", callback),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ]);
    let mut response = redirect(url.as_str());
    response.headers_mut().insert(
        header::SET_COOKIE,
        format!(
            "__Host-meetily_flow={binding}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=300"
        )
        .parse()
        .map_err(internal)?,
    );
    broker.flows.put(
        state,
        Flow {
            verifier,
            binding,
            desktop,
        },
        300,
    )?;
    Ok(response)
}
#[derive(Deserialize)]
pub(super) struct Callback {
    state: String,
    code: String,
}
#[derive(Deserialize)]
struct Token {
    access_token: String,
}
#[derive(Deserialize)]
struct Identity {
    sub: String,
}
async fn provider<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T, ApiError> {
    let mut response = request.send().await.map_err(|_| invalid())?;
    if !response.status().is_success() {
        return Err(invalid());
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| invalid())? {
        if data.len() + chunk.len() > 131072 {
            return Err(invalid());
        }
        data.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&data).map_err(|_| invalid())
}
async fn account(app: &App, id: &str) -> Result<User, ApiError> {
    sqlx::query("SELECT id, username, role, disabled FROM users WHERE id=? AND disabled=0")
        .bind(id)
        .fetch_optional(&app.db)
        .await
        .map_err(internal)?
        .as_ref()
        .map(user)
        .ok_or_else(unauthorized)
}
pub(super) async fn callback(
    State(app): State<App>,
    headers: HeaderMap,
    Query(q): Query<Callback>,
) -> Result<Response, ApiError> {
    let broker = app.oauth.read().await;
    let (c, callback, http) = broker.config.as_ref().ok_or_else(invalid)?;
    let flow = broker.flows.take(&q.state)?;
    let cookie = format!("__Host-meetily_flow={}", flow.binding);
    if !headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .any(|v| v.trim() == cookie)
    {
        return Err(unauthorized());
    }
    let token: Token = provider(
        http.post(c.token.clone())
            .basic_auth(&c.client_id, Some(&c.client_secret))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", &q.code),
                ("redirect_uri", callback),
                ("code_verifier", &flow.verifier),
            ]),
    )
    .await?;
    let identity: Identity =
        provider(http.get(c.userinfo.clone()).bearer_auth(token.access_token)).await?;
    let id = c
        .subjects
        .get(&identity.sub)
        .filter(|_| !identity.sub.is_empty())
        .ok_or_else(unauthorized)?;
    let user = account(&app, id).await?;
    if let Some((port, challenge)) = flow.desktop {
        let ticket = random();
        broker.tickets.put(
            ticket.clone(),
            Ticket {
                id: user.id,
                challenge: challenge.clone(),
            },
            60,
        )?;
        return Ok(redirect(&format!(
            "http://127.0.0.1:{port}/meetily/{challenge}/{ticket}"
        )));
    }
    let session = browser_session(headers, issue_session(&app, user, false).await?)?;
    let mut response = redirect("/server");
    response.headers_mut().insert(
        header::SET_COOKIE,
        session.headers()[header::SET_COOKIE].clone(),
    );
    Ok(response)
}
#[derive(Deserialize)]
pub(super) struct Exchange {
    ticket: String,
    verifier: String,
    remember: bool,
}
pub(super) async fn exchange(
    State(app): State<App>,
    Json(q): Json<Exchange>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let broker = app.oauth.read().await;
    let t = broker.tickets.take(&q.ticket)?;
    if hex::encode(Sha256::digest(q.verifier.as_bytes())) != t.challenge {
        return Err(unauthorized());
    }
    issue_session(&app, account(&app, &t.id).await?, q.remember).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_codes_expire_and_are_single_use() {
        let p = Pending::<String>::default();
        p.put("a".into(), "valid".into(), 60).unwrap();
        assert_eq!(p.take("a").unwrap(), "valid");
        assert!(p.take("a").is_err());
        p.put("b".into(), "expired".into(), 0).unwrap();
        assert!(p.take("b").is_err());
    }

    #[tokio::test]
    async fn simulated_provider_binds_browser_and_desktop_sessions() {
        let tmp = tempfile::tempdir().unwrap();
        let app = App::open(&tmp.path().join("test.db")).await.unwrap();
        sqlx::query("INSERT INTO users(id, username, role, password_hash) VALUES ('id1','alice','member','invalid')").execute(&app.db).await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let provider = Router::new()
            .route(
                "/token",
                post(
                    |headers: HeaderMap,
                     axum::Form(params): axum::Form<HashMap<String, String>>| async move {
                        assert!(headers[header::AUTHORIZATION]
                            .to_str()
                            .unwrap()
                            .starts_with("Basic "));
                        assert_eq!(params["code_verifier"].len(), 43);
                        Json(serde_json::json!({"access_token":"fixture"}))
                    },
                ),
            )
            .route(
                "/info",
                get(|headers: HeaderMap| async move {
                    assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture");
                    Json(serde_json::json!({"sub":"subject","role":"admin"}))
                }),
            );
        let task = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
        app.oauth.write().await.config = Some((
            Config {
                authorize: "https://id.example/auth".parse().unwrap(),
                token: format!("{base}/token").parse().unwrap(),
                userinfo: format!("{base}/info").parse().unwrap(),
                client_id: "client".into(),
                client_secret: "secret".into(),
                subjects: HashMap::from([("subject".into(), "id1".into())]),
            },
            "https://meet.example/api/v1/oauth/callback".into(),
            reqwest::Client::builder().no_proxy().build().unwrap(),
        ));
        for mode in 0..4 {
            let verifier = random();
            let response = start(
                State(app.clone()),
                Query(Start {
                    port: (mode >= 2).then_some(40000),
                    challenge: (mode >= 2)
                        .then(|| hex::encode(Sha256::digest(verifier.as_bytes()))),
                }),
            )
            .await
            .unwrap();
            let url: Url = response.headers()[header::LOCATION]
                .to_str()
                .unwrap()
                .parse()
                .unwrap();
            let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
            assert_eq!(params["code_challenge_method"], "S256");
            let q = || {
                Query(Callback {
                    state: params["state"].clone(),
                    code: "ok".into(),
                })
            };
            let mut h = HeaderMap::new();
            if mode != 0 {
                h.insert(
                    header::COOKIE,
                    response.headers()[header::SET_COOKIE].clone(),
                );
            }
            let result = callback(State(app.clone()), h.clone(), q()).await;
            assert!(callback(State(app.clone()), h, q()).await.is_err());
            if mode == 0 {
                assert!(result.is_err());
                continue;
            }
            let response = result.unwrap();
            let location = response.headers()[header::LOCATION].to_str().unwrap();
            if mode == 1 {
                assert_eq!(location, "/server");
                assert!(response.headers()[header::SET_COOKIE]
                    .to_str()
                    .unwrap()
                    .contains("HttpOnly"));
                continue;
            }
            assert!(location.starts_with("http://127.0.0.1:40000/meetily/"));
            let input = || {
                Json(Exchange {
                    ticket: location.rsplit('/').next().unwrap().into(),
                    verifier: if mode == 2 {
                        random()
                    } else {
                        verifier.clone()
                    },
                    remember: false,
                })
            };
            let result = exchange(State(app.clone()), input()).await;
            if mode == 2 {
                assert!(result.is_err())
            } else {
                assert_eq!(result.unwrap().0["user"]["role"], "member")
            }
            assert!(exchange(State(app.clone()), input()).await.is_err());
        }
        task.abort();
    }
}

#[tokio::test]
async fn only_admin_can_manage_provider_and_rotate_secret() {
    use serde_json::json;
    let tmp = tempfile::tempdir().unwrap();
    let app = App::open(&tmp.path().join("settings.db")).await.unwrap();
    let mut accounts = Vec::new();
    for role in ["admin", "member"] {
        sqlx::query("INSERT INTO users(id,username,password_hash,role) VALUES(?,?,'invalid',?)")
            .bind(role)
            .bind(role)
            .bind(role)
            .execute(&app.db)
            .await
            .unwrap();
        let u = account(&app, role).await.unwrap();
        let session = issue_session(&app, u, false).await.unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {}", session.0["token"].as_str().unwrap())
                .parse()
                .unwrap(),
        );
        accounts.push(headers);
    }
    let admin = accounts[0].clone();
    let member = accounts[1].clone();
    let initial = settings(State(app.clone()), admin.clone()).await.unwrap().0;
    let mut input = json!({"revision":initial["revision"],"enabled":true,"provider":{
        "origin":"https://meet.example","client_id":"meetily","client_secret":"private-test-value",
        "authorize":"https://id.example/auth","token":"https://id.example/token","userinfo":"https://id.example/info",
        "subjects":{"alice":"member"}
    }});
    assert_eq!(
        settings(State(app.clone()), member.clone())
            .await
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        save(State(app.clone()), member, Json(input.clone()))
            .await
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    let saved = save(State(app.clone()), admin.clone(), Json(input.clone()))
        .await
        .unwrap()
        .0;
    assert!(!saved.to_string().contains("private-test-value"));
    assert_eq!(
        save(State(app.clone()), admin.clone(), Json(input.clone()))
            .await
            .unwrap_err()
            .0,
        StatusCode::CONFLICT
    );
    input["revision"] = saved["revision"].clone();
    input["provider"]["client_secret"] = json!("");
    input["provider"]["token"] = json!("https://other.example/token");
    assert!(save(State(app.clone()), admin.clone(), Json(input.clone()))
        .await
        .is_err());
    input["provider"]["token"] = json!("https://id.example/token");
    input["provider"]["subjects"] = json!({"bob":"member"});
    let updated = save(State(app.clone()), admin.clone(), Json(input))
        .await
        .unwrap()
        .0;
    let reloaded = Broker::load(&app.db).await.unwrap();
    assert_eq!(reloaded.public(), updated);
    assert_eq!(
        reloaded.config.unwrap().0.client_secret,
        "private-test-value"
    );
    let disabled = save(
        State(app.clone()),
        admin,
        Json(json!({"enabled":false,"revision":updated["revision"]})),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(disabled["enabled"], false);
    assert!(Broker::load(&app.db).await.unwrap().config.is_none());
}
