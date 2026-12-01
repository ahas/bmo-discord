//! The road a call on another unit takes, and the road a unit is answered on: the unit's socket
//! where one answers beside its port on this machine, its address everywhere else
//! (`docs/boundary-api.md`, bmo-app-sdk's `docs/transport.md`).

use std::path::{Path, PathBuf};

use axum::Router;
use axum::routing::get;
use bmo_discord::person_road::{NodeRuns, NodeService};
use bmo_discord::seam::Gateway;
use serde_json::Value;

/// A gateway and node service answering the roads' health and file routes, each saying which road answered.
fn road(said: &'static str) -> Router {
  Router::new()
    .route(
      "/health",
      get(move || async move {
        axum::Json(serde_json::json!({ "ready": true, "reason": said, "version": "road" }))
      }),
    )
    .route("/nodes/{node}/file", get(move || async move { said }))
}

/// A token file of one road's caller, let go when that caller's assertions have run.
struct TokenFile(PathBuf);

impl TokenFile {
  fn of(name: &str) -> Self {
    let path = std::env::temp_dir().join(format!("discord-road-{name}-token"));
    std::fs::write(&path, "road-token\n").expect("the temporary directory takes a file");

    Self(path)
  }

  fn path(&self) -> &Path {
    &self.0
  }
}

impl Drop for TokenFile {
  fn drop(&mut self) {
    let _ = std::fs::remove_file(&self.0);
  }
}

/// What the base's own client for this address is answered with.
async fn base_client_says(base: &str) -> String {
  let client = bmo_app_transport::client(base).expect("a client for one address always builds");
  let answered = client.get(format!("{base}/health")).send().await.expect("the unit answered");
  let answered: Value = answered.json().await.expect("the answer is JSON");

  answered["reason"].as_str().expect("the answer named its road").to_owned()
}

/// What this service's own seam client of the gateway on this port is answered with.
async fn gateway_says(port: u16) -> String {
  let health = Gateway::new(port, "road-token").health().await.expect("the gateway answered");

  health.reason.expect("the answer named its road")
}

/// What this service's own caller of the node service on this address is answered with.
async fn node_road_says(base: &str, token_file: &TokenFile) -> String {
  let said = NodeService::new(base, token_file.path())
    .download("road", 7, "/x")
    .await
    .expect("the node answered");

  String::from_utf8(said).expect("the answer names its road")
}

#[tokio::test]
async fn a_call_to_a_unit_with_a_socket_beside_its_port_is_answered_on_that_socket() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let base = format!("http://127.0.0.1:{port}");
  let sockets = bmo_app_transport::beside(&listener);
  let held = sockets.into_iter().next().expect("the socket beside the port");
  // The road is answered by the listener, the path kept by its standing: the test serves on the
  // one and clears the other when its own assertions have run.
  let (on_socket, standing) = held.into_parts();
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, road("socket")).await });
  let token = TokenFile::of("socket");

  assert_eq!(
    base_client_says(&base).await,
    "socket",
    "the base's client reached the unit by its socket"
  );
  assert_eq!(gateway_says(port).await, "socket", "the seam reached the gateway by its socket");
  assert_eq!(
    node_road_says(&base, &token).await,
    "socket",
    "the person road reached the node by its socket"
  );

  over_address.abort();
  over_socket.abort();
  drop(standing);
}

#[tokio::test]
async fn a_call_to_a_unit_with_no_socket_beside_its_port_is_answered_on_its_address() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let base = format!("http://127.0.0.1:{port}");
  if let Some(standing) = bmo_app_transport::path_for(&base) {
    let _ = std::fs::remove_file(standing);
  }
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });
  let token = TokenFile::of("address");

  assert_eq!(base_client_says(&base).await, "address", "with no socket the address carries the call");
  assert_eq!(gateway_says(port).await, "address", "with no socket the address carries the seam");
  assert_eq!(
    node_road_says(&base, &token).await,
    "address",
    "with no socket the address carries the person road"
  );

  over_address.abort();
}
