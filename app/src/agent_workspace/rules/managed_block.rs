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
        let mut from = 0;
        while let Some(range) = block_range(original, markers, from) {
            if range.missing_end {
                return Err(ManagedBlockError::MissingEnd {
                    marker: markers.begin,
                });
            }
            from = range.stop;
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
    let has_warp_block = block_range(original, WARP_RULES_MARKERS, 0).is_some();

    let mut warnings = Vec::new();
    let mut text = original.to_owned();
    let mut inserted = false;
    for markers in LEGACY_MARKERS {
        while let Some(range) = block_range(&text, *markers, 0) {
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
    let range = block_range(text, WARP_RULES_MARKERS, 0)?;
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

const BOM: char = '\u{feff}';

/// Lines of `text` as `(start, end_without_terminator, end_with_terminator)`. A leading BOM is
/// not part of the first line, so it is never matched against or replaced.
fn lines(text: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    let bom = if text.starts_with(BOM) {
        BOM.len_utf8()
    } else {
        0
    };
    let mut offset = bom;
    text[bom..].split_inclusive('\n').map(move |line| {
        let start = offset;
        offset += line.len();
        let content = line.trim_end_matches('\n').trim_end_matches('\r');
        (start, start + content.len(), offset)
    })
}

/// The first block of `markers` whose begin line starts at or after `from`.
fn block_range(text: &str, markers: BlockMarkers, from: usize) -> Option<BlockRange> {
    let mut lines = lines(text).skip_while(|(start, _, _)| *start < from);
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

/// Replaces the first Warp block with `block` and removes any later ones, or appends `block`.
fn upsert(text: &str, block: &str, eol: &str) -> String {
    match block_range(text, WARP_RULES_MARKERS, 0) {
        Some(range) => {
            let mut text = format!("{}{block}{}", &text[..range.start], &text[range.stop..]);
            while let Some(first) = block_range(&text, WARP_RULES_MARKERS, 0)
                && let Some(extra) = block_range(&text, WARP_RULES_MARKERS, first.stop)
            {
                text = remove_range(&text, extra.start, extra.stop, eol);
            }
            text
        }
        None => {
            let base = text.trim_end();
            if base.trim_start_matches(BOM).is_empty() {
                format!("{base}{block}{eol}")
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
