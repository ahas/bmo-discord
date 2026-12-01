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
  /// What a writer in such a room is told its marks become.
  pub writing: String,
}

/// The person road: whose account is reached through a node, what a run is made of, what it keeps on the node,
/// the pace one account's writes keep, and what a call that cannot go answers (docs/people.md).
#[derive(Deserialize)]
pub struct PeoplePolicy {
  /// The secret in the person's own secret space their token stands in, and the field of it the road reads.
  pub secret: String,
  pub token_field: String,
  /// The mark a room's native id carries where it is one person's own one-to-one.
  pub mark: String,
  /// The folder the program and the accounts' folders stand in on a node.
  pub folder: String,
  pub program_linux: String,
  pub program_windows: String,
  /// The file in an account's folder each run writes its answer to, read back where the node cut the output.
  pub answer_file: String,
  /// The REST address a person's calls go to where the deployment names none.
  pub api_url: String,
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
  /// A send kind the person's account does not carry.
  pub person_verb: String,
  /// A send into one person's own room under another account, or under none.
  pub person_room: String,
  /// A sign-in that cannot be read, and one that names no token.
  pub sign_in_unreadable: String,
  pub sign_in_missing: String,
  /// The node service, or the program on it, did not answer.
  pub node_failed: String,
  pub no_answer: String,
  /// Discord's own refusals and failures, told with its words.
  pub token_refused: String,
  pub discord_refused: String,
  pub discord_failed: String,
  pub rate_limited: String,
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
  pub numbering: NumberingPolicy,
  pub dialect: DialectPolicy,
  pub people: PeoplePolicy,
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

/// The words of the pack for a language the repository ships, `ko`'s for any other.
pub fn words_in(language: &str) -> Words {
  let (_, pack) = PACKS.iter().find(|(shipped, _)| *shipped == language).unwrap_or(&PACKS[0]);

  toml::from_str(pack).expect("every pack under lang/ reads as the provider's words")
}

/// The words of the pack the deployment's language names (docs/boundary-api.md, 「Configuration」).
pub static WORDS: LazyLock<Words> = LazyLock::new(|| words_in(crate::config::language()));
