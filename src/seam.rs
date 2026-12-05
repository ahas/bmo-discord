// Generated from `docs/openapi.json` by `tools/generate.ts`. Do not edit by hand: change the document and run
// `bun tools/generate.ts`.
//
// The service's client of the gateway: the loopback routes the gateway serves in docs/api.md.

use std::fmt;

use bmo_chat::{ChatHealth, ChatMembers, ChatSendRequest, ChatSent, ProviderPrivateRoom, ProviderRoom};
use reqwest::{Client, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::hearing::Hearing;
use crate::people::{
  PeopleAnswer, PeopleAsk, PersonHeard, PersonHeardAnswer, PersonRoomsAnswer, PersonRoomsAsk, PersonSend,
  PersonSendAnswer, RoomChannel,
};

/// The gateway at its loopback port, behind the route token.
#[derive(Clone)]
pub struct Gateway {
  base: String,
  token: String,
  client: Client,
}

/// Why a call on the gateway was not answered with success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayFailure {
  /// The gateway answered, and not with success; the body is the error shape where it carried one.
  Answered { status: u16, body: Vec<u8> },
  /// The call did not reach a listener, or its answer could not be read.
  Transport(String),
}

impl fmt::Display for GatewayFailure {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Answered { status, body } => {
        write!(f, "the gateway answered {status}: {}", String::from_utf8_lossy(body))
      }
      Self::Transport(why) => f.write_str(why),
    }
  }
}

impl std::error::Error for GatewayFailure {}

impl Gateway {
  pub fn new(port: u16, token: impl Into<String>) -> Self {
    let base = format!("http://127.0.0.1:{port}");
    // The road is the base's (bmo-app-sdk's docs/transport.md): the gateway's socket where one
    // answers beside the port of its address on this machine, the address itself everywhere else.
    let client = bmo_app_transport::apply(Client::builder().no_proxy(), &base)
      .build()
      .expect("a client with no TLS and no proxy always builds");

    Self {
      base,
      token: token.into(),
      client,
    }
  }

  /// The answer of one call, read as the shape it carries. A call the gateway did not answer with success is
  /// the failure, with the status and the body it answered with.
  async fn call<T: DeserializeOwned>(
    &self,
    method: Method,
    route: &str,
    body: Option<&impl Serialize>,
  ) -> Result<T, GatewayFailure> {
    let mut request = self.client.request(method, format!("{}{route}", self.base)).bearer_auth(&self.token);

    if let Some(body) = body {
      request = request.json(body);
    }

    let answer = request
      .send()
      .await
      .map_err(|why| GatewayFailure::Transport(format!("the gateway does not answer: {why}")))?;
    let status = answer.status();
    let bytes = answer
      .bytes()
      .await
      .map_err(|why| GatewayFailure::Transport(format!("the gateway's answer could not be read: {why}")))?;

    if !status.is_success() {
      return Err(GatewayFailure::Answered {
        status: status.as_u16(),
        body: bytes.to_vec(),
      });
    }

    serde_json::from_slice(&bytes).map_err(|why| {
      GatewayFailure::Transport(format!(
        "the gateway answered {status} in a shape this route does not take: {why}"
      ))
    })
  }

  /// Whether the gateway is ready, and where it is not, why.
  pub async fn health(&self) -> Result<ChatHealth, GatewayFailure> {
    self.call(Method::GET, "/health", None::<&()>).await
  }

  /// One send, of a kind the provider declares.
  pub async fn send(&self, body: &ChatSendRequest) -> Result<ChatSent, GatewayFailure> {
    self.call(Method::POST, "/sends", Some(body)).await
  }

  /// One room as the gateway knows it; the caller reads a 404 as a room this provider does not own.
  pub async fn room(&self, room_id: i64) -> Result<ProviderRoom, GatewayFailure> {
    self.call(Method::GET, &format!("/rooms/{room_id}"), None::<&()>).await
  }

  /// A room's members as the gateway lists them; the caller reads a 404 as members not held, for its reason.
  pub async fn members(&self, room_id: i64) -> Result<ChatMembers, GatewayFailure> {
    self.call(Method::GET, &format!("/rooms/{room_id}/members"), None::<&()>).await
  }

  /// The room to speak into to reach a person unprompted, their one-to-one with the bot account, or null.
  pub async fn private_room(&self, person_id: i64) -> Result<ProviderPrivateRoom, GatewayFailure> {
    self.call(Method::GET, &format!("/people/{person_id}/private-room"), None::<&()>).await
  }

  /// Whether the gateway has confirmed the owner's account, and where it has not, why.
  pub async fn owner_account(&self) -> Result<ChatHealth, GatewayFailure> {
    self.call(Method::GET, "/owner-account", None::<&()>).await
  }

  /// What the bot account's socket hears beside messages: typing, and presence.
  pub async fn hearing(&self) -> Result<Hearing, GatewayFailure> {
    self.call(Method::GET, "/hearing", None::<&()>).await
  }

  /// The channel a room's number stands for, whose person road's own one-to-one it is where it is one, and
  /// the platform's own id of the message number the call named, where the store holds one.
  pub async fn room_channel(
    &self,
    room_id: i64,
    message_id: Option<i64>,
  ) -> Result<RoomChannel, GatewayFailure> {
    let route = match message_id {
      Some(message_id) => format!("/rooms/{room_id}/channel?messageId={message_id}"),
      None => format!("/rooms/{room_id}/channel"),
    };

    self.call(Method::GET, &route, None::<&()>).await
  }

  /// The numbers of the Discord accounts the call names, and the accounts behind the numbers it names.
  pub async fn people(&self, body: &PeopleAsk) -> Result<PeopleAnswer, GatewayFailure> {
    self.call(Method::POST, "/people", Some(body)).await
  }

  /// The rooms of a person's own account numbered: each one-to-one beside the person it is private to, and each
  /// guild channel beside whether the bot account reads it.
  pub async fn person_rooms(&self, body: &PersonRoomsAsk) -> Result<PersonRoomsAnswer, GatewayFailure> {
    self.call(Method::POST, "/person-rooms", Some(body)).await
  }

  /// A line that went out through a person's own account: written down as one this provider sent, with the
  /// account it went out in and the mark it went behind, and answered with the number the message is numbered
  /// under.
  pub async fn person_send(&self, body: &PersonSend) -> Result<PersonSendAnswer, GatewayFailure> {
    self.call(Method::POST, "/person-sends", Some(body)).await
  }

  /// A line read through a person's own account: its room and its writer numbered, and the line handed over
  /// naming the account, unless it is one this provider sent or one handed over before.
  pub async fn person_heard(&self, body: &PersonHeard) -> Result<PersonHeardAnswer, GatewayFailure> {
    self.call(Method::POST, "/person-heard", Some(body)).await
  }
}
