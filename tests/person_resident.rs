//! The resident on a person's node (docs/people.md, 「Reading」), against a stand-in of Discord's socket: which
//! lines it lays, which rooms it writes down, and which guilds it asks the socket for.

use std::path::PathBuf;

use bmo_discord::person_call::{HeardLine, RoomRow};
use bmo_discord::person_run::now_seconds;
use bmo_discord::person_run::pump::{ResidentSettings, SETTINGS_FILE};
use bmo_discord::policy::POLICY;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const ACCOUNT: &str = "222222222222222222";
const FRIEND: &str = "333333333333333333";
const STRANGER: &str = "444444444444444444";
const TOKEN: &str = "a-token-for-tests";

struct Folder(PathBuf);

impl Folder {
  fn new(name: &str) -> Self {
    let path = std::env::temp_dir().join(format!("discord-resident-{name}-{}", std::process::id()));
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

fn dispatch(kind: &str, sequence: u64, data: Value) -> Message {
  Message::text(json!({ "op": 0, "t": kind, "s": sequence, "d": data }).to_string())
}

fn said(channel: &str, guild: Option<&str>, author: &str, id: &str) -> Value {
  json!({
    "id": id, "channel_id": channel, "guild_id": guild, "content": "hello",
    "timestamp": "2026-12-05T00:00:00.000000+00:00", "author": { "id": author, "username": "tester" },
  })
}

/// The next frame the resident sends that is not a heartbeat, read as JSON.
async fn next_sent<S>(stream: &mut S) -> Value
where
  S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
  loop {
    let Some(Ok(Message::Text(text))) = stream.next().await else {
      panic!("the resident's socket closed");
    };
    let sent: Value = serde_json::from_str(text.as_str()).expect("the resident sends JSON");
    if sent["op"] != 1 {
      return sent;
    }
  }
}

#[tokio::test]
async fn the_resident_lays_one_to_ones_own_words_and_read_channels_and_writes_its_rooms() {
  let folder = Folder::new("guilds");
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port is free");
  let port = listener.local_addr().expect("the port is known").port();
  let settings = ResidentSettings {
    socket: format!("ws://127.0.0.1:{port}"),
    client: "test-road".to_owned(),
    read: vec!["801".to_owned(), "711".to_owned()],
  };
  std::fs::write(
    folder.0.join(SETTINGS_FILE),
    serde_json::to_string(&settings).expect("settings are JSON"),
  )
  .expect("the settings are laid");
  std::fs::write(folder.0.join(&POLICY.people.session_file), json!({ "token": TOKEN }).to_string())
    .expect("the session is laid");
  std::fs::write(folder.0.join(&POLICY.people.pumped_file), now_seconds().to_string())
    .expect("a pump is stamped");

  let path = folder.0.clone();
  let resident = tokio::spawn(async move { bmo_discord::person_resident::main_entry(&path).await });

  let within = std::time::Duration::from_secs(10);
  let socket = async {
    let (tcp, _) = listener.accept().await.expect("the resident connects");
    let socket = tokio_tungstenite::accept_async(tcp).await.expect("the socket opens");
    let (mut sink, mut stream) = socket.split();
    sink
      .send(Message::text(json!({ "op": 10, "d": { "heartbeat_interval": 60_000 } }).to_string()))
      .await
      .expect("hello goes");
    let identify = next_sent(&mut stream).await;
    assert_eq!(identify["op"], 2);
    assert_eq!(identify["d"]["token"], TOKEN);

    sink
      .send(dispatch(
        "READY",
        1,
        json!({
          "user": { "id": ACCOUNT },
          "users": [{ "id": FRIEND, "global_name": "A Friend" }],
          "private_channels": [
            { "id": "700", "type": 1, "recipient_ids": [FRIEND] },
            { "id": "710", "type": 3, "name": null, "recipients": [
              { "id": FRIEND, "global_name": "A Friend" },
              { "id": STRANGER, "username": "stranger" },
            ] },
            { "id": "711", "type": 3, "name": "Trip", "recipient_ids": [FRIEND, STRANGER] },
          ],
          "guilds": [{ "id": "G1", "channels": [
            { "id": "801", "type": 0, "name": "general" },
            { "id": "802", "type": 0, "name": "random" },
            { "id": "803", "type": 2, "name": "voice" },
          ] }],
        }),
      ))
      .await
      .expect("ready goes");
    let first = next_sent(&mut stream).await;

    for (sequence, message) in [
      said("801", Some("G1"), STRANGER, "1"),
      said("802", Some("G1"), STRANGER, "2"),
      said("802", Some("G1"), ACCOUNT, "3"),
      said("700", None, FRIEND, "4"),
      said("710", None, STRANGER, "5"),
      said("710", None, ACCOUNT, "6"),
      said("711", None, STRANGER, "7"),
      said("803", Some("G1"), STRANGER, "8"),
      said("803", Some("G1"), ACCOUNT, "9"),
    ]
    .into_iter()
    .enumerate()
    {
      sink
        .send(dispatch("MESSAGE_CREATE", 2 + sequence as u64, message))
        .await
        .expect("a line goes");
    }
    sink
      .send(dispatch(
        "GUILD_CREATE",
        20,
        json!({ "id": "G2", "channels": [{ "id": "901", "type": 0, "name": "news" }] }),
      ))
      .await
      .expect("a guild goes");
    // The resident reads its frames in order, so the guild asked for shows every line before it was taken.
    let second = next_sent(&mut stream).await;
    (first, second)
  };
  let (first, second) = tokio::time::timeout(within, socket).await.expect("the socket went its course");
  resident.abort();

  assert_eq!(
    first,
    json!({ "op": 37, "d": { "subscriptions": { "G1": { "typing": true, "activities": false, "threads": true } } } }),
    "every guild the account is in is asked for, so a large guild sends its lines"
  );
  assert_eq!(second["d"]["subscriptions"].as_object().map(|asked| asked.len()), Some(1));
  assert!(
    second["d"]["subscriptions"]["G2"].is_object(),
    "a guild joined later is asked for too: {second}"
  );

  let heard = folder.0.join(&POLICY.people.heard_folder);
  let mut names: Vec<_> = std::fs::read_dir(&heard)
    .expect("lines were laid")
    .map(|entry| entry.expect("an entry reads").path())
    .collect();
  names.sort();
  let lines: Vec<HeardLine> = names
    .iter()
    .map(|path| {
      serde_json::from_str(&std::fs::read_to_string(path).expect("a line reads")).expect("a line is JSON")
    })
    .collect();
  let laid: Vec<(&str, Option<&str>)> = lines
    .iter()
    .map(|line| (line.message["id"].as_str().unwrap_or_default(), line.title.as_deref()))
    .collect();
  assert_eq!(
    laid,
    vec![
      ("1", Some("general")),
      ("3", Some("random")),
      ("4", None),
      ("6", Some("A Friend, stranger")),
      ("7", Some("Trip")),
      ("9", None),
    ],
    "a read channel's or group's every line, the account's own words anywhere (untitled in a channel never \
     learnt, such as a voice channel's chat), and a one-to-one's lines are laid"
  );
  assert_eq!(lines[2].recipients, vec![json!({ "id": FRIEND, "global_name": "A Friend" })]);
  assert!(lines.iter().all(|line| line.account == ACCOUNT));

  let rooms: Vec<RoomRow> = serde_json::from_str(
    &std::fs::read_to_string(folder.0.join(&POLICY.people.rooms_file)).expect("the rooms were written"),
  )
  .expect("the rooms are JSON");
  let room = |channel: &str, guild: Option<&str>, user: Option<&str>, name: &str| RoomRow {
    channel: channel.to_owned(),
    guild: guild.map(str::to_owned),
    user: user.map(str::to_owned),
    name: name.to_owned(),
  };
  assert_eq!(
    rooms,
    vec![
      room("700", None, Some(FRIEND), "A Friend"),
      room("710", None, None, "A Friend, stranger"),
      room("711", None, None, "Trip"),
      room("801", Some("G1"), None, "general"),
      room("802", Some("G1"), None, "random"),
      room("901", Some("G2"), None, "news"),
    ],
    "the one-to-ones, the group conversations and the guilds' text channels are the rooms; a voice channel is none"
  );
}
