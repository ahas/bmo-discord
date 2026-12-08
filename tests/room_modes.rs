//! A room as the service answers it is the gateway's room with `modes` narrowed to the voices the declaration
//! has active, and every active voice where the gateway names none (docs/api.md, 「Rooms」).

use axum::Router;
use axum::routing::get;
use bmo_chat::{ChatProvider, ChatVoice};
use serde_json::json;

use crate::stand_in::{Road, closed_port, gateway, provider, provider_over};

/// A stand-in gateway answering a room that names no modes and a room a person's account answers too.
async fn rooms() -> u16 {
  let room = |id: i64, modes: Option<Vec<&'static str>>| {
    json!({
      "id": id, "owns": true, "identity": 7, "privateTo": null, "title": "A Room", "modes": modes,
    })
  };
  let unnamed = room(-5, None);
  let person_answers = room(-6, Some(vec!["bot-account", "human-reader", "human-avatar"]));

  gateway(
    Router::new()
      .route("/rooms/-5", get(move || async move { axum::Json(unnamed) }))
      .route("/rooms/-6", get(move || async move { axum::Json(person_answers) })),
  )
  .await
}

#[tokio::test]
async fn a_room_takes_the_bot_voice_where_the_token_is_set() {
  let port = rooms().await;

  let room = provider(true, port).room(-5).await.unwrap().expect("the gateway knows the room");
  assert_eq!(room.identity, Some(7));
  assert_eq!(room.modes, Some(vec![ChatVoice::BotAccount]));
}

#[tokio::test]
async fn a_room_takes_the_person_voices_only_where_the_person_road_stands() {
  let port = rooms().await;

  let room = provider(true, port).room(-6).await.unwrap().expect("the gateway knows the room");
  assert_eq!(room.modes, Some(vec![ChatVoice::BotAccount]), "no account stands in for a person's own");

  let holding = Road::new("room-modes", Some("a-token-for-tests"), b"program");
  let provider = provider_over(true, port, Some(holding.people(closed_port(), "http://127.0.0.1:9")));
  let room = provider.room(-6).await.unwrap().expect("the gateway knows the room");
  assert_eq!(
    room.modes,
    Some(vec![ChatVoice::BotAccount, ChatVoice::HumanReader, ChatVoice::HumanAvatar])
  );
}
