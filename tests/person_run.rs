//! The program a person's node runs (docs/people.md, 「The program on the node」 and 「What a run does」), against
//! a stand-in Discord: what leaves the machine, and what an answer says when Discord will not do the act.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use bmo_discord::person_call::{ContactRow, Done, PersonAct, PersonAnswer, PersonCall};
use bmo_discord::person_run::{run, written};
use bmo_discord::policy::POLICY;
use serde_json::{Value, json};

use crate::stand_in::gateway;

/// The channel and the account a scripted write answers with.
const CHANNEL: &str = "1234567890123456789";
const ACCOUNT: &str = "222222222222222222";
const TOKEN: &str = "a-token-for-tests";

/// One call on one account, addressed at the stand-in Discord on `port`.
fn call(act: PersonAct, port: u16) -> PersonCall {
  PersonCall {
    act,
    token: TOKEN.to_owned(),
    api: format!("http://127.0.0.1:{port}"),
    client: "test-road".to_owned(),
  }
}

/// One request the stand-in Discord saw: how it was addressed, the credential and client it carried, and the
/// body it brought.
#[derive(Clone)]
struct Seen {
  method: String,
  path: String,
  headers: Vec<(String, String)>,
  body: Value,
}

impl Seen {
  /// The value one header was carried with, where it was carried at all.
  fn header(&self, name: &str) -> Option<&str> {
    self.headers.iter().find(|(held, _)| held == name).map(|(_, value)| value.as_str())
  }
}

/// What the stand-in Discord was asked.
#[derive(Default)]
struct Asked {
  seen: Vec<Seen>,
}

impl Asked {
  fn one(&self, method: &str, tail: &str) -> Option<Seen> {
    self
      .seen
      .iter()
      .find(|seen| seen.method == method && seen.path.ends_with(tail))
      .cloned()
  }

  fn held(&self) -> Vec<(String, String)> {
    self.seen.iter().map(|seen| (seen.method.clone(), seen.path.clone())).collect()
  }
}

/// A stand-in Discord answering from a script and holding the first answer for each path it is asked about.
struct Discord {
  asked: Mutex<Asked>,
  /// The answer for each `(METHOD path suffix)`, and the status to answer it with.
  script: Mutex<Vec<(String, String, Value, u16)>>,
}

impl Discord {
  fn new(script: Vec<(&str, &str, Value, u16)>) -> Arc<Self> {
    Arc::new(Self {
      asked: Mutex::new(Asked::default()),
      script: Mutex::new(
        script
          .into_iter()
          .map(|(method, path, body, status)| (method.to_owned(), path.to_owned(), body, status))
          .collect(),
      ),
    })
  }

  fn asked(&self) -> Asked {
    let mut held = Asked::default();
    held.seen.clone_from(&self.asked.lock().expect("the record is readable").seen);
    held
  }

  fn answered(&self, method: &str, path: &str) -> Option<(Value, u16)> {
    self
      .script
      .lock()
      .expect("the script is readable")
      .iter()
      .find(|(held, tail, _, _)| held == method && path.ends_with(tail))
      .map(|(_, _, body, status)| (body.clone(), *status))
  }

  fn router(self: Arc<Self>) -> Router {
    Router::new()
      .fallback(
        |State(discord): State<Arc<Self>>, request: axum::http::Request<axum::body::Body>| async move {
          let method = request.method().as_str().to_owned();
          let path = request.uri().path().to_owned();
          let headers: Vec<(String, String)> = request
            .headers()
            .iter()
            .filter(|(name, _)| {
              ["authorization", "user-agent", "content-type"]
                .contains(&name.as_str().to_lowercase().as_str())
            })
            .map(|(name, value)| (name.as_str().to_owned(), value.to_str().unwrap_or_default().to_owned()))
            .collect();
          let bytes = axum::body::to_bytes(request.into_body(), 1_000_000)
            .await
            .expect("a test body is small");
          let body: Value = if bytes.is_empty() {
            Value::Null
          } else {
            serde_json::from_slice(&bytes).expect("a test body is JSON")
          };

          discord.asked.lock().expect("the record is readable").seen.push(Seen {
            method: method.clone(),
            path: path.clone(),
            headers,
            body,
          });

          let (answer, status) = discord.answered(&method, &path).unwrap_or((json!({}), 200));
          let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);

          (status, axum::Json(answer))
        },
      )
      .with_state(self)
  }
}

/// The Discord every test starts with: its own one-to-one channels, its friends, and a message answer.
fn standing(channels: Value, relationships: Value) -> Arc<Discord> {
  Discord::new(vec![
    ("GET", "/users/@me/channels", channels, 200),
    ("GET", "/users/@me/relationships", relationships, 200),
    (
      "POST",
      "/users/@me/channels",
      json!({ "id": "900", "type": 1, "recipients": [{ "id": "111", "global_name": "First Friend" }] }),
      200,
    ),
    ("POST", "/messages", json!({ "id": "99887766", "author": { "id": ACCOUNT } }), 200),
  ])
}

