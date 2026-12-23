//! The account service as this unit asks it (docs/boundary-api.md, 「Callers」): the relations the unit's design
//! holds, declared to it under the unit's own key, and which unit a key on a call to the provider's routes
//! belongs to and whether it may make the call.

use crate::attach;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::Method;
use bmo_chat::{Call, Callers};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::AccountSettings;

/// The object every provider route is one of: a read asks `viewer` on it, any other call `editor`.
pub const PROVIDER_OBJECT: &str = "discord/chat:provider";

/// The unit's own relations, built into the binary.
pub const RELATIONS: &str = include_str!("../relations.toml");

/// How long one ask of the account service waits for an answer.
const ASK_WAIT: Duration = Duration::from_secs(10);

/// The header a call names the key of the unit making it in.
pub const CALLER_KEY: &str = "Caller-Key";

/// One relation the unit's design holds, and why.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Designed {
  pub subject: String,
  pub relation: String,
  pub object: String,
  pub why: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
  #[serde(default)]
  relation: Vec<Designed>,
}

/// The relations of a `relations.toml`: each `[[relation]]` has its `subject`, `relation`, `object` and `why`, and a
/// line missing one or naming another field is refused.
pub fn read_designed(text: &str) -> Result<Vec<Designed>, String> {
  toml::from_str::<File>(text)
    .map(|file| file.relation)
    .map_err(|why| format!("the relations do not read: {why}"))
}

/// The key this unit calls under, the file `env/identity/discord.token` of the data root.
pub fn identity_key(file: &Path) -> Result<String, String> {
  let key = std::fs::read_to_string(file)
    .map_err(|why| format!("the key {} is not read: {why}", file.display()))?;
  let key = key.trim();

  if key.is_empty() {
    return Err(format!("the key {} is empty", file.display()));
  }

  Ok(key.to_owned())
}

/// What `POST /callers/check` answered: the unit the key belongs to, none for a key the service does not know, and
/// whether it holds what was asked.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Verdict {
  pub caller: Option<String>,
  pub holds: bool,
}

/// Why a declaration was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
  /// The account service was not reached.
  Unreached(String),
  /// The account service answered with this status and what it said.
  Answered { status: u16, said: String },
}

impl std::fmt::Display for Refused {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Unreached(why) => formatter.write_str(why),
      Self::Answered { status, said } => {
        write!(formatter, "the account service refused the relations with {status}: {said}")
      }
    }
  }
}

impl Refused {
  /// Whether asking again may be answered otherwise: the service not reached, or failing.
  fn may_pass(&self) -> bool {
    matches!(self, Self::Unreached(_) | Self::Answered { status: 500.., .. })
  }
}

/// The account service: its address and bearer, and the key this unit calls under.
pub struct Account {
  address: String,
  token: String,
  key: String,
  client: reqwest::Client,
}

impl Account {
  /// The account service the settings name, asked under `key`; its token is read from the file they name.
  pub fn from_settings(settings: &AccountSettings, key: String) -> Result<Self, String> {
    let token = std::fs::read_to_string(&settings.token_file).map_err(|why| {
      format!("the account service's token {} could not be read: {why}", settings.token_file.display())
    })?;

    Self::new(&settings.url, token.trim(), &key)
  }

  pub fn new(address: &str, token: &str, key: &str) -> Result<Self, String> {
    let address = address.trim_end_matches('/').to_owned();
    let builder =
      bmo_app_transport::apply(reqwest::Client::builder().no_proxy().timeout(ASK_WAIT), &address);
    let client = builder
      .build()
      .map_err(|why| format!("no client could be made for the account service: {why}"))?;

    Ok(Self {
      address,
      token: token.to_owned(),
      key: key.to_owned(),
      client,
    })
  }

  /// The provider's attachment stated at the address it serves on `port`, as soon as the account service answers:
  /// one not reached, or failing, is asked again after `pause`, and a refusal is the error.
  pub async fn attach_when_answered(&self, port: u16, pause: Duration) -> Result<(), String> {
    bmo_app_attach::Account::new(&self.address, &self.token, &self.key)
      .announce_when_answered(&format!("http://127.0.0.1:{port}"), &attach::offer()?, pause)
      .await
      .map_err(|why| why.to_string())
  }

