//! The pace one account's writes keep (docs/people.md, 「The pace of an account」): the gap after a write ends,
//! and the rolling minute's number of them. The clock the pace waits on is the runtime's own, held still, so
//! these tests stand the waits without spending them.

use std::time::Duration;
use tokio::time::Instant;

use bmo_discord::pace::Pace;
use bmo_discord::policy::POLICY;

fn gap() -> Duration {
  Duration::from_millis(POLICY.people.write_gap_ms)
}

/// Writes the pace lets go, one after the other, each ended the moment it began, and answers the pace after the
/// last of them.
async fn written(pace: &mut Pace, writes: usize) -> Instant {
  for _ in 0..writes {
    pace.wait_turn().await;
    pace.write_ended(Instant::now());
  }

  Instant::now()
}

#[tokio::test(start_paused = true)]
async fn the_first_write_of_an_account_waits_on_nothing() {
  let mut pace = Pace::default();

  assert_eq!(pace.waits(Instant::now()), Duration::ZERO);
  let opened = Instant::now();
  pace.wait_turn().await;
  assert_eq!(Instant::now(), opened, "nothing held the first write back");
}

#[tokio::test(start_paused = true)]
async fn a_write_waits_the_gap_after_the_last_one_ended() {
  let mut pace = Pace::default();
  let ended = written(&mut pace, 1).await;
  let half = gap() / 2;

  assert_eq!(pace.waits(ended + half), gap() - half, "half the gap has passed, half of it stands");
  assert_eq!(pace.waits(ended + gap()), Duration::ZERO, "the whole gap has passed");

  written(&mut pace, 1).await;
  assert_eq!(
    Instant::now(),
    ended + gap(),
    "the write went the moment its gap was whole, and no sooner"
  );
}

#[tokio::test(start_paused = true)]
async fn a_minute_full_of_writes_holds_the_next_until_the_oldest_leaves_it() {
  let mut pace = Pace::default();
  let minute = POLICY.people.writes_per_minute;
  let last = written(&mut pace, minute).await;

  let held = pace.waits(last);
  assert!(held > gap(), "a full minute holds its next write past its own gap, not {held:?}");
  assert!(
    held <= Duration::from_secs(60),
    "the hold is the minute's remainder, never a whole new minute"
  );

  written(&mut pace, 1).await;
  assert!(Instant::now() >= last + held, "the write waited out the hold it was promised");
}

#[tokio::test(start_paused = true)]
async fn a_write_of_a_minute_that_has_passed_is_no_write_at_all() {
  let mut pace = Pace::default();
  let last = written(&mut pace, POLICY.people.writes_per_minute).await;

  assert_eq!(
    pace.waits(last + Duration::from_secs(61)),
    Duration::ZERO,
    "the minute has left nothing standing, and only the gap does"
  );
}
