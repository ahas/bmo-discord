//! An earlier release's settings settled before the flip (docs/boundary-api.md, 「Settings from an earlier
//! release」): the person's account they held moved through the account service where the person set none, the DM
//! channel handed to the store, the keys taken out with the file kept, and nothing touched where a move fails.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, put};
use axum::{Json, Router};
use bmo_discord::settle_settings::{AccountMove, AccountService, RoomMove, settle};
use serde_json::{Value, json};

use crate::stand_in::{Folder, gateway};

const ACCOUNT: i64 = 41;
const TOKEN: &str = "example-user-token-for-tests";

/// A data root of the test's own, with its `env/`.
fn data_root(name: &str) -> Folder {
  let root = Folder::new("settle", name);
  std::fs::create_dir_all(root.0.join("env")).expect("the temporary directory takes a folder");
  root
}

fn env_file(root: &Folder) -> PathBuf {
  root.0.join("env/discord.env")
}

fn sign_in_file(root: &Folder) -> PathBuf {
  root.0.join(format!("env/users/{ACCOUNT}/discord-sign-in"))
}

/// The env file an earlier release ran on: its own lines around the retired keys, with a comment kept.
fn earlier(root: &Folder) -> String {
  format!(
    "# the provider's own\nBMO_DISCORD_PORT=4200\nBMO_DISCORD_OWNER_ID=900\nBMO_DISCORD_OWNER_CHANNEL=901\n\
     BMO_DISCORD_OWNER_ACCOUNT={ACCOUNT}\nBMO_DISCORD_OWNER_TOKEN={TOKEN}\nBMO_DISCORD_DATA={data}\n\
     BMO_DISCORD_PEOPLE_SECRETS={secrets}\nBMO_DISCORD_OWNER_PACE_MS=2000\n",
    data = root.0.join("discord").display(),
    secrets = root.0.join("env").display(),
  )
}

/// A stand-in account service: the person's Discord messenger account as it stands, and the secret space it
/// writes a sign-in into, as bmo-secret does, noting each call with the `Owner-Key` it came with.
struct Accounts {
  messenger: Mutex<Option<String>>,
  secrets: PathBuf,
  refuse_messenger: bool,
  calls: Mutex<Vec<String>>,
}

impl Accounts {
  fn note(&self, call: String, headers: &HeaderMap) {
    let key = headers.get("owner-key").and_then(|key| key.to_str().ok()).unwrap_or("none");
    let bearer = headers.get("authorization").and_then(|key| key.to_str().ok()).unwrap_or("none");
    let caller = headers.get("caller-key").and_then(|key| key.to_str().ok()).unwrap_or("none");
    self.calls.lock().unwrap().push(format!("{call} as {key} with {bearer} under {caller}"));
  }

  async fn serve(self: Arc<Self>) -> AccountService {
    let routes = Router::new()
      .route(
        "/users/{user}/messengers",
        get(|State(it): State<Arc<Self>>, headers: HeaderMap| async move {
          it.note("list".to_owned(), &headers);
          let account = it.messenger.lock().unwrap().clone().map(|node| json!({ "mode": "node", "node": node }));
          Json(json!({ "items": [{ "service": "telegram", "account": null }, { "service": "discord", "account": account }] }))
        }),
      )
      .route(
        "/users/{user}/messengers/{service}",
        put(|State(it): State<Arc<Self>>, headers: HeaderMap, Json(body): Json<Value>| async move {
          it.note(format!("set {body}"), &headers);
          if it.refuse_messenger {
            return (
              StatusCode::CONFLICT,
              Json(json!({ "code": "no-node", "error": "the person reaches no node" })),
            );
          }
          *it.messenger.lock().unwrap() = Some("person-pc".to_owned());
          (StatusCode::OK, Json(json!({ "service": "discord" })))
        }),
      )
      .route(
        "/users/{user}/secrets/{name}",
        put(
          |State(it): State<Arc<Self>>,
           UrlPath((user, name)): UrlPath<(String, String)>,
           Query(query): Query<Vec<(String, String)>>,
           headers: HeaderMap,
           Json(body): Json<Value>| async move {
            it.note(format!("secret {name} {query:?} replace={}", body["replace"]), &headers);
            let file = it.secrets.join("users").join(user).join(name);
            if file.exists() {
              return (StatusCode::CONFLICT, Json(json!({ "code": "secret-exists", "error": "it stands" })));
            }
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, body["value"].as_str().unwrap()).unwrap();
            (StatusCode::CREATED, Json(json!({ "name": "discord-sign-in" })))
          },
        ),
      )
      .with_state(self);
    let port = gateway(routes).await;

