//! The program a person's node runs (docs/people.md, 「The program on the node」): the call its environment
//! carries, that act done against Discord's REST API as the person's account, and one answer printed and
//! written. The account's session, the token its sign-in was answered with, stands in the account's folder on
//! the node and nowhere else; a run signs the account in where the folder holds none for the sign-in it is
//! handed. A pump starts the account's resident where none of its own program beats, ending one of another
//! release, and hands the lines it read
//! (`person_resident`).
//!
//! Every request is the endpoint Discord documents for a client acting as its own account, with the account's
//! token bare in the authorization header, as Discord takes a user token, and nothing of the service
//! around it, so what leaves a person's machine reads off Discord's own page.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::person_call::{
  Attached, CALL_VARIABLE, ContactRow, Done, FOLDER_VARIABLE, HeardLine, PersonAct, PersonAnswer,
  PersonCall, RoomRow, SignIn,
};
use crate::person_road::{printed, sha256};
use crate::policy::{POLICY, fill};

/// Discord's channel type for a one-to-one.
const DIRECT: i64 = 1;
/// Discord's relationship type for a friend: an account the person accepted, not one they blocked, asked, or
/// were asked by.
const FRIEND: i64 = 0;
/// Discord's JSON error codes for a request or a file larger than it takes.
const TOO_LARGE: [i64; 2] = [40005, 50045];
/// The word a run is started with to be the account's resident in place of one call.
pub const RESIDENT_WORD: &str = "resident";

