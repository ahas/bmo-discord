//! The Discord chat provider's service (docs/boundary-api.md): the declaration, the `discord-markdown`
//! dialect, the protocol's routes and the receiver link, with the gateway behind them.

pub mod account;
pub mod attach;
pub mod config;
pub mod dialect;
pub mod env_file;
pub mod hearing;
pub mod node_caller;
pub mod pace;
pub mod people;
pub mod person_call;
pub mod person_reading;
pub mod person_resident;
pub mod person_road;
pub mod person_run;
pub mod policy;
pub mod private_file;
pub mod provider;
pub mod receiver_link;
pub mod routes;
pub mod seam;
pub mod settle_settings;

/// The version the provider's health and its command name: the set's version the build was made at, which
/// the testbed hands the build as `BMO_VERSION`, else the manifest's placeholder (bmo-chat's
/// `docs/conventions.md`, 「Versions」).
pub const VERSION: &str = match option_env!("BMO_VERSION") {
  Some(version) => version,
  None => env!("CARGO_PKG_VERSION"),
};
