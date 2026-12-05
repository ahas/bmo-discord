//! The provider's calls on a person's own account (docs/people.md): words sent, the people they can write to
//! listed, and a one-to-one started — every one of them run on the node the person's messenger account names,
//! and every number they need taken from the gateway, which is what numbers this provider's rooms, people and
//! messages.

use bmo_chat::{
  ChatContact, ChatContactKind, ChatDialect, ChatFailure, ChatMessengerAccount, ChatProvider, ChatRefusal,
  ChatSend, ChatSendRequest, ChatSendResult, ChatSent, ChatStart, ChatStartRequest, ChatStartResult,
  ChatVoice, ProviderRoom,
};

use super::DiscordProvider;
use super::person_files::Gathered;
use crate::people::{PeopleAsk, PersonRoomAsk, PersonRoomsAsk, PersonSend, RoomChannel};
use crate::person_call::{Attached, Done, PersonAct, PersonAnswer};
use crate::person_road::{Laying, PersonRoad, sha256};
use crate::policy::{POLICY, WORDS, fill};

impl DiscordProvider {
  fn person_refusal(&self, detail: impl Into<String>) -> ChatRefusal {
    ChatRefusal::Platform {
      label: self.label().to_owned(),
      detail: detail.into(),
    }
  }

  /// The road, where the deployment stood one up.
  fn road_ref(&self) -> Option<&PersonRoad> {
    self.people.as_deref()
  }

  /// The mark of an agent's prefix: the prefix with its trailing whitespace trimmed.
  fn mark(prefix: &str) -> &str {
    prefix.trim_end()
  }

  /// The words a send puts out in a voice: in `human-avatar` behind the prefix, followed by one space unless it
  /// ends in one, left as they stand where they already begin with its mark, and the mark alone where a file
  /// carries no words, so its echo is still known as the agent's; in the person's own voice exactly as given.
  fn words(voice: ChatVoice, given: &str, prefix: Option<&str>) -> String {
    if voice != ChatVoice::HumanAvatar {
      return given.to_owned();
    }
    let prefix = prefix.unwrap_or_default();

    if given.is_empty() {
      return Self::mark(prefix).to_owned();
    }

    if given.starts_with(Self::mark(prefix)) {
      return given.to_owned();
    }

    if prefix.chars().next_back().is_some_and(char::is_whitespace) {
      format!("{prefix}{given}")
    } else {
      format!("{prefix} {given}")
    }
  }

  /// Words, a picture, several pictures or a file into a room in a person's own account, in their voice or the
  /// agent's behind the send's prefix, as one message. The room is one this provider's socket reads, or one that
  /// is that account's own.
  pub(super) async fn send_as_person(
    &self,
    request: &ChatSendRequest,
    messenger: &ChatMessengerAccount,
  ) -> Result<ChatSendResult, ChatFailure> {
    let (given, fold) = match &request.send {
      ChatSend::Text { text, fold, .. } => (text.as_str(), Some(*fold)),
      ChatSend::Photo { caption, .. } | ChatSend::Album { caption, .. } => {
        (caption.as_deref().unwrap_or_default(), None)
      }
      ChatSend::Document { .. } => ("", None),
      _ => return Ok(ChatSendResult::Refused(self.person_refusal(POLICY.people.person_verb.clone()))),
    };
    let voice = match request.mode {
      Some(voice @ (ChatVoice::HumanReader | ChatVoice::HumanAvatar)) => voice,
      _ => {
        return Ok(ChatSendResult::Refused(self.person_refusal(format!(
          "A person's own Discord account sends in a person's own voice, not in {}.",
          request.mode.map_or_else(|| "the room's own voice".to_owned(), wire_name)
        ))));
      }
    };
    let prefix = if voice == ChatVoice::HumanAvatar {
      match request.prefix.as_deref().filter(|prefix| !prefix.trim().is_empty()) {
        Some(prefix) => Some(prefix.to_owned()),
        None => {
          return Ok(ChatSendResult::Refused(
            self.person_refusal("A human-avatar send needs a prefix, and this send names none."),
          ));
        }
      }
    } else {
      None
    };
    let Some(road) = self.road_ref() else {
      return Ok(ChatSendResult::Refused(self.person_refusal(POLICY.people.person_road.clone())));
    };
    let Some(account) = request.account_id else {
      return Ok(ChatSendResult::Refused(self.person_refusal(POLICY.people.person_node.clone())));
    };
    let RoomChannel {
      channel_id,
      person_account,
      message_id,
    } = match self.gateway.room_channel(request.room_id, request.reply_to_message_id).await {
      Ok(held) => held,
      Err(failure) => return Err(failure.into()),
    };

    if person_account.is_some_and(|owner| owner != account) {
      return Ok(ChatSendResult::Refused(
        self.person_refusal(fill(&POLICY.people.person_room, &[("room", &request.room_id.to_string())])),
      ));
    }

    if let Some(named) = request.reply_to_message_id
      && message_id.is_none()
    {
      return Ok(ChatSendResult::Refused(self.person_refusal(format!("There is no message {named}."))));
    }

    // The size each file takes is judged before anything is laid on the node, by the judge the deployment's
    // own account's document is held to.
    let (files, missed) = match self.gathered(&request.send).await? {
      Gathered::Files { files, missed } => (files, missed),
      Gathered::Refused(refusal) => return Ok(ChatSendResult::Refused(refusal)),
    };
    let words = Self::words(voice, given, prefix.as_deref());
    let words = match fold {
      Some(fold) => self.dialect.outgoing(&words, fold),
      None => self.dialect.convert(&words).markup,
    };
    let (attached, laying): (Vec<Attached>, Vec<Laying>) = files
      .into_iter()
      .enumerate()
      .map(|(index, file)| {
        let laid = format!("{index}-{}", sha256(&file.bytes));
        let size = file.bytes.len() as u64;
        (
          Attached {
            name: file.name,
            laid: laid.clone(),
            kind: file.kind.to_owned(),
            size,
          },
          Laying {
            laid,
            bytes: file.bytes,
          },
        )
      })
      .unzip();
    let act = PersonAct::Write {
      channel: channel_id,
      text: words,
      reply_to: message_id,
      files: attached,
    };

    let (message, author) = match road.call_laying(account, messenger, act, laying).await {
      PersonAnswer::Done {
        done: Done::Written { message, author },
      } => (message, author),
      PersonAnswer::Done { done } => return Err(format!("a write was answered {done:?}").into()),
      // A refusal the person settles and a failure of this one time both go back as the call's own answer:
      // nothing is retried, and the words say which it was (docs/people.md, 「The credential」).
      PersonAnswer::Refused { reason } | PersonAnswer::Failed { reason } => {
        return Ok(ChatSendResult::Refused(self.person_refusal(reason)));
      }
    };

    // The gateway is what numbers this provider's messages, and it is told the voice the line went out in, the
    // account it went out in and the mark it went behind, which is what lets the echo read back down the socket
    // be known as this provider's own (docs/people.md, 「What comes back down the socket」).
    let numbered = self
      .gateway
      .person_send(&PersonSend {
        room_id: request.room_id,
        message,
        voice: voice_name(voice),
        account: author.unwrap_or_default(),
        prefix,
      })
      .await?;

    Ok(ChatSendResult::Sent(ChatSent {
      message_id: numbered.message_id,
      missed,
    }))
  }

