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
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::person_call::{CALL_VARIABLE, Done, FOLDER_VARIABLE, PersonAct, PersonAnswer, PersonCall};
use crate::person_road::printed;
use crate::policy::{POLICY, fill};

use discord::Discord;
use pump::{pumped, rooms_learnt, stopped};
use sign_in::Session;

pub(crate) mod discord;
pub mod pump;
mod sign_in;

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

/// Every file in the outbox removed, the folder left standing for the next write.
fn cleared(outbox: &Path) {
  let Ok(entries) = std::fs::read_dir(outbox) else {
    return;
  };

  for entry in entries.flatten() {
    let _ = std::fs::remove_file(entry.path());
  }
}
