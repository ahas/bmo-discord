//! What the binary refuses at its start (docs/boundary-api.md, 「Configuration」): a port that is no number, and a
//! `~/` data root where no HOME is set, each naming what is wrong, with nothing served or written.

use std::process::{Command, Output};

fn binary() -> Command {
  let mut command = Command::new(env!("CARGO_BIN_EXE_bmo-discord"));

  command.env_clear();
  command
}

/// `serve` with every required setting given and the extra ones as named.
fn serve(extra: &[(&str, &str)]) -> Output {
  binary()
    .arg("serve")
    .env("BMO_DISCORD_ROUTE_TOKEN", "example-route-token")
    .env("BMO_DISCORD_RECEIVER_URL", "http://127.0.0.1:1")
    .env("BMO_DISCORD_RECEIVER_TOKEN", "example-receiver-token")
    .envs(extra.iter().copied())
    .output()
    .expect("the binary runs")
}

fn said(output: &Output) -> String {
  String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_service_port_that_is_no_number_stops_the_start_naming_the_variable() {
  let output = serve(&[("BMO_DISCORD_PORT", "tester")]);

  assert!(!output.status.success());
  assert!(said(&output).contains("BMO_DISCORD_PORT must be a port number"), "{}", said(&output));
}

#[test]
fn a_gateway_port_that_is_no_number_stops_the_start_naming_the_variable() {
  let output = serve(&[("BMO_DISCORD_GATEWAY_PORT", "70000")]);

  assert!(!output.status.success());
  assert!(
    said(&output).contains("BMO_DISCORD_GATEWAY_PORT must be a port number"),
    "{}",
    said(&output)
  );
}

#[test]
fn both_unreadable_ports_are_named_at_once() {
  let output = serve(&[("BMO_DISCORD_PORT", "x"), ("BMO_DISCORD_GATEWAY_PORT", "y")]);
  let said = said(&output);

  assert!(said.contains("BMO_DISCORD_PORT must be"), "{said}");
  assert!(said.contains("BMO_DISCORD_GATEWAY_PORT must be"), "{said}");
}

#[test]
fn a_home_data_root_with_no_home_is_refused_by_both_steps() {
  for step in ["node-caller", "settle-settings"] {
    let output = binary().args([step, "--data-root", "~/tester"]).output().expect("the binary runs");

    assert!(!output.status.success(), "{step}");
    assert!(
      said(&output).contains("~/tester starts with ~/ and HOME is not set"),
      "{step}: {}",
      said(&output)
    );
  }
}
