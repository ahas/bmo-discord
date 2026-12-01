//! The person road's pace for one account (docs/people.md, 「The pace of an account」): no write begins sooner
//! than the gap after the account's last ended, and no more than the minute's number of them run in a rolling
//! minute. The waits are what the tests hold; the running wait is the same answer, asked of the moment.

use std::collections::VecDeque;
use std::time::Duration;

// The clock is the runtime's own, so a test holds it still and the waits pass without being spent.
use tokio::time::Instant;

use crate::policy::POLICY;

/// A rolling minute of writes, the span a platform counts an account's rate over.
const MINUTE: Duration = Duration::from_secs(60);

/// How long ago the moment is, never before it.
fn age(now: Instant, then: Instant) -> Duration {
  now.saturating_duration_since(then)
}

/// One account's pace: when its last write ended, and when each write of the rolling minute began.
#[derive(Default)]
pub struct Pace {
  ended: Option<Instant>,
  begun: VecDeque<Instant>,
}

impl Pace {
  /// How long a write waits before it may begin, asked at the moment given: nothing where the gap has passed
  /// and the minute has room.
  pub fn waits(&self, now: Instant) -> Duration {
    let gap = Duration::from_millis(POLICY.people.write_gap_ms);
    let until_gap = self.ended.map_or(Duration::ZERO, |ended| gap.saturating_sub(age(now, ended)));

    let held: Vec<Instant> = self.begun.iter().copied().filter(|began| age(now, *began) < MINUTE).collect();
    let until_minute = if held.len() < POLICY.people.writes_per_minute {
      Duration::ZERO
    } else {
      let oldest = *held.first().expect("a full minute holds its oldest write");
      MINUTE.saturating_sub(age(now, oldest))
    };

    until_gap.max(until_minute)
  }

  /// Waits this write's turn, which is the same answer asked again after each wait ends, and takes the write's
  /// place in the minute. A call that only reads never comes here.
  pub async fn wait_turn(&mut self) {
    loop {
      let waits = self.waits(Instant::now());

      if waits.is_zero() {
        break;
      }

      tokio::time::sleep(waits).await;
    }

    let now = Instant::now();
    self.begun.retain(|began| age(now, *began) < MINUTE);
    self.begun.push_back(now);
  }

  /// The account's last write ended at the moment given, which starts the gap the next one waits on.
  pub fn write_ended(&mut self, now: Instant) {
    self.ended = Some(now);
  }
}
