//! Settings an earlier release left, settled before this release starts on them (docs/boundary-api.md, 「Settings
//! from an earlier release」). An earlier release held one person's own Discord account on the service's machine
//! under `BMO_DISCORD_OWNER_*`; this release holds no person's account and reaches every person's, whoever the
//! person, through the messenger account they set, on their own node. A deployment that still carries those keys
//! moves what they held to where any person's stands, through the account service's own routes, and then takes
//! the keys out:
//!
//! - the person's messenger account for Discord is set to read through a node, the account service picking the
//!   node by its own rule, where the person has set none;
//! - the token becomes the person's own sign-in, the secret `discord-sign-in` in their own space, where they have
//!   set none, and is read back from where this service reads every person's;
//! - the DM channel becomes the person's private room in the gateway's store, as the socket would write it down;
//! - the keys come out of the env file, the file as it stood kept beside it as `<file>.before-settle`.
//!
//! Each move is read back before the next, and the env file is written last, so a move that fails leaves the file
//! as it stood and stops the deployment before its flip; run again, a move already made is found standing. A
//! deployment with none of the keys asks nothing of anyone and changes nothing. No value of a key is printed or
//! carried in an error.

use std::path::{Path, PathBuf};

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::account::{CALLER_KEY, identity_key};
use crate::env_file::{env_file_value, env_file_values};
use crate::policy::POLICY;
use crate::private_file::write_whole;

/// The keys an earlier release read for one person's account on the service's machine, none of which this release
/// reads.
pub const RETIRED_KEYS: &[&str] = &[
  "BMO_DISCORD_OWNER_ID",
  "BMO_DISCORD_OWNER_CHANNEL",
  "BMO_DISCORD_OWNER_ACCOUNT",
  "BMO_DISCORD_OWNER_TOKEN",
  "BMO_DISCORD_OWNER_PACE_MS",
];

const ACCOUNT_KEY: &str = "BMO_DISCORD_OWNER_ACCOUNT";
const TOKEN_KEY: &str = "BMO_DISCORD_OWNER_TOKEN";
const USER_KEY: &str = "BMO_DISCORD_OWNER_ID";
const CHANNEL_KEY: &str = "BMO_DISCORD_OWNER_CHANNEL";
const SECRETS_KEY: &str = "BMO_DISCORD_PEOPLE_SECRETS";
const DATA_KEY: &str = "BMO_DISCORD_DATA";

/// The account service a person's account is moved through: its address, its bearer and the key this unit calls
/// under, named in `Caller-Key` on every call.
#[derive(Debug, Clone)]
pub struct AccountService {
  pub address: String,
  pub token: String,
  pub key: String,
}

/// What became of the person's account the env file held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountMove {
  /// The file held no token, so nothing moved.
  NoneHeld,
  /// The account's messenger account and sign-in, each `true` where this settling set it and `false` where the
  /// person had set their own, which stays; `node` is the node the messenger account reads through.
  Moved {
    account: i64,
    node: String,
    messenger_set: bool,
    sign_in_set: bool,
  },
}

/// What became of the private room the env file named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomMove {
  /// The file named no DM channel with its person, so nothing moved.
  NoneNamed,
  /// The store holds the channel as the person's private room, in the store's own words.
  Written(String),
}

/// What a settling did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settled {
  /// The retired keys the file held, which are taken out.
  pub dropped: Vec<String>,
  pub account: AccountMove,
  pub room: RoomMove,
  /// Where the file as it stood is kept, where it was changed.
  pub kept: Option<PathBuf>,
}

/// How the gateway's store is asked to write a private room down: the data folder, the DM channel and the
/// person's Discord id, answered with the store's own line once it reads back, or why not.
pub type RecordRoom<'a> = &'a (dyn Fn(&Path, &str, &str) -> Result<String, String> + Sync);

/// The account service as its install writes it under the data root for the units that ask it, or why it cannot
/// be reached.
pub fn account_service(root: &Path) -> Result<AccountService, String> {
  let policy = &POLICY.settle;
  let env = root.join(&policy.account_env);
  let text = std::fs::read_to_string(&env)
    .map_err(|why| format!("the account service's env file {} could not be read: {why}", env.display()))?;
  let address = env_file_value(&text, &policy.account_address_key)
    .ok_or_else(|| format!("{} names no {}", env.display(), policy.account_address_key))?;
  let token_file = root.join(&policy.account_token_file);
  let token = std::fs::read_to_string(&token_file)
    .map_err(|why| {
      format!("the account service's token {} could not be read: {why}", token_file.display())
    })?
    .trim()
    .to_owned();

  let key = identity_key(&root.join(&policy.identity_file))?;

  Ok(AccountService {
    address,
    token,
    key,
  })
}

