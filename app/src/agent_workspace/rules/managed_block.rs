#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockMarkers {
    pub begin: &'static str,
    pub end: &'static str,
}

pub const WARP_RULES_MARKERS: BlockMarkers = BlockMarkers {
    begin: "<!-- warp:rules:begin -->",
    end: "<!-- warp:rules:end -->",
};

/// Blocks written by earlier tools that Warp's block replaces.
pub const LEGACY_MARKERS: &[BlockMarkers] = &[BlockMarkers {
    begin: "<!-- kit:nursery:begin -->",
    end: "<!-- kit:nursery:end -->",
}];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManagedBlockWarning {
    /// The begin marker had no end marker, so everything from it to the end of the file was
    /// replaced.
    MissingEnd {
        marker: &'static str,
    },
    LegacyBlockRemoved {
        marker: &'static str,
    },
}

impl std::fmt::Display for ManagedBlockWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ManagedBlockWarning::MissingEnd { marker } => write!(
                f,
                "{marker} had no end marker; replaced everything from it to the end of the file"
            ),
            ManagedBlockWarning::LegacyBlockRemoved { marker } => {
                write!(f, "removed the old {marker} block")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedBlockOutcome {
    pub content: String,
    pub changed: bool,
    pub warnings: Vec<ManagedBlockWarning>,
}

/// Puts `rendered` between Warp's markers in `existing`, keeping everything outside the block and
/// removing legacy blocks.
pub fn apply_managed_block(existing: Option<&str>, rendered: &str) -> ManagedBlockOutcome {
    let original = existing.unwrap_or("");
    let mut warnings = Vec::new();
    let block = format!(
        "{}\n{}\n{}",
        WARP_RULES_MARKERS.begin,
        rendered.trim(),
        WARP_RULES_MARKERS.end
    );
    let has_warp_block = original.contains(WARP_RULES_MARKERS.begin);

    let mut text = original.to_owned();
    let mut inserted = false;
    for markers in LEGACY_MARKERS {
        let Some(range) = block_range(&text, *markers) else {
            continue;
        };
        warnings.push(ManagedBlockWarning::LegacyBlockRemoved {
            marker: markers.begin,
        });
        if range.missing_end {
            warnings.push(ManagedBlockWarning::MissingEnd {
                marker: markers.begin,
            });
        }
        if !has_warp_block && !inserted {
            let suffix = if range.missing_end { "\n" } else { "" };
            text = format!(
                "{}{block}{suffix}{}",
                &text[..range.start],
                &text[range.stop..]
            );
            inserted = true;
        } else {
            text = remove_range(&text, range.start, range.stop);
        }
    }

    if !inserted {
        text = upsert(&text, &block, &mut warnings);
    }

    ManagedBlockOutcome {
        changed: existing != Some(text.as_str()),
        content: text,
        warnings,
    }
}

/// Returns the text between Warp's markers, trimmed, when the block is complete.
pub fn managed_block_content(text: &str) -> Option<&str> {
    let range = block_range(text, WARP_RULES_MARKERS)?;
    if range.missing_end {
        return None;
    }
    Some(
        text[range.start + WARP_RULES_MARKERS.begin.len()
            ..range.stop - WARP_RULES_MARKERS.end.len()]
            .trim(),
    )
}

struct BlockRange {
    start: usize,
    stop: usize,
    missing_end: bool,
}

fn block_range(text: &str, markers: BlockMarkers) -> Option<BlockRange> {
    let start = text.find(markers.begin)?;
    let search_from = start + markers.begin.len();
    Some(match text[search_from..].find(markers.end) {
        Some(offset) => BlockRange {
            start,
            stop: search_from + offset + markers.end.len(),
            missing_end: false,
        },
        None => BlockRange {
            start,
            stop: text.len(),
            missing_end: true,
        },
    })
}

fn upsert(text: &str, block: &str, warnings: &mut Vec<ManagedBlockWarning>) -> String {
    match block_range(text, WARP_RULES_MARKERS) {
        Some(range) if !range.missing_end => {
            format!("{}{block}{}", &text[..range.start], &text[range.stop..])
        }
        Some(range) => {
            warnings.push(ManagedBlockWarning::MissingEnd {
                marker: WARP_RULES_MARKERS.begin,
            });
            format!("{}{block}\n", &text[..range.start])
        }
        None => {
            let base = text.trim_end();
            if base.is_empty() {
                format!("{block}\n")
            } else {
                format!("{base}\n\n{block}\n")
            }
        }
    }
}

fn remove_range(text: &str, start: usize, stop: usize) -> String {
    let joined = format!(
        "{}\n\n{}",
        text[..start].trim_end(),
        text[stop..].trim_start()
    );
    let cleaned = joined.trim();
    if cleaned.is_empty() {
        String::new()
    } else {
        format!("{cleaned}\n")
    }
}

#[cfg(test)]
#[path = "managed_block_tests.rs"]
mod tests;
