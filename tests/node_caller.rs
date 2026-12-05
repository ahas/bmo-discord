//! The person road readied by the deployment (docs/people.md, 「Standing up the road」): what is
//! missing is written once, and what stands is left as it is.

use bmo_discord::env_file::env_file_value;
use bmo_discord::node_caller::ready;

/// A data root of the test's own, taken away with it.
struct Root(std::path::PathBuf);

impl Root {
  fn new(name: &str) -> Self {
    let path = std::env::temp_dir().join(format!("discord-node-caller-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the temporary directory takes a folder");
    Self(path)
  }
}

impl Drop for Root {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

#[test]
fn a_deployment_lays_the_token_the_declaration_and_the_env_lines_once() {
  let dir = Root::new("once");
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
  assert_eq!(token.trim().len(), 64);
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
  let dir = Root::new("no-node");
  let readied = ready(&dir.0).unwrap();
  let env = std::fs::read_to_string(dir.0.join("env/discord.env")).unwrap();

  assert!(readied.declared);
  assert_eq!(env_file_value(&env, "BMO_DISCORD_NODE_URL"), None);
  assert!(readied.said.iter().any(|line| line.contains("BMO_DISCORD_NODE_URL is left unset")));
}
