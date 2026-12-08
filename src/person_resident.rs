//! The account's resident on the person's node (docs/people.md, 「Reading」): the program started again as a
//! process of its own that outlives the run, holding Discord's socket open as the person's account and laying
//! into the account's folder, where the next pump takes them, each line said in one of the account's
//! one-to-ones, each line the account itself says in a guild, and each line said in a guild channel the pump
//! names to be read. It writes its beat and the rooms it learnt into the folder, and stands down when told to,
//! when another resident took its place, or when no pump came for a while.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use crate::person_call::{HeardKind, HeardLine, RoomRow};
use crate::person_run::{ResidentSettings, ResidentState, SETTINGS_FILE, now_seconds, resident_state};
use crate::policy::{POLICY, fill};

/// Discord's socket opcodes the resident speaks.
const DISPATCH: u64 = 0;
const HEARTBEAT: u64 = 1;
const IDENTIFY: u64 = 2;
const RECONNECT: u64 = 7;
const INVALID_SESSION: u64 = 9;
const HELLO: u64 = 10;
/// Asks Discord's socket for the events of many guilds at once, which a guild past the large threshold sends a
/// user account only once asked.
const GUILD_SUBSCRIPTIONS_BULK: u64 = 37;
/// The close Discord answers a token it does not take with.
const AUTHENTICATION_FAILED: u16 = 4004;
/// Discord's channel types for a one-to-one, and for a guild's text and announcement channels.
const DIRECT: u64 = 1;
const GROUP_DIRECT: u64 = 3;
const GUILD_TEXT: u64 = 0;
const GUILD_ANNOUNCEMENT: u64 = 5;

/// The resident started for an account's folder, so it outlives the run that starts it.
pub fn start(folder: &Path) -> Result<(), String> {
  let program =
    std::env::current_exe().map_err(|why| format!("the program's own path is unknown: {why}"))?;
  let program = program.to_string_lossy().into_owned();
  let folder_text = folder.to_string_lossy().into_owned();
  let account = unit_name(folder);
  let marks = [
    ("program", program.as_str()),
    ("folder", folder_text.as_str()),
    ("account", account.as_str()),
  ];

  if cfg!(windows) {
    let line = fill(&POLICY.people.resident_powershell, &marks);
    return started(
      std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &line])
        .current_dir(folder),
    );
  }

  let first = filled(&POLICY.people.resident_linux, &marks);
  let Err(why) = started_words(&first, folder) else {
    return Ok(());
  };
  let fallback = filled(&POLICY.people.resident_linux_fallback, &marks);
  started_words(&fallback, folder).map_err(|other| format!("{why}; {other}"))
}

/// A resident of another release ended by its process number, so a pump can start this release's in its place;
/// a process already gone is no failure.
pub fn end(pid: u32) {
  if pid == 0 || pid == std::process::id() {
    return;
  }
  let pid = pid.to_string();
  let words = if cfg!(windows) {
    &POLICY.people.resident_end_windows
  } else {
    &POLICY.people.resident_end_linux
  };
  let words = filled(words, &[("pid", pid.as_str())]);
  if let Some((head, rest)) = words.split_first() {
    let _ = std::process::Command::new(head)
      .args(rest)
      .stdin(std::process::Stdio::null())
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .status();
  }
}

/// The account's part of a unit's name: the folder's own name, kept to letters, digits and dashes.
fn unit_name(folder: &Path) -> String {
  folder
    .file_name()
    .map(|name| {
      name
        .to_string_lossy()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
    })
    .unwrap_or_default()
}

fn filled(words: &[String], marks: &[(&str, &str)]) -> Vec<String> {
  words.iter().map(|word| fill(word, marks)).collect()
}

fn started_words(words: &[String], folder: &Path) -> Result<(), String> {
  let (head, rest) = words.split_first().ok_or("the start command names nothing")?;
  started(std::process::Command::new(head).args(rest).current_dir(folder))
}

fn started(command: &mut std::process::Command) -> Result<(), String> {
  let output = command.stdin(std::process::Stdio::null()).output().map_err(|why| format!("{why}"))?;

  if output.status.success() {
    return Ok(());
  }

  Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
}

/// The resident's life: its state written at once, then the socket held until it stands down.
pub async fn main_entry(folder: &Path) {
  if folder.as_os_str().is_empty() {
    return;
  }

  let mut resident = Resident::new(folder);
  resident.beat();
  resident.live().await;
}