  /// The people one person's own account can write to, each under the number this provider gives them, with the
  /// one-to-one that account already stands in with them.
  pub(super) async fn contacts_of_person(
    &self,
    account: Option<i64>,
    messenger: &ChatMessengerAccount,
  ) -> Result<Vec<ChatContact>, ChatFailure> {
    let Some(road) = self.road_ref() else {
      return Err(POLICY.people.person_road.clone().into());
    };
    let Some(account) = account else {
      return Err(POLICY.people.person_node.clone().into());
    };
    let people = match road.call(account, messenger, PersonAct::Contacts).await {
      PersonAnswer::Done {
        done: Done::Contacts { people },
      } => people,
      PersonAnswer::Done { done } => return Err(format!("a listing was answered {done:?}").into()),
      PersonAnswer::Refused { reason } | PersonAnswer::Failed { reason } => return Err(reason.into()),
    };

    let numbered = self
      .gateway
      .people(&PeopleAsk {
        users: people.iter().map(|row| row.user.clone()).collect(),
        numbers: Vec::new(),
      })
      .await?
      .people;
    let channels: Vec<(String, String)> = people
      .iter()
      .filter_map(|row| row.channel.clone().map(|channel| (channel, row.user.clone())))
      .collect();
    let rooms = if channels.is_empty() {
      Vec::new()
    } else {
      self
        .gateway
        .person_rooms(&PersonRoomsAsk {
          account,
          rooms: channels
            .iter()
            .map(|(channel, user)| PersonRoomAsk {
              channel: channel.clone(),
              user: user.clone(),
              title: String::new(),
              guild: None,
            })
            .collect(),
        })
        .await?
        .rooms
    };

    numbered
      .iter()
      .map(|held| {
        let row = people.iter().find(|row| row.user == held.user);
        let room = row
          .and_then(|row| row.channel.as_deref())
          .and_then(|channel| rooms.iter().find(|held| held.channel == channel))
          .map(|held| held.room_id);

        Ok(ChatContact {
          id: held.number,
          name: named(row.map(|row| row.name.as_str())),
          kind: ChatContactKind::Person,
          room_id: room,
        })
      })
      .collect()
  }

