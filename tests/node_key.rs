//! The node service called under the unit's key and, where it refuses the key 401 or 403, once more under the old
//! caller token (docs/boundary-api.md, 「Callers」), on every route the person road takes.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use bmo_discord::config::People;
use bmo_discord::person_road::{NodeRuns, NodeService, PersonRoad};
use serde_json::json;

use crate::stand_in::{Folder, keyed};

const KEY: &str = "example-unit-key";
const OLD: &str = "example-caller-token";

/// A node service taking only `admitted`, refusing any other bearer with `refusal`, and the bearers it was sent.
async fn node(admitted: &'static str, refusal: u16) -> (String, Arc<Mutex<Vec<String>>>) {
  keyed(
    admitted,
    refusal,
    |_| json!({ "shell": "posix", "exit": 0, "stdout": "", "stderr": "" }),
  )
  .await
}

/// A folder holding the unit's key and its caller token.
fn files(name: &str) -> Folder {
  let folder = Folder::new("node-key", name);

  std::fs::write(folder.0.join("discord.token"), format!("{KEY}\n")).unwrap();
  std::fs::write(folder.0.join("discord-node.token"), format!("{OLD}\n")).unwrap();

  folder
}

#[tokio::test]
async fn every_route_of_the_road_asks_under_the_key_first_and_once_more_under_the_token_where_refused() {
  let files = files("routes");

  for (admitted, refusal, calls) in
    [(KEY, 401, &[KEY][..]), (OLD, 401, &[KEY, OLD][..]), (OLD, 403, &[KEY, OLD][..])]
  {
    let (base, bearers) = node(admitted, refusal).await;
    let service = NodeService::new(&base, &files.0.join("discord-node.token"))
      .keyed(Some(&files.0.join("discord.token")));

    service.shell("node-a").await.expect("the target");
    service.run("node-a", 7, "linux", "true", BTreeMap::new()).await.expect("the run");
    service.upload("node-a", 7, "/x", b"bytes".to_vec()).await.expect("the upload");
    service.download("node-a", 7, "/x").await.expect("the download");

    assert_eq!(*bearers.lock().unwrap(), calls.repeat(4), "{admitted} {refusal}");
  }
}

#[tokio::test]
async fn a_token_refused_too_is_not_tried_again_and_a_unit_with_no_key_asks_under_the_token() {
  let files = files("refused");
  let (base, bearers) = node("another-token", 403).await;
  let token = files.0.join("discord-node.token");
  let missing = files.0.join("missing");

  assert!(
    NodeService::new(&base, &token)
      .keyed(Some(&files.0.join("discord.token")))
      .shell("node-a")
      .await
      .is_err()
  );
  assert_eq!(*bearers.lock().unwrap(), [KEY, OLD]);

  bearers.lock().unwrap().clear();
  assert!(NodeService::new(&base, &token).keyed(Some(&missing)).shell("node-a").await.is_err());
  assert_eq!(*bearers.lock().unwrap(), [OLD]);
}

#[tokio::test]
async fn the_configured_road_asks_its_node_under_the_key_the_account_settings_name() {
  let files = files("configured");
  let (base, bearers) = node("another-token", 401).await;
  let people = People {
    node_url: base,
    node_token_file: files.0.join("discord-node.token"),
    secrets: files.0.clone(),
    program_dir: files.0.clone(),
    api: "http://127.0.0.1:9".to_owned(),
    socket: "ws://127.0.0.1:9".to_owned(),
    client: "test-road".to_owned(),
  };

  PersonRoad::configured(&people, Some(&files.0.join("discord.token")))
    .stop(7, "node-a")
    .await;

  assert_eq!(*bearers.lock().unwrap(), [KEY, OLD]);
}