/// One run: the call read, its act done, the answer written and printed. The exit code is always none of the
/// answer's business — what the service reads is the answer, so a run that could not act still ends with one.
/// A run started with the resident's word is the account's resident, reading until it stands down.
pub async fn main_entry() {
  let mut words = std::env::args().skip(1);

  if words.next().as_deref() == Some(RESIDENT_WORD) {
    let folder = PathBuf::from(words.next().unwrap_or_default());
    crate::person_resident::main_entry(&folder).await;
    return;
  }

  let folder = std::env::var(FOLDER_VARIABLE).unwrap_or_default();
  let answer = match std::env::var(CALL_VARIABLE) {
    _ if folder.is_empty() => PersonAnswer::Failed {
      reason: format!(
        "{FOLDER_VARIABLE} names no account folder, and this program keeps nothing without one."
      ),
    },
    Ok(carried) => match PersonCall::decoded(&carried) {
      Ok(call) => run(&call, Path::new(&folder)).await,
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

/// The seconds since the epoch, now.
pub fn now_seconds() -> u64 {
  SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// The act the call names, done as the account its sign-in opens. A run takes nothing from the node but what its
/// environment hands it and the account's own folder. Where Discord refuses the token of a session the folder
/// kept, the session is dropped and the account signed in once again for the same act.
pub async fn run(call: &PersonCall, folder: &Path) -> PersonAnswer {
  if call.act == PersonAct::Stop {
    return stopped(folder);
  }

  let mut session = Session::new(folder, &call.sign_in);
  let mut token = match session.token(call).await {
    Ok(token) => token,
    Err(answer) => return answer,
  };

  for again in [true, false] {
    let discord = Discord::new(call, &token);

    match act(&discord, call, folder).await {
      Err(_) if again && session.kept && discord.token_refused.load(Ordering::Relaxed) => {
        session.forget();
        token = match session.token(call).await {
          Ok(token) => token,
          Err(answer) => return answer,
        };
      }
      Ok(done) => return PersonAnswer::Done { done },
      Err(answer) => return answer,
    }
  }

  PersonAnswer::Failed {
    reason: fill(
      &POLICY.people.discord_failed,
      &[("why", "the account signed in again and was refused again")],
    ),
  }
}

/// One act done as the account.
async fn act(discord: &Discord, call: &PersonCall, folder: &Path) -> Result<Done, PersonAnswer> {
  match &call.act {
    PersonAct::Write {
      channel,
      text,
      reply_to,
      files,
    } => {
      let outbox = folder.join(&POLICY.people.outbox_folder);
      let written = discord.wrote(channel, text, reply_to.as_deref(), files, &outbox).await;
      // The outbox holds this write's files alone once it is done, whatever came of it, and any a run that never
      // started left behind.
      cleared(&outbox);
      written
    }
    PersonAct::Contacts => discord.contacts().await,
    PersonAct::Open { user } => discord.opened(user).await,
    PersonAct::Pump { taken, read } => pumped(call, folder, taken, read).await,
    PersonAct::Rooms => rooms_learnt(folder),
    PersonAct::Stop => Ok(Done::Stopped),
  }
}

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
struct Session {
  folder: PathBuf,
  sign_in: SignIn,
  /// Whether the token this run took is one the folder kept, which a refusal may drop.
  kept: bool,
}

impl Session {
  fn new(folder: &Path, sign_in: &SignIn) -> Self {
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

  fn forget(&self) {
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
  async fn token(&mut self, call: &PersonCall) -> Result<String, PersonAnswer> {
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

/// Discord's own sentence in an answer, with the first field error it names where it names one.
fn message_of(said: &Value) -> String {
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
fn error_codes(said: &Value) -> Vec<String> {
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

/// What the resident is to read with, written for it by each pump: the socket, and the name it is read as.
#[derive(Serialize, Deserialize)]
pub struct ResidentSettings {
  pub socket: String,
  pub client: String,
  /// The guild channels whose people's words are read, beside the account's own words everywhere.
  #[serde(default)]
  pub read: Vec<String>,
}

/// The resident's own state, which it writes at each beat.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResidentState {
  pub pid: u32,
  pub beat: u64,
  pub connected: bool,
  #[serde(default)]
  pub reason: Option<String>,
  #[serde(default)]
  pub user: Option<String>,
  /// The SHA-256 of the program the resident runs, empty for a resident of a release that wrote none.
  #[serde(default)]
  pub program: String,
}

/// The SHA-256 of the program running now, empty where its file cannot be read.
pub fn program_digest() -> String {
  std::env::current_exe()
    .and_then(std::fs::read)
    .map(|bytes| crate::person_road::sha256(&bytes))
    .unwrap_or_default()
}

/// Whether a resident stands that a pump of `program` leaves be: one beating lately and running the same program.
/// One of another release is replaced, and stands down once the new one takes the folder over.
pub fn resident_stands(state: Option<&ResidentState>, program: &str) -> bool {
  state.is_some_and(|state| beating(state) && state.program == program)
}

/// Whether a resident's beat is recent enough that it is taken to run still.
fn beating(state: &ResidentState) -> bool {
  now_seconds().saturating_sub(state.beat) < POLICY.people.beat_stale_seconds
}

/// The file the resident's settings stand in.
pub const SETTINGS_FILE: &str = "resident-settings.json";

/// The resident's state as its file holds it, where it does.
pub fn resident_state(folder: &Path) -> Option<ResidentState> {
  let text = std::fs::read_to_string(folder.join(&POLICY.people.resident_file)).ok()?;
  serde_json::from_str(&text).ok()
}

/// The lines waiting in the account's folder, oldest first, at most `limit` of them.
pub fn waiting_lines(folder: &Path, limit: usize) -> Vec<HeardLine> {
  let heard = folder.join(&POLICY.people.heard_folder);
  let mut names: Vec<String> = std::fs::read_dir(&heard)
    .into_iter()
    .flatten()
    .flatten()
    .filter_map(|entry| entry.file_name().into_string().ok())
    .filter(|name| name.ends_with(".json"))
    .collect();
  names.sort();

  names
    .into_iter()
    .take(limit)
    .filter_map(|name| {
      let text = std::fs::read_to_string(heard.join(&name)).ok()?;
      let mut line: HeardLine = serde_json::from_str(&text).ok()?;
      line.name = name;
      Some(line)
    })
    .collect()
}

/// One pump: the lines the service let go removed, the resident's settings written, the stamp of this pump
/// left, the resident started where none beats, and the lines read since taken, waiting a while for one.
async fn pumped(
  call: &PersonCall,
  folder: &Path,
  taken: &[String],
  read: &[String],
) -> Result<Done, PersonAnswer> {
  let heard = folder.join(&POLICY.people.heard_folder);
  let _ = std::fs::create_dir_all(&heard);

  for name in taken {
    if !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.') {
      let _ = std::fs::remove_file(heard.join(name));
    }
  }

  let settings = ResidentSettings {
    socket: call.socket.clone(),
    client: call.client.clone(),
    read: read.to_vec(),
  };
  let _ = crate::private_file::write_whole(
    &folder.join(SETTINGS_FILE),
    serde_json::to_string(&settings).unwrap_or_default(),
  );
  let _ = std::fs::write(folder.join(&POLICY.people.pumped_file), now_seconds().to_string());
  let _ = std::fs::remove_file(folder.join(&POLICY.people.stop_file));

  let program = program_digest();
  let state = resident_state(folder);

  if !resident_stands(state.as_ref(), &program) {
    if let Some(state) = state.as_ref().filter(|state| beating(state)) {
      crate::person_resident::end(state.pid);
    }
    crate::person_resident::start(folder).map_err(|why| PersonAnswer::Failed {
      reason: fill(&POLICY.people.resident_failed, &[("why", &why)]),
    })?;
  }

  let deadline = tokio::time::Instant::now() + Duration::from_secs(POLICY.people.pump_wait_seconds);
  let mut lines = waiting_lines(folder, POLICY.people.pump_lines);

  while lines.is_empty() && tokio::time::Instant::now() < deadline {
    tokio::time::sleep(Duration::from_millis(500)).await;
    lines = waiting_lines(folder, POLICY.people.pump_lines);
  }

  let state = resident_state(folder).unwrap_or_default();

  Ok(Done::Heard {
    lines,
    connected: state.connected,
    reason: state.reason,
    user: state.user,
  })
}

/// The rooms the account is in, as the resident last wrote them into the folder; none learnt yet is a failure
/// of this one time, since the resident writes them once its socket is ready.
fn rooms_learnt(folder: &Path) -> Result<Done, PersonAnswer> {
  let text =
    std::fs::read_to_string(folder.join(&POLICY.people.rooms_file)).map_err(|_| PersonAnswer::Failed {
      reason: POLICY.people.rooms_unknown.clone(),
    })?;
  let rooms: Vec<RoomRow> = serde_json::from_str(&text).map_err(|why| PersonAnswer::Failed {
    reason: format!("the rooms the resident wrote could not be read: {why}"),
  })?;

  Ok(Done::Rooms { rooms })
}

/// Every file in the outbox removed, the folder left standing for the next write.
fn cleared(outbox: &Path) {
  let Ok(entries) = std::fs::read_dir(outbox) else {
    return;
  };

  for entry in entries.flatten() {
    let _ = std::fs::remove_file(entry.path());
  }
}

/// The resident told to stand down: the word left in its folder, which it reads at its next beat.
fn stopped(folder: &Path) -> PersonAnswer {
  if !folder.as_os_str().is_empty() {
    let _ = std::fs::create_dir_all(folder);
    let _ = std::fs::write(folder.join(&POLICY.people.stop_file), now_seconds().to_string());
  }

  PersonAnswer::Done {
    done: Done::Stopped,
  }
}

/// Discord's REST API as one account: the address every call goes to, the token that opens the account, and the
/// client name the calls are made as.
struct Discord {
  api: String,
  token: String,
  client: String,
  http: reqwest::Client,
  /// Whether Discord refused the token itself, which a kept session answers by signing in again.
  token_refused: AtomicBool,
}

impl Discord {
  fn new(call: &PersonCall, token: &str) -> Self {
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
  async fn wrote(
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

/// The seconds Discord asked for before a call is made again, rounded up; none where its answer names none.
fn retry_after(said: &Value) -> Option<u64> {
  let named = said.get("retry_after")?;

  named
    .as_u64()
    .or_else(|| named.as_f64().filter(|seconds| *seconds >= 0.0).map(|seconds| seconds.ceil() as u64))
}