  /// The rooms one person's own account is in, as its resident on the node learnt them: its one-to-ones and its
  /// guilds' text channels, each numbered by the gateway. A guild channel the bot account reads is answered as
  /// `room` answers it; one it does not read, and every one-to-one, with the person's own active voices alone.
  pub(super) async fn rooms_of_person(
    &self,
    account: Option<i64>,
    messenger: &ChatMessengerAccount,
  ) -> Result<Vec<ProviderRoom>, ChatFailure> {
    let Some(road) = self.road_ref() else {
      return Err(POLICY.people.person_road.clone().into());
    };
    let Some(account) = account else {
      return Err(POLICY.people.person_node.clone().into());
    };
    let rooms = match road.call(account, messenger, PersonAct::Rooms).await {
      PersonAnswer::Done {
        done: Done::Rooms { rooms },
      } => rooms,
      PersonAnswer::Done { done } => return Err(format!("a room listing was answered {done:?}").into()),
      PersonAnswer::Refused { reason } | PersonAnswer::Failed { reason } => return Err(reason.into()),
    };

    if rooms.is_empty() {
      return Ok(Vec::new());
    }

    let titles: Vec<String> = rooms
      .iter()
      .map(|row| if row.guild.is_some() { row.name.clone() } else { named(Some(&row.name)) })
      .collect();
    let held = self
      .gateway
      .person_rooms(&PersonRoomsAsk {
        account,
        rooms: rooms
          .iter()
          .zip(&titles)
          .map(|(row, title)| PersonRoomAsk {
            channel: row.channel.clone(),
            user: row.user.clone().unwrap_or_default(),
            title: title.clone(),
            guild: row.guild.clone(),
          })
          .collect(),
      })
      .await?
      .rooms;

    let active = self.active_voices();
    let own: Vec<ChatVoice> = [ChatVoice::HumanReader, ChatVoice::HumanAvatar]
      .into_iter()
      .filter(|voice| active.contains(voice))
      .collect();
    let mut listed = Vec::with_capacity(held.len());
    for held in held {
      if held.bot_reads
        && let Some(room) = self.room(held.room_id).await?
      {
        listed.push(room);
        continue;
      }
      let title = rooms
        .iter()
        .zip(&titles)
        .find(|(row, _)| row.channel == held.channel)
        .map(|(_, title)| title);

      listed.push(ProviderRoom {
        id: held.room_id,
        owns: true,
        identity: None,
        private_to: held.private_to,
        title: title.filter(|title| !title.is_empty()).cloned(),
        modes: Some(own.clone()),
      });
    }
    Ok(listed)
  }

  /// A one-to-one in a person's own account with the contact the number names, numbered as that account's own.
  pub(super) async fn start_as_person(
    &self,
    request: &ChatStartRequest,
    messenger: &ChatMessengerAccount,
  ) -> Result<ChatStartResult, ChatFailure> {
    let ChatStart::OneToOne { contact_id } = request.start else {
      return Ok(ChatStartResult::Refused(self.person_refusal(POLICY.people.person_verb.clone())));
    };
    let Some(road) = self.road_ref() else {
      return Ok(ChatStartResult::Refused(self.person_refusal(POLICY.people.person_road.clone())));
    };
    let Some(account) = request.account_id else {
      return Ok(ChatStartResult::Refused(self.person_refusal(POLICY.people.person_node.clone())));
    };
    let held = self
      .gateway
      .people(&PeopleAsk {
        users: Vec::new(),
        numbers: vec![contact_id],
      })
      .await?
      .people
      .into_iter()
      .next();

    let Some(other) = held.map(|held| held.user) else {
      return Ok(ChatStartResult::NoContact { contact_id });
    };

    let opened = match road.call(account, messenger, PersonAct::Open { user: other }).await {
      PersonAnswer::Done {
        done: Done::Opened {
          channel,
          recipient,
          name,
        },
      } => (channel, recipient, name),
      PersonAnswer::Done { done } => return Err(format!("a start was answered {done:?}").into()),
      PersonAnswer::Refused { reason } => return Ok(ChatStartResult::Refused(self.person_refusal(reason))),
      PersonAnswer::Failed { reason } => return Err(reason.into()),
    };
    let (channel, recipient, name) = opened;
    let title = named(name.as_deref());
    let held = self
      .gateway
      .person_rooms(&PersonRoomsAsk {
        account,
        rooms: vec![PersonRoomAsk {
          channel,
          user: recipient,
          title: title.clone(),
          guild: None,
        }],
      })
      .await?
      .rooms
      .into_iter()
      .next()
      .ok_or("the gateway numbered no room for a one-to-one it was given")?;

    Ok(ChatStartResult::Started(ProviderRoom {
      id: held.room_id,
      owns: true,
      identity: None,
      private_to: held.private_to,
      title: Some(title),
      modes: Some(vec![ChatVoice::HumanReader, ChatVoice::HumanAvatar]),
    }))
  }
}

/// A person Discord gives no name for is named as the deployment's language names an unknown person.
fn named(given: Option<&str>) -> String {
  given
    .filter(|said| !said.trim().is_empty())
    .map_or_else(|| WORDS.unknown_sender.clone(), str::to_owned)
}

/// A voice by its name on the wire, as the store keeps the voice a message went out in.
fn voice_name(voice: ChatVoice) -> String {
  if voice == ChatVoice::HumanAvatar {
    return "human-avatar".to_owned();
  }

  "human-reader".to_owned()
}

/// A voice by the name a person reads it by, for a refusal that names the one a call asked for.
fn wire_name(voice: ChatVoice) -> String {
  serde_json::to_value(voice)
    .ok()
    .and_then(|name| name.as_str().map(str::to_owned))
    .unwrap_or_else(|| format!("{voice:?}"))
}
