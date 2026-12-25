//! The person road (docs/people.md): a call on a person's own account, made on the node their messenger account
//! names by the program the service carries there. The person's own sign-in is read from their secret space for
//! each call and handed to the run, never kept here; one call goes at a time for an account, and a write waits its
//! turn in that account's pace. A pump of what the account's resident read goes beside the calls, never waiting
//! on them.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bmo_app_attach::{Account, Slots};
use bmo_chat::{ChatAccountWay, ChatMessengerAccount};
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::account::identity_key;
use crate::config::{AccountSettings, People};
use crate::env_file::env_file_value;
use crate::pace::Pace;
use crate::person_call::{CALL_VARIABLE, FOLDER_VARIABLE, PersonAct, PersonAnswer, PersonCall, SignIn};
use crate::policy::{POLICY, fill};

/// The slot of the machines and what runs on them.
pub const MACHINES: &str = "agency/machines";

/// A file a write lays in the account's outbox before its run: the name the service made for it, and its bytes.
pub struct Laying {
  pub laid: String,
  pub bytes: Vec<u8>,
}

/// What a run on a node came to: how it ended, and what it printed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunEnd {
  #[serde(default)]
  pub exit_code: Option<i64>,
  #[serde(default)]
  pub stdout: String,
  #[serde(default)]
  pub stderr: String,
  #[serde(default)]
  pub stdout_cut: bool,
}

/// The machines' routes the road takes (bmo-app-sdk's `docs/slots.md`, 「agency/machines」): every one of them for
/// one person, on that person's own node.
#[async_trait]
pub trait NodeRuns: Send + Sync {
  /// Whether nothing is there to run on: no service fills the slot. A list never read says nothing either way.
  async fn vacant(&self) -> bool;
  /// The shell the node's target names: a POSIX shell, or PowerShell.
  async fn shell(&self, node: &str) -> Result<String, String>;
  async fn run(
    &self,
    node: &str,
    account: i64,
    shell: &str,
    command: &str,
    env: BTreeMap<String, String>,
  ) -> Result<RunEnd, String>;
  async fn upload(&self, node: &str, account: i64, path: &str, bytes: Vec<u8>) -> Result<(), String>;
  async fn download(&self, node: &str, account: i64, path: &str) -> Result<Vec<u8>, String>;
}

/// The machines over HTTP: the service the account service lists as filling `agency/machines` (bmo-app-sdk's
/// `docs/slots.md`), found again as the list is read and called under the unit's key alone.
pub struct Machines {
  // None where no account service is named: nothing then fills the slot.
  account: Option<AccountSettings>,
  slots: OnceLock<Slots>,
  // Whether the slot was empty as last read.
  unfilled: AtomicBool,
}

impl Machines {
  pub fn new(account: Option<AccountSettings>) -> Self {
    Self {
      account,
      slots: OnceLock::new(),
      unfilled: AtomicBool::new(false),
    }
  }

  /// Whether the slot was empty as last read, for what cannot wait for a read.
  pub fn unfilled(&self) -> bool {
    self.unfilled.load(Ordering::Relaxed)
  }

  // The address of the first filler by name with the key it is called under; none where nothing fills the slot.
  async fn filler(&self) -> Result<Option<(String, String)>, String> {
    let filler = self.read_filler().await;

    if let Ok(filler) = &filler {
      self.unfilled.store(filler.is_none(), Ordering::Relaxed);
    }

    filler
  }

  async fn read_filler(&self) -> Result<Option<(String, String)>, String> {
    let Some(account) = &self.account else { return Ok(None) };
    let key = identity_key(&account.identity_file)?;
    let slots = match self.slots.get() {
      Some(slots) => slots,
      None => {
        let token = std::fs::read_to_string(&account.token_file)
          .map_err(|why| format!("the account service's token could not be read: {}", why.kind()))?;

        self.slots.get_or_init(|| Slots::new(Account::new(&account.url, token.trim(), &key)))
      }
    };
    let filler = slots
      .first(MACHINES)
      .await
      .map_err(|why| format!("who fills {MACHINES} could not be read: {why}"))?;

    Ok(filler.map(|filler| (filler.address, key)))
  }

