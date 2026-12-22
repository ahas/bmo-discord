//! The sign-in a run acts with (docs/people.md, 「The credential」): the session the account's folder keeps, a
//! sign-in held up, and Discord's login and second step.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::discord::{error_codes, message_of, retry_after};
use super::now_seconds;
use crate::person_call::{PersonAnswer, PersonCall, SignIn};
use crate::person_road::sha256;
use crate::policy::{POLICY, fill};

/// The session an account's folder keeps: the token Discord answered a sign-in with, and the sign-in it was
/// answered for, so a person who sets another login is signed in again.
#[derive(Serialize, Deserialize)]
struct KeptSession {
  token: String,
  of: String,
}

/// A sign-in held up: what it was held for, why, and until when, where only time lets it go.
#[derive(Serialize, Deserialize)]
struct Held {
  of: String,
  reason: String,
  #[serde(default)]
  until: Option<u64>,
}

/// The account's session in its folder, opened for a call's sign-in.
pub(super) struct Session {
  folder: PathBuf,
  sign_in: SignIn,
  /// Whether the token this run took is one the folder kept, which a refusal may drop.
  pub(super) kept: bool,
}

impl Session {
  pub(super) fn new(folder: &Path, sign_in: &SignIn) -> Self {
    Self {
      folder: folder.to_owned(),
      sign_in: sign_in.clone(),
      kept: false,
    }
  }

  fn file(&self, name: &str) -> PathBuf {
    self.folder.join(name)
  }

  /// What a sign-in is known by: the digest of its login and password, never the values.
  fn login_digest(&self) -> String {
    let login = self.sign_in.login.as_deref().unwrap_or_default();
    let password = self.sign_in.password.as_deref().unwrap_or_default();
    sha256(format!("login\0{login}\0{password}").as_bytes())
  }

  /// What a sign-in with its code is known by.
  fn whole_digest(&self) -> String {
    let code = self.sign_in.code.as_deref().unwrap_or_default();
    sha256(format!("{}\0{code}", self.login_digest()).as_bytes())
  }

  fn read<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
    let text = std::fs::read_to_string(self.file(name)).ok()?;
    serde_json::from_str(&text).ok()
  }

  fn keep(&self, token: &str, of: &str) {
    let _ = std::fs::create_dir_all(&self.folder);
    let kept = KeptSession {
      token: token.to_owned(),
      of: of.to_owned(),
    };
    let _ = crate::private_file::write_whole(
      &self.file(&POLICY.people.session_file),
      serde_json::to_string(&kept).unwrap_or_default(),
    );
    let _ = std::fs::remove_file(self.file(&POLICY.people.held_file));
  }

  pub(super) fn forget(&self) {
    let _ = std::fs::remove_file(self.file(&POLICY.people.session_file));
  }

  /// The sign-in held up, answered as the refusal it was held with: until its time where it has one, else until
  /// the sign-in changes.
  fn hold(&self, reason: String, for_seconds: Option<u64>) -> PersonAnswer {
    let _ = std::fs::create_dir_all(&self.folder);
    let held = Held {
      of: self.whole_digest(),
      reason: reason.clone(),
      until: for_seconds.map(|seconds| now_seconds() + seconds),
    };
    let _ = crate::private_file::write_whole(
      &self.file(&POLICY.people.held_file),
      serde_json::to_string(&held).unwrap_or_default(),
    );
    PersonAnswer::Refused { reason }
  }

  /// The token the act goes with: a token the sign-in sets itself, else the session the folder keeps for this
  /// sign-in, else one Discord answers a sign-in with now. A sign-in held up for the same values is answered with
  /// what held it, and Discord is not asked.
  pub(super) async fn token(&mut self, call: &PersonCall) -> Result<String, PersonAnswer> {
    if let Some(token) = self.sign_in.token.clone() {
      let of = sha256(format!("token\0{token}").as_bytes());

      if self.read::<KeptSession>(&POLICY.people.session_file).is_none_or(|kept| kept.of != of) {
        self.keep(&token, &of);
      }
      self.kept = false;
      return Ok(token);
    }

    if let Some(kept) = self.read::<KeptSession>(&POLICY.people.session_file)
      && kept.of == self.login_digest()
    {
      self.kept = true;
      return Ok(kept.token);
    }

    if let Some(held) = self.read::<Held>(&POLICY.people.held_file)
      && held.of == self.whole_digest()
      && held.until.is_none_or(|until| now_seconds() < until)
    {
      return Err(PersonAnswer::Refused {
        reason: fill(&POLICY.people.held, &[("reason", &held.reason)]),
      });
    }

    let token = SignInCalls::new(call).signed_in(self).await?;
    self.kept = false;
    Ok(token)
  }
}

/// Discord's sign-in, asked as a client signing an account in: the login and password, then the code where the
/// account asks for one.
struct SignInCalls {
  api: String,
  client: String,
  http: reqwest::Client,
}

