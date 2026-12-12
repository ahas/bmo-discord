//! The unit's relations and the keys it admits (docs/boundary-api.md, 「Callers」): `relations.toml` reads and
//! stays in the unit's own namespace, a key the account service says holds nothing is refused 403 and one it says
//! holds the relation passes, the route token still passes with no account service asked, and a declaration is
//! sent under the unit's key until the account service takes it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{post, put};
use bmo_chat::{Callers, ChatReceiverLink};
use bmo_discord::account::{
  Account, PROVIDER_OBJECT, ProviderCallers, RELATIONS, Refused, identity_key, read_designed,
};
use bmo_discord::config::AccountSettings;
use bmo_discord::routes::service;
use serde_json::{Value, json};

use crate::stand_in::{ROUTE_TOKEN, closed_port, gateway, provider};

const ACCOUNT_TOKEN: &str = "example-account-token";
const OWN_KEY: &str = "example-own-key";
const VIEWER_KEY: &str = "example-viewer-key";
const EDITOR_KEY: &str = "example-editor-key";
/// The receiver's key: it holds what the lines the stand-in is given say of `service:receiver`.
const RECEIVER_KEY: &str = "example-receiver-key";

/// A stand-in account service: it knows the keys of two units, one holding `viewer` and the other `editor` on the
/// provider (which includes viewing), and notes the body of each caller check and the answers it gives a
/// declaration, one after the other, the last repeating.
#[derive(Default)]
struct Accounts {
  checks: Mutex<Vec<Value>>,
  declared: Mutex<Vec<(String, Value)>>,
  answers: Mutex<Vec<u16>>,
  lines: Mutex<Vec<(String, String)>>,
}

impl Accounts {
  /// The service knowing the receiver by the declared lines `keeping` picks.
  fn declared_as(keeping: impl Fn(&str) -> bool) -> Self {
    let lines = read_designed(RELATIONS)
      .expect("relations.toml reads")
      .into_iter()
      .filter(|line| line.subject == "service:receiver" && keeping(&line.relation))
      .map(|line| (line.relation, line.object))
      .collect();

    Self {
      lines: Mutex::new(lines),
      ..Self::default()
    }
  }

  // Whether a line holds `relation` on `object`: `editor` also views, and a line on `…:*` covers the whole kind.
  fn line_holds(&self, relation: &str, object: &str) -> bool {
    self.lines.lock().unwrap().iter().any(|(held, on)| {
      (held == relation || (held == "editor" && relation == "viewer"))
        && on.strip_suffix('*').map_or(on == object, |kind| object.starts_with(kind))
    })
  }
}

impl Accounts {
  async fn serve(self: &Arc<Self>) -> String {
    let routes = Router::new()
      .route(
        "/callers/check",
        post(|State(it): State<Arc<Self>>, headers: HeaderMap, Json(body): Json<Value>| async move {
          let bearer = headers.get("authorization").and_then(|value| value.to_str().ok());

          if bearer != Some(format!("Bearer {ACCOUNT_TOKEN}").as_str()) {
            return (StatusCode::UNAUTHORIZED, Json(json!({})));
          }

          it.checks.lock().unwrap().push(body.clone());
          let asked = body["relation"].as_str().unwrap_or_default();
          let key = body["key"].as_str().unwrap_or_default();
          // A check naming a person asks what that person holds, and no person holds anything of this unit's.
          let holds = body["for"].is_null()
            && match key {
              EDITOR_KEY => body["object"] == PROVIDER_OBJECT || asked == "act_for",
              VIEWER_KEY => body["object"] == PROVIDER_OBJECT && asked == "viewer",
              RECEIVER_KEY => it.line_holds(asked, body["object"].as_str().unwrap_or_default()),
              _ => false,
            };
          let caller = matches!(key, EDITOR_KEY | VIEWER_KEY | RECEIVER_KEY).then_some("agent-a");

          (StatusCode::OK, Json(json!({ "caller": caller, "holds": holds })))
        }),
      )
      .route(
        "/relations/designed",
        put(|State(it): State<Arc<Self>>, headers: HeaderMap, Json(body): Json<Value>| async move {
          let key = headers.get("caller-key").and_then(|value| value.to_str().ok()).unwrap_or("none");
          it.declared.lock().unwrap().push((key.to_owned(), body));
          let mut answers = it.answers.lock().unwrap();
          let status = if answers.len() > 1 {
            answers.remove(0)
          } else {
            answers.first().copied().unwrap_or(200)
          };

          (StatusCode::from_u16(status).unwrap(), Json(json!({})))
        }),
      )
      .with_state(self.clone());
    let port = gateway(routes).await;

    format!("http://127.0.0.1:{port}")
  }
}