  // One request on the node's route under `/nodes/{nodeName}`, the name written as one path segment. The road is the
  // base transport's (bmo-app-sdk's `docs/transport.md`).
  async fn answered(
    &self,
    method: Method,
    node: &str,
    tail: &str,
    build: impl FnOnce(reqwest::RequestBuilder) -> reqwest::RequestBuilder + Send,
  ) -> Result<reqwest::Response, String> {
    let (address, key) = self.filler().await?.ok_or_else(|| format!("nothing fills {MACHINES}"))?;
    let mut url = reqwest::Url::parse(&address).map_err(|why| why.to_string())?;
    url
      .path_segments_mut()
      .map_err(|()| format!("the address of {MACHINES} takes no path"))?
      .pop_if_empty()
      .extend(["nodes", node, tail]);
    let http = bmo_app_transport::apply(reqwest::Client::builder(), &address)
      .build()
      .map_err(|why| format!("no client for {MACHINES}: {why}"))?;
    let answer = build(http.request(method, url).bearer_auth(key))
      .send()
      .await
      .map_err(|why| format!("{MACHINES} could not be reached: {why}"))?;

    if answer.status().is_success() {
      return Ok(answer);
    }

    let status = answer.status();
    let said = answer.text().await.unwrap_or_default();
    Err(format!("{MACHINES} answered {status}: {}", said.trim()))
  }
}

#[async_trait]
impl NodeRuns for Machines {
  async fn vacant(&self) -> bool {
    matches!(self.filler().await, Ok(None))
  }

  async fn shell(&self, node: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Target {
      shell: String,
    }
    let answer = self.answered(Method::GET, node, "target", |request| request).await?;
    let target: Target =
      answer.json().await.map_err(|why| format!("the node's target did not read: {why}"))?;
    Ok(target.shell)
  }

  async fn run(
    &self,
    node: &str,
    account: i64,
    shell: &str,
    command: &str,
    env: BTreeMap<String, String>,
  ) -> Result<RunEnd, String> {
    let body = json!({ "account": account.to_string(), "command": command, "shell": shell, "env": env });
    let answer = self.answered(Method::POST, node, "runs", |request| request.json(&body)).await?;
    answer.json().await.map_err(|why| format!("the run's end did not read: {why}"))
  }

  async fn upload(&self, node: &str, account: i64, path: &str, bytes: Vec<u8>) -> Result<(), String> {
    let query = [
      ("account", account.to_string()),
      ("path", path.to_owned()),
      ("total", bytes.len().to_string()),
      ("checksum", sha256(&bytes)),
    ];
    self
      .answered(Method::POST, node, "file", |request| {
        request
          .query(&query)
          .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
          .body(bytes)
      })
      .await
      .map(|_| ())
  }

  async fn download(&self, node: &str, account: i64, path: &str) -> Result<Vec<u8>, String> {
    let query = [("account", account.to_string()), ("path", path.to_owned())];
    let answer = self.answered(Method::GET, node, "file", |request| request.query(&query)).await?;
    answer.bytes().await.map(|bytes| bytes.to_vec()).map_err(|why| why.to_string())
  }
}

