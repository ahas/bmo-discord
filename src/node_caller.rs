//! The person road readied by the deployment itself (docs/people.md, 「Standing up the road」): the
//! service's own caller token made where none stands, the caller's declaration laid in the node service's
//! callers' folder, and the service's env file given the lines the road reads, each only where it is missing, so
//! a deployment run again changes nothing and a value set by hand stays.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::env_file::env_file_values;
use crate::policy::POLICY;
use crate::private_file::write_whole;

/// What a readying wrote: whether the declaration was newly laid, which the node service takes up at its next
/// start, and a line for each thing written or left.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Readied {
  pub declared: bool,
  pub said: Vec<String>,
}

/// The part of the node service's configuration the road's address is read from.
#[derive(Deserialize)]
struct NodeListen {
  listen: String,
}

/// The data root as a setting writes it, `~/` standing for the home; refused where it starts with `~/` and no
/// home is set.
pub fn data_root(given: &str) -> Result<PathBuf, String> {
  match given.strip_prefix("~/") {
    Some(rest) => std::env::var_os("HOME")
      .filter(|home| !home.is_empty())
      .map(|home| PathBuf::from(home).join(rest))
      .ok_or_else(|| format!("{given} starts with ~/ and HOME is not set")),
    None => Ok(PathBuf::from(given)),
  }
}

/// Readies the person road under the data root, or says why it could not.
pub fn ready(root: &Path) -> Result<Readied, String> {
  let policy = &POLICY.node_caller;
  let mut readied = Readied::default();
  let token_file = root.join(&policy.token_file);

  if token_file.exists() {
    readied.said.push(format!("the caller token {} stands", token_file.display()));
  } else {
    make_parent(&token_file)?;
    write_whole(&token_file, format!("{}\n", fresh_token(&policy.token_prefix)?))
      .map_err(|why| format!("the caller token {} could not be written: {why}", token_file.display()))?;
    readied.said.push(format!("the caller token {} is made", token_file.display()));
  }

  let declaration = root.join(&policy.callers_folder).join(format!("{}.toml", policy.name));

  if declaration.exists() {
    readied.said.push(format!("the caller's declaration {} stands", declaration.display()));
  } else {
    make_parent(&declaration)?;
    let text = format!("token_file = {:?}\npersonal_nodes = true\n", token_file.display().to_string());
    write_whole(&declaration, text)
      .map_err(|why| format!("the declaration {} could not be written: {why}", declaration.display()))?;
    readied.declared = true;
    readied.said.push(format!("the caller's declaration {} is laid", declaration.display()));
  }

  let env_file = root.join(&policy.env_file);
  let mut lines = vec![
    ("BMO_DISCORD_NODE_TOKEN_FILE", Some(token_file.display().to_string())),
    (
      "BMO_DISCORD_PEOPLE_SECRETS",
      Some(root.join(&policy.secrets_folder).display().to_string()),
    ),
    ("BMO_DISCORD_NODE_URL", node_url(&root.join(&policy.node_config))),
  ];
  // The account service the unit is asked of and declares its relations to, named only where its address is
  // known; a deployment that names none runs with no account service.
  let account = account_address(root);

  lines.extend([
    ("BMO_DISCORD_ACCOUNT_URL", account.clone()),
    (
      "BMO_DISCORD_ACCOUNT_TOKEN_FILE",
      account
        .as_ref()
        .map(|_| root.join(&POLICY.settle.account_token_file).display().to_string()),
    ),
    (
      "BMO_DISCORD_IDENTITY_FILE",
      account.as_ref().map(|_| root.join(&POLICY.settle.identity_file).display().to_string()),
    ),
  ]);
  let text = match std::fs::read_to_string(&env_file) {
    Ok(text) => text,
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
    Err(why) => return Err(format!("the env file {} could not be read: {why}", env_file.display())),
  };
  let held: Vec<String> = env_file_values(&text).into_iter().map(|(key, _)| key).collect();
  let mut added = String::new();

  for (key, value) in lines.drain(..) {
    if held.iter().any(|name| name == key) {
      continue;
    }

    match value {
      Some(value) => {
        added.push_str(&format!("{key}={value}\n"));
        readied.said.push(format!("{key} is added to {}", env_file.display()));
      }
      None => readied.said.push(format!("{key} is left unset: what it is read from does not read")),
    }
  }

  if !added.is_empty() {
    let mut whole = text.clone();

    if !whole.is_empty() && !whole.ends_with('\n') {
      whole.push('\n');
    }

    whole.push_str(&added);
    make_parent(&env_file)?;
    write_whole(&env_file, whole)
      .map_err(|why| format!("the env file {} could not be written: {why}", env_file.display()))?;
  }

  Ok(readied)
}

/// The account service's address as its own env file under the data root gives it.
fn account_address(root: &Path) -> Option<String> {
  let text = std::fs::read_to_string(root.join(&POLICY.settle.account_env)).ok()?;

  crate::env_file::env_file_value(&text, &POLICY.settle.account_address_key)
}

/// The node service's address on this machine, read off its configuration's `listen`, an unspecified host as the
/// loopback; none where the configuration does not read.
pub fn node_url(config: &Path) -> Option<String> {
  let text = std::fs::read_to_string(config).ok()?;
  let listen: NodeListen = toml::from_str(&text).ok()?;
  let (host, port) = listen.listen.rsplit_once(':')?;
  let host = match host {
    "0.0.0.0" | "" => "127.0.0.1",
    "[::]" | "::" => "[::1]",
    other => other,
  };

  Some(format!("http://{host}:{port}"))
}

fn make_parent(path: &Path) -> Result<(), String> {
  match path.parent() {
    Some(parent) => std::fs::create_dir_all(parent)
      .map_err(|why| format!("the folder {} could not be made: {why}", parent.display())),
    None => Ok(()),
  }
}

/// A token of `prefix` before 32 random bytes as hex, read from the system's random source.
fn fresh_token(prefix: &str) -> Result<String, String> {
  let mut bytes = [0u8; 32];

  std::fs::File::open("/dev/urandom")
    .and_then(|mut source| source.read_exact(&mut bytes))
    .map_err(|why| format!("no random bytes could be read for the caller token: {why}"))?;

  let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();

  Ok(format!("{prefix}{hex}"))
}