/// The provider's routes admitting the keys `address` answers for, on a loopback port.
async fn routes_over(address: &str) -> u16 {
  let account = Arc::new(Account::new(address, ACCOUNT_TOKEN, OWN_KEY).unwrap());
  let callers: Arc<dyn Callers> = Arc::new(ProviderCallers::new(account));
  let provider = Arc::new(provider(true, 9));
  let receiver =
    ChatReceiverLink::new("http://127.0.0.1:1", "example-receiver-token").declared_by(&provider);

  gateway(service(provider, Arc::new(receiver), ROUTE_TOKEN, Some(callers))).await
}

async fn call(port: u16, method: &str, path: &str, bearer: Option<&str>, acting: Option<&str>) -> u16 {
  let mut request = reqwest::Client::new()
    .request(method.parse().unwrap(), format!("http://127.0.0.1:{port}{path}"))
    .json(&json!({}));

  if let Some(bearer) = bearer {
    request = request.bearer_auth(bearer);
  }

  if let Some(acting) = acting {
    request = request.header("Acting-Account", acting);
  }

  request.send().await.expect("the service answers").status().as_u16()
}

#[test]
fn the_relations_read_and_every_object_and_subject_is_of_the_allowed_kind() {
  let lines = read_designed(RELATIONS).expect("relations.toml reads");

  assert!(!lines.is_empty());

  for line in &lines {
    assert!(line.object.starts_with("discord/"), "{} is outside the unit's namespace", line.object);
    assert!(!line.why.trim().is_empty(), "{} {} has no why", line.subject, line.object);
    assert!(["owner", "editor", "viewer", "member", "admin", "act_for"].contains(&line.relation.as_str()));

    let subject_ok = line.subject.strip_prefix("service:").is_some_and(|namespace| {
      !namespace.is_empty()
        && namespace
          .bytes()
          .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte))
    }) || ["public:anyone", "user:*", "system:root"].contains(&line.subject.as_str())
      || line.subject.split_once('/').is_some_and(|(_, kind)| kind.contains(':'));

    assert!(subject_ok, "{} is no subject a declaration may name", line.subject);

    if line.object.ends_with(":*") {
      assert!(
        ["viewer", "editor", "member", "act_for"].contains(&line.relation.as_str()),
        "{} on {} is not one a whole kind takes",
        line.relation,
        line.object
      );
    }
  }

  assert!(lines.iter().any(|line| line.subject == "service:receiver"
    && line.relation == "editor"
    && line.object == PROVIDER_OBJECT));
}

#[test]
fn a_line_with_a_field_beyond_the_four_is_refused() {
  let text = "[[relation]]\nsubject = \"service:a\"\nrelation = \"viewer\"\nobject = \"discord/x:y\"\nwhy = \"w\"\nextra = 1\n";

  assert!(read_designed(text).is_err());
}

#[tokio::test]
async fn a_key_the_account_service_does_not_admit_is_refused_and_a_declared_one_passes() {
  let accounts = Arc::new(Accounts::default());
  let port = routes_over(&accounts.serve().await).await;

  assert_eq!(call(port, "GET", "/health", Some("example-unknown-key"), None).await, 403);
  assert_eq!(call(port, "GET", "/health", Some(VIEWER_KEY), None).await, 200);
  assert_eq!(call(port, "GET", "/health", Some(EDITOR_KEY), None).await, 200);
  assert_eq!(
    call(port, "POST", "/sends", Some(VIEWER_KEY), None).await,
    403,
    "a viewer does not write"
  );
  assert_ne!(call(port, "POST", "/sends", Some(EDITOR_KEY), None).await, 403);
  assert_eq!(call(port, "GET", "/health", None, None).await, 401);

  let checks = accounts.checks.lock().unwrap().clone();
  let relations: Vec<_> = checks
    .iter()
    .map(|check| (check["key"].as_str().unwrap(), check["relation"].as_str().unwrap()))
    .collect();

  assert_eq!(
    relations,
    [
      ("example-unknown-key", "viewer"),
      (VIEWER_KEY, "viewer"),
      (EDITOR_KEY, "viewer"),
      (VIEWER_KEY, "editor"),
      (EDITOR_KEY, "editor"),
    ]
  );
}