/// Why the resident leaves the socket it holds.
enum Leave {
  /// To stand down for good.
  StandDown,
  /// To open the socket again, after the pause named.
  Again(Duration),
}

struct Resident {
  folder: PathBuf,
  state: ResidentState,
  /// The people of each of the account's one-to-ones and group conversations, by channel.
  channels: HashMap<String, Vec<Value>>,
  /// The group conversations among those channels, by channel, each with its title.
  groups: HashMap<String, String>,
  /// The guild text channels the account is in, by channel.
  guild_channels: BTreeMap<String, GuildChannel>,
  /// The guild channels and group conversations whose people's words are read, as the pump last named them.
  read: HashSet<String>,
  /// The lines laid so far, which names each one apart within a microsecond.
  laid: u64,
  /// Whether the resident has written its state once, which takes the folder over from any resident before it.
  claimed: bool,
}

impl Resident {
  fn new(folder: &Path) -> Self {
    Self {
      folder: folder.to_owned(),
      state: ResidentState {
        pid: std::process::id(),
        program: crate::person_run::program_digest(),
        ..ResidentState::default()
      },
      claimed: false,
      channels: HashMap::new(),
      groups: HashMap::new(),
      guild_channels: BTreeMap::new(),
      read: HashSet::new(),
      laid: 0,
    }
  }

  fn file(&self, name: &str) -> PathBuf {
    self.folder.join(name)
  }

  /// The resident's state written with the time of this beat; once another resident took the folder over, its
  /// state is left as it is, so the place stays taken and this one stands down.
  fn beat(&mut self) {
    if self.claimed && resident_state(&self.folder).is_some_and(|state| state.pid != self.state.pid) {
      return;
    }
    self.claimed = true;
    self.state.beat = now_seconds();
    let _ = crate::private_file::write_whole(
      &self.file(&POLICY.people.resident_file),
      serde_json::to_string(&self.state).unwrap_or_default(),
    );
  }

  /// Whether the resident is to stand down: told to, its place taken by another, or left unpumped too long.
  fn standing_down(&self) -> bool {
    if self.file(&POLICY.people.stop_file).exists() {
      return true;
    }

    if resident_state(&self.folder).is_some_and(|state| state.pid != self.state.pid) {
      return true;
    }

    let pumped = std::fs::read_to_string(self.file(&POLICY.people.pumped_file))
      .ok()
      .and_then(|text| text.trim().parse::<u64>().ok())
      .unwrap_or(0);

    now_seconds().saturating_sub(pumped) > POLICY.people.unpumped_seconds
  }

  /// The token of the account's session, where the folder keeps one.
  fn token(&self) -> Option<String> {
    let text = std::fs::read_to_string(self.file(&POLICY.people.session_file)).ok()?;
    let kept: Value = serde_json::from_str(&text).ok()?;
    kept.get("token").and_then(Value::as_str).map(str::to_owned)
  }

  fn settings(&self) -> Option<ResidentSettings> {
    let text = std::fs::read_to_string(self.file(SETTINGS_FILE)).ok()?;
    serde_json::from_str(&text).ok()
  }

  /// The socket held, opened again after each loss, until the resident stands down.
  async fn live(&mut self) {
    let mut pause = Duration::from_secs(POLICY.people.pump_retry_first_seconds);
    let last = Duration::from_secs(POLICY.people.pump_retry_last_seconds);

    loop {
      if self.standing_down() {
        return;
      }

      let (Some(token), Some(settings)) = (self.token(), self.settings()) else {
        self.state.connected = false;
        self.state.reason = Some(POLICY.people.no_session.clone());
        self.beat();
        tokio::time::sleep(Duration::from_secs(POLICY.people.beat_every_seconds)).await;
        continue;
      };

      match self.held(&token, &settings).await {
        Leave::StandDown => {
          self.state.connected = false;
          self.beat();
          return;
        }
        Leave::Again(wait) => {
          self.state.connected = false;
          self.beat();
          let wait = wait.max(pause);
          pause = (pause * 2).min(last);
          tokio::time::sleep(wait).await;
        }
      }

      if self.state.connected {
        pause = Duration::from_secs(POLICY.people.pump_retry_first_seconds);
      }
    }
  }

