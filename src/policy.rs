//! The provider's fixed values in `policy/discord.toml` and the words a person reads in the language packs under
//! `lang/` (docs/discord.md), built into the binary and read once.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use bmo_chat::ChatCapability;
use serde::Deserialize;

/// One end of a range this provider assigns numbers in, both ends included.
#[derive(Deserialize)]
pub struct NumberRange {
  pub first: i64,
  pub last: i64,
}

/// The ranges of the spaces this provider assigns numbers in.
#[derive(Deserialize)]
pub struct NumberingPolicy {
  pub rooms: NumberRange,
  pub people: NumberRange,
}

/// The `discord-markdown` dialect's values.
#[derive(Deserialize)]
pub struct DialectPolicy {
  pub name: String,
  /// The longest one message and one caption hold, in characters.
  pub text_limit: u64,
  /// The most embeds one message carries.
  pub album_photos: u64,
  /// The largest file a guild with no boost takes, in bytes.
  pub file_bytes: u64,
  /// The refusal of a file past that size, naming its kind, its name and its size.
  pub too_large: String,
  /// The refusal of an album with more pictures than one message takes, naming how many it has.
  pub too_many: String,
  /// What a writer in such a room is told its marks become.
  pub writing: String,
}

/// The person road: whose account is reached through a node, what a run is made of, what it keeps on the node,
/// the pace one account's writes keep, and what a call that cannot go answers (docs/people.md).
#[derive(Deserialize)]
pub struct PeoplePolicy {
  /// The secret in the person's own secret space their sign-in stands in, and its fields: the login account, its
  /// password, the code Discord asks for, and a token a person sets in their place.
  pub secret: String,
  pub login_field: String,
  pub password_field: String,
  pub code_field: String,
  pub token_field: String,
  /// The mark a room's native id carries where it is one person's own one-to-one.
  pub mark: String,
  /// The folder the program and the accounts' folders stand in on a node.
  pub folder: String,
  pub program_linux: String,
  pub program_windows: String,
  /// The file in an account's folder each run writes its answer to, read back where the node cut the output.
  pub answer_file: String,
  /// The folder in an account's folder the files a write attaches are laid in before its run.
  pub outbox_folder: String,
  /// The REST address a person's calls go to where the deployment names none.
  pub api_url: String,
  /// The socket address a person's account is read on where the deployment names none.
  pub socket_url: String,
  /// The files of an account's folder: the session a sign-in keeps, the sign-in held up until it changes, the
  /// resident's own state, the stamp of the last pump, the word to stand down, and the folder of lines read.
  pub session_file: String,
  pub held_file: String,
  pub resident_file: String,
  pub pumped_file: String,
  pub stop_file: String,
  pub heard_folder: String,
  pub rooms_file: String,
  pub rooms_unknown: String,
  pub subscribe_batch: usize,
  /// How the resident is started to outlive the run: the Linux command, the one tried where it fails, and the
  /// PowerShell line on Windows, each with `{program}`, `{folder}` and `{account}` to fill.
  pub resident_linux: Vec<String>,
  pub resident_linux_fallback: Vec<String>,
  pub resident_powershell: String,
  pub resident_end_linux: Vec<String>,
  pub resident_end_windows: Vec<String>,
  /// How long a pump waits for a line, how many it takes at most, and how old the resident's beat may be
  /// before a pump starts it again, in seconds.
  pub pump_wait_seconds: u64,
  pub pump_lines: usize,
  pub beat_stale_seconds: u64,
  /// How often the resident writes its beat, and how long with no pump before it stands down, in seconds.
  pub beat_every_seconds: u64,
  pub unpumped_seconds: u64,
  /// How often the service asks the receiving side which accounts to read, and the pause after a pump that
  /// failed, doubling from the first up to the last, in seconds.
  pub accounts_every_seconds: u64,
  pub pump_retry_first_seconds: u64,
  pub pump_retry_last_seconds: u64,
  /// The client name a person's calls are made as where the deployment names none.
  pub client: String,
  /// The least time, in milliseconds, between one account's write ending and its next beginning.
  pub write_gap_ms: u64,
  /// The most writes one account makes in a rolling minute.
  pub writes_per_minute: usize,
  /// A call that names no node, or a road that stands on no settings.
  pub person_node: String,
  /// A call that needs the road while no road stands.
  pub person_road: String,
  /// A send in a person's voice that names an account and no messenger account of it.
  pub messenger_unnamed: String,
  /// A send kind the person's account does not carry.
  pub person_verb: String,
  /// An album sent in the deployment's own account, which carries albums through a person's account alone.
  pub bot_album: String,
  /// A picture by an address the service could not fetch, naming it and why.
  pub picture_unfetched: String,
  /// The name a picture goes up under where its address names no file.
  pub picture_name: String,
  /// Discord refusing a message as too large, naming each file it carried with its kind and size.
  pub files_too_large: String,
  /// A send into one person's own room under another account, or under none.
  pub person_room: String,
  /// A sign-in that cannot be read, and one that names neither a login account and password nor a token.
  pub sign_in_unreadable: String,
  pub sign_in_missing: String,
  /// Discord's answers to a sign-in: a code sent by text message, a code from the authenticator app wanted, a
  /// code it refused, a login account or password it refused, a login from a new place waiting on the person's
  /// approval, a captcha asked, and a sign-in held up until it changes.
  pub code_sent: String,
  pub code_needed: String,
  pub code_wrong: String,
  pub login_wrong: String,
  pub new_place: String,
  pub captcha: String,
  pub held: String,
  /// The resident could not be started on the node, or the account has no session for it to read.
  pub resident_failed: String,
  pub no_session: String,
  /// The node service, or the program on it, did not answer.
  pub node_failed: String,
  pub no_answer: String,
  /// Discord's own refusals and failures, told with its words.
  pub token_refused: String,
  pub discord_refused: String,
  pub discord_failed: String,
  pub rate_limited: String,
  pub rate_limited_unnamed: String,
  /// How long a sign-in Discord rate-limited is held where its answer names no wait, in seconds.
  pub rate_limit_hold_seconds: u64,
}

