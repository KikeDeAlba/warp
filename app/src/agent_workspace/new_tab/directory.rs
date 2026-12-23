use std::path::{Path, PathBuf};

pub const COMPLETION_PREFIX: &str = "cd ";
pub const MAX_SUGGESTIONS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryError {
    Empty,
    NotFound,
    NotADirectory,
}

impl DirectoryError {
    pub fn message(self) -> &'static str {
        match self {
            DirectoryError::Empty => "Choose a directory",
            DirectoryError::NotFound => "Directory does not exist",
            DirectoryError::NotADirectory => "Not a directory",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectorySuggestion {
    pub display: String,
    pub value: String,
}

pub fn expand_tilde(input: &str, home: Option<&Path>) -> PathBuf {
    match (input, home) {
        ("~", Some(home)) => home.to_path_buf(),
        (rest, Some(home)) if rest.starts_with("~/") => home.join(&rest[2..]),
        (other, _) => PathBuf::from(other),
    }
}

pub fn resolve_directory(
    input: &str,
    home: Option<&Path>,
    base: Option<&Path>,
) -> Result<PathBuf, DirectoryError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(DirectoryError::Empty);
    }
    let expanded = expand_tilde(input, home);
    let path = if expanded.is_absolute() {
        expanded
    } else {
        match base.or(home) {
            Some(base) => base.join(expanded),
            None => expanded,
        }
    };
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_dir() => Ok(path),
        Ok(_) => Err(DirectoryError::NotADirectory),
        Err(_) => Err(DirectoryError::NotFound),
    }
}

pub fn display_directory(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home {
        if path == home {
            return "~".to_owned();
        }
        if let Ok(rest) = path.strip_prefix(home) {
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

pub fn initial_directory(active: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    active.filter(|path| path.is_dir()).or(home)
}

pub fn completion_line(input: &str) -> String {
    format!("{COMPLETION_PREFIX}{input}")
}

pub fn apply_completion(input: &str, start: usize, end: usize, replacement: &str) -> String {
    let line = completion_line(input);
    let start = start.clamp(COMPLETION_PREFIX.len(), line.len());
    let end = end.clamp(start, line.len());
    if !line.is_char_boundary(start) || !line.is_char_boundary(end) {
        return input.to_owned();
    }
    let completed = format!("{}{}{}", &line[..start], replacement, &line[end..]);
    completed[COMPLETION_PREFIX.len()..].to_owned()
}

pub fn directory_suggestions<'a>(
    input: &str,
    start: usize,
    end: usize,
    candidates: impl IntoIterator<Item = (&'a str, &'a str, bool)>,
) -> Vec<DirectorySuggestion> {
    candidates
        .into_iter()
        .filter(|(display, _, is_dir)| *is_dir && *display != "." && *display != "./")
        .map(|(display, replacement, _)| DirectorySuggestion {
            display: display.to_owned(),
            value: apply_completion(input, start, end, replacement),
        })
        .filter(|suggestion| suggestion.value != input)
        .take(MAX_SUGGESTIONS)
        .collect()
}

#[cfg(test)]
#[path = "directory_tests.rs"]
mod tests;
