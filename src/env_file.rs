//! The deployment's secret files: one `KEY=value` a line, the value everything after the first `=`, trimmed.
//! This is the files' own shape rather than a dotenv file: a token may hold any character a shell would read
//! again, and stands unquoted, which a dotenv reader refuses. A value is read by its name and never written
//! anywhere else.

/// Every `KEY=value` line of the file's text, in its order.
pub fn env_file_values(text: &str) -> Vec<(String, String)> {
  text
    .lines()
    .filter_map(|line| {
      let (key, value) = line.split_once('=')?;
      let key = key.trim();
      (!key.is_empty()).then(|| (key.to_owned(), value.trim().to_owned()))
    })
    .collect()
}

/// The last value the file's text names under `key`, where it names a value that is not empty.
pub fn env_file_value(text: &str, key: &str) -> Option<String> {
  env_file_values(text)
    .into_iter()
    .rev()
    .find(|(name, _)| name == key)
    .map(|(_, value)| value)
    .filter(|value| !value.is_empty())
}