  /// `POST /callers/check`: whether the unit the `key` belongs to holds `relation` on `object`. No person is named
  /// with it: a check naming one asks what that person holds on the object, and no person holds one of this unit's.
  pub async fn check_caller(&self, key: &str, relation: &str, object: &str) -> Result<Verdict, String> {
    let body = json!({ "key": key, "relation": relation, "object": object });

    let answer = self
      .client
      .post(format!("{}/callers/check", self.address))
      .bearer_auth(&self.token)
      .header(CALLER_KEY, &self.key)
      .json(&body)
      .send()
      .await
      .map_err(|why| format!("the account service does not answer: {why}"))?;
    let status = answer.status();

    if !status.is_success() {
      return Err(format!("the account service answered {} to the caller check", status.as_u16()));
    }

    answer
      .json()
      .await
      .map_err(|why| format!("the account service's answer does not read: {why}"))
  }

  /// `PUT /relations/designed` under this unit's key: the whole list, replacing what it declared before.
  pub async fn declare_relations(&self, relations: &[Designed]) -> Result<(), Refused> {
    let lines: Vec<Value> = relations
      .iter()
      .map(|line| {
        json!({ "subject": line.subject, "relation": line.relation, "object": line.object, "why": line.why })
      })
      .collect();
    let answer = self
      .client
      .put(format!("{}/relations/designed", self.address))
      .bearer_auth(&self.token)
      .header(CALLER_KEY, &self.key)
      .json(&json!({ "relations": lines }))
      .send()
      .await
      .map_err(|why| Refused::Unreached(format!("the account service does not answer: {why}")))?;
    let status = answer.status();

    if status.is_success() {
      return Ok(());
    }

    Err(Refused::Answered {
      status: status.as_u16(),
      said: answer.text().await.unwrap_or_default(),
    })
  }

  /// The relations declared as soon as the account service answers: a service not reached, or failing, is asked
  /// again after `pause`, and a refusal, which asking again does not change, is the error.
  pub async fn declare_when_answered(
    &self,
    relations: &[Designed],
    pause: Duration,
  ) -> Result<(), Refused> {
    loop {
      match self.declare_relations(relations).await {
        Ok(()) => return Ok(()),
        Err(why) if why.may_pass() => tokio::time::sleep(pause).await,
        Err(why) => return Err(why),
      }
    }
  }
}

/// The units that call the provider's routes under a key of their own, as the account service answers for them.
pub struct ProviderCallers {
  account: Arc<Account>,
}

impl ProviderCallers {
  pub fn new(account: Arc<Account>) -> Self {
    Self { account }
  }

  async fn holds(&self, key: &str, relation: &str, object: &str) -> bool {
    match self.account.check_caller(key, relation, object).await {
      Ok(verdict) => verdict.holds,
      Err(why) => {
        eprintln!("discord: a caller's key is not admitted: {why}");
        false
      }
    }
  }
}

#[async_trait]
impl Callers for ProviderCallers {
  /// A read asks `viewer` on the provider and any other call `editor`; a call naming the person it acts for asks
  /// besides that the unit holds `act_for` on that person, and one naming a person that is no number is refused. A
  /// key the account service does not know or does not answer for is not admitted.
  async fn admits(&self, key: &str, call: &Call<'_>) -> bool {
    let relation = if call.method == Method::GET || call.method == Method::HEAD {
      "viewer"
    } else {
      "editor"
    };
    let person = match call.acting {
      Some(acting) => match acting.trim().parse::<i64>() {
        Ok(number) => Some(format!("discord/user:{number}")),
        Err(_) => return false,
      },
      None => None,
    };

    self.holds(key, relation, PROVIDER_OBJECT).await
      && match person {
        Some(person) => self.holds(key, "act_for", &person).await,
        None => true,
      }
  }
}
