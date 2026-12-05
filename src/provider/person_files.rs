//! The files a send carries through a person's own account (docs/people.md, 「Which calls take it」): a
//! picture fetched from its address, an album's pictures, a document's bytes, each held to the dialect's file
//! limit by the same judge the deployment's own account's document is held to, and named the way Discord shows
//! it.

use std::sync::LazyLock;
use std::time::Duration;

use bmo_chat::{
  AlbumItem, ChatFailure, ChatProvider, ChatRefusal, ChatSend, MissedPicture, MissedPictureReason,
};
use futures_util::StreamExt;

use super::DiscordProvider;
use crate::policy::{POLICY, fill};

/// The kind a refusal names a picture by, and any other file.
pub(super) const PICTURE: &str = "picture";
pub(super) const FILE: &str = "file";

/// The name a picture is shown under where its address names none.
const PICTURE_NAME: &str = "picture";

/// How long one picture's fetch may take.
const FETCH_TIMEOUT: Duration = Duration::from_secs(60);

static FETCHER: LazyLock<reqwest::Client> =
  LazyLock::new(|| reqwest::Client::builder().timeout(FETCH_TIMEOUT).build().unwrap_or_default());

/// One file a send attaches: the name Discord shows it under, its kind, and its bytes.
pub(super) struct Outgoing {
  pub name: String,
  pub kind: &'static str,
  pub bytes: Vec<u8>,
}

/// The files a send carries, the pictures of an album that did not come with why, or the refusal of the whole
/// send.
pub(super) enum Gathered {
  Files {
    files: Vec<Outgoing>,
    missed: Vec<MissedPicture>,
  },
  Refused(ChatRefusal),
}

impl DiscordProvider {
  /// The refusal of a file past the dialect's file limit, naming its kind, its name and its size.
  pub(super) fn too_large(&self, kind: &str, name: &str, size: &str) -> ChatRefusal {
    ChatRefusal::Platform {
      label: self.label().to_owned(),
      detail: fill(
        &POLICY.dialect.too_large,
        &[
          ("kind", kind),
          ("name", name),
          ("size", size),
          ("limit", &POLICY.dialect.file_bytes.to_string()),
        ],
      ),
    }
  }

  /// The files of a send a person's account carries: none for words, a picture fetched from its address, an
  /// album's pictures each fetched or read, and a document read once its size is within the limit.
  pub(super) async fn gathered(&self, send: &ChatSend) -> Result<Gathered, ChatFailure> {
    match send {
      ChatSend::Photo { image_url, .. } => Ok(match self.fetched(image_url).await {
        Ok(picture) => Gathered::Files {
          files: vec![picture],
          missed: Vec::new(),
        },
        Err(MissedPictureReason::Platform { detail }) => Gathered::Refused(ChatRefusal::Platform {
          label: self.label().to_owned(),
          detail,
        }),
        Err(reason) => Gathered::Refused(ChatRefusal::Platform {
          label: self.label().to_owned(),
          detail: fill(
            &POLICY.people.picture_unfetched,
            &[("address", image_url), ("why", &reason.to_string())],
          ),
        }),
      }),
      ChatSend::Album { items, .. } => self.album(items).await,
      ChatSend::Document { bytes, file_name } => {
        let size = bytes.size().await?;

        if size > POLICY.dialect.file_bytes {
          return Ok(Gathered::Refused(self.too_large(FILE, file_name, &size.to_string())));
        }

        Ok(Gathered::Files {
          files: vec![Outgoing {
            name: file_name.clone(),
            kind: FILE,
            bytes: bytes.read().await?,
          }],
          missed: Vec::new(),
        })
      }
      _ => Ok(Gathered::Files {
        files: Vec::new(),
        missed: Vec::new(),
      }),
    }
  }

