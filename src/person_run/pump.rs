//! What a run and the account's resident share through the account's folder (docs/people.md, 「What a run does」):
//! the resident's settings and state, the lines it read, the rooms it wrote and the word to stand down.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::now_seconds;
use crate::person_call::{Done, HeardLine, PersonAnswer, PersonCall, RoomRow};
use crate::policy::{POLICY, fill};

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
pub(super) async fn pumped(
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
pub(super) fn rooms_learnt(folder: &Path) -> Result<Done, PersonAnswer> {
  let text =
    std::fs::read_to_string(folder.join(&POLICY.people.rooms_file)).map_err(|_| PersonAnswer::Failed {
      reason: POLICY.people.rooms_unknown.clone(),
    })?;
  let rooms: Vec<RoomRow> = serde_json::from_str(&text).map_err(|why| PersonAnswer::Failed {
    reason: format!("the rooms the resident wrote could not be read: {why}"),
  })?;

  Ok(Done::Rooms { rooms })
}

/// The resident told to stand down: the word left in its folder, which it reads at its next beat.
pub(super) fn stopped(folder: &Path) -> PersonAnswer {
  if !folder.as_os_str().is_empty() {
    let _ = std::fs::create_dir_all(folder);
    let _ = std::fs::write(folder.join(&POLICY.people.stop_file), now_seconds().to_string());
  }

  PersonAnswer::Done {
    done: Done::Stopped,
  }
}