/// Settles the env file under the data root. `service` is asked for only where the file holds a token to move.
pub async fn settle(
  root: &Path,
  service: impl FnOnce() -> Result<AccountService, String>,
  record_room: RecordRoom<'_>,
) -> Result<Settled, String> {
  let env_file = root.join(&POLICY.settle.env_file);
  let text = match std::fs::read_to_string(&env_file) {
    Ok(text) => text,
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
    Err(why) => return Err(format!("the env file {} could not be read: {why}", env_file.display())),
  };
  let held: Vec<String> = env_file_values(&text).into_iter().map(|(key, _)| key).collect();
  let dropped: Vec<String> = RETIRED_KEYS
    .iter()
    .filter(|key| held.iter().any(|name| name == *key))
    .map(|key| (*key).to_owned())
    .collect();

  if dropped.is_empty() {
    return Ok(Settled {
      dropped,
      account: AccountMove::NoneHeld,
      room: RoomMove::NoneNamed,
      kept: None,
    });
  }

  let account = move_account(root, &text, service).await?;
  let room = move_room(&text, record_room)?;
  let kept = rewrite(&env_file, &text)?;

  Ok(Settled {
    dropped,
    account,
    room,
    kept: Some(kept),
  })
}

/// The person's messenger account and sign-in, set through the account service where the person set none.
async fn move_account(
  root: &Path,
  text: &str,
  service: impl FnOnce() -> Result<AccountService, String>,
) -> Result<AccountMove, String> {
  let Some(token) = env_file_value(text, TOKEN_KEY) else {
    return Ok(AccountMove::NoneHeld);
  };
  let account: i64 = env_file_value(text, ACCOUNT_KEY)
    .and_then(|value| value.parse().ok())
    .ok_or_else(|| format!("{TOKEN_KEY} stands with no account number in {ACCOUNT_KEY} to move it to"))?;
  // The people's secret space the env file names, else the one the deployment keeps it in.
  let secrets = env_file_value(text, SECRETS_KEY)
    .map_or_else(|| Ok(root.join(&POLICY.settle.secrets_folder)), |folder| expand_home(&folder))?;
  let service = service()?;
  let client = reqwest::Client::builder()
    .no_proxy()
    .build()
    .map_err(|why| format!("no client could be made for the account service: {why}"))?;
  let (node, messenger_set) = set_messenger(&client, &service, account).await?;
  let sign_in_set = set_sign_in(&client, &service, account, &token).await?;
  let file = secrets.join("users").join(account.to_string()).join(&POLICY.people.secret);
  let read = std::fs::read_to_string(&file)
    .map_err(|why| format!("account {account}'s sign-in {} does not read back: {why}", file.display()))?;
  let field = &POLICY.people.token_field;

  if sign_in_set && env_file_value(&read, field).as_deref() != Some(token.as_str()) {
    return Err(format!("account {account}'s sign-in {} does not read back as written", file.display()));
  }

  Ok(AccountMove::Moved {
    account,
    node,
    messenger_set,
    sign_in_set,
  })
}

/// The account's messenger account for Discord, set to read through a node where it stands as none, and read
/// back: the node it reads through, and whether this call set it.
async fn set_messenger(
  client: &reqwest::Client,
  service: &AccountService,
  account: i64,
) -> Result<(String, bool), String> {
  let route = format!("{}/users/{account}/messengers", service.address.trim_end_matches('/'));

  if let Some(node) = discord_node(client, service, &route, account).await? {
    return Ok((node, false));
  }

  let answer = client
    .put(format!("{route}/{}", crate::provider::KEY))
    .bearer_auth(&service.token)
    .header(CALLER_KEY, &service.key)
    .header("Owner-Key", account.to_string())
    .json(&json!({ "mode": "node" }))
    .send()
    .await
    .map_err(|why| format!("the account service does not answer: {why}"))?;

  refused(
    answer.status(),
    answer.text().await.unwrap_or_default(),
    "setting its messenger account",
  )?;

  match discord_node(client, service, &route, account).await? {
    Some(node) => Ok((node, true)),
    None => Err(format!("account {account}'s messenger account does not read back as set")),
  }
}

/// The node the account's Discord messenger account reads through, none where it has none.
async fn discord_node(
  client: &reqwest::Client,
  service: &AccountService,
  route: &str,
  account: i64,
) -> Result<Option<String>, String> {
  let answer = client
    .get(route)
    .bearer_auth(&service.token)
    .header(CALLER_KEY, &service.key)
    .header("Owner-Key", account.to_string())
    .send()
    .await
    .map_err(|why| format!("the account service does not answer: {why}"))?;
  let status = answer.status();
  let body = answer.text().await.unwrap_or_default();

  refused(status, body.clone(), "reading its messenger accounts")?;

  let listed: Value = serde_json::from_str(&body)
    .map_err(|why| format!("the account service's messenger accounts do not read: {why}"))?;
  let item = listed["items"]
    .as_array()
    .and_then(|items| items.iter().find(|item| item["service"] == crate::provider::KEY))
    .ok_or_else(|| format!("the account service lists no {} messenger account", crate::provider::KEY))?;

  Ok(match &item["account"] {
    Value::Null => None,
    held => Some(
      held["node"]
        .as_str()
        .ok_or_else(|| {
          format!("the account service's {} messenger account names no node", crate::provider::KEY)
        })?
        .to_owned(),
    ),
  })
}