    AccountService {
      address: format!("http://127.0.0.1:{port}"),
      token: "example-web-token".to_owned(),
      key: "example-discord-key".to_owned(),
    }
  }
}

fn accounts(root: &Folder, messenger: Option<&str>, refuse_messenger: bool) -> Arc<Accounts> {
  Arc::new(Accounts {
    messenger: Mutex::new(messenger.map(str::to_owned)),
    secrets: root.0.join("env"),
    refuse_messenger,
    calls: Mutex::new(Vec::new()),
  })
}

/// A store stand-in noting what it was asked to write down.
fn recorder(
  asked: &Mutex<Vec<String>>,
) -> impl Fn(&Path, &str, &str) -> Result<String, String> + Sync + '_ {
  move |data: &Path, channel: &str, user: &str| {
    asked.lock().unwrap().push(format!("{} {channel} {user}", data.display()));
    Ok(format!("room for {channel} is {user}'s private room"))
  }
}

#[tokio::test]
async fn the_account_room_and_keys_move_and_the_rest_of_the_file_stays() {
  let root = data_root("moves");
  std::fs::write(env_file(&root), earlier(&root)).unwrap();
  let held = accounts(&root, None, false);
  let service = held.clone().serve().await;
  let asked = Mutex::new(Vec::new());

  let settled = settle(&root.0, || Ok(service), &recorder(&asked)).await.unwrap();

  assert_eq!(
    settled.account,
    AccountMove::Moved {
      account: ACCOUNT,
      node: "person-pc".to_owned(),
      messenger_set: true,
      sign_in_set: true
    }
  );
  assert_eq!(
    *held.calls.lock().unwrap(),
    [
      format!("list as {ACCOUNT} with Bearer example-web-token under example-discord-key"),
      format!(
        "set {{\"mode\":\"node\"}} as {ACCOUNT} with Bearer example-web-token under example-discord-key"
      ),
      format!("list as {ACCOUNT} with Bearer example-web-token under example-discord-key"),
      format!(
        "secret discord-sign-in [(\"own\", \"true\")] replace=false as {ACCOUNT} with Bearer example-web-token under example-discord-key"
      ),
    ],
    "the node is the account service's own pick, and the sign-in goes to the person's own space"
  );
  assert_eq!(std::fs::read_to_string(sign_in_file(&root)).unwrap(), format!("token={TOKEN}\n"));
  assert_eq!(settled.room, RoomMove::Written("room for 901 is 900's private room".to_owned()));
  assert_eq!(*asked.lock().unwrap(), [format!("{} 901 900", root.0.join("discord").display())]);
  assert_eq!(settled.dropped.len(), 5);
  assert_eq!(
    std::fs::read_to_string(env_file(&root)).unwrap(),
    format!(
      "# the provider's own\nBMO_DISCORD_PORT=4200\nBMO_DISCORD_DATA={}\nBMO_DISCORD_PEOPLE_SECRETS={}\n",
      root.0.join("discord").display(),
      root.0.join("env").display()
    )
  );
  let kept = settled.kept.expect("the file as it stood is kept");
  assert_eq!(std::fs::read_to_string(kept).unwrap(), earlier(&root));
}

#[tokio::test]
async fn what_the_person_set_themselves_stays_and_a_second_run_finds_nothing() {
  let root = data_root("stands");
  std::fs::write(env_file(&root), earlier(&root)).unwrap();
  std::fs::create_dir_all(sign_in_file(&root).parent().unwrap()).unwrap();
  std::fs::write(sign_in_file(&root), "login=tester\npassword=example\n").unwrap();
  let held = accounts(&root, Some("tester-laptop"), false);
  let service = held.clone().serve().await;
  let asked = Mutex::new(Vec::new());

  let settled = settle(&root.0, || Ok(service), &recorder(&asked)).await.unwrap();

  assert_eq!(
    settled.account,
    AccountMove::Moved {
      account: ACCOUNT,
      node: "tester-laptop".to_owned(),
      messenger_set: false,
      sign_in_set: false
    }
  );
  assert!(!held.calls.lock().unwrap().iter().any(|call| call.starts_with("set ")));
  assert_eq!(
    std::fs::read_to_string(sign_in_file(&root)).unwrap(),
    "login=tester\npassword=example\n"
  );

  let again = settle(&root.0, || panic!("nothing is asked of the account service"), &recorder(&asked))
    .await
    .unwrap();

  assert!(again.dropped.is_empty() && again.kept.is_none());
  assert_eq!(asked.lock().unwrap().len(), 1, "the store is asked once");
}

