//! Discord's REST API as the person's account, and what its answers say.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use crate::person_call::{Attached, ContactRow, Done, PersonAnswer, PersonCall};
use crate::policy::{POLICY, fill};

/// Discord's channel type for a one-to-one.
const DIRECT: i64 = 1;
/// Discord's relationship type for a friend: an account the person accepted, not one they blocked, asked, or
/// were asked by.
const FRIEND: i64 = 0;
/// Discord's JSON error codes for a request or a file larger than it takes.
const TOO_LARGE: [i64; 2] = [40005, 50045];

/// Discord's own sentence in an answer, with the first field error it names where it names one.
pub(super) fn message_of(said: &Value) -> String {
  let message = said.get("message").and_then(Value::as_str).unwrap_or("Discord answered a failure");
  let field = first_error_message(said.get("errors"));
  match field {
    Some(field) if field != message => format!("{message} ({field})"),
    _ => message.to_owned(),
  }
}

fn first_error_message(errors: Option<&Value>) -> Option<String> {
  let errors = errors?;

  if let Some(listed) = errors.get("_errors").and_then(Value::as_array) {
    return listed
      .iter()
      .find_map(|one| one.get("message").and_then(Value::as_str).map(str::to_owned));
  }

  errors.as_object()?.values().find_map(|inner| first_error_message(Some(inner)))
}

/// Every error code a field error of Discord's answer names, wherever it stands.
pub(super) fn error_codes(said: &Value) -> Vec<String> {
  fn walk(value: &Value, found: &mut Vec<String>) {
    match value {
      Value::Object(map) => {
        if let Some(code) = map.get("code").and_then(Value::as_str) {
          found.push(code.to_owned());
        }
        map.values().for_each(|inner| walk(inner, found));
      }
      Value::Array(items) => items.iter().for_each(|inner| walk(inner, found)),
      _ => {}
    }
  }
  let mut found = Vec::new();
  if let Some(errors) = said.get("errors") {
    walk(errors, &mut found);
  }
  found
}

/// Discord's REST API as one account: the address every call goes to, the token that opens the account, and the
/// client name the calls are made as.
pub(super) struct Discord {
  api: String,
  token: String,
  client: String,
  http: reqwest::Client,
  /// Whether Discord refused the token itself, which a kept session answers by signing in again.
  pub(super) token_refused: AtomicBool,
}

impl Discord {
  pub(super) fn new(call: &PersonCall, token: &str) -> Self {
    Self {
      api: call.api.trim_end_matches('/').to_owned(),
      token: token.to_owned(),
      client: call.client.clone(),
      http: reqwest::Client::new(),
      token_refused: AtomicBool::new(false),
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
    let mut request = self.request(method, path);

    if let Some(body) = body {
      request = request.json(&body);
    }

    let (status, said) = self.answered(request).await?;

    if (200..300).contains(&status) {
      return Ok(said);
    }

    Err(self.refused(status, &said))
  }

  /// A request made as the account: its token bare and the client name.
  fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    self
      .http
      .request(method, format!("{}{path}", self.api))
      .header(reqwest::header::AUTHORIZATION, &self.token)
      .header(reqwest::header::USER_AGENT, &self.client)
  }