#[tokio::test]
async fn words_go_out_on_the_bare_token_as_the_named_client() {
  let discord = standing(json!([]), json!([]));
  let port = gateway(discord.clone().router()).await;

  let answer = run(&call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "bmo> I am here myself".to_owned(),
      reply_to: None,
    },
    port,
  ))
  .await;

  assert_eq!(
    answer,
    PersonAnswer::Done {
      done: Done::Written {
        message: Some("99887766".to_owned()),
        author: Some(ACCOUNT.to_owned())
      },
    }
  );
  let seen = discord.asked().one("POST", "/messages").expect("the write was asked");

  assert_eq!(seen.path, format!("/channels/{CHANNEL}/messages"));
  assert_eq!(
    seen.header("authorization"),
    Some(TOKEN),
    "a user account's token goes bare, where the bot's goes under the Bot scheme"
  );
  assert_eq!(seen.header("user-agent"), Some("test-road"));
  assert_eq!(seen.body, json!({ "content": "bmo> I am here myself" }));
}

#[tokio::test]
async fn a_reply_points_at_its_message_without_failing_whole() {
  let discord = standing(json!([]), json!([]));
  let port = gateway(discord.clone().router()).await;

  run(&call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "answering that".to_owned(),
      reply_to: Some("5566".to_owned()),
    },
    port,
  ))
  .await;

  let seen = discord.asked().one("POST", "/messages").expect("the write was asked");

  assert_eq!(
    seen.body["message_reference"],
    json!({ "message_id": "5566", "fail_if_not_exists": false })
  );
}

#[tokio::test]
async fn a_listing_merges_the_channels_and_friends_the_account_has() {
  let discord = standing(
    json!([
      { "id": "900", "type": 1, "recipients": [{ "id": "111", "global_name": "First Friend" }] },
      // A group channel is a room of several, never a person's own one-to-one.
      { "id": "901", "type": 3, "recipients": [{ "id": "111" }, { "id": "222" }] },
      // A one-to-one naming two recipients names nobody.
      { "id": "902", "type": 1, "recipients": [] },
      { "id": "903", "type": 1, "recipients": [{ "id": "333", "username": "third" }] },
    ]),
    json!([
      { "type": 0, "id": "111", "nickname": "My friend", "user": { "id": "111", "global_name": "First Friend" } },
      { "type": 0, "id": "444", "user": { "id": "444", "global_name": "Fourth Friend" } },
      // A blocked account and one the person only asked are nobody's contacts.
      { "type": 1, "id": "555", "user": { "id": "555", "global_name": "Blocked" } },
      { "type": 2, "id": "666", "user": { "id": "666", "global_name": "Asked me" } },
    ]),
  );
  let port = gateway(discord.clone().router()).await;

  let answer = run(&call(PersonAct::Contacts, port)).await;

  assert_eq!(
    answer,
    PersonAnswer::Done {
      done: Done::Contacts {
        people: vec![
          // The channel names the person first, and the friendship adds no second row for them.
          ContactRow {
            user: "111".to_owned(),
            name: "First Friend".to_owned(),
            channel: Some("900".to_owned())
          },
          ContactRow {
            user: "333".to_owned(),
            name: "third".to_owned(),
            channel: Some("903".to_owned())
          },
          ContactRow {
            user: "444".to_owned(),
            name: "Fourth Friend".to_owned(),
            channel: None
          },
        ],
      },
    },
    "the account's channels and friends, each once, and none the account cannot write to"
  );
  assert_eq!(
    discord.asked().held(),
    vec![
      ("GET".to_owned(), "/users/@me/channels".to_owned()),
      ("GET".to_owned(), "/users/@me/relationships".to_owned()),
    ]
  );
}

#[tokio::test]
async fn a_friend_known_by_a_name_the_person_gave_them_is_named_by_it() {
  let discord = standing(
    json!([]),
    json!([{ "type": 0, "id": "111", "nickname": "My friend", "user": { "id": "111", "global_name": "First Friend" } }]),
  );
  let port = gateway(discord.clone().router()).await;

  let answer = run(&call(PersonAct::Contacts, port)).await;

  let PersonAnswer::Done {
    done: Done::Contacts { people },
  } = answer
  else {
    panic!("the listing went round, not {answer:?}");
  };
  assert_eq!(people[0].name, "My friend", "the name the person gave them stands before their own");
}