/// The SHA-256 of the bytes, in lowercase hex.
pub fn sha256(bytes: &[u8]) -> String {
  Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The system a node runs, as its shell tells it: where the program stands there, how it is named, and how a
/// command is written for it.
pub trait NodeSystem: Send + Sync {
  /// The shell a run names, as the machines take it.
  fn shell(&self) -> &'static str;
  /// The program's file name on this system.
  fn program(&self) -> &str;
  /// A command that makes the program's folder, and the account's folder with its outbox inside it, where they
  /// are missing, and prints one line: the program folder's whole path, a `|`, and the SHA-256 of the program
  /// standing there, empty where none does.
  fn place(&self, account: &str) -> String;
  /// A path inside a folder of this system.
  fn join(&self, folder: &str, name: &str) -> String;
  /// The command that readies the program just laid at `path`, where the system needs one.
  fn readied(&self, path: &str) -> Option<String>;
  /// The command that runs the program at `path`.
  fn run(&self, path: &str) -> String;
}

/// A PowerShell literal: the words between single quotes, a quote doubled.
fn powershell_quoted(text: &str) -> String {
  format!("'{}'", text.replace('\'', "''"))
}

/// A POSIX shell literal: the words between single quotes, a quote closed, escaped and opened again.
fn posix_quoted(text: &str) -> String {
  format!("'{}'", text.replace('\'', "'\\''"))
}

/// A Windows node, which takes a command in PowerShell; the program stands under the local application data.
pub struct Windows;

impl NodeSystem for Windows {
  fn shell(&self) -> &'static str {
    "powershell"
  }

  fn program(&self) -> &str {
    &POLICY.people.program_windows
  }

  fn place(&self, account: &str) -> String {
    format!(
      "$d = Join-Path $env:LOCALAPPDATA {folder}; New-Item -ItemType Directory -Force -Path $d | Out-Null; \
       New-Item -ItemType Directory -Force -Path (Join-Path (Join-Path $d {account}) {outbox}) | Out-Null; \
       $f = Join-Path $d {program}; $h = ''; \
       if (Test-Path -LiteralPath $f) {{ $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $f).Hash.ToLower() }}; \
       Write-Output ($d + '|' + $h)",
      folder = powershell_quoted(&POLICY.people.folder),
      account = powershell_quoted(account),
      outbox = powershell_quoted(&POLICY.people.outbox_folder),
      program = powershell_quoted(self.program()),
    )
  }

  fn join(&self, folder: &str, name: &str) -> String {
    format!("{}\\{name}", folder.trim_end_matches('\\'))
  }

  fn readied(&self, _path: &str) -> Option<String> {
    None
  }

  fn run(&self, path: &str) -> String {
    format!("& {}", powershell_quoted(path))
  }
}

/// A Linux node, which takes a command in a POSIX shell; the program stands under `~/.local/share`.
pub struct Linux;

impl NodeSystem for Linux {
  fn shell(&self) -> &'static str {
    "linux"
  }

  fn program(&self) -> &str {
    &POLICY.people.program_linux
  }

  fn place(&self, account: &str) -> String {
    format!(
      "d=\"$HOME/.local/share/\"{folder}; mkdir -p \"$d\" && (umask 077; mkdir -p \"$d/\"{account}/{outbox}) && \
       f=\"$d/\"{program}; h=''; \
       if [ -f \"$f\" ]; then h=$(sha256sum \"$f\" | cut -d' ' -f1); fi; printf '%s|%s\\n' \"$d\" \"$h\"",
      folder = posix_quoted(&POLICY.people.folder),
      account = posix_quoted(account),
      outbox = posix_quoted(&POLICY.people.outbox_folder),
      program = posix_quoted(self.program()),
    )
  }

  fn join(&self, folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
  }

  fn readied(&self, path: &str) -> Option<String> {
    Some(format!("chmod 700 {}", posix_quoted(path)))
  }

  fn run(&self, path: &str) -> String {
    posix_quoted(path)
  }
}

/// The system a node's shell, as its target names it, says it runs: PowerShell a Windows node, a POSIX shell a
/// Linux one.
pub fn system_of(shell: &str) -> Option<&'static dyn NodeSystem> {
  match shell {
    "powershell" => Some(&Windows),
    "posix" | "linux" => Some(&Linux),
    _ => None,
  }
}

/// A program the service carries, read once: its bytes and their SHA-256.
struct Carried {
  bytes: Vec<u8>,
  checksum: String,
}