  /// The status Discord answered a request with and what it said, or the failure of a Discord not reached.
  async fn answered(&self, request: reqwest::RequestBuilder) -> Result<(u16, Value), PersonAnswer> {
    let answer = request
      .send()
      .await
      .map_err(|why| self.failed(&format!("Discord could not be reached: {why}")))?;
    let status = answer.status().as_u16();
    let said: Value = answer.json().await.unwrap_or(Value::Null);

    Ok((status, said))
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
        reason: match retry_after(said) {
          Some(seconds) => {
            fill(&POLICY.people.rate_limited, &[("said", message), ("seconds", &seconds.to_string())])
          }
          None => fill(&POLICY.people.rate_limited_unnamed, &[("said", message)]),
        },
      },
      // A refused token of a kept session is signed in again once; any other is the person's own to settle.
      "401" | "403" => {
        self.token_refused.store(status == "401", Ordering::Relaxed);
        PersonAnswer::Refused {
          reason: fill(&POLICY.people.token_refused, marks),
        }
      }
      code if code.starts_with('4') => PersonAnswer::Refused {
        reason: fill(&POLICY.people.discord_refused, marks),
      },
      _ => self.failed(&format!("Discord answered {status}: {message}")),
    }
  }

  /// Words into the channel, with the files laid in the outbox attached to the same message. A reply points at
  /// the message with `fail_if_not_exists` off, so an answer is never refused whole because the message it was
  /// aimed at has been taken down.
  pub(super) async fn wrote(
    &self,
    channel: &str,
    text: &str,
    reply_to: Option<&str>,
    files: &[Attached],
    outbox: &Path,
  ) -> Result<Done, PersonAnswer> {
    let mut body = json!({ "content": text });

    if let Some(message) = reply_to {
      body["message_reference"] = json!({ "message_id": message, "fail_if_not_exists": false });
    }

    let path = format!("/channels/{channel}/messages");
    let answer = if files.is_empty() {
      self.ask(reqwest::Method::POST, &path, Some(body)).await?
    } else {
      self.attached(channel, body, files, outbox).await?
    };

    Ok(Done::Written {
      message: text_of(&answer, "id"),
      author: answer.get("author").and_then(|author| text_of(author, "id")),
    })
  }

  /// One message carrying files, through the route Discord's own client uploads by: the files are announced
  /// to the channel by name and size, each one's bytes are put to the upload address Discord answers with, and
  /// the message names every uploaded file. A message Discord finds too large is refused naming every file it
  /// carried, with its kind and size.
  async fn attached(
    &self,
    channel: &str,
    mut body: Value,
    files: &[Attached],
    outbox: &Path,
  ) -> Result<Value, PersonAnswer> {
    let mut held = Vec::with_capacity(files.len());

    for file in files {
      let bytes = std::fs::read(outbox.join(&file.laid)).map_err(|why| {
        self.failed(&format!(
          "the {} {} laid for this message could not be read: {}",
          file.kind,
          file.name,
          why.kind()
        ))
      })?;
      held.push(bytes);
    }

    let announced: Vec<Value> = files
      .iter()
      .zip(&held)
      .enumerate()
      .map(|(index, (file, bytes))| {
        json!({ "id": index.to_string(), "filename": file.name, "file_size": bytes.len() })
      })
      .collect();
    let (status, said) = self
      .answered(
        self
          .request(reqwest::Method::POST, &format!("/channels/{channel}/attachments"))
          .json(&json!({ "files": announced })),
      )
      .await?;

    if !(200..300).contains(&status) {
      return Err(self.not_taken(files, status, &said));
    }

    let slots = said.get("attachments").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut attachments = Vec::with_capacity(files.len());

    for (index, (file, bytes)) in files.iter().zip(held).enumerate() {
      // Each upload address is tied to its file by the index it was announced under, answered as a string or
      // a number.
      let slot = slots.iter().find(|slot| match &slot["id"] {
        Value::String(id) => id.parse() == Ok(index),
        id => id.as_u64() == Some(index as u64),
      });
      let (Some(address), Some(uploaded)) = (
        slot.and_then(|slot| text_of(slot, "upload_url")),
        slot.and_then(|slot| text_of(slot, "upload_filename")),
      ) else {
        return Err(
          self.failed(&format!("Discord gave no upload address for the {} {}", file.kind, file.name)),
        );
      };
      // The upload address is signed by Discord itself, so the account's token never goes with it, and the
      // storage behind it refuses a content type it was not signed for, so the type goes empty.
      let put = self
        .http
        .put(address)
        .header(reqwest::header::CONTENT_TYPE, "")
        .header(reqwest::header::USER_AGENT, &self.client)
        .body(bytes)
        .send()
        .await
        .map_err(|why| {
          self.failed(&format!("the {} {} could not be uploaded: {why}", file.kind, file.name))
        })?;

      if !put.status().is_success() {
        return Err(self.failed(&format!(
          "the upload of the {} {} was answered {}",
          file.kind,
          file.name,
          put.status().as_u16()
        )));
      }

      attachments
        .push(json!({ "id": index.to_string(), "filename": file.name, "uploaded_filename": uploaded }));
    }

    if body["content"].as_str().is_some_and(str::is_empty) {
      body.as_object_mut().map(|held| held.remove("content"));
    }
    body["attachments"] = Value::Array(attachments);

    let (status, said) = self
      .answered(
        self
          .request(reqwest::Method::POST, &format!("/channels/{channel}/messages"))
          .json(&body),
      )
      .await?;

    if (200..300).contains(&status) {
      return Ok(said);
    }

    Err(self.not_taken(files, status, &said))
  }

  /// Discord's no to a message carrying files: too large for the account, named by every file it carried with
  /// its kind and size, or any other refusal in Discord's own words.
  fn not_taken(&self, files: &[Attached], status: u16, said: &Value) -> PersonAnswer {
    let code = said.get("code").and_then(Value::as_i64);

    // Discord answers past what the account may upload 413, or 400 with its code 40005 or 50045.
    if status == 413 || code.is_some_and(|code| TOO_LARGE.contains(&code)) {
      let named: Vec<String> = files
        .iter()
        .map(|file| format!("{} {}, {} bytes", file.kind, file.name, file.size))
        .collect();
      let message = said.get("message").and_then(Value::as_str).unwrap_or("Request entity too large");

      return PersonAnswer::Refused {
        reason: fill(&POLICY.people.files_too_large, &[("files", &named.join("; ")), ("said", message)]),
      };
    }

    self.refused(status, said)
  }

  /// The people the account can write to: the ones its own one-to-one channels are with, and its friends beside
  /// them, each once, each with the channel that already stands.
  pub(super) async fn contacts(&self) -> Result<Done, PersonAnswer> {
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
  pub(super) async fn opened(&self, user: &str) -> Result<Done, PersonAnswer> {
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

/// The name a Discord user object carries: their display name, else their username.
pub(crate) fn given_name(person: &Value) -> Option<&str> {
  ["global_name", "username"]
    .iter()
    .find_map(|key| person.get(*key).and_then(Value::as_str))
}

/// The name Discord gives a person: their display name, else their username, else nothing at all, which the
/// service answers with the unknown-sender name of the deployment's language.
fn name_of(person: &Value) -> String {
  given_name(person).unwrap_or_default().to_owned()
}

/// The seconds Discord asked for before a call is made again, rounded up; none where its answer names none.
pub(super) fn retry_after(said: &Value) -> Option<u64> {
  let named = said.get("retry_after")?;

  named
    .as_u64()
    .or_else(|| named.as_f64().filter(|seconds| *seconds >= 0.0).map(|seconds| seconds.ceil() as u64))
}