#[tokio::test]
async fn the_one_to_one_that_stands_is_taken_and_none_is_opened_beside_it() {
  let discord = standing(
    json!([{ "id": "900", "type": 1, "recipients": [{ "id": "111", "global_name": "First Friend" }] }]),
    json!([]),
  );
  let port = gateway(discord.clone().router()).await;

  let answer = run(&call(
    PersonAct::Open {
      user: "111".to_owned(),
    },
    port,
  ))
  .await;

  assert_eq!(
    answer,
    PersonAnswer::Done {
      done: Done::Opened {
        channel: "900".to_owned(),
        recipient: "111".to_owned(),
        name: Some("First Friend".to_owned()),
      },
    }
  );
  assert!(
    discord.asked().one("POST", "/users/@me/channels").is_none(),
    "no second channel is opened"
  );
}

#[tokio::test]
async fn a_one_to_one_is_opened_with_no_line_where_none_stands() {
  let discord = standing(json!([]), json!([]));
  let port = gateway(discord.clone().router()).await;

  let answer = run(&call(
    PersonAct::Open {
      user: "111".to_owned(),
    },
    port,
  ))
  .await;

  assert_eq!(
    answer,
    PersonAnswer::Done {
      done: Done::Opened {
        channel: "900".to_owned(),
        recipient: "111".to_owned(),
        name: Some("First Friend".to_owned()),
      },
    }
  );
  let seen = discord.asked().one("POST", "/users/@me/channels").expect("a channel was opened");

  assert_eq!(seen.body, json!({ "recipient_id": "111" }), "the channel is opened with no line in it");
}

#[tokio::test]
async fn a_token_discord_will_not_take_is_refused_with_its_own_words() {
  let discord =
    Discord::new(vec![("POST", "/messages", json!({ "message": "invalid token", "code": 50006 }), 401)]);
  let port = gateway(discord.router()).await;

  let answer = run(&call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "words".to_owned(),
      reply_to: None,
    },
    port,
  ))
  .await;

  assert_eq!(
    answer,
    PersonAnswer::Refused {
      reason: POLICY
        .people
        .token_refused
        .replace("{status}", "401")
        .replace("{said}", "invalid token"),
    }
  );
}

#[tokio::test]
async fn a_rate_limit_is_a_failure_naming_the_seconds_it_asked_for() {
  let discord =
    Discord::new(vec![("POST", "/messages", json!({ "message": "slow down", "retry_after": 2.5 }), 429)]);
  let port = gateway(discord.clone().router()).await;

  let answer = run(&call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "words".to_owned(),
      reply_to: None,
    },
    port,
  ))
  .await;

  assert_eq!(
    answer,
    PersonAnswer::Failed {
      reason: POLICY.people.rate_limited.replace("{said}", "slow down").replace("{seconds}", "3"),
    }
  );
  assert_eq!(
    discord.asked().held().iter().filter(|(_, path)| path.ends_with("/messages")).count(),
    1,
    "a rate limit is not retried within the call"
  );
}

#[tokio::test]
async fn a_discord_that_cannot_be_reached_fails_saying_so() {
  let port = 9;

  let answer = run(&call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "words".to_owned(),
      reply_to: None,
    },
    port,
  ))
  .await;

  let PersonAnswer::Failed { reason } = answer else {
    panic!("a failure of this one time, not {answer:?}");
  };
  assert!(reason.starts_with("Discord could not be reached"), "{reason}");
}

#[test]
fn the_answer_stands_in_the_account_folder_and_is_printed_whole() {
  let holding: PathBuf = std::env::temp_dir().join(format!("discord-answer-{}", std::process::id()));
  let _ = std::fs::remove_dir_all(&holding);
  std::fs::create_dir_all(&holding).expect("the temporary directory takes a folder");
  let answer = PersonAnswer::Done {
    done: Done::Contacts {
      people: vec![ContactRow {
        user: "111".to_owned(),
        name: "Élodie".to_owned(),
        channel: None,
      }],
    },
  };

  let line = written(Path::new(&holding), &answer);

  let held = std::fs::read(holding.join(&POLICY.people.answer_file)).expect("the answer was written");
  assert_eq!(
    String::from_utf8(held).expect("the answer is UTF-8"),
    serde_json::to_string(&answer).unwrap()
  );
  assert!(
    bmo_discord::person_road::answer_of(&format!("some noise\n{line}")).is_some(),
    "the printed line reads back as the answer it carries"
  );
  let _ = std::fs::remove_dir_all(&holding);
}

#[tokio::test]
async fn every_call_carries_the_account_s_token_and_the_client_name() {
  let discord = standing(json!([]), json!([]));
  let port = gateway(discord.clone().router()).await;

  run(&call(PersonAct::Contacts, port)).await;

  let channels = discord.asked().one("GET", "/users/@me/channels").expect("the channels were asked");
  let friends = discord.asked().one("GET", "/users/@me/relationships").expect("the friends were asked");

  assert_eq!(channels.header("authorization"), Some(TOKEN));
  assert_eq!(friends.header("user-agent"), Some("test-road"));
}