/// The program as it stands on a node, ready for its run.
struct Placed {
  system: &'static dyn NodeSystem,
  program: String,
  account_folder: String,
}

/// The road: the machines, the secret space's folder, the folder the programs stand in, and what every run
/// is told to call and as whom.
pub struct PersonRoad {
  node: Arc<dyn NodeRuns>,
  // The same machines where they are found by their slot, asked whether it was last read empty.
  machines: Option<Arc<Machines>>,
  secrets: PathBuf,
  programs: PathBuf,
  api: String,
  socket: String,
  client: String,
  /// One lock and one pace per account, so an account's writes go one at a time and none too soon.
  accounts: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<Pace>>>>,
  carried: Mutex<HashMap<String, Arc<Carried>>>,
}

impl PersonRoad {
  pub fn new(
    node: Arc<dyn NodeRuns>,
    secrets: PathBuf,
    programs: PathBuf,
    api: String,
    client: String,
  ) -> Self {
    Self {
      node,
      machines: None,
      secrets,
      programs,
      api,
      socket: POLICY.people.socket_url.clone(),
      client,
      accounts: Mutex::new(HashMap::new()),
      carried: Mutex::new(HashMap::new()),
    }
  }

  /// The road the configuration stands up: over whoever fills `agency/machines`, found through `account`, with its
  /// folders and the address and client name every run is told.
  pub fn configured(people: &People, account: Option<&AccountSettings>) -> Self {
    let machines = Arc::new(Machines::new(account.cloned()));
    let road = Self::new(
      machines.clone(),
      people.secrets.clone(),
      people.program_dir.clone(),
      people.api.clone(),
      people.client.clone(),
    )
    .with_socket(&people.socket);

    Self {
      machines: Some(machines),
      ..road
    }
  }

  /// Whether nothing fills the slot of machines, so no person's account can be reached.
  pub async fn vacant(&self) -> bool {
    self.node.vacant().await
  }

  /// Whether the slot of machines was last read empty.
  pub fn unfilled(&self) -> bool {
    self.machines.as_ref().is_some_and(|machines| machines.unfilled())
  }

  /// The road reading accounts on the socket at `socket` in place of Discord's own.
  pub fn with_socket(mut self, socket: &str) -> Self {
    socket.clone_into(&mut self.socket);
    self
  }

  /// The person's own sign-in, read from their secret space: their login account and password, the code Discord
  /// last asked for, or a token they set themselves. Why it cannot be read, or names neither a login and password
  /// nor a token, is the refusal the call answers with, and nothing is asked of Discord (docs/people.md, 「The
  /// credential」).
  pub fn sign_in(&self, account: i64) -> Result<SignIn, String> {
    let account = account.to_string();
    let path = self.secrets.join("users").join(&account).join(&POLICY.people.secret);
    let text = std::fs::read_to_string(&path).map_err(|why| {
      fill(
        &POLICY.people.sign_in_unreadable,
        &[("account", &account), ("why", &why.kind().to_string())],
      )
    })?;
    let field = |name: &str| env_file_value(&text, name);
    let sign_in = SignIn {
      login: field(&POLICY.people.login_field),
      password: field(&POLICY.people.password_field),
      code: field(&POLICY.people.code_field),
      token: field(&POLICY.people.token_field),
    };

    if sign_in.token.is_some() {
      return Ok(sign_in);
    }

    let missing = if sign_in.login.is_none() {
      Some(&POLICY.people.login_field)
    } else if sign_in.password.is_none() {
      Some(&POLICY.people.password_field)
    } else {
      None
    };

    match missing {
      Some(field) => Err(fill(&POLICY.people.sign_in_missing, &[("account", &account), ("field", field)])),
      None => Ok(sign_in),
    }
  }