/// How long a sign-in Discord answered with a wait of its own is held: a login from a new place waits for the
/// person's approval in the mail, and a captcha or another refusal is not asked again within the hour.
const NEW_PLACE_HELD: u64 = 600;
const REFUSAL_HELD: u64 = 3600;

impl SignInCalls {
  fn new(call: &PersonCall) -> Self {
    Self {
      api: call.api.trim_end_matches('/').to_owned(),
      client: call.client.clone(),
      http: reqwest::Client::new(),
    }
  }

  async fn post(&self, path: &str, body: &Value) -> Result<(u16, Value), PersonAnswer> {
    let answer = self
      .http
      .post(format!("{}{path}", self.api))
      .header(reqwest::header::USER_AGENT, &self.client)
      .json(body)
      .send()
      .await
      .map_err(|why| PersonAnswer::Failed {
        reason: fill(
          &POLICY.people.discord_failed,
          &[("why", &format!("Discord could not be reached: {why}"))],
        ),
      })?;
    let status = answer.status().as_u16();
    let said: Value = answer.json().await.unwrap_or(Value::Null);
    Ok((status, said))
  }

  /// The account signed in, its session kept, and its token answered; or the refusal Discord's answer comes to,
  /// held where asking again could not answer otherwise.
  async fn signed_in(&self, session: &Session) -> Result<String, PersonAnswer> {
    let login = json!({
      "login": session.sign_in.login.clone().unwrap_or_default(),
      "password": session.sign_in.password.clone().unwrap_or_default(),
      "undelete": false,
    });
    let (status, said) = self.post("/auth/login", &login).await?;

    if let Some(token) = said.get("token").and_then(Value::as_str).filter(|token| !token.is_empty()) {
      session.keep(token, &session.login_digest());
      return Ok(token.to_owned());
    }

    if (200..300).contains(&status) && said.get("mfa").and_then(Value::as_bool) == Some(true) {
      return self.second_factor(session, &said).await;
    }

    Err(self.refusal(session, status, &said))
  }

  /// The second step Discord asks of an account with two-factor sign-in: the code the sign-in holds, or one asked
  /// for by text message, or the person told to type the authenticator app's.
  async fn second_factor(&self, session: &Session, said: &Value) -> Result<String, PersonAnswer> {
    let ticket = said.get("ticket").and_then(Value::as_str).unwrap_or_default();
    let totp = said.get("totp").and_then(Value::as_bool) == Some(true);
    let sms = said.get("sms").and_then(Value::as_bool) == Some(true);

    let Some(code) = session.sign_in.code.clone() else {
      if sms && !totp {
        let (_, sent) = self.post("/auth/mfa/sms/send", &json!({ "ticket": ticket })).await?;
        let phone = sent.get("phone").and_then(Value::as_str).unwrap_or("?");
        return Err(session.hold(fill(&POLICY.people.code_sent, &[("phone", phone)]), None));
      }
      return Err(session.hold(POLICY.people.code_needed.clone(), None));
    };

    let path = if totp { "/auth/mfa/totp" } else { "/auth/mfa/sms" };
    let (status, answered) = self.post(path, &json!({ "code": code, "ticket": ticket })).await?;

    if let Some(token) = answered.get("token").and_then(Value::as_str).filter(|token| !token.is_empty()) {
      session.keep(token, &session.login_digest());
      return Ok(token.to_owned());
    }

    if status == 429 {
      return Err(self.refusal(session, status, &answered));
    }

    let message = message_of(&answered);
    Err(session.hold(fill(&POLICY.people.code_wrong, &[("said", &message)]), None))
  }

  /// What Discord's refusal of a login comes to.
  fn refusal(&self, session: &Session, status: u16, said: &Value) -> PersonAnswer {
    let message = message_of(said);

    if said.get("captcha_key").is_some() || said.get("captcha_sitekey").is_some() {
      return session.hold(fill(&POLICY.people.captcha, &[("said", &message)]), Some(REFUSAL_HELD));
    }

    let codes = error_codes(said);

    if codes.iter().any(|code| code.contains("VERIFICATION")) {
      return session.hold(POLICY.people.new_place.clone(), Some(NEW_PLACE_HELD));
    }

    if codes.iter().any(|code| code.contains("INVALID") || code.contains("PASSWORD")) {
      return session.hold(fill(&POLICY.people.login_wrong, &[("said", &message)]), None);
    }

    if status == 429 {
      let held_for = retry_after(said).unwrap_or(POLICY.people.rate_limit_hold_seconds).max(1);
      return session.hold(
        fill(&POLICY.people.rate_limited, &[("said", &message), ("seconds", &held_for.to_string())]),
        Some(held_for),
      );
    }

    if (400..500).contains(&status) {
      let status = status.to_string();
      return session.hold(
        fill(&POLICY.people.discord_refused, &[("status", &status), ("said", &message)]),
        Some(REFUSAL_HELD),
      );
    }

    PersonAnswer::Failed {
      reason: fill(
        &POLICY.people.discord_failed,
        &[("why", &format!("Discord answered {status}: {message}"))],
      ),
    }
  }
}
