//! The program a person's node runs (docs/people.md, 「The program on the node」): the call its environment
//! carries, that act done against Discord's REST API with the token the call hands it, and one answer printed and
//! written. It opens no socket, keeps no session and holds nothing of its own between runs: the token a call
//! carries is the whole credential, and each call is one short exchange with Discord.
//!
//! Every request is the endpoint Discord documents for a client acting as its own account, with the account's
//! token bare in the authorization header (docs/discord.md, 「The owner's account」) and nothing of the service
//! around it, so what leaves a person's machine reads off Discord's own page.

use std::path::Path;

use serde_json::{Value, json};

use crate::person_call::{
  CALL_VARIABLE, ContactRow, Done, FOLDER_VARIABLE, PersonAct, PersonAnswer, PersonCall,
};
use crate::person_road::printed;
use crate::policy::{POLICY, fill};

/// Discord's channel type for a one-to-one.
const DIRECT: i64 = 1;
/// Discord's relationship type for a friend: an account the person accepted, not one they blocked, asked, or
/// were asked by.
const FRIEND: i64 = 0;

/// One run: the call read, its act done, the answer written and printed. The exit code is always none of the
/// answer's business — what the service reads is the answer, so a run that could not act still ends with one.
pub async fn main_entry() {
  let folder = std::env::var(FOLDER_VARIABLE).unwrap_or_default();
  let answer = match std::env::var(CALL_VARIABLE) {
    Ok(carried) => match PersonCall::decoded(&carried) {
      Ok(call) => run(&call).await,
      Err(why) => PersonAnswer::Failed { reason: why },
    },
    Err(_) => PersonAnswer::Failed {
      reason: format!("{CALL_VARIABLE} names no call, and this program does nothing without one."),
    },
  };

  println!("{}", written(Path::new(&folder), &answer));
}

/// The answer written into the account's folder, where the service reads it back when the run's own output was
/// cut short, and the line it prints for a run that is read whole.
pub fn written(folder: &Path, answer: &PersonAnswer) -> String {
  if !folder.as_os_str().is_empty() {
    let path = folder.join(&POLICY.people.answer_file);

    if let Some(holding) = path.parent() {
      let _ = std::fs::create_dir_all(holding);
    }
    let _ = crate::private_file::write_whole(&path, serde_json::to_string(answer).unwrap_or_default());
  }

  printed(answer)
}

/// The act the call names, done as the account it hands. A run takes nothing from the node but what its
/// environment hands it.
pub async fn run(call: &PersonCall) -> PersonAnswer {
  let discord = Discord::new(call);
  let done = match &call.act {
    PersonAct::Write {
      channel,
      text,
      reply_to,
    } => discord.wrote(channel, text, reply_to.as_deref()).await,
    PersonAct::Contacts => discord.contacts().await,
    PersonAct::Open { user } => discord.opened(user).await,
  };

  match done {
    Ok(done) => PersonAnswer::Done { done },
    Err(answer) => answer,
  }
}

/// Discord's REST API as one account: the address every call goes to, the token that opens the account, and the
/// client name the calls are made as.
struct Discord {
  api: String,
  token: String,
  client: String,
  http: reqwest::Client,
}

impl Discord {
  fn new(call: &PersonCall) -> Self {
    Self {
      api: call.api.trim_end_matches('/').to_owned(),
      token: call.token.clone(),
      client: call.client.clone(),
      http: reqwest::Client::new(),
    }
  }

  /// One call, made as the account. Discord's own words answer a refusal; a rate limit and a failure of its own
  /// are of this one time, and nothing is asked again within the run.
  async fn ask(
    &self,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
  ) -> Result<Value, PersonAnswer> {
    let mut request = self
      .http
      .request(method, format!("{}{path}", self.api))
      .header(reqwest::header::AUTHORIZATION, &self.token)
      .header(reqwest::header::USER_AGENT, &self.client);

    if let Some(body) = body {
      request = request.json(&body);
    }

    let answer = request
      .send()
      .await
      .map_err(|why| self.failed(&format!("Discord could not be reached: {why}")))?;
    let status = answer.status();
    let said: Value = answer.json().await.unwrap_or(Value::Null);

    if status.is_success() {
      return Ok(said);
    }

    Err(self.refused(status.as_u16(), &said))
  }

  fn failed(&self, why: &str) -> PersonAnswer {
    PersonAnswer::Failed {
      reason: fill(&POLICY.people.discord_failed, &[("why", why)]),
    }
  }

  /// What Discord said no to, in its own words, told as the account's to settle or as this one time's failure.
  fn refused(&self, status: u16, said: &Value) -> PersonAnswer {
    let message = said.get("message").and_then(Value::as_str).unwrap_or("Discord answered a failure");
    let status = status.to_string();
    let marks = &[("status", status.as_str()), ("said", message)];

    match status.as_str() {
      // Discord asked for a wait, named in seconds, and the account's calls keep to their own pace besides it.
      "429" => PersonAnswer::Failed {
        reason: fill(&POLICY.people.rate_limited, &[("said", message), ("seconds", &retry_after(said))]),
      },
      // The token is the person's own to settle; nothing about the account is held between calls, since each one
      // carries whatever token is set by then.
      "401" | "403" => PersonAnswer::Refused {
        reason: fill(&POLICY.people.token_refused, marks),
      },
      code if code.starts_with('4') => PersonAnswer::Refused {
        reason: fill(&POLICY.people.discord_refused, marks),
      },
      _ => self.failed(&format!("Discord answered {status}: {message}")),
    }
  }

