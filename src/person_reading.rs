//! Reading people's own accounts (docs/people.md, 「Reading」): the service asks the receiving side which
//! accounts to read, keeps one pump going for each account on a node, and hands every line the account's
//! resident read on through the gateway, which numbers it and hands it over naming the account. A line is let go
//! on the node only once the gateway took it, with the next pump.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bmo_chat::{AccountsQuery, ChatAccountWay, ChatMessengerAccount, ChatReceiver};
use tokio::task::{AbortHandle, JoinHandle, JoinSet};

use crate::people::PersonHeard;
use crate::person_call::{Done, PersonAnswer};
use crate::person_road::PersonRoad;
use crate::policy::POLICY;
use crate::seam::Gateway;

/// The receiving side's name for this provider's accounts.
const VIA: &str = "discord";
/// The accounts one page of the receiving side's listing asks for.
const PAGE: u32 = 100;

/// The reading of every account the receiving side asks to be read, until it is aborted.
pub fn spawn(road: Arc<PersonRoad>, gateway: Gateway, receiver: Arc<dyn ChatReceiver>) -> JoinHandle<()> {
  tokio::spawn(async move { read(road, gateway, receiver).await })
}

/// One pump going for an account, and the node it reads on.
struct Pumping {
  node: String,
  task: AbortHandle,
}

async fn read(road: Arc<PersonRoad>, gateway: Gateway, receiver: Arc<dyn ChatReceiver>) {
  // The pumps stand in a set of their own, so the reading aborted takes every pump down with it.
  let mut pumps: JoinSet<()> = JoinSet::new();
  let mut pumping: HashMap<i64, Pumping> = HashMap::new();
  let mut said: Option<String> = None;

  loop {
    match accounts(receiver.as_ref()).await {
      Ok(wanted) => {
        said = None;
        let gone: Vec<i64> = pumping
          .iter()
          .filter(|(account, held)| wanted.get(account) != Some(&held.node) || held.task.is_finished())
          .map(|(account, _)| *account)
          .collect();

        for account in gone {
          if let Some(held) = pumping.remove(&account) {
            held.task.abort();

            if wanted.get(&account) != Some(&held.node) {
              let road = road.clone();
              tokio::spawn(async move { road.stop(account, &held.node).await });
            }
          }
        }

        for (account, node) in wanted {
          pumping.entry(account).or_insert_with(|| Pumping {
            task: pumps.spawn(pump(road.clone(), gateway.clone(), account, node.clone())),
            node,
          });
        }
      }
      Err(why) => {
        let why = format!("the accounts to read could not be asked: {why}");

        if said.as_deref() != Some(why.as_str()) {
          eprintln!("discord: {why}");
          said = Some(why);
        }
      }
    }

    while pumps.try_join_next().is_some() {}
    tokio::time::sleep(Duration::from_secs(POLICY.people.accounts_every_seconds)).await;
  }
}

/// Every account on a node the receiving side asks this provider to read, with its node, page after page.
async fn accounts(receiver: &dyn ChatReceiver) -> Result<HashMap<i64, String>, bmo_chat::ChatFailure> {
  let mut wanted = HashMap::new();
  let mut after = None;

  loop {
    let page = receiver
      .accounts(AccountsQuery {
        via: VIA.to_owned(),
        after,
        limit: Some(PAGE),
      })
      .await?;

    after = page.items.last().map(|account| account.account_id);

    for account in page.items {
      if let (ChatAccountWay::Node, Some(node)) = (account.mode, account.node)
        && !node.trim().is_empty()
      {
        wanted.insert(account.account_id, node);
      }
    }

    if !page.more || after.is_none() {
      return Ok(wanted);
    }
  }
}

/// One account's pump: each pump waits on the node for lines a while, and each line it brings is handed to the
/// gateway. A pump that failed is tried again after a pause that doubles up to its last, each new reason said
/// once.
async fn pump(road: Arc<PersonRoad>, gateway: Gateway, account: i64, node: String) {
  let messenger = ChatMessengerAccount {
    mode: ChatAccountWay::Node,
    handle: None,
    node: Some(node),
  };
  let first = Duration::from_secs(POLICY.people.pump_retry_first_seconds);
  let last = Duration::from_secs(POLICY.people.pump_retry_last_seconds);
  let mut pause = first;
  let mut taken: Vec<String> = Vec::new();
  let mut said: Option<String> = None;
  let mut say = |why: Option<String>| {
    if why != said {
      if let Some(why) = &why {
        eprintln!("discord: reading account {account}: {why}");
      }
      said = why;
    }
  };

  loop {
    match road.pump(account, &messenger, taken.clone()).await {
      PersonAnswer::Done {
        done: Done::Heard {
          lines,
          reason,
          connected,
          ..
        },
      } => {
        taken.clear();
        pause = first;
        say(if connected { None } else { reason });

        for line in lines {
          let name = line.name.clone();

          match gateway.person_heard(&PersonHeard { account, line }).await {
            Ok(_) => taken.push(name),
            // The lines left stay on the node and come again with the next pump.
            Err(why) => {
              say(Some(format!("the gateway did not take a line: {why}")));
              tokio::time::sleep(pause).await;
              break;
            }
          }
        }
      }
      PersonAnswer::Done { .. } => {
        tokio::time::sleep(pause).await;
      }
      PersonAnswer::Refused { reason } | PersonAnswer::Failed { reason } => {
        say(Some(reason));
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(last);
      }
    }
  }
}
