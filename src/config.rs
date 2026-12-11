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

/// A loopback port a variable names, or the one the provider uses where it names none; a value that is no port
/// number is refused, naming the variable.
fn port(name: &str, unset: u16) -> Result<u16, String> {
  given(name).map_or(Ok(unset), |value| value.parse().map_err(|_| format!("{name} must be a port number")))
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
  pub program_dir: PathBuf,
  /// The REST address every person call goes to.
  pub api: String,
  /// The socket address a person's account is read on.
  pub socket: String,
  /// The client name every person call is made as.
  pub client: String,
}

impl People {
  /// The road's settings as the environment gives them: none where the node service, its caller token or the
  /// secret space is missing, which is a deployment with no person road. A road whose program folder cannot be
  /// found is refused, saying so.
  pub fn from_environment() -> Result<Option<Self>, String> {
    let (Some(node_url), Some(node_token_file), Some(secrets)) = (
      given("BMO_DISCORD_NODE_URL"),
      given("BMO_DISCORD_NODE_TOKEN_FILE"),
      given("BMO_DISCORD_PEOPLE_SECRETS"),
    ) else {
      return Ok(None);
    };

    Ok(Some(Self {
      node_url,
      node_token_file: PathBuf::from(node_token_file),
      secrets: PathBuf::from(secrets),
      program_dir: given("BMO_DISCORD_PERSON_DIR")
        .map_or_else(release_programs, |dir| Ok(PathBuf::from(dir)))?,
      api: given("BMO_DISCORD_API_URL").unwrap_or_else(|| POLICY.people.api_url.clone()),
      socket: given("BMO_DISCORD_PERSON_SOCKET_URL").unwrap_or_else(|| POLICY.people.socket_url.clone()),
      client: given("BMO_DISCORD_CLIENT_NAME").unwrap_or_else(|| POLICY.people.client.clone()),
    }))
  }
}

/// The release's own `person/`, beside the `bin/` the running binary stands in.
fn release_programs() -> Result<PathBuf, String> {
  let binary = std::env::current_exe().map_err(|why| {
    format!("BMO_DISCORD_PERSON_DIR is not set and the running binary cannot be found to find the release's person/: {why}")
  })?;

  binary
    .parent()
    .and_then(|bin| bin.parent())
    .map(|release| release.join("person"))
    .ok_or_else(|| {
      format!("BMO_DISCORD_PERSON_DIR is not set and {} stands in no release's bin/", binary.display())
    })
}

/// The account service this unit asks which unit a key belongs to and declares its relations to, and the key it
/// calls under (docs/boundary-api.md, 「Callers」).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSettings {
  /// The account service's base address.
  pub url: String,
  /// The file holding the account service's bearer token.
  pub token_file: PathBuf,
  /// The file holding this unit's own key, `env/identity/discord.token` under the data root.
  pub identity_file: PathBuf,
}

impl AccountSettings {
  /// The settings as the environment gives them: none where no address is named, which is a deployment with no
  /// account service; an address with no token file or no key file is refused, naming what is missing.
  pub fn from_environment() -> Result<Option<Self>, Vec<String>> {
    let Some(url) = given("BMO_DISCORD_ACCOUNT_URL") else {
      return Ok(None);
    };
    let token_file = given("BMO_DISCORD_ACCOUNT_TOKEN_FILE");
    let identity_file = given("BMO_DISCORD_IDENTITY_FILE");
    let faults: Vec<String> = [
      ("BMO_DISCORD_ACCOUNT_TOKEN_FILE", token_file.is_none()),
      ("BMO_DISCORD_IDENTITY_FILE", identity_file.is_none()),
    ]
    .into_iter()
    .filter(|(_, missing)| *missing)
    .map(|(name, _)| format!("{name} is not set, and BMO_DISCORD_ACCOUNT_URL names an account service"))
    .collect();

    match (token_file, identity_file) {
      (Some(token_file), Some(identity_file)) => Ok(Some(Self {
        url,
        token_file: PathBuf::from(token_file),
        identity_file: PathBuf::from(identity_file),
      })),
      _ => Err(faults),
    }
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
  /// The account service, where the deployment names one.
  pub account: Option<AccountSettings>,
}

impl Config {
  /// The whole configuration as the environment gives it, or every fault in it: a required value it does not
  /// give and a value it gives that cannot be used, each naming its variable.
  pub fn from_environment() -> Result<Self, Vec<String>> {
    let mut faults = Vec::new();
    let mut required = |name: &str| {
      let value = given(name);

      if value.is_none() {
        faults.push(format!("{name} is not set"));
      }

      value.unwrap_or_default()
    };
    let route_token = required("BMO_DISCORD_ROUTE_TOKEN");
    let receiver_url = required("BMO_DISCORD_RECEIVER_URL");
    let receiver_token = required("BMO_DISCORD_RECEIVER_TOKEN");
    let ports = (port("BMO_DISCORD_PORT", SERVICE_PORT), port("BMO_DISCORD_GATEWAY_PORT", GATEWAY_PORT));

    let account = AccountSettings::from_environment();

    match (ports, People::from_environment(), account) {
      ((Ok(port), Ok(gateway_port)), Ok(people), Ok(account)) if faults.is_empty() => Ok(Self {
        bot_token: given("BMO_DISCORD_TOKEN").is_some(),
        people,
        port,
        gateway_port,
        route_token,
        receiver_url,
        receiver_token,
        account,
      }),
      ((port, gateway_port), people, account) => {
        faults.extend([port.err(), gateway_port.err(), people.err()].into_iter().flatten());
        faults.extend(account.err().into_iter().flatten());
        Err(faults)
      }
    }
  }
}
