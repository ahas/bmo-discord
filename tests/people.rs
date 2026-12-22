//! A person's own account (docs/people.md): the call the service carries to the node their messenger account
//! names, what the run is handed, what the gateway is told, and the refusals that stop a call before anything
//! leaves the machine.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use bmo_chat::{
  AlbumItem, ChatAccountWay, ChatCapability, ChatContact, ChatContactKind, ChatFailure,
  ChatMessengerAccount, ChatProvider, ChatRefusal, ChatSend, ChatSendRequest, ChatSendResult, ChatSent,
  ChatStart, ChatStartRequest, ChatStartResult, ChatVoice, FileBody, FileItem, MissedPicture,
  MissedPictureReason,
};
use bmo_discord::person_call::{
  Attached, CALL_VARIABLE, ContactRow, Done, PersonAct, PersonAnswer, PersonCall, RoomRow,
};
use bmo_discord::person_road::{printed, sha256};
use bmo_discord::policy::{POLICY, WORDS, fill};
use bmo_discord::provider::DiscordProvider;
use serde_json::{Value, json};

use crate::stand_in::{PERSON, Road, closed_port, gateway, provider_over};

/// The room every test sends into, and the channel the gateway answers it stands for.
const ROOM: i64 = -8_000_000_000_000;
const CHANNEL: &str = "1234567890123456789";
const NODE: &str = "person-pc";
/// The number the stand-in gateway gives every message that goes out through a person's account.
const NUMBERED: i64 = 41;

/// Everything a node service was asked, in the order it was asked.
#[derive(Default)]
struct Asked {
  shells: usize,
  runs: Vec<(String, BTreeMap<String, String>)>,
  uploads: Vec<String>,
  /// The bytes each upload carried, in the same order.
  laid: Vec<Vec<u8>>,
  downloads: usize,
}

impl Asked {
  fn held(&self) -> Self {
    Self {
      shells: self.shells,
      runs: self.runs.clone(),
      uploads: self.uploads.clone(),
      laid: self.laid.clone(),
      downloads: self.downloads,
    }
  }

  /// The one run of the program, which is the one run handed a call.
  fn program_run(&self) -> Option<(String, BTreeMap<String, String>)> {
    self.runs.iter().find(|(_, env)| env.contains_key(CALL_VARIABLE)).cloned()
  }
}

/// The node service a road is set on: a Linux node whose folder holds no program at first, printing the answers
/// a test scripts, one per run of the program.
struct Node {
  asked: Mutex<Asked>,
  answers: Mutex<Vec<PersonAnswer>>,
  /// The checksum the node reports its standing program by, which says whether the service lays its own.
  standing: Mutex<String>,
  /// The bytes a download answers with, where a test wants an answer read back from the account's folder.
  file: Mutex<Option<Vec<u8>>>,
  /// Where the node says its program folder is.
  folder: &'static str,
  /// Told each time the program is run with a call.
  ran: tokio::sync::Notify,
}

impl Node {
  fn new(answers: Vec<PersonAnswer>) -> Arc<Self> {
    Arc::new(Self {
      asked: Mutex::new(Asked::default()),
      answers: Mutex::new(answers),
      standing: Mutex::new(String::new()),
      file: Mutex::new(None),
      folder: "/home/tester/.local/share/bmo-discord",
      ran: tokio::sync::Notify::new(),
    })
  }

  fn asked(&self) -> Asked {
    self.asked.lock().expect("the record is readable").held()
  }

  /// The node reports a program of this checksum standing in its folder already.
  fn holds(&self, checksum: &str) {
    *self.standing.lock().expect("the checksum is writable") = checksum.to_owned();
  }

  /// The node cuts a run's printed answer short, leaving only the file the run wrote.
  fn cuts_output(&self, bytes: Vec<u8>) {
    *self.file.lock().expect("the file is writable") = Some(bytes);
  }

  fn router(self: Arc<Self>) -> Router {
    Router::new()
      .route(
        "/nodes/{node}/target",
        get(|State(node): State<Arc<Self>>| async move {
          node.asked.lock().expect("the record is readable").shells += 1;
          Json(json!({ "shell": "linux" }))
        }),
      )
      .route(
        "/nodes/{node}/runs",
        post(|State(node): State<Arc<Self>>, Json(body): Json<Value>| async move {
          let command = body.get("command").and_then(Value::as_str).unwrap_or_default().to_owned();
          let env: BTreeMap<String, String> = body
            .get("env")
            .and_then(Value::as_object)
            .map(|held| {
              held
                .iter()
                .map(|(name, value)| (name.clone(), value.as_str().unwrap_or_default().to_owned()))
                .collect()
            })
            .unwrap_or_default();
          let cut = body
            .get("command")
            .and_then(Value::as_str)
            .is_some_and(|command| command.contains("discord-person"))
            && node.file.lock().expect("the file is readable").is_some();
          let stdout = if command.contains("sha256sum") {
            format!("{}|{}\n", node.folder, node.standing.lock().expect("the checksum is readable"))
          } else if command.contains("chmod") || cut {
            String::new()
          } else {
            let mut answers = node.answers.lock().expect("the answers are readable");
            let answer = if answers.is_empty() {
              PersonAnswer::Failed {
                reason: "the script is done".to_owned(),
              }
            } else {
              answers.remove(0)
            };

            printed(&answer)
          };

          let program = env.contains_key(CALL_VARIABLE);
          node.asked.lock().expect("the record is readable").runs.push((command, env));
          if program {
            node.ran.notify_one();
          }
          Json(json!({ "exitCode": 0, "stdout": stdout, "stderr": "", "stdoutCut": cut }))
        }),
      )
      .route(
        "/nodes/{node}/file",
        post(
          |State(node): State<Arc<Self>>,
           Query(query): Query<BTreeMap<String, String>>,
           body: axum::body::Bytes| async move {
            let mut asked = node.asked.lock().expect("the record is readable");
            asked.uploads.push(query.get("path").cloned().unwrap_or_default());
            asked.laid.push(body.to_vec());
            (StatusCode::OK, Json(json!({})))
          },
        ),
      )
      .route(
        "/nodes/{node}/file",
        get(|State(node): State<Arc<Self>>| async move {
          node.asked.lock().expect("the record is readable").downloads += 1;
          node
            .file
            .lock()
            .expect("the file is readable")
            .clone()
            .map_or_else(|| (StatusCode::NOT_FOUND, Vec::new()), |bytes| (StatusCode::OK, bytes))
        }),
      )
      .with_state(self)
  }
}