  /// Words into the channel. A reply points at the message with `fail_if_not_exists` off, so an answer is never
  /// refused whole because the message it was aimed at has been taken down.
  async fn wrote(&self, channel: &str, text: &str, reply_to: Option<&str>) -> Result<Done, PersonAnswer> {
    let mut body = json!({ "content": text });

    if let Some(message) = reply_to {
      body["message_reference"] = json!({ "message_id": message, "fail_if_not_exists": false });
    }

    let answer = self
      .ask(reqwest::Method::POST, &format!("/channels/{channel}/messages"), Some(body))
      .await?;

    Ok(Done::Written {
      message: text_of(&answer, "id"),
      author: answer.get("author").and_then(|author| text_of(author, "id")),
    })
  }

  /// The people the account can write to: the ones its own one-to-one channels are with, and its friends beside
  /// them, each once, each with the channel that already stands.
  async fn contacts(&self) -> Result<Done, PersonAnswer> {
    let mut people = self.written_to().await?;

    for row in self.relationships().await? {
      if !people.iter().any(|held| held.user == row.user) {
        people.push(row);
      }
    }

    Ok(Done::Contacts { people })
  }

  /// The account's own one-to-one channels, each with the person it is with.
  async fn written_to(&self) -> Result<Vec<ContactRow>, PersonAnswer> {
    let answer = self.ask(reqwest::Method::GET, "/users/@me/channels", None).await?;

    Ok(
      answer
        .as_array()
        .into_iter()
        .flatten()
        .filter(|channel| channel.get("type").and_then(Value::as_i64) == Some(DIRECT))
        .filter_map(|channel| {
          let channel_id = text_of(channel, "id")?;

          Some(ContactRow {
            user: text_of(recipient_of(channel)?, "id")?,
            name: name_of(recipient_of(channel)?),
            channel: Some(channel_id),
          })
        })
        .collect(),
    )
  }

  /// The account's friends, each with the name the person gave them, and no channel of its own: a friendship
  /// names nothing's channel, and a person with both a friendship and a channel is named by the channel.
  async fn relationships(&self) -> Result<Vec<ContactRow>, PersonAnswer> {
    let answer = match self.ask(reqwest::Method::GET, "/users/@me/relationships", None).await {
      Ok(answer) => answer,
      // An account with no friends answers an empty list, and one whose token carries no reading of them is not
      // a reason to say it has no people to write to: its channels are already held.
      Err(_) => return Ok(Vec::new()),
    };

    Ok(
      answer
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row.get("type").and_then(Value::as_i64) == Some(FRIEND))
        .filter_map(|row| {
          let person = row.get("user").unwrap_or(row);

          Some(ContactRow {
            user: text_of(person, "id")?,
            name: text_of(row, "nickname").unwrap_or_else(|| name_of(person)),
            channel: None,
          })
        })
        .collect(),
    )
  }

  /// The one-to-one with the account: the channel that stands, else one opened with no line.
  async fn opened(&self, user: &str) -> Result<Done, PersonAnswer> {
    if let Some(stands) = self.written_to().await?.into_iter().find(|held| held.user == user)
      && let Some(channel) = stands.channel
    {
      return Ok(Done::Opened {
        channel,
        recipient: user.to_owned(),
        name: (!stands.name.is_empty()).then_some(stands.name),
      });
    }

    let channel = self
      .ask(reqwest::Method::POST, "/users/@me/channels", Some(json!({ "recipient_id": user })))
      .await?;
    let channel_id =
      text_of(&channel, "id").ok_or_else(|| self.failed("Discord answered a channel with no id."))?;

    Ok(Done::Opened {
      channel: channel_id,
      recipient: user.to_owned(),
      name: recipient_of(&channel).map(name_of).filter(|said| !said.is_empty()),
    })
  }
}

/// The person a one-to-one channel is with: its one recipient, where it names exactly one. A channel of several
/// is nobody's one-to-one.
fn recipient_of(channel: &Value) -> Option<&Value> {
  let mut recipients = channel.get("recipients").and_then(Value::as_array)?.iter();
  let one = recipients.next()?;

  recipients.next().is_none().then_some(one)
}

/// The text a value holds under a key, where it holds one that is not empty.
fn text_of(value: &Value, key: &str) -> Option<String> {
  value
    .get(key)
    .and_then(Value::as_str)
    .filter(|text| !text.is_empty())
    .map(str::to_owned)
}

/// The name Discord gives a person: their display name, else their username, else nothing at all, which the
/// service answers with the unknown-sender name of the deployment's language.
fn name_of(person: &Value) -> String {
  person
    .get("global_name")
    .and_then(Value::as_str)
    .or_else(|| person.get("username").and_then(Value::as_str))
    .unwrap_or_default()
    .to_owned()
}

/// The seconds Discord asked for before a call is made again.
fn retry_after(said: &Value) -> String {
  said.get("retry_after").and_then(Value::as_f64).map_or_else(
    || {
      said
        .get("retry_after")
        .and_then(Value::as_i64)
        .map_or_else(|| "a little".to_owned(), |seconds| seconds.to_string())
    },
    |seconds| seconds.ceil().to_string(),
  )
}
