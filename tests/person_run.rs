//! The program a person's node runs (docs/people.md, 「The program on the node」 and 「What a run does」), against
//! a stand-in Discord: what leaves the machine, and what an answer says when Discord will not do the act.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use bmo_discord::person_call::{Attached, ContactRow, Done, PersonAct, PersonAnswer, PersonCall, SignIn};
use bmo_discord::person_run::{run, written};
use bmo_discord::policy::{POLICY, fill};
use serde_json::{Value, json};

use crate::stand_in::gateway;

/// The channel and the account a scripted write answers with.
const CHANNEL: &str = "1234567890123456789";
const ACCOUNT: &str = "222222222222222222";
const TOKEN: &str = "a-token-for-tests";

/// One call on one account whose sign-in sets its token, addressed at the stand-in Discord on `port`.
fn call(act: PersonAct, port: u16) -> PersonCall {
  signed(
    act,
    port,
    SignIn {
      token: Some(TOKEN.to_owned()),
      ..SignIn::default()
    },
  )
}

/// One call on one account with the sign-in given.
fn signed(act: PersonAct, port: u16, sign_in: SignIn) -> PersonCall {
  PersonCall {
    act,
    sign_in,
    socket: String::new(),
    api: format!("http://127.0.0.1:{port}"),
    client: "test-road".to_owned(),
  }
}

/// A login and password, with the code given.
fn login(code: Option<&str>) -> SignIn {
  SignIn {
    login: Some("tester@example.com".to_owned()),
    password: Some("a-password-for-tests".to_owned()),
    code: code.map(str::to_owned),
    token: None,
  }
}

/// An account's folder of its own for one test, gone when the test ends.
struct Folder(PathBuf);

