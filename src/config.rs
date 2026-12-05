//! The service's configuration, read from the environment the deployment's env file supplies
//! (docs/boundary-api.md, 「Configuration」). The gateway in `gateway/` reads the same names; the values that
//! name no person and no address have defaults, the credentials do not.

use std::path::PathBuf;

use crate::policy::POLICY;

/// The loopback port the service listens on, and the one the gateway listens on, where the environment names
/// neither.
const SERVICE_PORT: u16 = 3230;
const GATEWAY_PORT: u16 = 3231;

/// The value a variable gives, trimmed; null where it is unset or empty.
fn given(name: &str) -> Option<String> {
  let value = std::env::var(name).ok();

  match value.as_ref().map(|value| value.trim()) {
    Some(trimmed) if !trimmed.is_empty() => Some(trimmed.to_owned()),
    _ => None,
  }
}

/// A loopback port a variable names, or the one the provider uses where it names none or an unusable one.
fn port(name: &str, otherwise: u16) -> u16 {
  given(name).map_or(otherwise, |value| value.parse().unwrap_or(otherwise))
}

/// The language pack a language tag names, matched by its language (`ja-JP` is `ja`, any Chinese tag is
/// `zh-CN`), and `ko` where it names none the repository ships. The gateway reads tags the same way.
pub fn pack_language(tag: &str) -> &'static str {
  let named = tag.trim().to_ascii_lowercase();

  match named.split(['-', '_']).next().unwrap_or_default() {
    "en" => "en",
    "ja" => "ja",
    "zh" => "zh-CN",
    _ => "ko",
  }
}

/// The language pack the provider draws its words from: the one `BMO_DISCORD_LANGUAGE` names, `ko` where it is
/// unset.
pub fn language() -> &'static str {
  pack_language(&given("BMO_DISCORD_LANGUAGE").unwrap_or_default())
}

/// The person road's settings: the node service it runs the program on a person's node through, the secret
/// space a person's token is read from, where the node programs stand, and what a run calls and as whom
/// (docs/people.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct People {
  /// The node service's base address.
  pub node_url: String,
  /// The file holding the caller token the node service keeps for this provider, read for each call.
  pub node_token_file: PathBuf,
  /// The secret space's folder; a person's sign-in stands under its `users/<account>/`.
  pub secrets: PathBuf,
  /// The folder the node programs stand in; the release's own `person/` where it is named by no setting.
  pub program_dir: Option<PathBuf>,
  /// The REST address every person call goes to.
  pub api: String,
  /// The socket address a person's account is read on.
  pub socket: String,
  /// The client name every person call is made as.
  pub client: String,
}

impl People {
  /// The road's settings as the environment gives them: none where the node service, its caller token or the
  /// secret space is missing, which is a deployment with no person road.
  pub fn from_environment() -> Option<Self> {
    Some(Self {
      node_url: given("BMO_DISCORD_NODE_URL")?,
      node_token_file: PathBuf::from(given("BMO_DISCORD_NODE_TOKEN_FILE")?),
      secrets: PathBuf::from(given("BMO_DISCORD_PEOPLE_SECRETS")?),
      program_dir: given("BMO_DISCORD_PERSON_DIR").map(PathBuf::from),
      api: given("BMO_DISCORD_API_URL").unwrap_or_else(|| POLICY.people.api_url.clone()),
      socket: given("BMO_DISCORD_PERSON_SOCKET_URL").unwrap_or_else(|| POLICY.people.socket_url.clone()),
      client: given("BMO_DISCORD_CLIENT_NAME").unwrap_or_else(|| POLICY.people.client.clone()),
    })
  }

  /// The folder the node programs stand in: the one configured, else the release's `person/`, beside the `bin/`
  /// the running binary stands in.
  pub fn programs(&self) -> PathBuf {
    self.program_dir.clone().unwrap_or_else(|| {
      std::env::current_exe()
        .ok()
        .and_then(|binary| {
          binary.parent().and_then(|bin| bin.parent()).map(|release| release.join("person"))
        })
        .unwrap_or_else(|| PathBuf::from("person"))
    })
  }
}

/// What the service stands on.
pub struct Config {
  /// Whether the application's bot token is set, which the `bot-account` mode stands on.
  pub bot_token: bool,
  /// The person road's settings, where the deployment stands one up.
  pub people: Option<People>,
  /// The loopback port the service listens on.
  pub port: u16,
  /// The loopback port the gateway listens on.
  pub gateway_port: u16,
  /// The bearer every route of the service and of the gateway takes.
  pub route_token: String,
  /// The receiver's base address.
  pub receiver_url: String,
  /// The token the receiver's routes take.
  pub receiver_token: String,
  /// The account number the owner's account stands under on the receiving side, which a send in a person's voice
  /// names to go out in the owner's account where no person road stands; none where unset, and then no such send
  /// goes out in it.
  pub owner_account: Option<i64>,
}

impl Config {
  /// The whole configuration as the environment gives it.
  pub fn from_environment() -> Self {
    Self {
      bot_token: given("BMO_DISCORD_TOKEN").is_some(),
      people: People::from_environment(),
      port: port("BMO_DISCORD_PORT", SERVICE_PORT),
      gateway_port: port("BMO_DISCORD_GATEWAY_PORT", GATEWAY_PORT),
      route_token: given("BMO_DISCORD_ROUTE_TOKEN").unwrap_or_default(),
      receiver_url: given("BMO_DISCORD_RECEIVER_URL").unwrap_or_default(),
      receiver_token: given("BMO_DISCORD_RECEIVER_TOKEN").unwrap_or_default(),
      owner_account: given("BMO_DISCORD_OWNER_ACCOUNT").and_then(|id| id.parse().ok()),
    }
  }

  /// The required values the environment does not give, each named by its variable.
  pub fn missing(&self) -> Vec<&'static str> {
    let required = [
      ("BMO_DISCORD_ROUTE_TOKEN", !self.route_token.is_empty()),
      ("BMO_DISCORD_RECEIVER_URL", !self.receiver_url.is_empty()),
      ("BMO_DISCORD_RECEIVER_TOKEN", !self.receiver_token.is_empty()),
    ];

    required.into_iter().filter(|(_, given)| !given).map(|(name, _)| name).collect()
  }
}
