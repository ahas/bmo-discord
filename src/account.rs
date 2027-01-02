//! The account service as this unit asks it (docs/boundary-api.md, 「Callers」): the relations the unit's design
//! holds, declared to it under the unit's own key, and which unit a key on a call to the provider's routes
//! belongs to and whether it may make the call.

use crate::attach;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::Method;
use bmo_chain::{Chain, Designed, Refused, Unchecked, Verdict};
use bmo_chat::{Call, Callers, Judgement};

use crate::config::AccountSettings;

/// The object every provider route is one of: a read asks `viewer` on it, any other call `editor`.
pub const PROVIDER_OBJECT: &str = "discord/chat:provider";

/// The unit's own relations, built into the binary.
pub const RELATIONS: &str = include_str!("../relations.toml");

/// How long one ask of the account service waits for an answer.
const ASK_WAIT: Duration = Duration::from_secs(10);

const NAMESPACE: &str = "discord";

/// The account service: its address and bearer, the key this unit calls under, and the chain asked with them.
pub struct Account {
  address: String,
  token: String,
  key: String,
  chain: Chain,
}

impl Account {
  /// The account service the settings name, asked under `key`; its token is read from the file they name.
  pub fn from_settings(settings: &AccountSettings, key: String) -> Result<Self, String> {
    let token = std::fs::read_to_string(&settings.token_file).map_err(|why| {
      format!("the account service's token {} could not be read: {why}", settings.token_file.display())
    })?;

    Ok(Self::new(&settings.url, token.trim(), &key))
  }

  pub fn new(address: &str, token: &str, key: &str) -> Self {
    let address = address.trim_end_matches('/').to_owned();
    let chain = Chain::new(&address, token, NAMESPACE, ASK_WAIT)
      .keyed(key.to_owned())
      .with_road(|builder, address| bmo_app_transport::apply(builder.no_proxy(), address));

    Self {
      address,
      token: token.to_owned(),
      key: key.to_owned(),
      chain,
    }
  }

  /// The same account service, a caller check asked again every `pause` for at most `limit` while it does not
  /// answer.
  #[must_use]
  pub fn asking_again(mut self, pause: Duration, limit: Duration) -> Self {
    self.chain = self.chain.asking_again(pause, limit);
    self
  }

  /// The provider's attachment stated at the address it serves on `port`, as soon as the account service answers:
  /// one not reached, or failing, is asked again after `pause`, and a refusal is the error.
  pub async fn attach_when_answered(&self, port: u16, pause: Duration) -> Result<(), String> {
    bmo_app_attach::Account::new(&self.address, &self.token, &self.key)
      .announce_when_answered(&format!("http://127.0.0.1:{port}"), &attach::offer()?, pause)
      .await
      .map_err(|why| why.to_string())
  }

  /// Whether the unit the `key` belongs to holds `relation` on `object`. No person is named with it: a check
  /// naming one asks what that person holds on the object, and no person holds one of this unit's.
  /// A service that is not reached or fails is asked again before the check is given up as unanswered.
  pub async fn check_caller(&self, key: &str, relation: &str, object: &str) -> Result<Verdict, Unchecked> {
    self.chain.check_caller_when_answered(key, relation, object, None).await
  }

  /// The unit's relations declared under its key, asked again after `pause` while the service does not take them
  /// for a reason that may pass.
  pub async fn declare_when_answered(
    &self,
    relations: &[Designed],
    pause: Duration,
  ) -> Result<(), Refused> {
    self.chain.declare_when_answered(&self.key, relations, pause).await
  }
}

/// The units that call the provider's routes under a key of their own, as the account service answers for them.
pub struct ProviderCallers {
  account: Arc<Account>,
}

impl ProviderCallers {
  pub fn new(account: Arc<Account>) -> Self {
    Self { account }
  }

  async fn holds(&self, key: &str, relation: &str, object: &str) -> Judgement {
    match self.account.check_caller(key, relation, object).await {
      Ok(verdict) if verdict.holds => Judgement::Admitted,
      Ok(_) => Judgement::Refused,
      Err(why) => {
        eprintln!("discord: a caller's key is not admitted: {why}");

        match why {
          Unchecked::Unanswered(_) => Judgement::Unanswered,
          Unchecked::Refused(_) => Judgement::Refused,
        }
      }
    }
  }
}

#[async_trait]
impl Callers for ProviderCallers {
  async fn admits(&self, key: &str, call: &Call<'_>) -> bool {
    self.judged(key, call).await == Judgement::Admitted
  }

  /// A read asks `viewer` on the provider and any other call `editor`; a call naming the person it acts for asks
  /// besides that the unit holds `act_for` on that person, and one naming a person that is no number is refused. A
  /// key the account service does not know is refused, and one it does not answer for is not judged.
  async fn judged(&self, key: &str, call: &Call<'_>) -> Judgement {
    let relation = if call.method == Method::GET || call.method == Method::HEAD {
      "viewer"
    } else {
      "editor"
    };
    let person = match call.acting {
      Some(acting) => match acting.trim().parse::<i64>() {
        Ok(number) => Some(format!("discord/user:{number}")),
        Err(_) => return Judgement::Refused,
      },
      None => None,
    };
    let provider = self.holds(key, relation, PROVIDER_OBJECT).await;

    match person {
      Some(person) if provider == Judgement::Admitted => self.holds(key, "act_for", &person).await,
      _ => provider,
    }
  }
}
