#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockMarkers {
    pub begin: &'static str,
    pub end: &'static str,
}

pub const WARP_RULES_MARKERS: BlockMarkers = BlockMarkers {
    begin: "<!-- warp:rules:begin -->",
    end: "<!-- warp:rules:end -->",
};

/// Legacy managed blocks that Warp's block replaces.
pub const LEGACY_MARKERS: &[BlockMarkers] = &[BlockMarkers {
    begin: "<!-- kit:nursery:begin -->",
    end: "<!-- kit:nursery:end -->",
}];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManagedBlockWarning {
    LegacyBlockRemoved { marker: &'static str },
}

impl std::fmt::Display for ManagedBlockWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ManagedBlockWarning::LegacyBlockRemoved { marker } => {
                write!(f, "removed the legacy managed block {marker}")
            }
        }
    }
}

/// Why a file was left untouched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManagedBlockError {
    /// A begin marker has no end marker after it; writing would lose whatever follows it.
    MissingEnd { marker: &'static str },
    /// The rendered rules contain a marker line, which would break the next update.
    MarkerInContent { marker: &'static str },
}

impl std::fmt::Display for ManagedBlockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ManagedBlockError::MissingEnd { marker } => write!(
                f,
                "{marker} has no end marker; fix the file by hand, it was not changed"
            ),
            ManagedBlockError::MarkerInContent { marker } => write!(
                f,
                "RULES.md contains the marker {marker}; remove it, the file was not changed"
            ),
        }
    }
}

impl std::error::Error for ManagedBlockError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedBlockOutcome {
    pub content: String,
    pub changed: bool,
    pub warnings: Vec<ManagedBlockWarning>,
}

fn all_markers() -> impl Iterator<Item = BlockMarkers> {
    std::iter::once(WARP_RULES_MARKERS).chain(LEGACY_MARKERS.iter().copied())
}

/// Puts `rendered` between Warp's markers in `existing`, keeping everything outside the block and
/// removing legacy blocks. Markers only count as whole lines. The block uses the file's line
/// endings. Nothing is produced when a block is unterminated or `rendered` contains a marker.
pub fn apply_managed_block(
    existing: Option<&str>,
    rendered: &str,
) -> Result<ManagedBlockOutcome, ManagedBlockError> {
    for markers in all_markers() {
        for marker in [markers.begin, markers.end] {
            if rendered.contains(marker) {
                return Err(ManagedBlockError::MarkerInContent { marker });
            }
        }
    }
    let original = existing.unwrap_or("");
    for markers in all_markers() {
        if block_range(original, markers).is_some_and(|range| range.missing_end) {
            return Err(ManagedBlockError::MissingEnd {
                marker: markers.begin,
            });
        }
    }

    let eol = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let body = rendered.replace("\r\n", "\n");
    let body = body.trim().replace('\n', eol);
    let block = format!(
        "{}{eol}{body}{eol}{}",
        WARP_RULES_MARKERS.begin, WARP_RULES_MARKERS.end
    );
    let has_warp_block = block_range(original, WARP_RULES_MARKERS).is_some();

    let mut warnings = Vec::new();
    let mut text = original.to_owned();
    let mut inserted = false;
    for markers in LEGACY_MARKERS {
        while let Some(range) = block_range(&text, *markers) {
            warnings.push(ManagedBlockWarning::LegacyBlockRemoved {
                marker: markers.begin,
            });
            if !has_warp_block && !inserted {
                text = format!("{}{block}{}", &text[..range.start], &text[range.stop..]);
                inserted = true;
            } else {
                text = remove_range(&text, range.start, range.stop, eol);
            }
        }
    }

    if !inserted {
        text = upsert(&text, &block, eol);
    }

    Ok(ManagedBlockOutcome {
        changed: existing != Some(text.as_str()),
        content: text,
        warnings,
    })
}

/// Returns the text between Warp's markers, trimmed, when the block is complete.
pub fn managed_block_content(text: &str) -> Option<&str> {
    let range = block_range(text, WARP_RULES_MARKERS)?;
    if range.missing_end {
        return None;
    }
    Some(text[range.content_start..range.content_stop].trim())
}

/// A block whose `start..stop` covers the begin marker line through the end marker text,
/// excluding the end line's terminator.
struct BlockRange {
    start: usize,
    stop: usize,
    content_start: usize,
    content_stop: usize,
    missing_end: bool,
}

/// Lines of `text` as `(start, end_without_terminator, end_with_terminator)`.
fn lines(text: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    let mut offset = 0;
    text.split_inclusive('\n').map(move |line| {
        let start = offset;
        offset += line.len();
        let content = line.trim_end_matches('\n').trim_end_matches('\r');
        (start, start + content.len(), offset)
    })
}

fn block_range(text: &str, markers: BlockMarkers) -> Option<BlockRange> {
    let mut lines = lines(text);
    let (start, _, content_start) = lines
        .by_ref()
        .find(|(start, end, _)| text[*start..*end].trim() == markers.begin)?;
    Some(
        match lines.find(|(start, end, _)| text[*start..*end].trim() == markers.end) {
            Some((end_start, end_stop, _)) => BlockRange {
                start,
                stop: end_stop,
                content_start,
                content_stop: end_start,
                missing_end: false,
            },
            None => BlockRange {
                start,
                stop: text.len(),
                content_start,
                content_stop: text.len(),
                missing_end: true,
            },
        },
    )
}

fn upsert(text: &str, block: &str, eol: &str) -> String {
    match block_range(text, WARP_RULES_MARKERS) {
        Some(range) => format!("{}{block}{}", &text[..range.start], &text[range.stop..]),
        None => {
            let base = text.trim_end();
            if base.is_empty() {
                format!("{block}{eol}")
            } else {
                format!("{base}{eol}{eol}{block}{eol}")
            }
        }
    }
}

fn remove_range(text: &str, start: usize, stop: usize, eol: &str) -> String {
    let joined = format!(
        "{}{eol}{eol}{}",
        text[..start].trim_end(),
        text[stop..].trim_start()
    );
    let cleaned = joined.trim();
    if cleaned.is_empty() {
        String::new()
    } else {
        format!("{cleaned}{eol}")
    }
}

#[cfg(test)]
#[path = "managed_block_tests.rs"]
mod tests;
