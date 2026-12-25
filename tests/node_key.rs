//! The machines filling `agency/machines` called under the unit's key alone, on every route the person road takes
//! (docs/boundary-api.md, 「Callers」), and left alone while nothing fills the slot.

use std::collections::BTreeMap;

use bmo_discord::person_road::{Machines, NodeRuns};
use serde_json::json;

use crate::stand_in::{Folder, account_service, keyed};

const KEY: &str = "example-unit-key";

#[tokio::test]
async fn every_route_of_the_road_asks_once_under_the_key_and_a_refusal_stands() {
  for refusal in [401, 403] {
    let folder = Folder::new("node-key", &format!("refused-{refusal}"));
    let (base, bearers) = keyed("another-key", refusal, |_| json!({})).await;
    let machines = Machines::new(Some(account_service(&folder.0, Some(base))));

    assert!(machines.shell("node-a").await.is_err());
    assert!(machines.run("node-a", 7, "linux", "true", BTreeMap::new()).await.is_err());
    assert!(machines.upload("node-a", 7, "/x", b"bytes".to_vec()).await.is_err());
    assert!(machines.download("node-a", 7, "/x").await.is_err());
    assert_eq!(*bearers.lock().unwrap(), [KEY; 4]);
  }
}

#[tokio::test]
async fn an_empty_slot_of_machines_is_vacant_and_nothing_is_sent() {
  let folder = Folder::new("node-key", "empty");

  for machines in [Machines::new(Some(account_service(&folder.0, None))), Machines::new(None)] {
    assert!(machines.vacant().await);
    assert!(machines.shell("node-a").await.is_err());
  }
}
