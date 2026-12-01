//! A file written whole and readable by its owner alone: a node's account folder holds the answer a run wrote,
//! which names the people an account can write to. It is written into a file beside it and moved over it, so a
//! reader never meets half of it; on a system with Unix permissions it is made readable by its owner alone, and
//! elsewhere it takes the permissions of the folder it stands in, which on a person's node is their own profile.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

/// Writes `text` whole over the file at `path`, or answers why it could not.
pub fn write_whole(path: &Path, text: impl AsRef<[u8]>) -> std::io::Result<()> {
  let mut beside_name = path.file_name().unwrap_or_default().to_os_string();
  beside_name.push(".new");
  let beside = path.with_file_name(beside_name);
  let mut options = OpenOptions::new();
  options.write(true).create(true).truncate(true);
  #[cfg(unix)]
  {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(0o600);
  }
  let mut file = options.open(&beside)?;
  file.write_all(text.as_ref()).and_then(|()| file.sync_all())?;
  std::fs::rename(&beside, path)
}