/// What `policy/discord.toml` holds.
#[derive(Deserialize)]
pub struct Policy {
  /// What the provider sends, and the members of a room it lists, as its declaration's `can`.
  pub can: BTreeSet<ChatCapability>,
  /// Discord's terms on automating a user account: why the `own-account` mode is unsupported.
  pub user_accounts: String,
  /// A conversation started in the deployment's own account, which it never is.
  pub own_start: String,
  /// A send in the bot account's voice where no bot token is set.
  pub bot_unconfigured: String,
  pub numbering: NumberingPolicy,
  pub dialect: DialectPolicy,
  pub people: PeoplePolicy,
  pub node_caller: NodeCallerPolicy,
  pub settle: SettlePolicy,
}

/// Where a deployment finds the account service: its env file and the key of its address there, its token file and
/// this unit's own key for it, each under the data root.
#[derive(Debug, Deserialize)]
pub struct SettlePolicy {
  pub account_env: String,
  pub account_address_key: String,
  pub account_token_file: String,
  /// This unit's own key for the account service, under the data root.
  pub identity_file: String,
}

/// How a deployment readies the person road: paths under the data root, the caller's name and its
/// token's prefix.
#[derive(Deserialize)]
pub struct NodeCallerPolicy {
  pub name: String,
  pub token_file: String,
  pub token_prefix: String,
  pub callers_folder: String,
  pub node_config: String,
  pub env_file: String,
  pub node_unit: String,
  pub secrets_folder: String,
}

/// The words of a template with its `{marks}` filled; a mark it is not given stays as it is written.
pub fn fill(template: &str, marks: &[(&str, &str)]) -> String {
  marks
    .iter()
    .fold(template.to_owned(), |text, (name, value)| text.replace(&format!("{{{name}}}"), value))
}

/// Every language pack the repository ships, by its language, each as its file under `lang/` holds it.
pub const PACKS: [(&str, &str); 4] = [
  ("ko", include_str!("../lang/ko.toml")),
  ("en", include_str!("../lang/en.toml")),
  ("ja", include_str!("../lang/ja.toml")),
  ("zh-CN", include_str!("../lang/zh-CN.toml")),
];

/// What a language pack holds that the service draws: the platform's name as the declaration's label, and the
/// name a person Discord gives none for is answered under.
#[derive(Deserialize)]
pub struct Words {
  pub label: String,
  pub unknown_sender: String,
}

pub static POLICY: LazyLock<Policy> = LazyLock::new(|| {
  toml::from_str(include_str!("../policy/discord.toml"))
    .expect("policy/discord.toml reads as the provider's policy")
});

/// The words of the pack for a language the repository ships, as `pack_language` names one. A language no pack
/// is shipped for is a fault of the caller's, which panics.
pub fn words_in(language: &str) -> Words {
  let (_, pack) = PACKS
    .iter()
    .find(|(shipped, _)| *shipped == language)
    .unwrap_or_else(|| panic!("no language pack is shipped for {language:?}"));

  toml::from_str(pack).expect("every pack under lang/ reads as the provider's words")
}

/// The words of the pack the deployment's language names (docs/boundary-api.md, 「Configuration」).
pub static WORDS: LazyLock<Words> = LazyLock::new(|| words_in(crate::config::language()));
