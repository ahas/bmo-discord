//! A stand-in gateway on a loopback port, answering the seam routes a test gives it in the seam's own shapes,
//! and a provider whose service calls it — with, where a test needs one, a person road standing on folders of
//! its own in the temporary directory.

use std::path::PathBuf;

use axum::Router;
use bmo_discord::config::{Config, People};
use bmo_discord::provider::DiscordProvider;
use bmo_discord::seam::Gateway;

pub const ROUTE_TOKEN: &str = "example-route-token";

/// The person's account a road's tests act for, and the messenger account they set for it.
pub const PERSON: i64 = 7;
/// The owner's account number, `BMO_DISCORD_OWNER_ACCOUNT`.
pub const OWNERS_ACCOUNT: i64 = 1;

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

/// The folders a person road stands on, made in the temporary directory and let go at the end of the test:
/// the secret space holding `token=<token>` for `PERSON`, and the programs' folder holding a program of the
/// given bytes. A test that wants no secret, or no program, takes it away again.
pub struct Road {
  pub holding: PathBuf,
  pub secrets: PathBuf,
  pub programs: PathBuf,
}

impl Road {
  pub fn new(name: &str, token: Option<&str>, program: &[u8]) -> Self {
    let holding = std::env::temp_dir().join(format!("discord-road-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&holding);
    let secrets = holding.join("env");
    let programs = holding.join("person");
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
    let caller = holding.join("discord-node.token");
    std::fs::write(
      &caller,
      "example-node-caller-token
",
    )
    .expect("a caller token is written");

    Self {
      holding,
      secrets,
      programs,
    }
  }

  /// The road's settings, standing on a node service at `node_port` and calling Discord at `api`.
  pub fn people(&self, node_port: u16, api: &str) -> People {
    People {
      node_url: format!("http://127.0.0.1:{node_port}"),
      node_token_file: self.holding.join("discord-node.token"),
      secrets: self.secrets.clone(),
      program_dir: Some(self.programs.clone()),
      api: api.to_owned(),
      socket: "ws://127.0.0.1:9".to_owned(),
      client: "test-road".to_owned(),
    }
  }
}

impl Drop for Road {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.holding);
  }
}

/// A provider whose service reads the bot token as given, calls the gateway at `port`, and stands no person road.
pub fn provider(bot_token: bool, port: u16) -> DiscordProvider {
  provider_over(bot_token, port, None)
}

/// A provider with a person road where `people` names one.
pub fn provider_over(bot_token: bool, port: u16, people: Option<People>) -> DiscordProvider {
  let config = Config {
    bot_token,
    people: people.inspect(|people| {
      assert!(!people.node_token_file.as_os_str().is_empty(), "a road names its caller token");
    }),
    port: 3230,
    gateway_port: port,
    route_token: ROUTE_TOKEN.to_owned(),
    receiver_url: "http://127.0.0.1:3200".to_owned(),
    receiver_token: "example-receiver-token".to_owned(),
    owner_account: Some(OWNERS_ACCOUNT),
  };

  DiscordProvider::new(config, Gateway::new(port, ROUTE_TOKEN))
}
