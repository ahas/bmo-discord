//! The shapes the service and the gateway pass each other for a person's own account (docs/api.md,
//! 「A person's account」): the channel a room's number stands for, the numbers of Discord accounts and the
//! accounts behind numbers, a person's own one-to-ones as they are numbered, and a line that went out through a
//! person's account. The gateway holds every number a provider gives out (`docs/discord.md`, 「Numbering」), and
//! the road that makes a person's call is the one that needs them, so they cross the seam rather than being
//! kept twice.

use serde::{Deserialize, Serialize};

/// What a room's number stands for: the channel it is, whose person road's own one-to-one it is where it is
/// one, and — where the call named a message number as the one it points at — the platform's own id for that
/// message, where the store holds one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomChannel {
  pub channel_id: String,
  #[serde(default)]
  pub person_account: Option<i64>,
  #[serde(default)]
  pub message_id: Option<String>,
}

/// The Discord accounts to number, and the numbers to read back to accounts. Either list may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeopleAsk {
  #[serde(default)]
  pub users: Vec<String>,
  #[serde(default)]
  pub numbers: Vec<i64>,
}

/// One Discord account and the number this provider gives the person it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeopleHeld {
  pub user: String,
  pub number: i64,
}

/// Every account named and every number named, each as the pair it belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeopleAnswer {
  #[serde(default)]
  pub people: Vec<PeopleHeld>,
}

/// One room of a person's own account: a one-to-one, named by its channel, the account it is with and the name
/// its room is titled by; or a guild's channel, named by its channel, its guild and its name, the account empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonRoomAsk {
  pub channel: String,
  pub user: String,
  pub title: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub guild: Option<String>,
}

/// The one-to-ones of one person's own account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonRoomsAsk {
  pub account: i64,
  pub rooms: Vec<PersonRoomAsk>,
}

/// One room of a person's own account as the store numbers it, the person a one-to-one is private to, and
/// whether the bot account reads a guild channel itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonRoomsHeld {
  pub channel: String,
  pub room_id: i64,
  #[serde(default)]
  pub private_to: Option<i64>,
  #[serde(default)]
  pub bot_reads: bool,
}

/// Every room named, each with the number it is numbered under.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonRoomsAnswer {
  #[serde(default)]
  pub rooms: Vec<PersonRoomsHeld>,
}

/// A line that went out through a person's own Discord account: the room it went into, the message Discord made,
/// the voice it went in, the account it went out in, and the mark an agent's line went behind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonSend {
  pub room_id: i64,
  pub message: Option<String>,
  pub voice: String,
  pub account: String,
  #[serde(default)]
  pub prefix: Option<String>,
}

/// The number this provider gives a message that went out, or null where Discord answered with none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonSendAnswer {
  pub message_id: Option<i64>,
}

/// A line read through a person's own Discord account: the account number the receiving side knows it by, and
/// the line as the resident on the person's node laid it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonHeard {
  pub account: i64,
  pub line: crate::person_call::HeardLine,
}

/// Whether the line was handed over: false where it is one this provider sent, or one handed over before.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonHeardAnswer {
  #[serde(default)]
  pub handed: bool,
}
