//! The node service called under the unit's key and, where it refuses the key 401 or 403, once more under the old
//! caller token (docs/boundary-api.md, 「Callers」), on every route the person road takes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use bmo_discord::config::People;
use bmo_discord::person_road::{NodeRuns, NodeService, PersonRoad};
use serde_json::json;

const KEY: &str = "example-unit-key";
const OLD: &str = "example-caller-token";

/// A node service taking only `admitted`, refusing any other bearer with `refusal`, and the bearers it was sent.
async fn node(admitted: &'static str, refusal: u16) -> (String, Arc<Mutex<Vec<String>>>) {
  let bearers = Arc::new(Mutex::new(Vec::new()));
  let heard = bearers.clone();
  let app = Router::new().fallback(move |request: Request| async move {
    let bearer = request
      .headers()
      .get(header::AUTHORIZATION)
      .and_then(|value| value.to_str().ok())
      .and_then(|value| value.strip_prefix("Bearer "))
      .unwrap_or_default()
      .to_owned();
    let taken = bearer == admitted;

    heard.lock().unwrap().push(bearer);

    if taken {
      axum::Json(json!({ "shell": "posix", "exit": 0, "stdout": "", "stderr": "" })).into_response()
    } else {
      StatusCode::from_u16(refusal).unwrap().into_response()
    }
  });
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move {
    axum::serve(listener, app).await.unwrap();
  });

  (address, bearers)
}

// A folder holding the unit's key and its caller token.
struct Files(PathBuf);

impl Files {
  fn new(name: &str) -> Self {
    let folder = std::env::temp_dir().join(format!("discord-node-key-{name}-{}", std::process::id()));

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("discord.token"), format!("{KEY}\n")).unwrap();
    std::fs::write(folder.join("discord-node.token"), format!("{OLD}\n")).unwrap();

    Self(folder)
  }
}

impl Drop for Files {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

#[tokio::test]
async fn every_route_of_the_road_asks_under_the_key_first_and_once_more_under_the_token_where_refused() {
  let files = Files::new("routes");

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
  let files = Files::new("refused");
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
  let files = Files::new("configured");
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
