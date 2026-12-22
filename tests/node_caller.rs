//! The person road readied by the deployment (docs/people.md, 「Standing up the road」): what is
//! missing is written once, and what stands is left as it is.

use bmo_discord::env_file::env_file_value;
use bmo_discord::node_caller::ready;

use crate::stand_in::Folder;

#[test]
fn a_deployment_lays_the_token_the_declaration_and_the_env_lines_once() {
  let dir = Folder::new("node-caller", "once");
  let root = dir.0.as_path();

  std::fs::create_dir_all(root.join("env")).unwrap();
  std::fs::write(root.join("env/node.toml"), "listen = \"0.0.0.0:4100\"\ntoken = \"t\"\n").unwrap();
  std::fs::write(root.join("env/discord.env"), "BMO_DISCORD_PORT=4200\nBMO_DISCORD_PEOPLE_SECRETS=/kept")
    .unwrap();

  let first = ready(root).unwrap();
  let token = std::fs::read_to_string(root.join("env/discord-node.token")).unwrap();
  let declaration = std::fs::read_to_string(root.join("env/node-callers/discord.toml")).unwrap();
  let env = std::fs::read_to_string(root.join("env/discord.env")).unwrap();

  assert!(first.declared);
  let hex = token
    .trim()
    .strip_prefix("sk-bmo-")
    .unwrap_or_else(|| panic!("{token} lacks the prefix"));
  assert_eq!(hex.len(), 64);
  assert!(hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
  assert!(declaration.contains("personal_nodes = true"));
  assert!(declaration.contains("discord-node.token"));
  assert_eq!(env_file_value(&env, "BMO_DISCORD_NODE_URL").as_deref(), Some("http://127.0.0.1:4100"));
  assert_eq!(
    env_file_value(&env, "BMO_DISCORD_PEOPLE_SECRETS").as_deref(),
    Some("/kept"),
    "a value set stays"
  );
  assert_eq!(env_file_value(&env, "BMO_DISCORD_PORT").as_deref(), Some("4200"));
  assert!(env_file_value(&env, "BMO_DISCORD_NODE_TOKEN_FILE").is_some());

  let again = ready(root).unwrap();

  assert!(!again.declared);
  assert_eq!(std::fs::read_to_string(root.join("env/discord-node.token")).unwrap(), token);
  assert_eq!(std::fs::read_to_string(root.join("env/discord.env")).unwrap(), env);
}

#[test]
fn a_node_service_whose_configuration_does_not_read_leaves_its_address_unset() {
  let dir = Folder::new("node-caller", "no-node");
  let readied = ready(&dir.0).unwrap();
  let env = std::fs::read_to_string(dir.0.join("env/discord.env")).unwrap();

  assert!(readied.declared);
  assert_eq!(env_file_value(&env, "BMO_DISCORD_NODE_URL"), None);
  assert!(readied.said.iter().any(|line| line.contains("BMO_DISCORD_NODE_URL is left unset")));
}

#[test]
fn a_caller_token_made_before_the_prefix_is_kept() {
  let dir = Folder::new("node-caller", "bare");
  let token = dir.0.join("env/discord-node.token");
  let bare = format!("{}\n", "a1".repeat(32));
  std::fs::create_dir_all(token.parent().unwrap()).unwrap();
  std::fs::write(&token, &bare).unwrap();

  let readied = ready(&dir.0).unwrap();

  assert_eq!(std::fs::read_to_string(&token).unwrap(), bare);
  assert!(
    readied
      .said
      .iter()
      .any(|line| line.starts_with("the caller token") && line.ends_with("stands"))
  );
}

#[test]
fn the_account_service_lines_are_written_only_where_its_address_is_known() {
  let dir = Folder::new("node-caller", "account");
  let root = dir.0.as_path();

  ready(root).unwrap();
  let without = std::fs::read_to_string(root.join("env/discord.env")).unwrap();

  assert_eq!(env_file_value(&without, "BMO_DISCORD_ACCOUNT_URL"), None);
  assert_eq!(env_file_value(&without, "BMO_DISCORD_IDENTITY_FILE"), None);

  std::fs::remove_file(root.join("env/discord.env")).unwrap();
  std::fs::write(root.join("env/web.env"), "WEB_ADDRESS=http://127.0.0.1:4300\n").unwrap();
  ready(root).unwrap();
  let with = std::fs::read_to_string(root.join("env/discord.env")).unwrap();

  assert_eq!(
    env_file_value(&with, "BMO_DISCORD_ACCOUNT_URL").as_deref(),
    Some("http://127.0.0.1:4300")
  );
  assert_eq!(
    env_file_value(&with, "BMO_DISCORD_ACCOUNT_TOKEN_FILE"),
    Some(root.join("env/web.token").display().to_string())
  );
  assert_eq!(
    env_file_value(&with, "BMO_DISCORD_IDENTITY_FILE"),
    Some(root.join("env/identity/discord.token").display().to_string())
  );
}