  /// An album's pictures, each fetched from its address or read from the file the send carries. A picture that
  /// does not come is missed with why, and an album none of whose pictures came, or with more pictures than the
  /// dialect's `album_photos`, is refused whole.
  async fn album(&self, items: &[AlbumItem]) -> Result<Gathered, ChatFailure> {
    let limit = POLICY.dialect.album_photos;

    // One message takes so many attachments and no more, so a longer album is refused before anything is
    // fetched.
    if items.len() as u64 > limit {
      return Ok(Gathered::Refused(ChatRefusal::Platform {
        label: self.label().to_owned(),
        detail: fill(
          &POLICY.dialect.too_many,
          &[("count", &items.len().to_string()), ("limit", &limit.to_string())],
        ),
      }));
    }

    let mut files = Vec::new();
    let mut missed = Vec::new();

    for item in items {
      match item {
        AlbumItem::Address { address } => match self.fetched(address).await {
          Ok(picture) => files.push(picture),
          Err(reason) => missed.push(MissedPicture {
            address: address.clone(),
            reason,
          }),
        },
        AlbumItem::File(file) => {
          let size = file.bytes.size().await?;

          if size > POLICY.dialect.file_bytes {
            missed.push(MissedPicture {
              address: file.name.clone(),
              reason: self.missed_by_size(&file.name, &size.to_string()),
            });
            continue;
          }

          files.push(Outgoing {
            name: named(&file.name, Some(&file.mime)),
            kind: PICTURE,
            bytes: file.bytes.read().await?,
          });
        }
      }
    }

    if files.is_empty() {
      return Ok(Gathered::Refused(ChatRefusal::NoPictureSent {
        label: self.label().to_owned(),
        missed,
      }));
    }

    Ok(Gathered::Files { files, missed })
  }

  /// A picture past the file limit, as a missed picture's reason.
  fn missed_by_size(&self, name: &str, size: &str) -> MissedPictureReason {
    match self.too_large(PICTURE, name, size) {
      ChatRefusal::Platform { detail, .. } => MissedPictureReason::Platform { detail },
      _ => MissedPictureReason::Unfetched,
    }
  }

  /// A picture fetched from its web address, read no further than the file limit, and named by the last part
  /// of its path, given the extension its content type names where that part has none. A person's account
  /// attaches the picture itself, since an embed by address is the application's alone.
  async fn fetched(&self, address: &str) -> Result<Outgoing, MissedPictureReason> {
    let url = reqwest::Url::parse(address)
      .ok()
      .filter(|url| matches!(url.scheme(), "http" | "https"))
      .ok_or(MissedPictureReason::NotAnAddress)?;
    let answer = FETCHER
      .get(url.clone())
      .send()
      .await
      .ok()
      .filter(|answer| answer.status().is_success())
      .ok_or(MissedPictureReason::Unfetched)?;
    let mime = answer
      .headers()
      .get(reqwest::header::CONTENT_TYPE)
      .and_then(|value| value.to_str().ok())
      .map(str::to_owned);
    let last = url
      .path_segments()
      .and_then(|mut parts| parts.next_back().map(str::to_owned))
      .filter(|part| !part.is_empty())
      .unwrap_or_else(|| PICTURE_NAME.to_owned());
    let name = named(&last, mime.as_deref());
    let limit = POLICY.dialect.file_bytes;

    if let Some(size) = answer.content_length().filter(|size| *size > limit) {
      return Err(self.missed_by_size(&name, &size.to_string()));
    }

    let mut bytes = Vec::new();
    let mut stream = answer.bytes_stream();

    while let Some(chunk) = stream.next().await {
      let chunk = chunk.map_err(|_| MissedPictureReason::Unfetched)?;
      bytes.extend_from_slice(&chunk);

      if bytes.len() as u64 > limit {
        return Err(self.missed_by_size(&name, &format!("more than {limit}")));
      }
    }

    Ok(Outgoing {
      name,
      kind: PICTURE,
      bytes,
    })
  }
}

/// A file's name as Discord shows it, which is also how Discord tells a picture from any other file: the name
/// as given where it has an extension, else with the subtype its content type names (`image/png` gives `png`).
fn named(given: &str, mime: Option<&str>) -> String {
  if given.contains('.') {
    return given.to_owned();
  }

  let subtype = mime
    .and_then(|mime| mime.parse::<mime::Mime>().ok())
    .map(|mime| mime.subtype().as_str().to_owned())
    .filter(|subtype| subtype.chars().all(|letter| letter.is_ascii_alphanumeric()));

  match subtype {
    Some(subtype) => format!("{given}.{subtype}"),
    None => given.to_owned(),
  }
}
