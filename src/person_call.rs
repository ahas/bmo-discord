//! What the service hands the program on a person's node, and what the program answers (docs/people.md, 「The
//! program on the node」): one call, carried base64-encoded in the run's environment, and one line of JSON back.
//! The shapes are the ones this repository's own `discord-person` binary reads, so nothing of the service stands
//! between the two.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

/// The environment variable the call stands in on the node.
pub const CALL_VARIABLE: &str = "BMO_DISCORD_PERSON_CALL";

/// The variable naming the account's own folder on the node, the one the run's answer stands in.
pub const FOLDER_VARIABLE: &str = "BMO_DISCORD_PERSON_FOLDER";

/// One call: what to do, whose token does it, and the REST address to call it on.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonCall {
  pub act: PersonAct,
  /// The person's own account token. It is the whole credential, so it is handed with each call and kept
  /// nowhere.
  pub token: String,
  /// The REST address every call goes to: Discord's own, or the one the deployment names in its place.
  pub api: String,
  /// The client name every call is made as, which is the name the bot account's socket names itself with.
  pub client: String,
}

impl std::fmt::Debug for PersonCall {
  // The token never reaches a log, even through a debug print.
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("PersonCall")
      .field("act", &self.act)
      .field("api", &self.api)
      .finish_non_exhaustive()
  }
}

impl PersonCall {
  /// The call as the run's environment carries it.
  pub fn encoded(&self) -> String {
    STANDARD.encode(serde_json::to_vec(self).expect("a call is always JSON"))
  }

  /// The call the run's environment carried, or why it is none.
  pub fn decoded(text: &str) -> Result<Self, String> {
    let bytes = STANDARD.decode(text.trim()).map_err(|why| format!("the call is no base64: {why}"))?;
    serde_json::from_slice(&bytes).map_err(|why| format!("the call is not the shape a call takes: {why}"))
  }
}

/// What a call asks of the person's account. The ids it names are Discord's own snowflakes, as strings: a
/// snowflake is larger than a JSON number holds exactly, and the provider's numbers never cross to the node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "camelCase")]
pub enum PersonAct {
  /// Words into the channel, behind the agent's prefix where the voice is the avatar's, aimed at the message
  /// where the send names one.
  #[serde(rename_all = "camelCase")]
  Write {
    channel: String,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
  },
  /// The people the account can write to: its friends and the ones its own channels are with.
  Contacts,
  /// The one-to-one with the account the id names: the channel that stands, else one opened with no line.
  #[serde(rename_all = "camelCase")]
  Open { user: String },
}

impl PersonAct {
  /// Whether the act puts something on Discord, which the account's pace lets go one at a time.
  pub fn writes(&self) -> bool {
    matches!(self, Self::Write { .. })
  }
}

/// What a run came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "camelCase")]
pub enum PersonAnswer {
  /// The act was done.
  #[serde(rename_all = "camelCase")]
  Done { done: Done },
  /// The act was not done, for a reason the person settles: a token Discord will not take, an account Discord
  /// will not let write here.
  Refused { reason: String },
  /// The act could not be done this time: the connection to Discord, or the call, failed.
  Failed { reason: String },
}

/// What a done act answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "done", rename_all = "camelCase")]
pub enum Done {
  /// The message Discord made, and the account it went out in — the author its answer names, which is whose
  /// account the road spoke through.
  #[serde(rename_all = "camelCase")]
  Written {
    message: Option<String>,
    author: Option<String>,
  },
  Contacts {
    people: Vec<ContactRow>,
  },
  /// The one-to-one's channel, the account it is with, and the name Discord gives that account.
  #[serde(rename_all = "camelCase")]
  Opened {
    channel: String,
    recipient: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
  },
}

/// One person the account can write to: their account, the name the person knows them by, and the channel that
/// already stands with them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactRow {
  pub user: String,
  pub name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub channel: Option<String>,
}