#[tokio::test]
async fn the_route_token_passes_with_no_account_service_asked() {
  let accounts = Arc::new(Accounts::default());
  let port = routes_over(&accounts.serve().await).await;

  assert_eq!(call(port, "GET", "/health", Some(ROUTE_TOKEN), None).await, 200);
  assert!(accounts.checks.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_call_acting_for_a_person_asks_for_that_person_and_a_name_that_is_no_number_is_refused() {
  let accounts = Arc::new(Accounts::default());
  let port = routes_over(&accounts.serve().await).await;

  assert_eq!(call(port, "GET", "/health", Some(EDITOR_KEY), Some("7")).await, 200);
  assert_eq!(call(port, "GET", "/health", Some(EDITOR_KEY), Some("someone")).await, 403);

  let checks = accounts.checks.lock().unwrap().clone();

  let asked: Vec<_> = checks
    .iter()
    .map(|check| {
      (
        check["relation"].as_str().unwrap(),
        check["object"].as_str().unwrap(),
        check["for"].as_str(),
      )
    })
    .collect();

  assert_eq!(
    asked,
    [("viewer", PROVIDER_OBJECT, None), ("act_for", "discord/user:7", None)],
    "two checks that name no person, and none for a name that is no number"
  );
}

#[tokio::test]
async fn the_declared_key_passes_in_a_persons_name_and_not_without_the_act_for_line() {
  let accounts = Arc::new(Accounts::declared_as(|_| true));
  let port = routes_over(&accounts.serve().await).await;

  assert_eq!(call(port, "GET", "/health", Some(RECEIVER_KEY), Some("7")).await, 200);

  let sent = call(port, "POST", "/sends", Some(RECEIVER_KEY), Some("7")).await;

  assert!(![401, 403, 404].contains(&sent), "{sent}");

  let accounts = Arc::new(Accounts::declared_as(|relation| relation != "act_for"));
  let port = routes_over(&accounts.serve().await).await;

  assert_eq!(call(port, "GET", "/health", Some(RECEIVER_KEY), None).await, 200);
  assert_eq!(call(port, "GET", "/health", Some(RECEIVER_KEY), Some("7")).await, 403);
  assert_eq!(call(port, "POST", "/sends", Some(RECEIVER_KEY), Some("7")).await, 403);
}

#[tokio::test]
async fn an_account_service_that_does_not_answer_admits_no_key() {
  let port = routes_over(&format!("http://127.0.0.1:{}", closed_port())).await;

  assert_eq!(call(port, "GET", "/health", Some(EDITOR_KEY), None).await, 403);
  assert_eq!(call(port, "GET", "/health", Some(ROUTE_TOKEN), None).await, 200);
}

#[tokio::test]
async fn the_declaration_goes_under_the_key_until_the_account_service_takes_it() {
  let accounts = Arc::new(Accounts::default());
  *accounts.answers.lock().unwrap() = vec![503, 200];
  let account = Account::new(&accounts.serve().await, ACCOUNT_TOKEN, OWN_KEY).unwrap();
  let lines = read_designed(RELATIONS).unwrap();

  account
    .declare_when_answered(&lines, Duration::ZERO)
    .await
    .expect("the second ask is taken");

  let declared = accounts.declared.lock().unwrap().clone();

  assert_eq!(declared.len(), 2);
  assert!(declared.iter().all(|(key, _)| key == OWN_KEY));
  assert_eq!(declared[1].1["relations"].as_array().unwrap().len(), lines.len());
}

#[tokio::test]
async fn a_refused_declaration_is_asked_once_and_not_again() {
  let accounts = Arc::new(Accounts::default());
  *accounts.answers.lock().unwrap() = vec![400];
  let account = Account::new(&accounts.serve().await, ACCOUNT_TOKEN, OWN_KEY).unwrap();

  let refused = account.declare_when_answered(&read_designed(RELATIONS).unwrap(), Duration::ZERO).await;

  assert!(matches!(refused, Err(Refused::Answered { status: 400, .. })));
  assert_eq!(accounts.declared.lock().unwrap().len(), 1);
}

#[test]
fn the_key_is_read_from_its_file_and_an_empty_one_is_refused() {
  let folder = std::env::temp_dir().join(format!("discord-identity-{}", std::process::id()));
  std::fs::create_dir_all(&folder).unwrap();
  let file = folder.join("discord.token");

  std::fs::write(&file, "  example-own-key\n").unwrap();
  assert_eq!(identity_key(&file).unwrap(), OWN_KEY);
  std::fs::write(&file, "\n").unwrap();
  assert!(identity_key(&file).is_err());
  assert!(identity_key(&folder.join("missing")).is_err());

  let settings = AccountSettings {
    url: "http://127.0.0.1:1".to_owned(),
    token_file: folder.join("missing-token"),
    identity_file: file,
  };

  assert!(Account::from_settings(&settings, OWN_KEY.to_owned()).is_err());
  let _ = std::fs::remove_dir_all(&folder);
}
