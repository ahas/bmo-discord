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

/// One call: what to do, the person's sign-in, the REST address to call it on and the socket to read on.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonCall {
  pub act: PersonAct,
  /// The person's own sign-in, as their secret holds it: the login account and its password, with the code
  /// Discord last asked for, or a token they set themselves. It is handed with each call and kept nowhere but the
  /// session the node keeps for the account (docs/people.md, 「The credential」).
  pub sign_in: SignIn,
  /// The REST address every call goes to: Discord's own, or the one the deployment names in its place.
  pub api: String,
  /// The socket address the resident reads the account on: Discord's own, or the one the deployment names.
  #[serde(default)]
  pub socket: String,
  /// The client name every call is made as, which is the name the bot account's socket names itself with.
  pub client: String,
}

impl std::fmt::Debug for PersonCall {
  // The sign-in never reaches a log, even through a debug print.
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("PersonCall")
      .field("act", &self.act)
      .field("api", &self.api)
      .finish_non_exhaustive()
  }
}

/// A person's sign-in, field by field as the secret `discord-sign-in` holds it. Every field is optional: a
/// person sets their login account and password, and the code once Discord asks for one; a token set in the
/// secret stands for itself and nothing is signed in for it.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub login: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub password: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub code: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub token: Option<String>,
}

impl std::fmt::Debug for SignIn {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("SignIn")
      .field("login", &self.login.is_some())
      .field("password", &self.password.is_some())
      .field("code", &self.code.is_some())
      .field("token", &self.token.is_some())
      .finish()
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
  /// where the send names one, with the files the service laid in the account's outbox attached to the one
  /// message.
  #[serde(rename_all = "camelCase")]
  Write {
    channel: String,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<Attached>,
  },
  /// The people the account can write to: its friends and the ones its own channels are with.
  Contacts,
  /// The one-to-one with the account the id names: the channel that stands, else one opened with no line.
  #[serde(rename_all = "camelCase")]
  Open { user: String },
  /// What the resident read since the last pump: the resident started where none runs, the lines the service
  /// handed over by the last pump let go, and the lines read since taken, waiting a while for one to come.
  #[serde(rename_all = "camelCase")]
  Pump {
    #[serde(default)]
    taken: Vec<String>,
    /// The guild channels whose people's words the receiving side asks read through the account; in every other
    /// guild channel only the account's own words are read.
    #[serde(default)]
    read: Vec<String>,
  },
  /// The rooms the account is in, as its resident last learnt them from Discord's socket.
  Rooms,
  /// The resident told to stand down, the account no longer being read on this node.
  Stop,
}

/// One file a write attaches: the name Discord shows it under, the name the service laid it under in the
/// account's outbox (one it made, never the sender's), its kind as a refusal names it, and its size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
  pub name: String,
  pub laid: String,
  pub kind: String,
  pub size: u64,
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
  /// The node could not be reached or readied, so the program was never run with the call.
  Unplaced { reason: String },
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
  /// The lines the resident read, oldest first, and how the resident stands: whether its socket is connected,
  /// why not where it is not, and the Discord account it reads as.
  #[serde(rename_all = "camelCase")]
  Heard {
    lines: Vec<HeardLine>,
    connected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    user: Option<String>,
  },
  /// The rooms the account is in, as its resident last learnt them.
  Rooms {
    rooms: Vec<RoomRow>,
  },
  /// The resident was told to stand down.
  Stopped,
}

/// One room the account is in: a guild's text channel, with its guild, or a one-to-one, with the account it is
/// with; and the name it goes by, the channel's own or the other party's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomRow {
  pub channel: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub guild: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub user: Option<String>,
  #[serde(default)]
  pub name: String,
}

/// One line the resident read on the account's socket: the name it is kept under until the service lets it go,
/// whether it was said or changed, the message as Discord's socket gave it, the account the resident reads as,
/// the people a one-to-one is with, as the account's own channel list names them, and a guild channel's own
/// name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeardLine {
  pub name: String,
  pub kind: HeardKind,
  pub message: serde_json::Value,
  #[serde(default)]
  pub account: String,
  #[serde(default)]
  pub recipients: Vec<serde_json::Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
}

/// Whether a line was said or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeardKind {
  Created,
  Edited,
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