/// What the gateway was asked over the person road's routes, and what it answers each time.
struct Seam {
  asked: Mutex<Vec<(String, Value)>>,
  /// Told each time a line read through a person's account reaches the gateway.
  heard: tokio::sync::Notify,
  channel: Mutex<Value>,
  people: Mutex<Vec<Value>>,
  rooms: Mutex<Vec<Value>>,
}

impl Seam {
  fn new() -> Arc<Self> {
    Arc::new(Self {
      asked: Mutex::new(Vec::new()),
      heard: tokio::sync::Notify::new(),
      channel: Mutex::new(json!({ "channelId": CHANNEL, "personAccount": null, "messageId": null })),
      people: Mutex::new(Vec::new()),
      rooms: Mutex::new(Vec::new()),
    })
  }

  fn note(&self, route: &str, body: Value) {
    self.asked.lock().expect("the record is readable").push((route.to_owned(), body));
  }

  fn asked(&self) -> Vec<(String, Value)> {
    self.asked.lock().expect("the record is readable").clone()
  }

  /// The body the gateway last saw on one of the person road's routes.
  fn body(&self, route: &str) -> Option<Value> {
    self.asked().into_iter().find(|(held, _)| held == route).map(|(_, body)| body)
  }

  /// The room the gateway says a number stands for.
  fn holds(&self, channel: Value) {
    *self.channel.lock().expect("the channel is writable") = channel;
  }

  fn numbers(&self, people: Vec<Value>) {
    *self.people.lock().expect("the people are writable") = people;
  }

  fn numbered(&self, rooms: Vec<Value>) {
    *self.rooms.lock().expect("the rooms are writable") = rooms;
  }

  fn router(self: Arc<Self>) -> Router {
    let channel = self.clone();
    let people = self.clone();
    let rooms = self.clone();
    let sends = self.clone();
    let heard = self.clone();
    let bot = self.clone();

    Router::new()
      .route(
        "/rooms/{room_id}",
        get(move |Path(room): Path<i64>| async move {
          Json(json!({
            "id": room, "owns": true, "identity": 7, "privateTo": null,
            "title": "As The Bot Sees It", "modes": null,
          }))
        }),
      )
      .route(
        "/rooms/{room_id}/channel",
        get(move |State(seam): State<Arc<Self>>, Path(room): Path<i64>| {
          let seam = seam.clone();
          async move {
            seam.note("channel", json!({ "roomId": room }));
            Json(seam.channel.lock().expect("the channel is readable").clone())
          }
        }),
      )
      .route(
        "/people",
        post(move |Json(body): Json<Value>| {
          let seam = people.clone();
          async move {
            seam.note("people", body);
            Json(json!({ "people": seam.people.lock().expect("the people are readable").clone() }))
          }
        }),
      )
      .route(
        "/person-rooms",
        post(move |Json(body): Json<Value>| {
          let seam = rooms.clone();
          async move {
            seam.note("rooms", body);
            Json(json!({ "rooms": seam.rooms.lock().expect("the rooms are readable").clone() }))
          }
        }),
      )
      .route(
        "/sends",
        post(move |Json(body): Json<Value>| {
          let seam = bot.clone();
          async move {
            seam.note("bot-sends", body);
            Json(json!({ "messageId": NUMBERED }))
          }
        }),
      )
      .route(
        "/person-sends",
        post(move |Json(body): Json<Value>| {
          let seam = sends.clone();
          async move {
            seam.note("sends", body);
            Json(json!({ "messageId": NUMBERED }))
          }
        }),
      )
      .route(
        "/person-heard",
        post(move |Json(body): Json<Value>| {
          let seam = heard.clone();
          async move {
            seam.note("heard", body);
            seam.heard.notify_one();
            Json(json!({ "handed": true }))
          }
        }),
      )
      .with_state(channel)
  }
}

/// The messenger account a person sets: a node of their own.
fn messenger(node: Option<&str>) -> ChatMessengerAccount {
  ChatMessengerAccount {
    mode: ChatAccountWay::Node,
    handle: None,
    node: node.map(str::to_owned),
  }
}

/// Words a person speaks in their own voice.
fn spoken(words: &str) -> ChatSendRequest {
  let mut request = ChatSendRequest::new(
    ROOM,
    ChatSend::Text {
      text: words.to_owned(),
      silent: false,
      fold: false,
      mentions: Vec::new(),
    },
  );
  request.mode = Some(ChatVoice::HumanReader);
  request.account_id = Some(PERSON);
  request.messenger_account = Some(messenger(Some(NODE)));
  request
}

/// A line written by an account the call names as its own.
fn own(channel: &str, account: i64) -> Value {
  json!({ "channelId": channel, "personAccount": account, "messageId": null })
}

/// The provider, its node service and its gateway, with a road standing on folders of the test's own.
async fn road(answers: Vec<PersonAnswer>, holding: &Road) -> (DiscordProvider, Arc<Node>, Arc<Seam>) {
  let node = Node::new(answers);
  let seam = Seam::new();
  let node_port = gateway(node.clone().router()).await;
  let seam_port = gateway(seam.clone().router()).await;
  let provider = provider_over(true, seam_port, Some(holding.people(node_port, "http://127.0.0.1:9")));

  (provider, node, seam)
}

/// The words a run was handed.
fn carried(env: &BTreeMap<String, String>) -> PersonCall {
  PersonCall::decoded(&env[CALL_VARIABLE]).expect("the run was handed a call")
}

/// The detail of a refusal, where the send was refused at all.
fn refused(answer: Result<ChatSendResult, ChatFailure>) -> String {
  match answer {
    Ok(ChatSendResult::Refused(ChatRefusal::Platform { detail, .. })) => detail,
    other => panic!("a refusal, not {other:?}"),
  }
}

