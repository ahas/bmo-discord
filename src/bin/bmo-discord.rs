//! The service's binary (docs/boundary-api.md, 「Commands」): `node-caller` readies the person road and
//! `settle-settings` settles an earlier release's settings, each as a deployment's step, `serve` answers the provider's routes and the
//! gateway's hand-overs until the unit tells it to stop, and `health` ends 0 only where the served service
//! answers ready, which a deployment waits on. Both read the environment the deployment's env file supplies.

use std::process::ExitCode;
use std::sync::Arc;

use clap::{Parser, Subcommand};

use bmo_chat::{Callers, ChatHealth, ChatProvider, ChatReceiver, ChatReceiverLink};
use bmo_discord::account::{Account, ProviderCallers, RELATIONS, identity_key, read_designed};
use bmo_discord::config::Config;
use bmo_discord::provider::DiscordProvider;
use bmo_discord::receiver_link::ReceiverLinks;
use bmo_discord::routes::service;
use bmo_discord::seam::Gateway;

/// How long the declaration waits before asking an account service that did not answer again.
const DECLARE_PAUSE: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Parser)]
#[command(
  name = "bmo-discord",
  version = bmo_discord::VERSION,
  about = "The Discord chat provider: the declaration, the dialect and the protocol's routes, with the gateway behind them."
)]
struct Cli {
  #[command(subcommand)]
  command: Command,
}

#[derive(Subcommand)]
enum Command {
  /// The provider's routes and the gateway's hand-overs answered, until the unit tells it to stop.
  Serve,
  /// Whether the served service answers ready: exit code 0 where it does, 1 where it does not.
  Health,
  /// The person road readied under the data root, as a deployment's step: the caller token, the caller's
  /// declaration to the node service and the env file's lines, each where it is missing.
  NodeCaller {
    /// The data root, `~/` standing for the home.
    #[arg(long)]
    data_root: String,
  },
  /// An earlier release's settings settled under the data root, as a deployment's step before the flip: the
  /// person's account it held on this machine moved to where any person's stands, and its keys taken out.
  SettleSettings {
    /// The data root, `~/` standing for the home.
    #[arg(long)]
    data_root: String,
  },
}

// The stop the served routes answer to: the signal the unit sends, either of them once.
async fn stopped() {
  let interrupted = tokio::signal::ctrl_c();
  let terminated = async {
    #[cfg(unix)]
    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
      Ok(mut terminate) => {
        terminate.recv().await;
      }
      Err(_) => std::future::pending::<()>().await,
    }
    // A system with no terminate signal is stopped by the interrupt alone.
    #[cfg(not(unix))]
    std::future::pending::<()>().await;
  };

  tokio::select! {
    _ = interrupted => {}
    () = terminated => {}
  }
}

/// The service stood up from the environment: the provider watching the gateway, and the routes served on
/// the loopback, until a stop ends the process.
async fn serve() -> Result<(), String> {
  let config = Config::from_environment().map_err(|faults| {
    for fault in faults {
      eprintln!("discord: {fault}");
    }

    "the configuration is incomplete".to_owned()
  })?;

  // Where an account service is named, this unit calls under its own key: the receiver is called with it, the
  // units that call the provider are asked of the account service, and the unit's relations are declared to it.
  let account = match &config.account {
    Some(settings) => {
      let key = identity_key(&settings.identity_file)?;

      Some((Arc::new(Account::from_settings(settings, key.clone())?), key))
    }
    None => None,
  };
  let gateway = Gateway::new(config.gateway_port, config.route_token.as_str());
  let port = config.port;
  let token = config.route_token.clone();
  let link = |bearer: &str| {
    ChatReceiverLink::new(config.receiver_url.as_str(), bearer).with_road(bmo_app_transport::apply)
  };
  // Under the key the receiver is asked first, and under the old token only where it refuses the key.
  let (first, old) = match &account {
    Some((_, key)) => (link(key), Some(link(&config.receiver_token))),
    None => (link(&config.receiver_token), None),
  };
  let provider = Arc::new(DiscordProvider::new(config, gateway));
  // The link reads the provider's declaration at each typing mark and presence change, and drops one whose
  // capability the provider does not declare now.
  let receiver: Arc<dyn ChatReceiver> = Arc::new(ReceiverLinks::new(
    first.declared_by(&provider),
    old.map(|old| old.declared_by(&provider)),
  ));

  if let Some(reason) = provider.configured() {
    eprintln!("discord: {reason}");
  }

  provider.start(receiver.clone()).await.map_err(|why| why.to_string())?;

  let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
    .await
    .map_err(|why| why.to_string())?;
  let callers = account.as_ref().map(|(account, _)| {
    let callers: Arc<dyn Callers> = Arc::new(ProviderCallers::new(account.clone()));

    callers
  });
  let app = service(provider.clone(), receiver, &token, callers);

  if let Some((account, _)) = account {
    tokio::spawn(state_to_account_service(account, port));
  }

  println!("discord: serving on 127.0.0.1:{port}");

  // Both roads answer this router: the configured address, and the machine's socket beside its port.
  let served = bmo_app_transport::serving(listener, app)
    .with_graceful_shutdown(stopped())
    .await
    .map_err(|why| why.to_string());

  provider.stop().await;

  served
}

/// The unit's relations declared and its attachment stated to the account service, each asked again every few
/// seconds while it does not answer; a refusal, which asking again does not change, is said once. Nothing waits on
/// it.
async fn state_to_account_service(account: Arc<Account>, port: u16) {
  declare_relations(&account).await;

  if let Err(why) = account.attach_when_answered(port, DECLARE_PAUSE).await {
    eprintln!("discord: the attachment is not stated: {why}");
  }
}

