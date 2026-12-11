//! The receiver called under the unit's key and, where it refuses the key 401 or 403, once more under the old token
//! (docs/boundary-api.md, 「Calls made on the receiving side」): against a receiver on its old release, one that takes
//! the key, one refusing both, and a unit that holds no old token; on a body sent and on a page read.

use std::sync::{Arc, Mutex};

use axum::Json;
use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use bmo_chat::{ChatReceiver, ChatReceiverLink, Deletion, RoomsQuery};
use bmo_discord::receiver_link::ReceiverLinks;
use serde_json::json;

const KEY: &str = "example-unit-key";
const OLD: &str = "example-old-token";

#[derive(Clone)]
struct Stand {
  admitted: &'static str,
  refusal: StatusCode,
  bearers: Arc<Mutex<Vec<String>>>,
}

async fn answer(State(stand): State<Stand>, request: Request) -> Response {
  let bearer = request
    .headers()
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .unwrap_or_default()
    .to_owned();
  let admitted = bearer == stand.admitted;

  stand.bearers.lock().unwrap().push(bearer);
  match (admitted, request.uri().path()) {
    (false, _) => (stand.refusal, Json(json!({ "code": "forbidden", "error": "refused" }))).into_response(),
    (true, "/rooms") => Json(json!({ "items": [], "more": false })).into_response(),
    (true, _) => Json(json!({})).into_response(),
  }
}

/// A receiver taking only `admitted`, refusing any other bearer with `refusal`, and the bearers it was sent.
async fn receiver(admitted: &'static str, refusal: u16) -> (String, Arc<Mutex<Vec<String>>>) {
  let bearers = Arc::new(Mutex::new(Vec::new()));
  let stand = Stand {
    admitted,
    refusal: StatusCode::from_u16(refusal).unwrap(),
    bearers: bearers.clone(),
  };
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move {
    axum::serve(listener, Router::new().fallback(answer).with_state(stand)).await.unwrap();
  });

  (address, bearers)
}

fn links(address: &str, old: Option<&str>) -> ReceiverLinks {
  ReceiverLinks::new(
    ChatReceiverLink::new(address, KEY),
    old.map(|old| ChatReceiverLink::new(address, old)),
  )
}

fn deletion() -> Deletion {
  Deletion {
    via: "discord".to_owned(),
    room_id: 7,
    message_ids: vec![1],
    stamps: Vec::new(),
  }
}

fn rooms() -> RoomsQuery {
  RoomsQuery {
    via: "discord".to_owned(),
    after: None,
    limit: None,
  }
}

fn seen(bearers: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
  bearers.lock().unwrap().clone()
}

#[tokio::test]
async fn a_receiver_on_its_old_release_is_asked_again_under_the_old_token_and_its_answer_stands() {
  for refusal in [401, 403] {
    let (address, bearers) = receiver(OLD, refusal).await;
    let links = links(&address, Some(OLD));

    links.deleted(deletion()).await.unwrap();
    links.rooms(rooms()).await.unwrap();

    assert_eq!(seen(&bearers), [KEY, OLD, KEY, OLD], "each call: the key once, then the old token once");
  }
}

#[tokio::test]
async fn a_receiver_that_takes_the_key_is_asked_once_and_never_under_the_old_token() {
  let (address, bearers) = receiver(KEY, 403).await;

  links(&address, Some(OLD)).deleted(deletion()).await.unwrap();

  assert_eq!(seen(&bearers), [KEY]);
}

#[tokio::test]
async fn a_receiver_refusing_both_is_asked_twice_at_most_and_the_refusal_is_returned_without_either_token()
{
  let (address, bearers) = receiver("another-token", 401).await;
  let failure = links(&address, Some(OLD)).deleted(deletion()).await.unwrap_err().to_string();

  assert!(failure.contains("401"), "{failure}");
  assert!(!failure.contains(KEY) && !failure.contains(OLD), "{failure}");
  assert_eq!(seen(&bearers), [KEY, OLD]);
}

#[tokio::test]
async fn a_unit_with_no_old_token_asks_once_and_the_refusal_is_returned() {
  let (address, bearers) = receiver(OLD, 403).await;
  let failure = links(&address, None).deleted(deletion()).await.unwrap_err().to_string();

  assert!(failure.contains("403"), "{failure}");
  assert_eq!(seen(&bearers), [KEY]);
}

#[tokio::test]
async fn any_other_refusal_is_not_asked_again() {
  let (address, bearers) = receiver(OLD, 404).await;

  links(&address, Some(OLD)).deleted(deletion()).await.unwrap_err();

  assert_eq!(seen(&bearers), [KEY]);
}
