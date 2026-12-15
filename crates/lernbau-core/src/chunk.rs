use crate::source::{ParsedSource, SourceUnit};

pub const DEFAULT_MIN_TOKENS: usize = 800;
pub const DEFAULT_MAX_TOKENS: usize = 1200;
pub const DEFAULT_MIN_CHARS: usize = 200;
pub const CHARS_PER_TOKEN: usize = 4;
const HEADING_MAX_CHARS: usize = 70;
const HEADING_MAX_WORDS: usize = 10;
const HEADING_FLUSH_MIN_TOKENS: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkConfig {
    pub min_tokens: usize,
    pub max_tokens: usize,
    pub min_chars: usize,
}

impl Default for ChunkConfig {
    fn default() -> Self {
        Self {
            min_tokens: DEFAULT_MIN_TOKENS,
            max_tokens: DEFAULT_MAX_TOKENS,
            min_chars: DEFAULT_MIN_CHARS,
        }
    }
}

impl ChunkConfig {
    pub fn target_tokens(&self) -> usize {
        (self.min_tokens + self.max_tokens) / 2
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub id: usize,
    pub source_ref: String,
    pub heading: Option<String>,
    pub text: String,
    pub approx_tokens: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkingReport {
    pub chunks: Vec<Chunk>,
    pub dropped_short: usize,
    pub dropped_chars: usize,
    pub normalized_chars: usize,
}

pub fn normalize_text(input: &str) -> String {
    let unified = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    for raw_line in unified.split('\n') {
        let trimmed_end = raw_line.trim_end();
        let collapsed = collapse_spaces(trimmed_end);
        if collapsed.is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                lines.push(String::new());
            }
            continue;
        }
        blank_run = 0;
        lines.push(collapsed);
    }
    lines.join("\n").trim().to_string()
}

fn collapse_spaces(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_space = false;
    for ch in line.chars() {
        if ch == '\t' {
            out.push(' ');
            in_space = true;
        } else if ch == ' ' {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(ch);
            in_space = false;
        }
    }
    out.trim().to_string()
}

pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    chars.div_ceil(CHARS_PER_TOKEN)
}

pub fn is_heading_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    let without_marks = trimmed.trim_start_matches('#').trim_start();
    let words = without_marks.split_whitespace().count();
    let chars = without_marks.chars().count();
    let ends_open = !without_marks.ends_with(['.', '!', '?', ':', ';', ',']);
    chars <= HEADING_MAX_CHARS && (1..=HEADING_MAX_WORDS).contains(&words) && ends_open
}

fn heading_text(unit: &SourceUnit) -> Option<String> {
    let text = unit.text.trim();
    if text.contains('\n') {
        return None;
    }
    if unit.heading {
        return Some(text.trim_start_matches('#').trim().to_string());
    }
    if is_heading_line(text) {
        return Some(text.to_string());
    }
    None
}

struct Piece {
    text: String,
    label: crate::source::UnitLabel,
}

struct Section {
    heading: Option<String>,
    pieces: Vec<Piece>,
}

pub fn chunk_source(source: &ParsedSource, config: &ChunkConfig) -> ChunkingReport {
    let mut sections: Vec<Section> = Vec::new();
    let mut current = Section {
        heading: None,
        pieces: Vec::new(),
    };
    for unit in &source.units {
        if let Some(heading) = heading_text(unit) {
            let current_tokens: usize = current
                .pieces
                .iter()
                .map(|piece| estimate_tokens(&piece.text))
                .sum();
            let explicit = unit.heading;
            if !current.pieces.is_empty()
                && (explicit || current_tokens >= HEADING_FLUSH_MIN_TOKENS)
            {
                sections.push(current);
                current = Section {
                    heading: None,
                    pieces: Vec::new(),
                };
            }
            if current.heading.is_none() {
                current.heading = Some(heading);
            }
            continue;
        }
        current.pieces.push(Piece {
            text: unit.text.clone(),
            label: unit.label,
        });
    }
    if !current.pieces.is_empty() || current.heading.is_some() {
        sections.push(current);
    }

    let mut chunks: Vec<Chunk> = Vec::new();
    let mut dropped_short = 0usize;
    let mut dropped_chars = 0usize;

    for section in sections {
        let mut groups: Vec<Vec<Piece>> = Vec::new();
        let mut group: Vec<Piece> = Vec::new();
        for piece in section.pieces {
            for split in split_oversize(piece, config.target_tokens()) {
                let projected: usize = group
                    .iter()
                    .map(|p| estimate_tokens(&p.text))
                    .sum::<usize>()
                    + estimate_tokens(&split.text)
                    + 1;
                if !group.is_empty() && projected > config.max_tokens {
                    groups.push(std::mem::take(&mut group));
                }
                group.push(split);
            }
        }
        if !group.is_empty() {
            groups.push(group);
        }

        for group in groups {
            if group.is_empty() {
                continue;
            }
            let label = group[0].label;
            let body = group
                .iter()
                .map(|piece| piece.text.as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            let text = match &section.heading {
                Some(heading) => format!("{heading}\n\n{body}"),
                None => body,
            };
            let chars = text.chars().count();
            if chars < config.min_chars {
                dropped_short += 1;
                dropped_chars += chars;
                continue;
            }
            chunks.push(Chunk {
                id: chunks.len(),
                source_ref: source.source_ref(label),
                heading: section.heading.clone(),
                approx_tokens: estimate_tokens(&text),
                text,
            });
        }
    }

    ChunkingReport {
        chunks,
        dropped_short,
        dropped_chars,
        normalized_chars: source.total_chars(),
    }
}

fn split_oversize(piece: Piece, target_tokens: usize) -> Vec<Piece> {
    if estimate_tokens(&piece.text) <= target_tokens {
        return vec![piece];
    }
    let budget = target_tokens.max(1) * CHARS_PER_TOKEN;
    let mut out: Vec<Piece> = Vec::new();
    let mut buffer = String::new();
    for word in piece.text.split_whitespace() {
        if !buffer.is_empty() && buffer.chars().count() + word.chars().count() + 1 > budget {
            out.push(Piece {
                text: std::mem::take(&mut buffer),
                label: piece.label,
            });
        }
        if !buffer.is_empty() {
            buffer.push(' ');
        }
        buffer.push_str(word);
    }
    if !buffer.trim().is_empty() {
        out.push(Piece {
            text: buffer,
            label: piece.label,
        });
    }
    out
}