#[tokio::test]
async fn a_file_with_no_retired_key_is_left_as_it_stands() {
  let root = data_root("none");
  std::fs::write(env_file(&root), "BMO_DISCORD_PORT=4200\n").unwrap();
  let asked = Mutex::new(Vec::new());

  let settled = settle(&root.0, || panic!("nothing is asked of the account service"), &recorder(&asked))
    .await
    .unwrap();

  assert!(settled.dropped.is_empty() && settled.kept.is_none());
  assert!(asked.lock().unwrap().is_empty());
  assert_eq!(std::fs::read_to_string(env_file(&root)).unwrap(), "BMO_DISCORD_PORT=4200\n");
  assert!(!root.0.join("env/discord.env.before-settle").exists());
}

#[tokio::test]
async fn a_move_that_fails_stops_with_the_file_as_it_stood_and_names_no_token() {
  let root = data_root("fails");
  std::fs::write(env_file(&root), earlier(&root)).unwrap();
  let service = accounts(&root, None, true).serve().await;
  let asked = Mutex::new(Vec::new());

  let failed = settle(&root.0, || Ok(service), &recorder(&asked)).await.unwrap_err();

  assert!(failed.contains("409") && failed.contains("no-node"), "{failed}");
  assert!(!failed.contains(TOKEN));
  assert_eq!(std::fs::read_to_string(env_file(&root)).unwrap(), earlier(&root));
  assert!(!root.0.join("env/discord.env.before-settle").exists());
  assert!(!sign_in_file(&root).exists());

  let unreachable = settle(&root.0, || Err("no account service".to_owned()), &recorder(&asked)).await;

  assert_eq!(unreachable.unwrap_err(), "no account service");
  assert_eq!(std::fs::read_to_string(env_file(&root)).unwrap(), earlier(&root));
}

#[tokio::test]
async fn a_room_the_store_does_not_take_stops_with_the_file_as_it_stood() {
  let root = data_root("room");
  let room_only = format!(
    "BMO_DISCORD_OWNER_ID=900\nBMO_DISCORD_OWNER_CHANNEL=901\nBMO_DISCORD_DATA={}\n",
    root.0.join("discord").display()
  );
  std::fs::write(env_file(&root), &room_only).unwrap();
  let store_fails =
    |_: &Path, _: &str, _: &str| Err::<String, String>("the store did not take it".to_owned());

  let failed = settle(&root.0, || panic!("no token stands to move"), &store_fails).await;

  assert_eq!(failed.unwrap_err(), "the store did not take it");
  assert_eq!(std::fs::read_to_string(env_file(&root)).unwrap(), room_only);
  assert!(!root.0.join("env/discord.env.before-settle").exists());
}

#[tokio::test]
async fn a_receiver_address_naming_no_path_takes_the_chat_prefix_once_and_the_other_lines_stay() {
  for (held, settled_to) in [
    ("http://127.0.0.1:3200", "http://127.0.0.1:3200/chat"),
    ("http://127.0.0.1:3200/", "http://127.0.0.1:3200/chat"),
    ("http://127.0.0.1:3200/elsewhere", "http://127.0.0.1:3200/elsewhere"),
  ] {
    let root = data_root("address");
    let file =
      |address: &str| format!("# own\nBMO_DISCORD_RECEIVER_URL={address}\nBMO_DISCORD_PORT=4200\n");
    std::fs::write(env_file(&root), file(held)).unwrap();
    let asked = Mutex::new(Vec::new());
    let record = recorder(&asked);
    let run = || settle(&root.0, || panic!("nothing is asked of the account service"), &record);

    let settled = run().await.unwrap();

    assert_eq!(std::fs::read_to_string(env_file(&root)).unwrap(), file(settled_to), "{held}");
    assert_eq!(settled.readdressed.is_some(), held != settled_to, "{held}");

    if let Some(kept) = settled.readdressed {
      assert_eq!(std::fs::read_to_string(kept).unwrap(), file(held));
    }

    assert!(run().await.unwrap().readdressed.is_none(), "{held}: a second run changes nothing");
    assert!(!root.0.join("env/discord.env.before-settle").exists());
  }
}