  /// The node a messenger account names, or the refusal of one that names none: the node is never stood in for.
  fn node_of(messenger: &ChatMessengerAccount) -> Result<String, PersonAnswer> {
    match (messenger.mode, messenger.node.as_deref()) {
      (ChatAccountWay::Node, Some(node)) if !node.trim().is_empty() => Ok(node.to_owned()),
      _ => Err(PersonAnswer::Refused {
        reason: POLICY.people.person_node.clone(),
      }),
    }
  }

  /// The call a run is handed for an act on an account.
  fn call_of(&self, act: PersonAct, sign_in: SignIn) -> PersonCall {
    PersonCall {
      act,
      sign_in,
      api: self.api.clone(),
      socket: self.socket.clone(),
      client: self.client.clone(),
    }
  }

  /// One pump of what the account's resident read, on the node its messenger account names, letting go of the
  /// lines `taken` names: it waits on no call of the account's, as a call waits on no pump.
  pub async fn pump(
    &self,
    account: i64,
    messenger: &ChatMessengerAccount,
    taken: Vec<String>,
    read: Vec<String>,
  ) -> PersonAnswer {
    let node = match Self::node_of(messenger) {
      Ok(node) => node,
      Err(refused) => return refused,
    };
    let sign_in = match self.sign_in(account) {
      Ok(sign_in) => sign_in,
      Err(reason) => return PersonAnswer::Refused { reason },
    };
    let call = self.call_of(PersonAct::Pump { taken, read }, sign_in);

    self.answered_on(&node, account, &call, &[]).await
  }

  /// The account's resident on `node` told to stand down; no sign-in is read for it.
  pub async fn stop(&self, account: i64, node: &str) -> PersonAnswer {
    let call = self.call_of(PersonAct::Stop, SignIn::default());

    self.answered_on(node, account, &call, &[]).await
  }

  /// A run's answer, or the failure of a node that could not run it.
  async fn answered_on(
    &self,
    node: &str,
    account: i64,
    call: &PersonCall,
    files: &[Laying],
  ) -> PersonAnswer {
    let failed = |why: String| fill(&POLICY.people.node_failed, &[("node", node), ("why", &why)]);
    let placed = match self.placed(node, account, files).await {
      Ok(placed) => placed,
      Err(why) => {
        return PersonAnswer::Unplaced {
          reason: failed(why),
        };
      }
    };

    match self.ran(node, account, &placed, call).await {
      Ok(answer) => answer,
      Err(why) => PersonAnswer::Failed {
        reason: failed(why),
      },
    }
  }

  /// One call on a person's own account, through the messenger account they set: the act done on the node it
  /// names, or why it was not. The node is never stood in for, and an account names one or the call is refused
  /// before anything is read or run.
  pub async fn call(&self, account: i64, messenger: &ChatMessengerAccount, act: PersonAct) -> PersonAnswer {
    self.call_laying(account, messenger, act, Vec::new()).await
  }

  /// One call that lays the files it attaches in the account's outbox on the node before its run, each under
  /// the name its act gives it.
  pub async fn call_laying(
    &self,
    account: i64,
    messenger: &ChatMessengerAccount,
    act: PersonAct,
    files: Vec<Laying>,
  ) -> PersonAnswer {
    let node = match Self::node_of(messenger) {
      Ok(node) => node,
      Err(refused) => return refused,
    };
    let sign_in = match self.sign_in(account) {
      Ok(sign_in) => sign_in,
      Err(reason) => return PersonAnswer::Refused { reason },
    };
    let writes = act.writes();
    let pace = self.pace_of(account);
    let mut pace = pace.lock().await;
    let call = self.call_of(act, sign_in);

    if writes {
      pace.wait_turn().await;
    }

    let answer = self.answered_on(&node, account, &call, &files).await;

    if writes {
      pace.write_ended(tokio::time::Instant::now());
    }

    answer
  }

  fn pace_of(&self, account: i64) -> Arc<tokio::sync::Mutex<Pace>> {
    let mut accounts = self.accounts.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    Arc::clone(accounts.entry(account).or_default())
  }