  /// One socket held as the account until it closes, the session changes, or the resident stands down.
  async fn held(&mut self, token: &str, settings: &ResidentSettings) -> Leave {
    self.read = settings.read.iter().cloned().collect();
    let socket = match tokio_tungstenite::connect_async(settings.socket.as_str()).await {
      Ok((socket, _)) => socket,
      Err(why) => {
        self.state.reason = Some(format!("Discord's socket could not be opened: {why}"));
        return Leave::Again(Duration::ZERO);
      }
    };
    let (mut sink, mut stream) = socket.split();
    let mut sequence: Option<u64> = None;
    let mut heartbeat: Option<tokio::time::Interval> = None;
    let mut beat = tokio::time::interval(Duration::from_secs(POLICY.people.beat_every_seconds));

    loop {
      let ticked = async {
        match heartbeat.as_mut() {
          Some(interval) => interval.tick().await,
          None => std::future::pending().await,
        }
      };

      tokio::select! {
        _ = beat.tick() => {
          self.beat();
          if let Some(now) = self.settings() {
            self.read = now.read.into_iter().collect();
          }
          if self.standing_down() {
            let _ = sink.close().await;
            return Leave::StandDown;
          }
          if self.token().as_deref() != Some(token) {
            let _ = sink.close().await;
            return Leave::Again(Duration::ZERO);
          }
        }
        _ = ticked => {
          let sent = json!({ "op": HEARTBEAT, "d": sequence });
          if sink.send(Message::text(sent.to_string())).await.is_err() {
            self.state.reason = Some("Discord's socket closed".to_owned());
            return Leave::Again(Duration::ZERO);
          }
        }
        read = stream.next() => {
          let frame = match read {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(close))) => {
              let code = close.as_ref().map(|close| close.code);
              let said = close.map(|close| close.reason.to_string()).unwrap_or_default();
              return self.closed(code, &said);
            }
            Some(Ok(_)) => continue,
            Some(Err(why)) => {
              self.state.reason = Some(format!("Discord's socket failed: {why}"));
              return Leave::Again(Duration::ZERO);
            }
            None => {
              self.state.reason = Some("Discord's socket closed".to_owned());
              return Leave::Again(Duration::ZERO);
            }
          };
          let Ok(said) = serde_json::from_str::<Value>(frame.as_str()) else {
            continue;
          };
          if let Some(number) = said.get("s").and_then(Value::as_u64) {
            sequence = Some(number);
          }

          match said.get("op").and_then(Value::as_u64) {
            Some(HELLO) => {
              // A hello that names no beat leaves nothing to keep the socket alive by: it is left and opened again.
              let Some(every) = said.pointer("/d/heartbeat_interval").and_then(Value::as_u64) else {
                self.state.reason = Some("Discord's hello named no heartbeat interval".to_owned());
                let _ = sink.close().await;
                return Leave::Again(Duration::ZERO);
              };
              let every = Duration::from_millis(every.max(1_000));
              heartbeat = Some(tokio::time::interval_at(tokio::time::Instant::now() + every, every));
              let identify = json!({
                "op": IDENTIFY,
                "d": {
                  "token": token,
                  "properties": { "os": std::env::consts::OS, "browser": settings.client, "device": settings.client },
                  "presence": { "status": "unknown", "since": 0, "activities": [], "afk": false },
                  "compress": false,
                },
              });
              if sink.send(Message::text(identify.to_string())).await.is_err() {
                return Leave::Again(Duration::ZERO);
              }
            }
            Some(HEARTBEAT) => {
              let sent = json!({ "op": HEARTBEAT, "d": sequence });
              let _ = sink.send(Message::text(sent.to_string())).await;
            }
            Some(RECONNECT) => {
              let _ = sink.close().await;
              return Leave::Again(Duration::ZERO);
            }
            Some(INVALID_SESSION) => {
              let _ = sink.close().await;
              self.state.reason = Some("Discord ended the socket's session".to_owned());
              return Leave::Again(Duration::from_secs(5));
            }
            Some(DISPATCH) => {
              let kind = said.get("t").and_then(Value::as_str).unwrap_or_default();
              let data = said.get("d").cloned().unwrap_or(Value::Null);
              let joined = self.dispatched(kind, data);
              for sent in subscriptions(&joined) {
                if sink.send(Message::text(sent.to_string())).await.is_err() {
                  return Leave::Again(Duration::ZERO);
                }
              }
            }
            _ => {}
          }
        }
      }
    }
  }

  /// What a close of the socket comes to: a token Discord does not take drops the session, so the next run signs
  /// in again; any other close opens the socket again.
  fn closed(&mut self, code: Option<CloseCode>, said: &str) -> Leave {
    let number = code.map(u16::from).unwrap_or(0);
    self.state.reason = Some(format!("Discord closed the socket ({number}): {said}"));

    if number == AUTHENTICATION_FAILED {
      let _ = std::fs::remove_file(self.file(&POLICY.people.session_file));
      self.state.user = None;
      return Leave::Again(Duration::from_secs(POLICY.people.beat_every_seconds));
    }

    Leave::Again(Duration::ZERO)
  }

  /// One event of the socket: the account, its one-to-ones and its guilds' channels learnt, or a line laid into
  /// the folder. It answers with the guilds the socket is to be asked for, those the account was found in.
  fn dispatched(&mut self, kind: &str, data: Value) -> Vec<String> {
    let mut joined = Vec::new();

    match kind {
      "READY" => {
        self.state.connected = true;
        self.state.reason = None;
        self.state.user = data.pointer("/user/id").and_then(Value::as_str).map(str::to_owned);
        let users = data.get("users").and_then(Value::as_array).cloned().unwrap_or_default();
        self.channels.clear();
        self.groups.clear();
        self.guild_channels.clear();

        for channel in data.get("private_channels").and_then(Value::as_array).into_iter().flatten() {
          self.learn(channel, &users);
        }
        for guild in data.get("guilds").and_then(Value::as_array).into_iter().flatten() {
          joined.extend(self.learn_guild(guild));
        }
        self.beat();
        self.write_rooms();
      }
      "GUILD_CREATE" => {
        joined.extend(self.learn_guild(&data));
        self.write_rooms();
      }
      "GUILD_DELETE" if data.get("unavailable").and_then(Value::as_bool) != Some(true) => {
        let guild = data.get("id").and_then(Value::as_str).unwrap_or_default();
        self.guild_channels.retain(|_, channel| channel.guild != guild);
        self.write_rooms();
      }
      "CHANNEL_CREATE" | "CHANNEL_UPDATE" => {
        self.learn(&data, &[]);
        let guild = data.get("guild_id").and_then(Value::as_str).unwrap_or_default().to_owned();
        self.learn_guild_channel(&guild, &data);
        self.write_rooms();
      }
      "CHANNEL_DELETE" => {
        let channel = data.get("id").and_then(Value::as_str).unwrap_or_default();
        self.channels.remove(channel);
        self.groups.remove(channel);
        self.guild_channels.remove(channel);
        self.write_rooms();
      }
      "MESSAGE_CREATE" => self.lay(HeardKind::Created, data),
      "MESSAGE_UPDATE" if data.get("author").is_some() && data.get("content").is_some() => {
        self.lay(HeardKind::Edited, data);
      }
      _ => {}
    }

    joined
  }

  /// A guild's text channels learnt from the guild as READY or GUILD_CREATE gives it; the guild's id answered.
  fn learn_guild(&mut self, guild: &Value) -> Option<String> {
    let id = guild.get("id").and_then(Value::as_str)?.to_owned();
    for channel in guild.get("channels").and_then(Value::as_array).into_iter().flatten() {
      self.learn_guild_channel(&id, channel);
    }
    Some(id)
  }

  /// One guild text channel learnt, or forgotten where it is no longer a text channel.
  fn learn_guild_channel(&mut self, guild: &str, channel: &Value) {
    let Some(id) = channel.get("id").and_then(Value::as_str) else {
      return;
    };
    let kind = channel.get("type").and_then(Value::as_u64);
    if guild.is_empty() || !matches!(kind, Some(GUILD_TEXT | GUILD_ANNOUNCEMENT)) {
      self.guild_channels.remove(id);
      return;
    }
    let name = channel.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    self.guild_channels.insert(
      id.to_owned(),
      GuildChannel {
        guild: guild.to_owned(),
        name,
      },
    );
  }

  /// The rooms the account is in written into the folder whole, for a run that asks for them.
  fn write_rooms(&self) {
    let mut rooms: Vec<RoomRow> = Vec::new();

    for (channel, people) in &self.channels {
      if let Some(title) = self.groups.get(channel) {
        rooms.push(RoomRow {
          channel: channel.clone(),
          guild: None,
          user: None,
          name: title.clone(),
        });
        continue;
      }
      let person = people.first();
      let user = person.and_then(|person| person.get("id")).and_then(Value::as_str).map(str::to_owned);
      let name = person
        .and_then(|person| {
          ["global_name", "username"]
            .iter()
            .find_map(|key| person.get(*key).and_then(Value::as_str))
        })
        .unwrap_or_default()
        .to_owned();
      rooms.push(RoomRow {
        channel: channel.clone(),
        guild: None,
        user,
        name,
      });
    }
    rooms.sort_by(|a, b| a.channel.cmp(&b.channel));

    for (channel, known) in &self.guild_channels {
      rooms.push(RoomRow {
        channel: channel.clone(),
        guild: Some(known.guild.clone()),
        user: None,
        name: known.name.clone(),
      });
    }

    let _ = crate::private_file::write_whole(
      &self.file(&POLICY.people.rooms_file),
      serde_json::to_string(&rooms).unwrap_or_default(),
    );
  }

  /// A one-to-one's person, or a group conversation's people and title, learnt from the channel's own recipients
  /// or the ids READY names beside its users.
  fn learn(&mut self, channel: &Value, users: &[Value]) {
    let kind = channel.get("type").and_then(Value::as_u64);
    if !matches!(kind, Some(DIRECT | GROUP_DIRECT)) {
      return;
    }
    let Some(id) = channel.get("id").and_then(Value::as_str) else {
      return;
    };
    let mut people: Vec<Value> =
      channel.get("recipients").and_then(Value::as_array).cloned().unwrap_or_default();

    if people.is_empty() {
      for wanted in channel.get("recipient_ids").and_then(Value::as_array).into_iter().flatten() {
        if let Some(user) = users.iter().find(|user| user.get("id") == Some(wanted)) {
          people.push(user.clone());
        } else {
          people.push(json!({ "id": wanted }));
        }
      }
    }

    if kind == Some(GROUP_DIRECT) {
      let title = channel
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
          people
            .iter()
            .filter_map(|person| {
              ["global_name", "username"]
                .iter()
                .find_map(|key| person.get(*key).and_then(Value::as_str))
            })
            .collect::<Vec<_>>()
            .join(", ")
        });
      self.groups.insert(id.to_owned(), title);
    }
    self.channels.insert(id.to_owned(), people);
  }

  /// A line laid into the folder whole, under a name that sorts by when it was read: one of a one-to-one, one
  /// the account itself says in a guild channel or a group conversation, or one said in either where the pump
  /// names the channel to be read.
  fn lay(&mut self, kind: HeardKind, message: Value) {
    let channel = message.get("channel_id").and_then(Value::as_str).unwrap_or_default().to_owned();
    let in_guild = message.get("guild_id").is_some_and(|guild| !guild.is_null());
    let author = message.pointer("/author/id").and_then(Value::as_str);
    let read = (author.is_some() && author == self.state.user.as_deref()) || self.read.contains(&channel);
    let (recipients, title) = if in_guild {
      if !read {
        return;
      }
      (Vec::new(), self.guild_channels.get(&channel).map(|known| known.name.clone()))
    } else {
      let Some(recipients) = self.channels.get(&channel).cloned() else {
        return;
      };
      let title = self.groups.get(&channel).cloned();
      if title.is_some() && !read {
        return;
      }
      (recipients, title)
    };

    let micros = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_micros());
    self.laid += 1;
    let name = format!("{micros:020}-{:06}.json", self.laid);
    let line = HeardLine {
      name: name.clone(),
      kind,
      message,
      account: self.state.user.clone().unwrap_or_default(),
      recipients,
      title,
    };
    let heard = self.file(&POLICY.people.heard_folder);
    let _ = std::fs::create_dir_all(&heard);
    // Written beside and moved in whole, so a pump never reads half a line.
    let _ = crate::private_file::write_whole(
      &heard.join(&name),
      serde_json::to_string(&line).unwrap_or_default(),
    );
  }
}

/// A guild text channel the account is in: its guild and its name.
struct GuildChannel {
  guild: String,
  name: String,
}

/// The subscriptions that ask Discord's socket for the guilds named, in batches kept under its payload limit.
pub fn subscriptions(guilds: &[String]) -> Vec<Value> {
  guilds
    .chunks(POLICY.people.subscribe_batch.max(1))
    .map(|batch| {
      let asked: serde_json::Map<String, Value> = batch
        .iter()
        .map(|guild| (guild.clone(), json!({ "typing": true, "activities": false, "threads": true })))
        .collect();
      json!({ "op": GUILD_SUBSCRIPTIONS_BULK, "d": { "subscriptions": asked } })
    })
    .collect()
}
