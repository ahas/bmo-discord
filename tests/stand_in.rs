//! A stand-in gateway on a loopback port, answering the seam routes a test gives it in the seam's own shapes,
//! and a provider whose service calls it — with, where a test needs one, a person road standing on folders of
//! its own in the temporary directory.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::{Json, Router};
use bmo_discord::config::{AccountSettings, Config, People};
use bmo_discord::provider::DiscordProvider;
use bmo_discord::seam::Gateway;
use serde_json::{Value, json};

pub const ROUTE_TOKEN: &str = "example-route-token";

/// The person's account a road's tests act for, and the messenger account they set for it.
pub const PERSON: i64 = 7;

/// Serves `routes` on a free loopback port for as long as the test's runtime lives, and answers the port.
pub async fn gateway(routes: Router) -> u16 {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a loopback port is free");
  let port = listener.local_addr().expect("the listener has an address").port();
  tokio::spawn(async move { axum::serve(listener, routes).await });
  port
}

/// A loopback port just let go, so a call on it is refused at once: a gateway that does not serve.
pub fn closed_port() -> u16 {
  std::net::TcpListener::bind("127.0.0.1:0")
    .and_then(|listener| listener.local_addr())
    .expect("a loopback port is free")
    .port()
}

/// A stand-in taking only the bearer `admitted` and refusing any other with `refusal`, a taken call answered what
/// `taken` says for its path; its address and the bearers it was sent.
pub async fn keyed(
  admitted: &'static str,
  refusal: u16,
  taken: fn(&str) -> Value,
) -> (String, Arc<Mutex<Vec<String>>>) {
  let bearers = Arc::new(Mutex::new(Vec::new()));
  let heard = bearers.clone();
  let refusal = StatusCode::from_u16(refusal).expect("a test names a status");
  let routes = Router::new().fallback(move |request: Request| async move {
    let bearer = request
      .headers()
      .get(header::AUTHORIZATION)
      .and_then(|value| value.to_str().ok())
      .and_then(|value| value.strip_prefix("Bearer "))
      .unwrap_or_default()
      .to_owned();
    let admitted = bearer == admitted;

    heard.lock().expect("no holder panicked").push(bearer);

    if admitted {
      Json(taken(request.uri().path())).into_response()
    } else {
      (refusal, Json(json!({ "code": "forbidden", "error": "refused" }))).into_response()
    }
  });
  let port = gateway(routes).await;

  (format!("http://127.0.0.1:{port}"), bearers)
}

/// A folder of one test's own in the temporary directory, named by its module's prefix and the test, gone when
/// the test ends.
pub struct Folder(pub PathBuf);

impl Folder {
  pub fn new(prefix: &str, name: &str) -> Self {
    let path = std::env::temp_dir().join(format!("discord-{prefix}-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the temporary directory takes a folder");
    Self(path)
  }
}

impl Drop for Folder {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

/// The folders a person road stands on, made in the temporary directory and let go at the end of the test:
/// the secret space holding `token=<token>` for `PERSON`, and the programs' folder holding a program of the
/// given bytes. A test that wants no secret, or no program, takes it away again.
pub struct Road {
  pub holding: Folder,
  pub secrets: PathBuf,
  pub programs: PathBuf,
}

impl Road {
  pub fn new(name: &str, token: Option<&str>, program: &[u8]) -> Self {
    let holding = Folder::new("road", name);
    let secrets = holding.0.join("env");
    let programs = holding.0.join("person");
    std::fs::create_dir_all(&programs).expect("the temporary directory takes folders");

    if let Some(token) = token {
      let space = secrets.join("users").join(PERSON.to_string());
      std::fs::create_dir_all(&space).expect("the temporary directory takes folders");
      std::fs::write(
        space.join("discord-sign-in"),
        format!(
          "token={token}
"
        ),
      )
      .expect("a secret is written");
    }

    std::fs::write(programs.join("discord-person"), program).expect("a program is written");
    Self {
      holding,
      secrets,
      programs,
    }
  }

  /// The road's settings calling Discord at `api`, and an account service listing the machines on `node_port` as
  /// filling their slot.
  pub fn people(&self, node_port: u16, api: &str) -> (People, AccountSettings) {
    let people = People {
      secrets: self.secrets.clone(),
      program_dir: self.programs.clone(),
      api: api.to_owned(),
      socket: "ws://127.0.0.1:9".to_owned(),
      client: "test-road".to_owned(),
    };

    (people, account_service(&self.holding.0, Some(format!("http://127.0.0.1:{node_port}"))))
  }
}

/// An account service on a loopback port listing `machines` as filling `agency/machines`, or nothing doing so, with
/// the files a unit reads it by under `folder`.
pub fn account_service(folder: &std::path::Path, machines: Option<String>) -> AccountSettings {
  let filling: Vec<Value> = machines
    .into_iter()
    .map(|address| {
      json!({ "service": "some-machines", "address": address, "name": {}, "icon": "i",
        "fills": [{ "slot": "agency/machines" }] })
    })
    .collect();
  let routes = Router::new().route(
    "/attachments",
    axum::routing::get(move || {
      let filling = filling.clone();

      async move { Json(json!({ "attachments": filling })) }
    }),
  );
  let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port is free");

  listener.set_nonblocking(true).expect("a listener takes its mode");

  let url = format!("http://127.0.0.1:{}", listener.local_addr().expect("an address").port());
  let listener = tokio::net::TcpListener::from_std(listener).expect("the runtime takes the listener");

  tokio::spawn(async move { axum::serve(listener, routes).await });
  std::fs::write(folder.join("discord.token"), "example-unit-key\n").expect("the key is written");
  std::fs::write(folder.join("web.token"), "example-web-token\n").expect("the token is written");

  AccountSettings {
    url,
    token_file: folder.join("web.token"),
    identity_file: folder.join("discord.token"),
  }
}

/// A provider whose service reads the bot token as given, calls the gateway at `port`, and stands no person road.
pub fn provider(bot_token: bool, port: u16) -> DiscordProvider {
  provider_over(bot_token, port, None)
}

/// A provider with a person road where `people` names one.
pub fn provider_over(
  bot_token: bool,
  port: u16,
  road: Option<(People, AccountSettings)>,
) -> DiscordProvider {
  let (people, account) = road.map_or((None, None), |(people, account)| (Some(people), Some(account)));
  let config = Config {
    bot_token,
    people,
    port: 3230,
    gateway_port: port,
    route_token: ROUTE_TOKEN.to_owned(),
    receiver_url: "http://127.0.0.1:3200".to_owned(),
    receiver_token: "example-receiver-token".to_owned(),
    account,
  };

  DiscordProvider::new(config, Gateway::new(port, ROUTE_TOKEN))
}