/// The token written as the account's own sign-in unless one stands: whether this call wrote it.
async fn set_sign_in(
  client: &reqwest::Client,
  service: &AccountService,
  account: i64,
  token: &str,
) -> Result<bool, String> {
  let answer = client
    .put(format!(
      "{}/users/{account}/secrets/{}",
      service.address.trim_end_matches('/'),
      POLICY.people.secret
    ))
    .query(&[("own", "true")])
    .bearer_auth(&service.token)
    .header(CALLER_KEY, &service.key)
    .header("Owner-Key", account.to_string())
    .json(&json!({
      "value": format!("{}={token}\n", POLICY.people.token_field),
      "encoding": "text",
      "replace": false,
    }))
    .send()
    .await
    .map_err(|why| format!("the account service does not answer: {why}"))?;
  let status = answer.status();

  if status == StatusCode::CONFLICT {
    return Ok(false);
  }

  refused(status, answer.text().await.unwrap_or_default(), "writing its sign-in").map(|()| true)
}

/// A refusal of the account service, in its own code and sentence, which never carry a value.
fn refused(status: StatusCode, body: String, doing: &str) -> Result<(), String> {
  if status.is_success() {
    return Ok(());
  }

  let said: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
  let code = said["code"].as_str().unwrap_or_default();
  let sentence = said["error"].as_str().or_else(|| said["message"].as_str()).unwrap_or_default();

  Err(
    format!("the account service refused {doing}: {status} {code} {sentence}")
      .trim()
      .to_owned(),
  )
}

/// The DM channel written down as its person's private room in the gateway's store.
fn move_room(text: &str, record_room: RecordRoom<'_>) -> Result<RoomMove, String> {
  let (Some(channel), Some(user)) = (env_file_value(text, CHANNEL_KEY), env_file_value(text, USER_KEY))
  else {
    return Ok(RoomMove::NoneNamed);
  };
  let data = env_file_value(text, DATA_KEY)
    .ok_or_else(|| format!("{CHANNEL_KEY} stands with no {DATA_KEY} naming the store it is written in"))
    .and_then(|folder| expand_home(&folder))?;

  record_room(&data, &channel, &user).map(RoomMove::Written)
}

/// The env file without the retired keys, written over it in its own mode once the file as it stood is kept, and
/// read back. Every other line stays as it stood, comments and order with it. Answers where the file is kept.
fn rewrite(env_file: &Path, text: &str) -> Result<PathBuf, String> {
  let settled: String = text
    .split_inclusive('\n')
    .filter(|line| {
      let key = line.split_once('=').map(|(key, _)| key.trim());
      !key.is_some_and(|key| RETIRED_KEYS.contains(&key))
    })
    .collect();
  let kept = beside(env_file, ".before-settle");

  if !kept.exists() {
    std::fs::copy(env_file, &kept).map_err(|why| format!("{} could not be kept: {why}", kept.display()))?;
  }

  let permissions = std::fs::metadata(env_file)
    .map_err(|why| format!("the env file {} could not be read: {why}", env_file.display()))?
    .permissions();
  write_whole(env_file, &settled)
    .map_err(|why| format!("the env file {} could not be written: {why}", env_file.display()))?;
  std::fs::set_permissions(env_file, permissions)
    .map_err(|why| format!("the env file {} could not take its mode again: {why}", env_file.display()))?;

  let read = std::fs::read_to_string(env_file)
    .map_err(|why| format!("the env file {} could not be read back: {why}", env_file.display()))?;
  let before: Vec<(String, String)> = env_file_values(text)
    .into_iter()
    .filter(|(key, _)| !RETIRED_KEYS.contains(&key.as_str()))
    .collect();

  if env_file_values(&read) != before {
    return Err(format!("the env file {} did not read back as settled", env_file.display()));
  }

  Ok(kept)
}

/// A folder as a setting writes it, `~/` standing for the home; refused where it starts with `~/` and no home is set.
pub fn expand_home(given: &str) -> Result<PathBuf, String> {
  match given.strip_prefix("~/") {
    Some(rest) => std::env::var_os("HOME")
      .filter(|home| !home.is_empty())
      .map(|home| PathBuf::from(home).join(rest))
      .ok_or_else(|| format!("{given} starts with ~/ and HOME is not set")),
    None => Ok(PathBuf::from(given)),
  }
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
  let mut named = path.as_os_str().to_owned();
  named.push(suffix);
  PathBuf::from(named)
}
