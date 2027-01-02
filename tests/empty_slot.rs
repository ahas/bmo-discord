//! The service started with nothing filling `agency/machines`: the bot's conversation goes both ways, a message
//! the gateway hands over reaching the receiver and an answer reaching the gateway.

use std::process::Stdio;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::header::AUTHORIZATION;
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Json, Response};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::stand_in::{Folder, ROUTE_TOKEN, closed_port, gateway};

const ROOM: i64 = 100;
const PATIENCE: Duration = Duration::from_secs(20);

// The bearer the receiver stand-in takes: the unit's own key.
const UNIT_KEY: &str = "Bearer example-unit-key";

// A stand-in that reports each request by `method path` with its body and answers what `answer` makes of it.
async fn stand_in(answer: fn(&str, &Value) -> Response) -> (u16, UnboundedReceiver<(String, Value)>) {
  telling(false, answer).await
}

// The same, each request reported with the bearer it came under where `bearers` says so.
async fn telling(
  bearers: bool,
  answer: fn(&str, &Value) -> Response,
) -> (u16, UnboundedReceiver<(String, Value)>) {
  let (heard, requests) = unbounded_channel();
  let routes = Router::new().fallback(move |request: Request| {
    let heard = heard.clone();

    async move {
      let mut asked = format!("{} {}", request.method(), request.uri().path());

      if bearers {
        let bearer = request.headers().get(AUTHORIZATION).and_then(|value| value.to_str().ok());

        asked = format!("{asked} {}", bearer.unwrap_or_default());
      }

      let bytes = axum::body::to_bytes(request.into_body(), usize::MAX).await.unwrap_or_default();
      let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
      let _ = heard.send((asked.clone(), body.clone()));

      answer(&asked, &body)
    }
  });

  (gateway(routes).await, requests)
}

async fn until(heard: &mut UnboundedReceiver<(String, Value)>, wanted: &str) -> Value {
  tokio::time::timeout(PATIENCE, async {
    loop {
      let (asked, body) = heard.recv().await.expect("the stand-in serves");

      if asked == wanted {
        return body;
      }
    }
  })
  .await
  .expect("the request came")
}