#[tokio::test]
async fn words_go_to_the_node_the_account_names_with_the_token_read_for_them() {
  let holding = Road::new("send", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Written {
        message: Some("99887766".to_owned()),
        author: Some("2233".to_owned()),
      },
    }],
    &holding,
  )
  .await;

  let sent = provider.send(spoken("I am here myself")).await.expect("the send went");

  assert_eq!(
    sent,
    ChatSendResult::Sent(ChatSent {
      message_id: Some(NUMBERED),
      missed: vec![]
    })
  );
  let (command, env) = node.asked().program_run().expect("the program was run once");
  assert!(
    command.contains(node.folder),
    "the program is run from the folder it stands in, not {command}"
  );
  let call = carried(&env);
  assert_eq!(
    call.sign_in.token.as_deref(),
    Some("a-token-for-tests"),
    "the person's own token is what opens the account"
  );
  assert_eq!(call.api, "http://127.0.0.1:9", "the run calls the address the deployment names");
  assert_eq!(call.client, "test-road");
  assert_eq!(
    call.act,
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "I am here myself".to_owned(),
      reply_to: None,
      files: vec![],
    }
  );
  assert_eq!(
    seam.body("sends"),
    Some(json!({
      "roomId": ROOM,
      "message": "99887766",
      "voice": "human-reader",
      "account": "2233",
      "prefix": null,
    })),
    "the gateway numbers the line and is told whose account it went out in"
  );
}

#[tokio::test]
async fn an_agents_line_goes_behind_its_mark_and_tells_the_gateway_both() {
  let holding = Road::new("avatar", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Written {
        message: Some("1".to_owned()),
        author: Some("2233".to_owned()),
      },
    }],
    &holding,
  )
  .await;
  let mut request = spoken("the agent speaks through me");
  request.mode = Some(ChatVoice::HumanAvatar);
  request.prefix = Some("bmo>".to_owned());

  provider.send(request).await.expect("the send went");

  let (_, env) = node.asked().program_run().expect("the program was run");
  let PersonAct::Write { text, .. } = carried(&env).act else {
    panic!("a write was carried");
  };
  assert_eq!(text, "bmo> the agent speaks through me", "the mark goes before the words");
  let body = seam.body("sends").expect("the gateway was told of the line");
  assert_eq!(body["voice"], "human-avatar");
  assert_eq!(body["prefix"], "bmo>");
}

#[tokio::test]
async fn a_line_already_behind_the_mark_is_not_marked_twice() {
  let holding = Road::new("twice", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Written {
        message: Some("1".to_owned()),
        author: Some("2233".to_owned()),
      },
    }],
    &holding,
  )
  .await;
  let mut request = spoken("bmo> said once already");
  request.mode = Some(ChatVoice::HumanAvatar);
  request.prefix = Some("bmo>".to_owned());

  provider.send(request).await.expect("the send went");

  let (_, env) = node.asked().program_run().expect("the program was run");
  let PersonAct::Write { text, .. } = carried(&env).act else {
    panic!("a write was carried");
  };
  assert_eq!(text, "bmo> said once already");
}

#[tokio::test]
async fn an_agents_line_naming_no_prefix_is_refused() {
  let holding = Road::new("no-prefix", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let mut request = spoken("whose words are these");
  request.mode = Some(ChatVoice::HumanAvatar);

  let answer = provider.send(request).await;

  assert_eq!(refused(answer), "A human-avatar send needs a prefix, and this send names none.");
  assert!(node.asked().runs.is_empty(), "nothing is carried to a node for a send that cannot go");
}

#[tokio::test]
async fn a_reply_points_at_the_message_the_store_holds() {
  let holding = Road::new("reply", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Written {
        message: Some("1".to_owned()),
        author: Some("2233".to_owned()),
      },
    }],
    &holding,
  )
  .await;
  seam.holds(json!({ "channelId": CHANNEL, "personAccount": null, "messageId": "5566" }));
  let mut request = spoken("answering that");
  request.reply_to_message_id = Some(7);

  provider.send(request).await.expect("the send went");

  let (_, env) = node.asked().program_run().expect("the program was run");
  assert_eq!(
    carried(&env).act,
    PersonAct::Write {
      channel: CHANNEL.to_owned(),
      text: "answering that".to_owned(),
      reply_to: Some("5566".to_owned()),
      files: vec![],
    }
  );
  assert_eq!(
    seam.body("channel"),
    Some(json!({ "roomId": ROOM })),
    "the room is asked once, its message with it"
  );
}