  /// The program laid on the node where it does not hold the one carried, and the call's files beside it.
  async fn placed(&self, node: &str, account: i64, files: &[Laying]) -> Result<Placed, String> {
    let shell = self.node.shell(node).await?;
    let system =
      system_of(&shell).ok_or_else(|| format!("the node's shell {shell} is no system the road runs"))?;
    let placed = self
      .node
      .run(node, account, system.shell(), &system.place(&account.to_string()), BTreeMap::new())
      .await?;
    let line = placed.stdout.lines().rev().find(|line| line.contains('|')).unwrap_or_default();
    let (folder, standing) = line
      .trim()
      .split_once('|')
      .filter(|(folder, _)| !folder.is_empty())
      .ok_or_else(|| format!("the node named no folder for the program: {}", placed.stderr.trim()))?;
    let program = system.join(folder, system.program());
    let carried = self.carried(system.program())?;

    if standing.trim() != carried.checksum {
      self.node.upload(node, account, &program, carried.bytes.clone()).await?;

      if let Some(command) = system.readied(&program) {
        self.node.run(node, account, system.shell(), &command, BTreeMap::new()).await?;
      }
    }

    let account_folder = system.join(folder, &account.to_string());
    let outbox = system.join(&account_folder, &POLICY.people.outbox_folder);

    for file in files {
      self
        .node
        .upload(node, account, &system.join(&outbox, &file.laid), file.bytes.clone())
        .await?;
    }

    Ok(Placed {
      system,
      program,
      account_folder,
    })
  }

  /// The placed program run with the call, and its answer.
  async fn ran(
    &self,
    node: &str,
    account: i64,
    placed: &Placed,
    call: &PersonCall,
  ) -> Result<PersonAnswer, String> {
    let Placed {
      system,
      program,
      account_folder,
    } = placed;
    let env = BTreeMap::from([
      (CALL_VARIABLE.to_owned(), call.encoded()),
      (FOLDER_VARIABLE.to_owned(), account_folder.clone()),
    ]);
    let ended = self.node.run(node, account, system.shell(), &system.run(program), env).await?;

    if let Some(answer) = answer_of(&ended.stdout) {
      return Ok(answer);
    }

    if ended.stdout_cut {
      let path = system.join(account_folder, &POLICY.people.answer_file);
      let bytes = self.node.download(node, account, &path).await?;
      return serde_json::from_slice(&bytes).map_err(|why| format!("the answer file did not read: {why}"));
    }

    let exit = ended.exit_code.map_or_else(|| "none".to_owned(), |code| code.to_string());

    Ok(PersonAnswer::Failed {
      reason: fill(
        &POLICY.people.no_answer,
        &[("node", node), ("exit", &exit), ("said", ended.stderr.trim())],
      ),
    })
  }

  /// The program the service carries for a system, read once from the programs' folder.
  fn carried(&self, name: &str) -> Result<Arc<Carried>, String> {
    let mut carried = self.carried.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    if let Some(found) = carried.get(name) {
      return Ok(Arc::clone(found));
    }

    let path = self.programs.join(name);
    let bytes = std::fs::read(&path)
      .map_err(|why| format!("the program {} could not be read: {}", path.display(), why.kind()))?;
    let read = Arc::new(Carried {
      checksum: sha256(&bytes),
      bytes,
    });
    carried.insert(name.to_owned(), Arc::clone(&read));

    Ok(read)
  }
}

/// The answer a run printed: its last line, base64 of the answer's JSON, so a node's console encoding cannot
/// change a letter of it.
pub fn answer_of(stdout: &str) -> Option<PersonAnswer> {
  let line = stdout.lines().rev().map(str::trim).find(|line| !line.is_empty())?;
  let bytes = STANDARD.decode(line).ok()?;
  serde_json::from_slice(&bytes).ok()
}

/// The line a run prints for its answer.
pub fn printed(answer: &PersonAnswer) -> String {
  STANDARD.encode(serde_json::to_vec(answer).unwrap_or_default())
}