#[tokio::test]
async fn with_no_machines_the_service_starts_and_the_bot_hears_and_answers() {
  let (account, mut asked_of_account) = stand_in(|asked, _| match asked {
    "GET /attachments" => Json(json!({ "attachments": [] })).into_response(),
    _ => Json(json!({})).into_response(),
  })
  .await;
  // The receiver takes the unit's key alone, and under `/chat` alone, as the installed address names it.
  let (receiver, mut handed) = telling(true, |asked, body| {
    let mut words = asked.splitn(3, ' ');
    let (method, path, bearer) = (words.next(), words.next().unwrap_or_default(), words.next());

    match path.strip_prefix("/chat") {
      _ if bearer != Some(UNIT_KEY) => StatusCode::FORBIDDEN.into_response(),
      Some("/accounts" | "/rooms") => Json(json!({ "items": [], "more": false })).into_response(),
      Some(_) if method == Some(Method::PUT.as_str()) => {
        (StatusCode::CREATED, Json(body.clone())).into_response()
      }
      _ => StatusCode::NOT_FOUND.into_response(),
    }
  })
  .await;
  let (bot, mut sent) = stand_in(|asked, _| match asked {
    "GET /health" => Json(json!({ "ready": true, "version": "0" })).into_response(),
    "POST /sends" => (StatusCode::CREATED, Json(json!({ "messageId": 6, "missed": [] }))).into_response(),
    _ => Json(json!({})).into_response(),
  })
  .await;

  let home = Folder::new("empty-slot", "conversation");
  let kept = |name: &str, text: &str| {
    let path = home.0.join(name);
    std::fs::write(&path, text).unwrap();
    path
  };
  let port = closed_port();
  let mut service = Command::new(env!("CARGO_BIN_EXE_bmo-discord"))
    .arg("serve")
    .env_clear()
    .env("HOME", &home.0)
    .env("BMO_DATA_DIR", home.0.join("data"))
    .env("BMO_DISCORD_PORT", port.to_string())
    .env("BMO_DISCORD_GATEWAY_PORT", bot.to_string())
    .env("BMO_DISCORD_ROUTE_TOKEN", ROUTE_TOKEN)
    .env("BMO_DISCORD_TOKEN", "example-bot-token")
    .env("BMO_DISCORD_RECEIVER_URL", format!("http://127.0.0.1:{receiver}/chat"))
    .env("BMO_DISCORD_RECEIVER_TOKEN", "example-receiver-token")
    .env("BMO_DISCORD_PEOPLE_SECRETS", home.0.join("secrets"))
    .env("BMO_DISCORD_PERSON_DIR", home.0.join("person"))
    .env("BMO_DISCORD_ACCOUNT_URL", format!("http://127.0.0.1:{account}"))
    .env("BMO_DISCORD_ACCOUNT_TOKEN_FILE", kept("web.token", "example-web-token\n"))
    .env("BMO_DISCORD_IDENTITY_FILE", kept("discord.token", "example-unit-key\n"))
    .stdout(Stdio::piped())
    .kill_on_drop(true)
    .spawn()
    .expect("the service runs");
  let mut lines = BufReader::new(service.stdout.take().expect("piped")).lines();
  let serving = tokio::time::timeout(PATIENCE, async {
    while let Some(line) = lines.next_line().await.expect("a line") {
      if line.contains("serving on") {
        return true;
      }
    }
    false
  });
  assert!(serving.await.expect("the service says it serves"), "the service ended before it served");
  until(&mut asked_of_account, "GET /attachments").await;

  let client = reqwest::Client::new();
  let message = json!({ "origin": "live", "senderId": 55, "senderName": "Someone", "sentAt": 1_700_000_000_000_i64,
    "text": "ping", "replyToMessageId": null, "via": "discord", "album": null, "mode": "bot-account" });
  let heard = client
    .put(format!("http://127.0.0.1:{port}/rooms/{ROOM}/messages/5"))
    .bearer_auth(ROUTE_TOKEN)
    .json(&message)
    .send()
    .await
    .expect("the service answers");
  assert_eq!(heard.status(), StatusCode::CREATED);
  let delivery = format!("PUT /chat/rooms/{ROOM}/messages/5 {UNIT_KEY}");
  let read_at_start = format!("GET /chat/accounts {UNIT_KEY}");
  let mut calls = Vec::new();
  let mut delivered = Value::Null;
  let text = tokio::time::timeout(PATIENCE, async {
    loop {
      let (asked, body) = handed.recv().await.expect("the stand-in serves");

      calls.push(asked.clone());

      if asked == delivery {
        delivered = body["text"].clone();
      }

      // The accounts read is the start's own call.
      if !delivered.is_null() && calls.contains(&read_at_start) {
        return delivered;
      }
    }
  })
  .await
  .expect("the message was handed over");
  assert_eq!(text, "ping");

  let answered = client
    .post(format!("http://127.0.0.1:{port}/sends"))
    .bearer_auth(ROUTE_TOKEN)
    .json(&json!({ "roomId": ROOM, "kind": "text", "fields": { "text": "pong" } }))
    .send()
    .await
    .expect("the service answers");
  let (status, said) = (answered.status(), answered.text().await.unwrap());
  assert_eq!(status, StatusCode::CREATED, "{said}");
  assert_eq!(until(&mut sent, "POST /sends").await["fields"]["text"], "pong");

  while let Ok((asked, _)) = handed.try_recv() {
    calls.push(asked);
  }

  assert!(
    calls.iter().all(|asked| asked.ends_with(UNIT_KEY)),
    "the old token never came: {calls:?}"
  );
  assert_eq!(calls.iter().filter(|asked| **asked == delivery).count(), 1, "{calls:?}");
}