#[tokio::test]
async fn a_reply_to_a_message_the_store_does_not_hold_is_refused() {
  let holding = Road::new("no-target", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let mut request = spoken("answering nothing");
  request.reply_to_message_id = Some(7);

  let answer = provider.send(request).await;

  assert_eq!(refused(answer), "There is no message 7.");
  assert!(node.asked().runs.is_empty(), "a target the store holds no number for is not aimed at");
}

#[tokio::test]
async fn a_room_of_another_accounts_own_is_refused_before_the_node_is_asked() {
  let holding = Road::new("other-room", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(vec![], &holding).await;
  seam.holds(own(CHANNEL, PERSON + 1));

  let answer = provider.send(spoken("not my own room")).await;

  assert_eq!(
    answer.expect("the answer came"),
    ChatSendResult::Refused(ChatRefusal::Platform {
      label: WORDS.label.clone(),
      detail: POLICY.people.person_room.replace("{room}", &ROOM.to_string()),
    })
  );
  assert!(node.asked().runs.is_empty(), "nothing is asked of the node");
}

#[tokio::test]
async fn an_account_naming_no_node_is_refused_with_the_road_untouched() {
  let holding = Road::new("no-node", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let mut request = spoken("where do I speak from");
  request.messenger_account = Some(messenger(None));

  let answer = provider.send(request).await;

  assert_eq!(refused(answer), POLICY.people.person_node);
  assert!(node.asked().runs.is_empty(), "a node is invented by nobody");
}

/// A send in a person's voice that names their account and no messenger account of it goes out nowhere: not on
/// the node, and not through any other account in its place.
#[tokio::test]
async fn a_persons_voice_naming_no_messenger_account_is_refused_and_no_other_road_taken() {
  let holding = Road::new("unnamed", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(vec![], &holding).await;
  let mut request = spoken("in whose account");
  request.messenger_account = None;

  let answer = provider.send(request).await;

  match answer {
    Ok(ChatSendResult::Refused(ChatRefusal::AccountUnavailable { detail, .. })) => {
      assert_eq!(detail, POLICY.people.messenger_unnamed)
    }
    other => panic!("an account-unavailable refusal, not {other:?}"),
  }
  assert!(node.asked().runs.is_empty(), "nothing is asked of the node");
  assert!(seam.asked().is_empty(), "nothing is asked of the gateway");
}

/// Where no person road stands, a send in a person's voice naming no messenger account is refused alike for
/// every account, whoever it is, with nothing handed to the gateway: no account speaks in a person's place.
#[tokio::test]
async fn without_a_road_every_account_naming_no_messenger_account_is_refused_alike() {
  let seam = Seam::new();
  let provider = provider_over(true, gateway(seam.clone().router()).await, None);

  for account in [PERSON, 1] {
    for voice in [ChatVoice::HumanReader, ChatVoice::HumanAvatar] {
      let mut request = spoken("from nobody's road");
      request.account_id = Some(account);
      request.mode = Some(voice);
      request.messenger_account = None;

      match provider.send(request).await {
        Ok(ChatSendResult::Refused(ChatRefusal::AccountUnavailable { detail, .. })) => {
          assert_eq!(detail, POLICY.people.messenger_unnamed)
        }
        other => panic!("an account-unavailable refusal for account {account}, not {other:?}"),
      }
    }
  }
  assert!(seam.asked().is_empty(), "no person's send is handed to the gateway");
}

#[tokio::test]
async fn a_road_that_stands_on_no_settings_refuses_a_person_call() {
  let provider = provider_over(true, closed_port(), None);

  let answer = provider.send(spoken("nobody set me up")).await;

  assert_eq!(refused(answer), POLICY.people.person_road);
}

#[tokio::test]
async fn a_secret_that_cannot_be_read_or_names_no_login_is_refused_without_a_call() {
  let holding = Road::new("no-secret", None, b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;

  let answer = provider.send(spoken("no token set")).await;

  assert_eq!(
    refused(answer),
    POLICY
      .people
      .sign_in_unreadable
      .replace("{account}", &PERSON.to_string())
      .replace("{why}", &std::io::ErrorKind::NotFound.to_string())
  );
  assert!(node.asked().runs.is_empty(), "nothing is asked of Discord or of the node");

  let holding = Road::new("blank-secret", Some(""), b"program");
  let (provider, _node, _seam) = road(vec![], &holding).await;

  let answer = provider.send(spoken("a blank token")).await;

  assert_eq!(
    refused(answer),
    POLICY
      .people
      .sign_in_missing
      .replace("{account}", &PERSON.to_string())
      .replace("{field}", &POLICY.people.login_field)
  );
}

#[tokio::test]
async fn a_kind_the_road_does_not_carry_is_refused() {
  let holding = Road::new("sticker", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let mut request = spoken("a reaction");
  request.send = ChatSend::Reaction {
    message_id: 1,
    emoji: "👍".to_owned(),
  };

  let answer = provider.send(request).await;

  assert_eq!(refused(answer), POLICY.people.person_verb);
  assert!(node.asked().runs.is_empty());
}

/// A written message answering every write.
fn written() -> PersonAnswer {
  PersonAnswer::Done {
    done: Done::Written {
      message: Some("99887766".to_owned()),
      author: Some("2233".to_owned()),
    },
  }
}

/// A web server holding pictures: `/cat.png` and `/plain` (named by its content type alone); every other path
/// is not found.
async fn pictures() -> u16 {
  gateway(
    Router::new()
      .route("/cat.png", get(|| async { ([("content-type", "image/png")], b"png bytes".to_vec()) }))
      .route("/plain", get(|| async { ([("content-type", "image/jpeg")], b"jpeg bytes".to_vec()) })),
  )
  .await
}

/// The program's write as the run was handed it, with the files it attaches.
fn write_of(node: &Node) -> (String, Vec<Attached>) {
  let (_, env) = node.asked().program_run().expect("the program was run once");
  match carried(&env).act {
    PersonAct::Write { text, files, .. } => (text, files),
    other => panic!("a write, not {other:?}"),
  }
}

/// The files laid in the account's outbox before the run, by path and bytes.
fn laid_in_outbox(node: &Node) -> Vec<(String, Vec<u8>)> {
  let asked = node.asked();
  let outbox = format!("{}/{PERSON}/{}/", node.folder, POLICY.people.outbox_folder);
  asked
    .uploads
    .iter()
    .zip(asked.laid.iter())
    .filter(|(path, _)| path.starts_with(&outbox))
    .map(|(path, bytes)| (path.trim_start_matches(&outbox).to_owned(), bytes.clone()))
    .collect()
}

#[tokio::test]
async fn a_picture_with_its_words_is_fetched_and_attached_to_one_message() {
  let holding = Road::new("picture", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(vec![written()], &holding).await;
  let port = pictures().await;
  let mut request = spoken("unused");
  request.send = ChatSend::Photo {
    image_url: format!("http://127.0.0.1:{port}/cat.png"),
    caption: Some("look at this".to_owned()),
  };

  let sent = provider.send(request).await.expect("the send went");

  assert_eq!(
    sent,
    ChatSendResult::Sent(ChatSent {
      message_id: Some(NUMBERED),
      missed: vec![]
    })
  );
  let (text, files) = write_of(&node);
  assert_eq!(text, "look at this", "the words go in the same message as the picture");
  assert_eq!(files.len(), 1);
  assert_eq!(files[0].name, "cat.png");
  assert_eq!(files[0].kind, "picture");
  assert_eq!(files[0].size, 9);
  assert_eq!(
    laid_in_outbox(&node),
    vec![(files[0].laid.clone(), b"png bytes".to_vec())],
    "the picture is laid in the account's outbox under the name the act gives it"
  );
  assert!(!files[0].laid.contains("cat"), "the laid name is the service's own, not the sender's");
  assert!(
    node
      .asked()
      .runs
      .iter()
      .any(|(command, _)| command.contains(&format!("{PERSON}'/'{}", POLICY.people.outbox_folder))),
    "the outbox is made before anything is laid in it"
  );
  assert_eq!(seam.body("sends").expect("the line was told")["message"], "99887766");
}

#[tokio::test]
async fn several_pictures_go_in_one_message_and_one_that_did_not_come_is_missed() {
  let holding = Road::new("album", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![written()], &holding).await;
  let port = pictures().await;
  let gone = format!("http://127.0.0.1:{port}/gone.png");
  let mut request = spoken("unused");
  request.send = ChatSend::Album {
    items: vec![
      AlbumItem::Address {
        address: format!("http://127.0.0.1:{port}/plain"),
      },
      AlbumItem::Address {
        address: gone.clone(),
      },
      AlbumItem::File(FileItem {
        name: "drawn".to_owned(),
        mime: "image/webp".to_owned(),
        bytes: FileBody::Inline(b"webp bytes".to_vec()),
      }),
    ],
    caption: None,
  };

  let sent = provider.send(request).await.expect("the send went");

  assert_eq!(
    sent,
    ChatSendResult::Sent(ChatSent {
      message_id: Some(NUMBERED),
      missed: vec![MissedPicture {
        address: gone,
        reason: MissedPictureReason::Unfetched,
      }]
    })
  );
  let (text, files) = write_of(&node);
  assert_eq!(text, "", "a person's own pictures with no words carry none");
  let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
  assert_eq!(
    names,
    ["plain.jpeg", "drawn.webp"],
    "a name is given the extension its content type names"
  );
  assert_eq!(laid_in_outbox(&node).len(), 2);
}

#[tokio::test]
async fn an_album_none_of_whose_pictures_came_is_refused_without_a_run() {
  let holding = Road::new("album-gone", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let mut request = spoken("unused");
  request.send = ChatSend::Album {
    items: vec![AlbumItem::Address {
      address: "not an address".to_owned(),
    }],
    caption: None,
  };

  let sent = provider.send(request).await.expect("the answer came");

  assert_eq!(
    sent,
    ChatSendResult::Refused(ChatRefusal::NoPictureSent {
      label: WORDS.label.clone(),
      missed: vec![MissedPicture {
        address: "not an address".to_owned(),
        reason: MissedPictureReason::NotAnAddress,
      }],
    })
  );
  assert!(node.asked().runs.is_empty());
}

#[tokio::test]
async fn an_album_past_the_pictures_one_message_takes_is_refused_before_any_fetch() {
  let holding = Road::new("album-long", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let mut request = spoken("unused");
  let count = POLICY.dialect.album_photos + 1;
  request.send = ChatSend::Album {
    items: (0..count)
      .map(|_| AlbumItem::Address {
        address: "not an address".to_owned(),
      })
      .collect(),
    caption: None,
  };

  let sent = provider.send(request).await.expect("the answer came");

  assert_eq!(
    sent,
    ChatSendResult::Refused(ChatRefusal::Platform {
      label: WORDS.label.clone(),
      detail: fill(
        &POLICY.dialect.too_many,
        &[("count", &count.to_string()), ("limit", &POLICY.dialect.album_photos.to_string())]
      ),
    })
  );
  assert!(node.asked().runs.is_empty());
}

#[tokio::test]
async fn a_file_in_the_agent_s_voice_carries_the_mark_alone() {
  let holding = Road::new("document", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(vec![written()], &holding).await;
  let mut request = spoken("unused");
  request.mode = Some(ChatVoice::HumanAvatar);
  request.prefix = Some("bmo> ".to_owned());
  request.send = ChatSend::Document {
    bytes: FileBody::Inline(b"a clip".to_vec()),
    file_name: "clip.mp4".to_owned(),
  };

  provider.send(request).await.expect("the send went");

  let (text, files) = write_of(&node);
  assert_eq!(text, "bmo>", "the echo of a file with no words is still known by the agent's mark");
  assert_eq!(files.len(), 1);
  assert_eq!((files[0].name.as_str(), files[0].kind.as_str()), ("clip.mp4", "file"));
  assert_eq!(laid_in_outbox(&node), vec![(files[0].laid.clone(), b"a clip".to_vec())]);
  assert_eq!(seam.body("sends").expect("the line was told")["prefix"], "bmo> ");
}

#[tokio::test]
async fn a_file_past_the_limit_is_refused_by_its_name_and_size_before_the_node() {
  let holding = Road::new("too-large", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let path = std::env::temp_dir().join(format!("bmo-discord-person-large-{}", std::process::id()));
  let limit = POLICY.dialect.file_bytes;
  // A sparse file: its size is past the limit while nothing of it is written.
  std::fs::File::create(&path)
    .and_then(|created| created.set_len(limit + 1))
    .expect("the temporary directory takes a file");
  let mut request = spoken("unused");
  request.send = ChatSend::Document {
    bytes: FileBody::stored(&path),
    file_name: "film.mkv".to_owned(),
  };

  let answer = provider.send(request).await;
  let _ = std::fs::remove_file(&path);

  assert_eq!(
    refused(answer),
    format!("The file film.mkv is {} bytes, and Discord takes at most {limit}.", limit + 1)
  );
  assert!(node.asked().runs.is_empty(), "nothing is laid or run for a file Discord would refuse");
}

#[tokio::test]
async fn an_album_in_the_deployment_s_own_account_is_refused_without_the_gateway() {
  let holding = Road::new("bot-album", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(vec![], &holding).await;
  let album = ChatSendRequest::new(
    ROOM,
    ChatSend::Album {
      items: vec![AlbumItem::Address {
        address: "https://example.invalid/a.png".to_owned(),
      }],
      caption: None,
    },
  );

  let answer = provider.send(album).await;

  assert_eq!(refused(answer), POLICY.people.bot_album);
  assert!(node.asked().runs.is_empty());
  assert!(seam.asked().is_empty());
}

#[tokio::test]
async fn what_discord_says_no_to_comes_back_as_the_call_said_it() {
  let holding = Road::new("refused", Some("a-token-for-tests"), b"program");
  let reason = POLICY
    .people
    .token_refused
    .replace("{status}", "401")
    .replace("{said}", "invalid token");
  let (provider, node, _seam) = road(
    vec![PersonAnswer::Refused {
      reason: reason.clone(),
    }],
    &holding,
  )
  .await;

  let answer = provider.send(spoken("a dead token")).await;

  assert_eq!(refused(answer), reason);
  assert_eq!(node.asked().program_run().map_or(0, |_| 1), 1, "a refusal is not tried again");
}

#[tokio::test]
async fn a_send_stopped_before_its_run_is_not_ready() {
  let holding = Road::new("unplaced", Some("a-token-for-tests"), b"program");
  let node = Node::new(Vec::new());
  let node_port = gateway(node.clone().router()).await;
  let seam_port = gateway(Seam::new().router()).await;
  let closed = closed_port();

  for (node_port, seam_port) in [(closed, seam_port), (node_port, closed)] {
    let provider = provider_over(true, seam_port, Some(holding.people(node_port, "http://127.0.0.1:9")));
    let answer = provider.send(spoken("not yet")).await;

    assert!(
      matches!(answer, Ok(ChatSendResult::Refused(ChatRefusal::NotReady { .. }))),
      "{answer:?}"
    );
  }

  assert!(node.asked().runs.is_empty());
}

#[tokio::test]
async fn a_run_that_fails_leaves_the_send_a_failure_and_no_refusal() {
  let holding = Road::new("unsure", Some("a-token-for-tests"), b"program");
  let (provider, _node, _seam) = road(
    vec![PersonAnswer::Failed {
      reason: "the connection dropped".to_owned(),
    }],
    &holding,
  )
  .await;

  let answer = provider.send(spoken("maybe sent")).await;

  assert!(answer.is_err(), "{answer:?}");
}

#[tokio::test]
async fn a_program_is_laid_on_a_node_that_does_not_hold_this_release_s() {
  let holding = Road::new("carry", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Written {
        message: Some("1".to_owned()),
        author: Some("2233".to_owned()),
      },
    }],
    &holding,
  )
  .await;

  provider.send(spoken("first line")).await.expect("the send went");
  let asked = node.asked();
  assert_eq!(asked.uploads, vec![format!("{}/discord-person", node.folder)], "the program is laid");
  assert!(
    asked.runs.iter().any(|(command, _)| command.contains("chmod")),
    "the laid program is readied for the shell that runs it"
  );

  let holding = Road::new("carry-again", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Written {
        message: Some("1".to_owned()),
        author: Some("2233".to_owned()),
      },
    }],
    &holding,
  )
  .await;
  node.holds(&sha256(b"program"));

  provider.send(spoken("second line")).await.expect("the send went");

  assert!(
    node.asked().uploads.is_empty(),
    "a node holding this release's program is not sent it again"
  );
}

#[tokio::test]
async fn an_answer_cut_short_is_read_back_from_the_account_folder() {
  let holding = Road::new("cut", Some("a-token-for-tests"), b"program");
  let answer = PersonAnswer::Done {
    done: Done::Written {
      message: Some("7788".to_owned()),
      author: Some("2233".to_owned()),
    },
  };
  let (provider, node, seam) = road(vec![], &holding).await;
  node.cuts_output(serde_json::to_vec(&answer).expect("an answer is JSON"));

  let sent = provider.send(spoken("a long answer")).await.expect("the send went");

  assert_eq!(
    sent,
    ChatSendResult::Sent(ChatSent {
      message_id: Some(NUMBERED),
      missed: vec![]
    })
  );
  assert_eq!(node.asked().downloads, 1, "the answer was read back from the file it stands in");
  assert_eq!(seam.body("sends").expect("the line was told")["message"], "7788");
}

#[tokio::test]
async fn a_listing_is_numbered_by_the_gateway_and_its_channels_are_rooms() {
  let holding = Road::new("contacts", Some("a-token-for-tests"), b"program");
  let (provider, _node, seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Contacts {
        people: vec![
          ContactRow {
            user: "111".to_owned(),
            name: "First Friend".to_owned(),
            channel: Some("900".to_owned()),
          },
          ContactRow {
            user: "222".to_owned(),
            name: String::new(),
            channel: None,
          },
        ],
      },
    }],
    &holding,
  )
  .await;
  seam.numbers(vec![
    json!({ "user": "111", "number": 8_000_000_000_000i64 }),
    json!({ "user": "222", "number": 8_000_000_000_001i64 }),
  ]);
  seam.numbered(vec![json!({
    "channel": "900",
    "roomId": -8_000_000_000_001i64,
    "privateTo": 8_000_000_000_000i64,
  })]);

  let listed = provider
    .contacts_through(Some(PERSON), Some(&messenger(Some(NODE))))
    .await
    .expect("the listing went round");

  assert_eq!(
    listed,
    vec![
      ChatContact {
        id: 8_000_000_000_000,
        name: "First Friend".to_owned(),
        kind: ChatContactKind::Person,
        room_id: Some(-8_000_000_000_001),
      },
      ChatContact {
        id: 8_000_000_000_001,
        name: WORDS.unknown_sender.clone(),
        kind: ChatContactKind::Person,
        room_id: None,
      },
    ],
    "a person Discord gives no name for is named as the deployment's language names an unknown person"
  );
  assert_eq!(
    seam.body("rooms"),
    Some(json!({ "account": PERSON, "rooms": [{ "channel": "900", "user": "111", "title": "" }] })),
    "the channels that stand are numbered; the friendships without one are not"
  );
}

#[tokio::test]
async fn a_persons_rooms_are_their_one_to_ones_and_guild_channels_numbered_by_the_gateway() {
  let holding = Road::new("rooms", Some("a-token-for-tests"), b"program");
  let room = |channel: &str, guild: Option<&str>, user: Option<&str>, name: &str| RoomRow {
    channel: channel.to_owned(),
    guild: guild.map(str::to_owned),
    user: user.map(str::to_owned),
    name: name.to_owned(),
  };
  let (provider, node, seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Rooms {
        rooms: vec![
          room("900", None, Some("111"), ""),
          room("801", Some("71"), None, "general"),
          room("802", Some("71"), None, "random"),
        ],
      },
    }],
    &holding,
  )
  .await;
  seam.numbered(vec![
    json!({ "channel": "900", "roomId": -8_000_000_000_001i64, "privateTo": 8_000_000_000_000i64 }),
    json!({ "channel": "801", "roomId": -8_000_000_000_002i64, "privateTo": null, "botReads": false }),
    json!({ "channel": "802", "roomId": -8_000_000_000_003i64, "privateTo": null, "botReads": true }),
  ]);

  let listed = provider
    .account_rooms_through(Some(PERSON), Some(&messenger(Some(NODE))))
    .await
    .expect("the listing went round");

  let own = Some(vec![ChatVoice::HumanReader, ChatVoice::HumanAvatar]);
  let expected =
    |id: i64, title: &str, private_to: Option<i64>, modes: Option<Vec<ChatVoice>>| bmo_chat::ProviderRoom {
      id,
      owns: true,
      identity: None,
      private_to,
      title: Some(title.to_owned()),
      modes,
    };
  assert_eq!(
    listed,
    vec![
      expected(-8_000_000_000_001, &WORDS.unknown_sender, Some(8_000_000_000_000), own.clone()),
      expected(-8_000_000_000_002, "general", None, own),
      bmo_chat::ProviderRoom {
        identity: Some(7),
        title: Some("As The Bot Sees It".to_owned()),
        ..expected(
          -8_000_000_000_003,
          "random",
          None,
          Some(vec![ChatVoice::BotAccount, ChatVoice::HumanReader, ChatVoice::HumanAvatar])
        )
      },
    ],
    "a channel the bot reads is answered as the room itself; the rest speak in the person's own voices alone"
  );
  assert_eq!(
    carried(&node.asked().program_run().expect("the node was asked").1).act,
    PersonAct::Rooms
  );
  assert_eq!(
    seam.body("rooms"),
    Some(json!({ "account": PERSON, "rooms": [
      { "channel": "900", "user": "111", "title": WORDS.unknown_sender.clone() },
      { "channel": "801", "user": "", "title": "general", "guild": "71" },
      { "channel": "802", "user": "", "title": "random", "guild": "71" },
    ] }))
  );
  assert!(provider.declaration().can.contains(&ChatCapability::RoomList));
}

#[tokio::test]
async fn the_deployment_lists_nobody_of_its_own() {
  let holding = Road::new("own-contacts", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;

  let listed = provider.contacts_through(None, None).await.expect("the listing went round");

  assert!(listed.is_empty(), "a bot account is in rooms, not in anybody's friends");
  assert!(node.asked().runs.is_empty(), "no node is asked for the deployment's own listing");
}

#[tokio::test]
async fn a_started_one_to_one_is_numbered_as_that_accounts_own_room() {
  let holding = Road::new("start", Some("a-token-for-tests"), b"program");
  let (provider, _node, seam) = road(
    vec![PersonAnswer::Done {
      done: Done::Opened {
        channel: "900".to_owned(),
        recipient: "111".to_owned(),
        name: Some("First Friend".to_owned()),
      },
    }],
    &holding,
  )
  .await;
  seam.numbers(vec![json!({ "user": "111", "number": 8_000_000_000_000i64 })]);
  seam.numbered(vec![json!({
    "channel": "900",
    "roomId": -8_000_000_000_002i64,
    "privateTo": 8_000_000_000_000i64,
  })]);
  let mut request = ChatStartRequest::new(ChatStart::OneToOne {
    contact_id: 8_000_000_000_000,
  });
  request.account_id = Some(PERSON);
  request.messenger_account = Some(messenger(Some(NODE)));

  let started = provider.start_chat(request).await.expect("the start went round");

  let ChatStartResult::Started(room) = started else {
    panic!("a room was started, not {started:?}");
  };
  assert_eq!(room.id, -8_000_000_000_002);
  assert_eq!(room.private_to, Some(8_000_000_000_000));
  assert_eq!(room.identity, None, "the bot account is not in the channel");
  assert_eq!(room.title.as_deref(), Some("First Friend"));
  assert_eq!(room.modes, Some(vec![ChatVoice::HumanReader, ChatVoice::HumanAvatar]));
  let asked = seam.asked();
  assert_eq!(asked[0].0, "people", "the contact is read back to its account first");
  assert_eq!(
    asked[1].1,
    json!({ "account": PERSON, "rooms": [{ "channel": "900", "user": "111", "title": "First Friend" }] })
  );
}

#[tokio::test]
async fn a_contact_the_provider_has_no_number_for_is_answered_as_no_contact() {
  let holding = Road::new("stranger", Some("a-token-for-tests"), b"program");
  let (provider, node, _seam) = road(vec![], &holding).await;
  let mut request = ChatStartRequest::new(ChatStart::OneToOne {
    contact_id: 8_000_000_000_009,
  });
  request.account_id = Some(PERSON);
  request.messenger_account = Some(messenger(Some(NODE)));

  let started = provider.start_chat(request).await.expect("the answer came");

  assert_eq!(
    started,
    ChatStartResult::NoContact {
      contact_id: 8_000_000_000_009
    }
  );
  assert!(node.asked().runs.is_empty(), "nothing is opened with an account nobody holds");
}

#[tokio::test]
async fn a_group_is_no_person_s_own_call() {
  let holding = Road::new("group", Some("a-token-for-tests"), b"program");
  let (provider, _node, _seam) = road(vec![], &holding).await;
  let mut request = ChatStartRequest::new(ChatStart::Group {
    title: "several of them".to_owned(),
    contact_ids: vec![8_000_000_000_000],
  });
  request.account_id = Some(PERSON);
  request.messenger_account = Some(messenger(Some(NODE)));

  let started = provider.start_chat(request).await.expect("the answer came");

  assert_eq!(
    started,
    ChatStartResult::Refused(ChatRefusal::Platform {
      label: WORDS.label.clone(),
      detail: POLICY.people.person_verb.clone(),
    })
  );
}

#[tokio::test]
async fn the_deployment_never_starts_a_conversation_in_its_own_account() {
  let holding = Road::new("own-start", Some("a-token-for-tests"), b"program");
  let (provider, _node, _seam) = road(vec![], &holding).await;

  let started = provider
    .start_chat(ChatStartRequest::new(ChatStart::OneToOne {
      contact_id: 8_000_000_000_000,
    }))
    .await
    .expect("the answer came");

  assert_eq!(
    started,
    ChatStartResult::Refused(ChatRefusal::Platform {
      label: WORDS.label.clone(),
      detail: POLICY.own_start.clone(),
    })
  );
}

/// A receiving side that asks one account on a node to be read, and keeps the account each hand-over named.
#[derive(Default)]
struct Reader {
  through: Mutex<Vec<Option<i64>>>,
}

#[async_trait::async_trait]
impl bmo_chat::ChatReceiver for Reader {
  async fn hand_over(
    &self,
    _: i64,
    _: i64,
    message: bmo_chat::HandedMessage,
  ) -> Result<bmo_chat::HeldMessage, ChatFailure> {
    self.through.lock().expect("the record is readable").push(None);
    Ok(bmo_chat::HeldMessage {
      created: true,
      message,
    })
  }

  async fn hand_over_through(
    &self,
    _: i64,
    _: i64,
    account: i64,
    message: bmo_chat::HandedMessage,
  ) -> Result<bmo_chat::HeldMessage, ChatFailure> {
    self.through.lock().expect("the record is readable").push(Some(account));
    Ok(bmo_chat::HeldMessage {
      created: true,
      message,
    })
  }

  async fn gathered(
    &self,
    _: i64,
    _: i64,
    _: bmo_chat::GatheredPatch,
  ) -> Result<bmo_chat::HandedMessage, ChatFailure> {
    Err("not asked here".into())
  }

  async fn avatars_changed(&self, _: bmo_chat::AvatarChange) -> Result<(), ChatFailure> {
    Err("not asked here".into())
  }

  async fn reactions_changed(&self, _: bmo_chat::ReactionChange) -> Result<(), ChatFailure> {
    Err("not asked here".into())
  }

  async fn deleted(&self, _: bmo_chat::Deletion) -> Result<(), ChatFailure> {
    Err("not asked here".into())
  }

  async fn room(
    &self,
    _: i64,
    _: bmo_chat::RoomQuery,
  ) -> Result<Option<bmo_chat::ReceiverRoom>, ChatFailure> {
    Ok(None)
  }

  async fn rooms(
    &self,
    _: bmo_chat::RoomsQuery,
  ) -> Result<bmo_chat::Page<bmo_chat::ReceiverRoom>, ChatFailure> {
    Err("not asked here".into())
  }

  async fn accounts(
    &self,
    _: bmo_chat::AccountsQuery,
  ) -> Result<bmo_chat::Page<bmo_chat::ReceiverAccount>, ChatFailure> {
    let account: bmo_chat::ReceiverAccount = serde_json::from_value(json!({
      "accountId": PERSON, "mode": "node", "node": NODE,
      "rooms": [
        { "id": ROOM, "listened": true, "read": true, "oldestMessageId": null, "oldestSentAt": null },
        { "id": ROOM + 1, "listened": true, "read": false, "oldestMessageId": null, "oldestSentAt": null },
      ],
    }))
    .expect("an account reads from the protocol's shape");
    Ok(bmo_chat::Page::whole(vec![account]))
  }
}

/// One line as the resident lays it.
fn heard_line(name: &str) -> bmo_discord::person_call::HeardLine {
  bmo_discord::person_call::HeardLine {
    name: name.to_owned(),
    kind: bmo_discord::person_call::HeardKind::Created,
    message: json!({ "id": "55", "channel_id": CHANNEL, "content": "hello", "author": { "id": "333" } }),
    account: "2233".to_owned(),
    recipients: vec![json!({ "id": "333", "global_name": "A Friend" })],
    title: None,
  }
}

#[tokio::test]
async fn an_account_on_a_node_is_read_and_its_lines_go_to_the_gateway_then_are_let_go() {
  let holding = Road::new("reading", Some("a-token-for-tests"), b"program");
  let (provider, node, seam) = road(
    vec![
      PersonAnswer::Done {
        done: Done::Heard {
          lines: vec![heard_line("0001-a.json")],
          connected: true,
          reason: None,
          user: Some("2233".to_owned()),
        },
      },
      PersonAnswer::Done {
        done: Done::Heard {
          lines: vec![],
          connected: true,
          reason: None,
          user: Some("2233".to_owned()),
        },
      },
    ],
    &holding,
  )
  .await;

  provider.start(Arc::new(Reader::default())).await.expect("the provider starts");
  let within = std::time::Duration::from_secs(10);
  tokio::time::timeout(within, seam.heard.notified())
    .await
    .expect("the line reached the gateway");
  let runs = || node.asked().runs.iter().filter(|(_, env)| env.contains_key(CALL_VARIABLE)).count();
  while runs() < 2 {
    tokio::time::timeout(within, node.ran.notified()).await.expect("the next pump ran");
  }
  provider.stop().await;

  assert_eq!(
    seam.body("heard"),
    Some(
      json!({ "account": PERSON, "line": serde_json::to_value(heard_line("0001-a.json")).expect("a line is JSON") })
    )
  );
  let calls: Vec<PersonAct> = node
    .asked()
    .runs
    .iter()
    .filter(|(_, env)| env.contains_key(CALL_VARIABLE))
    .map(|(_, env)| carried(env).act)
    .collect();
  assert_eq!(
    calls[0],
    PersonAct::Pump {
      taken: vec![],
      read: vec![CHANNEL.to_owned()]
    },
    "the channel of the room asked read, and only that room, is named to the resident"
  );
  assert_eq!(
    calls[1],
    PersonAct::Pump {
      taken: vec!["0001-a.json".to_owned()],
      read: vec![CHANNEL.to_owned()]
    },
    "the line the gateway took is let go with the next pump"
  );
  assert_eq!(
    seam
      .asked()
      .iter()
      .filter(|(route, _)| route == "channel")
      .map(|(_, body)| body.clone())
      .collect::<Vec<_>>(),
    vec![json!({ "roomId": ROOM })],
    "a room's channel is asked of the gateway once"
  );
}

#[tokio::test]
async fn a_hand_over_read_through_a_person_s_account_names_it() {
  let reader = Arc::new(Reader::default());
  let routes = bmo_discord::routes::service(
    Arc::new(crate::stand_in::provider(true, 9)),
    reader.clone(),
    crate::stand_in::ROUTE_TOKEN,
    None,
  );
  let port = gateway(routes).await;
  let message = json!({
    "origin": "live", "senderId": 5, "senderName": "tester", "sentAt": 1, "text": "hello",
    "via": "discord", "mode": "human-reader", "context": {}, "room": {}, "files": [], "gathering": false,
  });

  for query in ["?accountId=7", ""] {
    let status = reqwest::Client::new()
      .put(format!("http://127.0.0.1:{port}/rooms/{ROOM}/messages/3{query}"))
      .bearer_auth(crate::stand_in::ROUTE_TOKEN)
      .json(&message)
      .send()
      .await
      .expect("the service answers")
      .status();
    assert_eq!(status.as_u16(), 201);
  }

  assert_eq!(*reader.through.lock().expect("the record is readable"), vec![Some(PERSON), None]);
}
