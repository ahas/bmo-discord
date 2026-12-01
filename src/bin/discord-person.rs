//! The program a person's node runs for one call on their own Discord account (docs/people.md, 「The program on
//! the node」). Its body is the service crate's, so the REST calls it makes are read in one place with the rest
//! of what this repository asks of Discord; nothing of the service itself stands in this binary.

#[tokio::main(flavor = "current_thread")]
async fn main() {
  bmo_discord::person_run::main_entry().await;
}
