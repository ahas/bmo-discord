//! The receiving side as this unit calls it (docs/boundary-api.md, 「Calls made on the receiving side」): bmo-chat's
//! link under this unit's key, and where the receiving side refuses the key 401 or 403, the same call once more over
//! a second link under the old receiver token. The receiving side may still be on a release that knows only that
//! token; the second answer stands.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use bmo_chat::{
  AccountQuery, AccountsQuery, AvatarChange, ChatFailure, ChatReceiver, ChatReceiverLink, Deletion,
  GatheredPatch, HandedMessage, HeldMessage, LinkFailure, OwnNode, Page, PresenceChange, ReactionChange,
  ReadChange, ReceiverAccount, ReceiverRoom, RoomMove, RoomQuery, RoomsQuery, TypingMark,
};
use futures_util::future::BoxFuture;

/// The receiver as one link under the key and, where one is held, a second under the old token.
pub struct ReceiverLinks {
  first: ChatReceiverLink,
  old: Option<ChatReceiverLink>,
  said: AtomicBool,
}

impl ReceiverLinks {
  /// `first`, the link every call is made over, and `old`, the link a call the receiving side refused 401 or 403
  /// is made over once more; none where no old token is held.
  pub fn new(first: ChatReceiverLink, old: Option<ChatReceiverLink>) -> Self {
    Self {
      first,
      old,
      said: AtomicBool::new(false),
    }
  }

  /// One call made over the first link and, where the receiving side refuses its credential and a second link
  /// is held, once more over the second, whose answer stands. The retry is said once, with neither token in it.
  async fn asked<T>(
    &self,
    call: impl for<'a> Fn(&'a ChatReceiverLink) -> BoxFuture<'a, Result<T, ChatFailure>>,
  ) -> Result<T, ChatFailure> {
    let first = call(&self.first).await;

    match (&self.old, &first) {
      (Some(old), Err(failure)) if refuses_credential(failure) => {
        if !self.said.swap(true, Ordering::Relaxed) {
          eprintln!("discord: the receiver refused the unit's key and was asked again under the old token");
        }

        call(old).await
      }
      _ => first,
    }
  }
}

/// Whether the receiving side answered a call 401 or 403.
fn refuses_credential(failure: &ChatFailure) -> bool {
  matches!(
    failure.downcast_ref::<LinkFailure>(),
    Some(LinkFailure::Answered {
      status: 401 | 403,
      ..
    })
  )
}

#[async_trait]
impl ChatReceiver for ReceiverLinks {
  async fn hand_over(
    &self,
    room_id: i64,
    message_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure> {
    self.asked(|link| link.hand_over(room_id, message_id, message.clone())).await
  }

  async fn hand_over_through(
    &self,
    room_id: i64,
    message_id: i64,
    account_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure> {
    self
      .asked(|link| link.hand_over_through(room_id, message_id, account_id, message.clone()))
      .await
  }

  async fn gathered(
    &self,
    room_id: i64,
    message_id: i64,
    patch: GatheredPatch,
  ) -> Result<HandedMessage, ChatFailure> {
    self.asked(|link| link.gathered(room_id, message_id, patch.clone())).await
  }

  async fn avatars_changed(&self, change: AvatarChange) -> Result<(), ChatFailure> {
    self.asked(|link| link.avatars_changed(change.clone())).await
  }

  async fn reactions_changed(&self, change: ReactionChange) -> Result<(), ChatFailure> {
    self.asked(|link| link.reactions_changed(change.clone())).await
  }

  async fn deleted(&self, deletion: Deletion) -> Result<(), ChatFailure> {
    self.asked(|link| link.deleted(deletion.clone())).await
  }

  async fn room_moved(&self, moved: RoomMove) -> Result<(), ChatFailure> {
    self.asked(|link| link.room_moved(moved.clone())).await
  }

  async fn typing_marked(&self, mark: TypingMark) -> Result<(), ChatFailure> {
    self.asked(|link| link.typing_marked(mark.clone())).await
  }

  async fn presence_changed(&self, change: PresenceChange) -> Result<(), ChatFailure> {
    self.asked(|link| link.presence_changed(change.clone())).await
  }

  async fn reads_changed(&self, change: ReadChange) -> Result<(), ChatFailure> {
    self.asked(|link| link.reads_changed(change.clone())).await
  }

  async fn room(&self, room_id: i64, query: RoomQuery) -> Result<Option<ReceiverRoom>, ChatFailure> {
    self.asked(|link| link.room(room_id, query.clone())).await
  }

  async fn rooms(&self, query: RoomsQuery) -> Result<Page<ReceiverRoom>, ChatFailure> {
    self.asked(|link| link.rooms(query.clone())).await
  }

  async fn accounts(&self, query: AccountsQuery) -> Result<Page<ReceiverAccount>, ChatFailure> {
    self.asked(|link| link.accounts(query.clone())).await
  }

  async fn account(
    &self,
    account_id: i64,
    query: AccountQuery,
  ) -> Result<Option<ReceiverAccount>, ChatFailure> {
    self.asked(|link| link.account(account_id, query.clone())).await
  }

  async fn own_node(&self, account_id: i64, query: AccountQuery) -> Result<Option<OwnNode>, ChatFailure> {
    self.asked(|link| link.own_node(account_id, query.clone())).await
  }
}