/// The unit's relations declared to the account service.
async fn declare_relations(account: &Account) {
  let relations = match read_designed(RELATIONS) {
    Ok(relations) => relations,
    Err(why) => return eprintln!("discord: {why}"),
  };

  match account.declare_when_answered(&relations, DECLARE_PAUSE).await {
    Ok(()) => println!("discord: the relations are declared to the account service"),
    Err(why) => eprintln!("discord: the relations are not declared: {why}"),
  }
}

/// The served service asked whether it is ready, for a deployment to wait on.
async fn health() -> Result<(), String> {
  let config = Config::from_environment().map_err(|faults| faults.join("; "))?;

  let answer = reqwest::Client::builder()
    .no_proxy()
    .build()
    .map_err(|why| why.to_string())?
    .get(format!("http://127.0.0.1:{}/health", config.port))
    .bearer_auth(&config.route_token)
    .send()
    .await
    .map_err(|why| format!("the service does not answer: {why}"))?;
  let status = answer.status();
  let health: ChatHealth =
    answer.json().await.map_err(|why| format!("the service answered {status}: {why}"))?;

  if health.ready {
    // A ready answer can still say what is down, such as a provider with no Discord application.
    if let Some(reason) = health.reason {
      println!("bmo-discord: ready; {reason}");
    }

    Ok(())
  } else {
    Err(format!("the service is not ready: {}", health.reason.unwrap_or_default()))
  }
}

/// The person road readied; a declaration newly laid restarts the node service where it runs, so it takes the
/// caller up now rather than at its own next start.
async fn node_caller(data_root: &str) -> Result<(), String> {
  let readied = bmo_discord::node_caller::ready(&bmo_discord::node_caller::data_root(data_root)?)?;

  for line in &readied.said {
    println!("bmo-discord: {line}");
  }

  if readied.declared {
    let unit = &bmo_discord::policy::POLICY.node_caller.node_unit;
    let restarted = tokio::process::Command::new("systemctl")
      .args(["--user", "try-restart", unit.as_str()])
      .status()
      .await;

    match restarted {
      Ok(status) if status.success() => println!("bmo-discord: {unit} is restarted where it ran"),
      Ok(status) => {
        println!("bmo-discord: {unit} was not restarted ({status}); it takes the caller at its next start")
      }
      Err(why) => {
        println!("bmo-discord: {unit} was not restarted ({why}); it takes the caller at its next start")
      }
    }
  }

  Ok(())
}

/// The release this binary stands in: the folder above its `bin/`.
fn release_folder() -> Result<std::path::PathBuf, String> {
  let exe = std::env::current_exe().map_err(|why| format!("the binary's own path is not known: {why}"))?;

  exe
    .parent()
    .and_then(std::path::Path::parent)
    .map(std::path::Path::to_path_buf)
    .ok_or_else(|| format!("{} stands in no release folder", exe.display()))
}

/// The gateway's store asked, through the release's own gateway, to write a DM channel down as its person's
/// private room; its line once the store reads it back.
fn record_room(
  release: &std::path::Path,
  data: &std::path::Path,
  channel: &str,
  user: &str,
) -> Result<String, String> {
  let script = release.join("gateway").join("src").join("settle.ts");
  let answer = std::process::Command::new("bun")
    .arg(&script)
    .arg("--data")
    .arg(data)
    .args(["--channel", channel, "--person", user])
    .output()
    .map_err(|why| format!("bun could not run {}: {why}", script.display()))?;
  let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();

  if answer.status.success() {
    Ok(said(&answer.stdout))
  } else {
    Err(format!(
      "the store did not take the private room ({}): {}",
      answer.status,
      said(&answer.stderr)
    ))
  }
}

/// An earlier release's settings settled, each thing done said by its name and never its value.
async fn settle_settings(data_root: &str) -> Result<(), String> {
  use bmo_discord::settle_settings::{AccountMove, RoomMove, account_service, settle};

  let release = release_folder()?;
  let root = bmo_discord::node_caller::data_root(data_root)?;
  let record =
    |data: &std::path::Path, channel: &str, user: &str| record_room(&release, data, channel, user);
  let settled = settle(&root, || account_service(&root), &record).await?;

  if settled.dropped.is_empty() {
    println!(
      "bmo-discord: the env file holds no key an earlier release read for a person's account; nothing to settle"
    );
    return Ok(());
  }

  match &settled.account {
    AccountMove::NoneHeld => println!("bmo-discord: no token stood to move"),
    AccountMove::Moved {
      account,
      node,
      messenger_set,
      sign_in_set,
    } => {
      let messenger = if *messenger_set { "is set to read" } else { "stood already, reading" };
      let sign_in = if *sign_in_set { "is written from the token" } else { "stood already and stays" };

      println!(
        "bmo-discord: account {account}'s Discord messenger account {messenger} through node {node}"
      );
      println!("bmo-discord: account {account}'s own sign-in {sign_in}");
    }
  }

  match &settled.room {
    RoomMove::NoneNamed => println!("bmo-discord: no DM channel stood to record"),
    RoomMove::Written(line) => println!("bmo-discord: {line}"),
  }

  println!("bmo-discord: taken out of the env file: {}", settled.dropped.join(", "));

  if let Some(kept) = &settled.kept {
    println!("bmo-discord: the env file as it stood is kept as {}", kept.display());
  }

  Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
  let cli = Cli::parse();

  let ended = match cli.command {
    Command::Serve => serve().await,
    Command::Health => health().await,
    Command::NodeCaller { data_root } => node_caller(&data_root).await,
    Command::SettleSettings { data_root } => settle_settings(&data_root).await,
  };

  match ended {
    Ok(()) => ExitCode::SUCCESS,
    Err(why) => {
      eprintln!("bmo-discord: {why}");

      ExitCode::FAILURE
    }
  }
}