impl Folder {
  fn new(name: &str) -> Self {
    let path = std::env::temp_dir().join(format!("discord-person-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("the temporary directory takes a folder");
    Self(path)
  }
}

impl Drop for Folder {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

/// One run in a folder of its own.
async fn ran(call: PersonCall) -> PersonAnswer {
  static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
  let folder = Folder::new(&format!("run-{}", RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
  run(&call, &folder.0).await
}

/// One request the stand-in Discord saw: how it was addressed, the credential and client it carried, and the
/// body it brought.
#[derive(Clone)]
struct Seen {
  method: String,
  path: String,
  headers: Vec<(String, String)>,
  body: Value,
  /// The bytes of a body that is not JSON, as a file's upload carries them.
  raw: Vec<u8>,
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

  /// One more answer, held before every scripted one.
  fn answering(&self, method: &str, path: &str, body: Value, status: u16) {
    self
      .script
      .lock()
      .expect("the script is writable")
      .insert(0, (method.to_owned(), path.to_owned(), body, status));
  }

  /// Upload addresses at this stand-in itself for the files a message announces.
  fn uploading(&self, port: u16, count: usize) {
    // Answered last first, the way nothing promises an order, with the ids as numbers.
    let slots: Vec<Value> = (0..count)
      .rev()
      .map(|index| {
        json!({
          "id": index,
          "upload_url": format!("http://127.0.0.1:{port}/upload/{index}"),
          "upload_filename": format!("uploads/{index}/file"),
        })
      })
      .collect();
    self.answering("POST", "/attachments", json!({ "attachments": slots }), 200);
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
          let json = headers
            .iter()
            .any(|(name, value)| name == "content-type" && value.starts_with("application/json"));
          let bytes = axum::body::to_bytes(request.into_body(), 1_000_000)
            .await
            .expect("a test body is small")
            .to_vec();
          let (body, raw) = if json {
            (serde_json::from_slice(&bytes).expect("a test body is JSON"), Vec::new())
          } else {
            (Value::Null, bytes)
          };

          discord.asked.lock().expect("the record is readable").seen.push(Seen {
            method: method.clone(),
            path: path.clone(),
            headers,
            body,
            raw,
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

  let answer = ran(call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "bmo> I am here myself".to_owned(),
      reply_to: None,
      files: vec![],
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

  ran(call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "answering that".to_owned(),
      reply_to: Some("5566".to_owned()),
      files: vec![],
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

/// A file the service laid in the outbox of the account's folder, as the act names it.
fn laid(folder: &Path, name: &str, laid: &str, kind: &str, bytes: &[u8]) -> Attached {
  let outbox = folder.join(&POLICY.people.outbox_folder);
  std::fs::create_dir_all(&outbox).expect("the folder takes an outbox");
  std::fs::write(outbox.join(laid), bytes).expect("the outbox takes a file");
  Attached {
    name: name.to_owned(),
    laid: laid.to_owned(),
    kind: kind.to_owned(),
    size: bytes.len() as u64,
  }
}

#[tokio::test]
async fn files_go_out_attached_to_the_one_message_and_leave_the_outbox() {
  let discord = standing(json!([]), json!([]));
  let port = gateway(discord.clone().router()).await;
  discord.uploading(port, 2);
  let folder = Folder::new("attached");
  let files = vec![
    laid(&folder.0, "cat.png", "0-aa", "picture", b"png bytes"),
    laid(&folder.0, "notes.pdf", "1-bb", "file", b"pdf bytes"),
  ];
  std::fs::write(folder.0.join(&POLICY.people.outbox_folder).join("left-over"), b"old")
    .expect("the outbox takes a file");

  let answer = run(
    &call(
      PersonAct::Write {
        channel: CHANNEL.to_owned(),
        text: "both of them".to_owned(),
        reply_to: Some("5566".to_owned()),
        files,
      },
      port,
    ),
    &folder.0,
  )
  .await;

  assert!(matches!(answer, PersonAnswer::Done { .. }), "{answer:?}");
  let asked = discord.asked();
  let announced = asked.one("POST", "/attachments").expect("the files were announced");
  assert_eq!(announced.path, format!("/channels/{CHANNEL}/attachments"));
  assert_eq!(announced.header("authorization"), Some(TOKEN));
  assert_eq!(
    announced.body,
    json!({ "files": [
      { "id": "0", "filename": "cat.png", "file_size": 9 },
      { "id": "1", "filename": "notes.pdf", "file_size": 9 },
    ] })
  );
  let first = asked.one("PUT", "/upload/0").expect("the picture was uploaded");
  let second = asked.one("PUT", "/upload/1").expect("the document was uploaded");
  assert_eq!(first.raw, b"png bytes");
  assert_eq!(second.raw, b"pdf bytes");
  assert_eq!(first.header("authorization"), None, "the signed upload address takes no token");
  assert_eq!(
    first.header("content-type"),
    Some(""),
    "the signed upload address takes no content type"
  );
  let seen = asked.one("POST", "/messages").expect("the write was asked");
  assert_eq!(seen.path, format!("/channels/{CHANNEL}/messages"));
  assert_eq!(seen.header("authorization"), Some(TOKEN));
  assert_eq!(
    seen.body,
    json!({
      "content": "both of them",
      "message_reference": { "message_id": "5566", "fail_if_not_exists": false },
      "attachments": [
        { "id": "0", "filename": "cat.png", "uploaded_filename": "uploads/0/file" },
        { "id": "1", "filename": "notes.pdf", "uploaded_filename": "uploads/1/file" },
      ],
    })
  );
  let left = std::fs::read_dir(folder.0.join(&POLICY.people.outbox_folder))
    .expect("the outbox stands")
    .count();
  assert_eq!(left, 0, "the write's files and any left before are gone from the outbox");
}

#[tokio::test]
async fn files_with_no_words_carry_no_content() {
  let discord = standing(json!([]), json!([]));
  let port = gateway(discord.clone().router()).await;
  discord.uploading(port, 1);
  let folder = Folder::new("wordless");
  let files = vec![laid(&folder.0, "cat.png", "0-aa", "picture", b"png bytes")];

  run(
    &call(
      PersonAct::Write {
        channel: CHANNEL.to_owned(),
        text: String::new(),
        reply_to: None,
        files,
      },
      port,
    ),
    &folder.0,
  )
  .await;

  let seen = discord.asked().one("POST", "/messages").expect("the write was asked");
  assert_eq!(
    seen.body,
    json!({ "attachments": [{ "id": "0", "filename": "cat.png", "uploaded_filename": "uploads/0/file" }] })
  );
}

#[tokio::test]
async fn a_message_discord_finds_too_large_is_refused_naming_its_files() {
  let discord = Discord::new(vec![(
    "POST",
    "/attachments",
    json!({ "message": "File uploaded exceeds the maximum size", "code": 50045 }),
    400,
  )]);
  let port = gateway(discord.clone().router()).await;
  let folder = Folder::new("too-large");
  let files = vec![laid(&folder.0, "clip.mp4", "0-aa", "file", b"0123456789")];

  let answer = run(
    &call(
      PersonAct::Write {
        channel: CHANNEL.to_owned(),
        text: String::new(),
        reply_to: None,
        files,
      },
      port,
    ),
    &folder.0,
  )
  .await;

  assert_eq!(
    answer,
    PersonAnswer::Refused {
      reason: fill(
        &POLICY.people.files_too_large,
        &[("files", "file clip.mp4, 10 bytes"), ("said", "File uploaded exceeds the maximum size")]
      ),
    }
  );
  assert!(
    discord.asked().one("POST", "/messages").is_none(),
    "no message goes out without its files"
  );
  assert_eq!(
    std::fs::read_dir(folder.0.join(&POLICY.people.outbox_folder))
      .expect("the outbox stands")
      .count(),
    0,
    "a refused write's files are let go too"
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

  let answer = ran(call(PersonAct::Contacts, port)).await;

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

  let answer = ran(call(PersonAct::Contacts, port)).await;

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

  let answer = ran(call(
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

  let answer = ran(call(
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

  let answer = ran(call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "words".to_owned(),
      reply_to: None,
      files: vec![],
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

  let answer = ran(call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "words".to_owned(),
      reply_to: None,
      files: vec![],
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

  let answer = ran(call(
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "words".to_owned(),
      reply_to: None,
      files: vec![],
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

  ran(call(PersonAct::Contacts, port)).await;

  let channels = discord.asked().one("GET", "/users/@me/channels").expect("the channels were asked");
  let friends = discord.asked().one("GET", "/users/@me/relationships").expect("the friends were asked");

  assert_eq!(channels.header("authorization"), Some(TOKEN));
  assert_eq!(friends.header("user-agent"), Some("test-road"));
}

/// A write the tests sign in for.
fn hello() -> PersonAct {
  PersonAct::Write {
    channel: CHANNEL.to_owned(),
    text: "hello".to_owned(),
    reply_to: None,
    files: vec![],
  }
}

/// The Discord a login is answered by: the login's answer, and the write and the code answers beside it.
fn signing(login_answer: Value, login_status: u16) -> Arc<Discord> {
  Discord::new(vec![
    ("POST", "/auth/login", login_answer, login_status),
    ("POST", "/auth/mfa/totp", json!({ "token": "a-coded-token" }), 200),
    ("POST", "/auth/mfa/sms/send", json!({ "phone": "+*******1234" }), 200),
    ("POST", "/messages", json!({ "id": "99887766", "author": { "id": ACCOUNT } }), 200),
  ])
}

#[tokio::test]
async fn a_login_signs_in_once_and_the_folder_keeps_the_session() {
  let discord = signing(json!({ "user_id": ACCOUNT, "token": "a-session-token" }), 200);
  let port = gateway(discord.clone().router()).await;
  let folder = Folder::new("login");

  let first = run(&signed(hello(), port, login(None)), &folder.0).await;
  let second = run(&signed(hello(), port, login(None)), &folder.0).await;

  assert!(matches!(first, PersonAnswer::Done { .. }), "the write went: {first:?}");
  assert!(matches!(second, PersonAnswer::Done { .. }), "the write went: {second:?}");
  let asked = discord.asked();
  let logins: Vec<&Seen> = asked.seen.iter().filter(|seen| seen.path == "/auth/login").collect();
  assert_eq!(logins.len(), 1, "the second run takes the kept session");
  assert_eq!(
    logins[0].body,
    json!({ "login": "tester@example.com", "password": "a-password-for-tests", "undelete": false })
  );
  let write = asked.one("POST", "/messages").expect("the write was asked");
  assert_eq!(write.header("authorization"), Some("a-session-token"));
}

#[tokio::test]
async fn a_two_factor_account_asks_for_the_code_then_signs_in_with_it() {
  let discord = signing(json!({ "mfa": true, "totp": true, "sms": false, "ticket": "a-ticket" }), 200);
  let port = gateway(discord.clone().router()).await;
  let folder = Folder::new("code");

  let asked = run(&signed(hello(), port, login(None)), &folder.0).await;
  assert_eq!(
    asked,
    PersonAnswer::Refused {
      reason: POLICY.people.code_needed.clone()
    }
  );

  let again = run(&signed(hello(), port, login(None)), &folder.0).await;
  assert_eq!(
    again,
    PersonAnswer::Refused {
      reason: fill(&POLICY.people.held, &[("reason", &POLICY.people.code_needed)])
    },
    "the same sign-in is held, and Discord is not asked again"
  );

  let coded = run(&signed(hello(), port, login(Some("123456"))), &folder.0).await;
  assert!(matches!(coded, PersonAnswer::Done { .. }), "the code signed the account in: {coded:?}");
  let seen = discord.asked();
  let code = seen.one("POST", "/auth/mfa/totp").expect("the code was handed");
  assert_eq!(code.body, json!({ "code": "123456", "ticket": "a-ticket" }));
  assert_eq!(
    seen
      .one("POST", "/messages")
      .and_then(|seen| seen.header("authorization").map(str::to_owned)),
    Some("a-coded-token".to_owned())
  );
  assert_eq!(seen.seen.iter().filter(|seen| seen.path == "/auth/login").count(), 2);
}

#[tokio::test]
async fn a_text_message_account_is_sent_its_code() {
  let discord = signing(json!({ "mfa": true, "totp": false, "sms": true, "ticket": "a-ticket" }), 200);
  let port = gateway(discord.clone().router()).await;
  let folder = Folder::new("sms");

  let answer = run(&signed(hello(), port, login(None)), &folder.0).await;

  assert_eq!(
    answer,
    PersonAnswer::Refused {
      reason: fill(&POLICY.people.code_sent, &[("phone", "+*******1234")])
    }
  );
  let sent = discord.asked().one("POST", "/auth/mfa/sms/send").expect("the code was asked for");
  assert_eq!(sent.body, json!({ "ticket": "a-ticket" }));
}

#[tokio::test]
async fn a_captcha_is_held_and_not_asked_again() {
  let discord = signing(json!({ "captcha_key": ["captcha-required"], "captcha_sitekey": "a-site" }), 400);
  let port = gateway(discord.clone().router()).await;
  let folder = Folder::new("captcha");

  let first = run(&signed(hello(), port, login(None)), &folder.0).await;
  let second = run(&signed(hello(), port, login(None)), &folder.0).await;

  let PersonAnswer::Refused { reason } = first else {
    panic!("a captcha is the account's to settle: {first:?}");
  };
  let held_with = fill(&POLICY.people.captcha, &[("said", "Discord answered a failure")]);
  assert_eq!(reason, held_with);
  assert!(matches!(second, PersonAnswer::Refused { .. }));
  assert_eq!(discord.asked().seen.len(), 1, "the held sign-in did not ask Discord again");
}

#[tokio::test]
async fn a_wrong_password_is_told_in_discord_s_words() {
  let said = json!({
    "message": "Invalid Form Body",
    "code": 50035,
    "errors": { "login": { "_errors": [{ "code": "INVALID_LOGIN", "message": "Login or password is invalid." }] } },
  });
  let discord = signing(said, 400);
  let port = gateway(discord.clone().router()).await;
  let folder = Folder::new("wrong");

  let answer = run(&signed(hello(), port, login(None)), &folder.0).await;

  assert_eq!(
    answer,
    PersonAnswer::Refused {
      reason: fill(
        &POLICY.people.login_wrong,
        &[("said", "Invalid Form Body (Login or password is invalid.)")]
      )
    }
  );
}

#[tokio::test]
async fn a_refused_session_signs_in_once_again() {
  let discord = Discord::new(vec![
    ("POST", "/auth/login", json!({ "token": "a-session-token" }), 200),
    ("POST", "/messages", json!({ "message": "401: Unauthorized", "code": 0 }), 401),
  ]);
  let port = gateway(discord.clone().router()).await;
  let folder = Folder::new("refused");

  // The first run signs in now, and a token Discord refuses at once is the person's to settle.
  let first = run(&signed(hello(), port, login(None)), &folder.0).await;
  // The second takes the kept session, is refused, drops it, and signs in once again.
  let second = run(&signed(hello(), port, login(None)), &folder.0).await;

  assert!(matches!(first, PersonAnswer::Refused { .. }), "{first:?}");
  assert!(matches!(second, PersonAnswer::Refused { .. }), "{second:?}");
  let seen = discord.asked();
  assert_eq!(seen.seen.iter().filter(|seen| seen.path.ends_with("/messages")).count(), 3);
  assert_eq!(seen.seen.iter().filter(|seen| seen.path == "/auth/login").count(), 2);
}

#[tokio::test]
async fn a_pump_hands_the_lines_read_and_lets_go_of_the_taken() {
  let folder = Folder::new("pump");
  let heard = folder.0.join(&POLICY.people.heard_folder);
  std::fs::create_dir_all(&heard).expect("the folder takes its lines");
  let line = |name: &str| {
    json!({ "name": "", "kind": "created", "message": { "id": name }, "account": ACCOUNT, "recipients": [] })
      .to_string()
  };
  std::fs::write(heard.join("0001-a.json"), line("1")).expect("a line is laid");
  std::fs::write(heard.join("0002-b.json"), line("2")).expect("a line is laid");
  std::fs::write(heard.join("0003-c.json.new"), line("3")).expect("a half line is laid");
  // A resident that beats now stands, so the pump starts none.
  std::fs::write(
    folder.0.join(&POLICY.people.resident_file),
    json!({
      "pid": 1, "beat": bmo_discord::person_run::now_seconds(), "connected": true, "user": ACCOUNT,
      "program": bmo_discord::person_run::pump::program_digest(),
    })
    .to_string(),
  )
  .expect("the resident's state is laid");

  let answer = run(
    &call(
      PersonAct::Pump {
        taken: vec!["0001-a.json".to_owned(), "../escape".to_owned()],
        read: vec![CHANNEL.to_owned()],
      },
      9,
    ),
    &folder.0,
  )
  .await;

  let PersonAnswer::Done {
    done: Done::Heard {
      lines,
      connected,
      user,
      ..
    },
  } = answer
  else {
    panic!("a pump answers what was read: {answer:?}");
  };
  assert_eq!(lines.iter().map(|line| line.name.as_str()).collect::<Vec<_>>(), vec!["0002-b.json"]);
  assert!(connected);
  assert_eq!(user.as_deref(), Some(ACCOUNT));
  assert!(folder.0.join(&POLICY.people.pumped_file).exists(), "the pump left its stamp");
  let settings: bmo_discord::person_run::pump::ResidentSettings = serde_json::from_str(
    &std::fs::read_to_string(folder.0.join(bmo_discord::person_run::pump::SETTINGS_FILE))
      .expect("settings were left"),
  )
  .expect("the settings are JSON");
  assert_eq!(settings.read, vec![CHANNEL.to_owned()], "the resident is told the channels to read");
}

#[tokio::test]
async fn the_rooms_are_answered_as_the_resident_wrote_them() {
  let folder = Folder::new("rooms");

  let unknown = run(&call(PersonAct::Rooms, 9), &folder.0).await;
  std::fs::write(
    folder.0.join(&POLICY.people.rooms_file),
    json!([{ "channel": CHANNEL, "guild": "71", "name": "general" }]).to_string(),
  )
  .expect("the rooms are laid");
  let known = run(&call(PersonAct::Rooms, 9), &folder.0).await;

  assert_eq!(
    unknown,
    PersonAnswer::Failed {
      reason: POLICY.people.rooms_unknown.clone()
    },
    "before the resident connected, the rooms are not known yet"
  );
  assert_eq!(
    known,
    PersonAnswer::Done {
      done: Done::Rooms {
        rooms: vec![bmo_discord::person_call::RoomRow {
          channel: CHANNEL.to_owned(),
          guild: Some("71".to_owned()),
          user: None,
          name: "general".to_owned(),
        }]
      }
    }
  );
}

#[tokio::test]
async fn a_stop_leaves_the_word_in_the_folder() {
  let folder = Folder::new("stop");

  let answer = run(&call(PersonAct::Stop, 9), &folder.0).await;

  assert_eq!(
    answer,
    PersonAnswer::Done {
      done: Done::Stopped
    }
  );
  assert!(folder.0.join(&POLICY.people.stop_file).exists());
}

#[test]
fn a_pump_leaves_a_resident_of_its_own_program_and_replaces_one_of_another_release() {
  use bmo_discord::person_run::now_seconds;
  use bmo_discord::person_run::pump::{ResidentState, resident_stands};

  let state = |beat: u64, program: &str| ResidentState {
    pid: 1,
    beat,
    program: program.to_owned(),
    ..ResidentState::default()
  };
  let now = now_seconds();
  let stale = now - POLICY.people.beat_stale_seconds - 1;

  assert!(resident_stands(Some(&state(now, "this")), "this"));
  assert!(
    !resident_stands(Some(&state(now, "")), "this"),
    "a resident that names no program is an older release's"
  );
  assert!(!resident_stands(Some(&state(now, "older")), "this"));
  assert!(
    !resident_stands(Some(&state(stale, "this")), "this"),
    "a resident gone quiet is started again"
  );
  assert!(!resident_stands(None, "this"));
}
