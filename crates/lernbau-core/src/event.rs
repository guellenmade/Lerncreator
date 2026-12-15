use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Progress {
        chunks_done: usize,
        chunks_total: usize,
        items_generated: usize,
        items_passed: usize,
        chunks_dropped: usize,
        source_name: String,
    },
    Log(String),
    ItemDone {
        passed: bool,
        source_ref: String,
    },
    Finished(Outcome),
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DroppedChunk {
    pub source_ref: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceOutcome {
    pub name: String,
    pub chunks: usize,
    pub chunks_dropped: usize,
    pub items_generated: usize,
    pub items_passed: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub output_path: Option<PathBuf>,
    pub items_passed: usize,
    pub items_generated: usize,
    pub rejected_by_validation: usize,
    pub verify_calls: usize,
    pub verify_valid: usize,
    pub repairs: usize,
    pub chunks_total: usize,
    pub chunks_done: usize,
    pub chunks_dropped_short: usize,
    pub chunk_errors: Vec<DroppedChunk>,
    pub warnings: Vec<String>,
    pub sources: Vec<SourceOutcome>,
    pub cancelled: bool,
    pub below_five: bool,
    pub duration_secs: u64,
}

impl Outcome {
    pub fn pass_rate(&self) -> Option<(usize, usize)> {
        if self.verify_calls == 0 {
            None
        } else {
            Some((self.verify_valid, self.verify_calls))
        }
    }

    pub fn pass_rate_percent(&self) -> Option<u8> {
        self.pass_rate().map(|(valid, calls)| {
            valid
                .saturating_mul(100)
                .checked_div(calls)
                .map(|percent| percent.min(100) as u8)
                .unwrap_or(0)
        })
    }
}
