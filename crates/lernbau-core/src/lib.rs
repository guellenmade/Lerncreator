pub mod cache;
pub mod chunk;
pub mod error;
pub mod event;
pub mod item;
pub mod llm;
pub mod parse;
pub mod pipeline;
pub mod prompt;
pub mod render;
pub mod scoring;
pub mod settings;
pub mod source;
pub mod verify;

pub use cache::Cache;
pub use chunk::{
    chunk_source, estimate_tokens, normalize_text, Chunk, ChunkConfig, ChunkingReport,
};
pub use error::{german_message, ApiError};
pub use event::{DroppedChunk, Event, Outcome, SourceOutcome};
pub use item::{parse_item_batch, validate_raw, Item, RawItem, RejectReason};
pub use llm::{CallKind, CompletionRequest, LlmClient, MockClient, OpenAiCompat};
pub use pipeline::{run, RunConfig};
pub use render::{render_player, PlayerMeta};
pub use scoring::{
    points_for_answer, streak_multiplier, AnswerScore, LevelStats, Progress, LEVEL_UP_BONUS,
    MAX_LEVEL, POINTS_PER_CORRECT, UNLOCK_PERCENT,
};
pub use settings::Settings;
pub use source::{parse_file, ParsedSource, SourceKind, SourceSpec, SourceUnit, UnitLabel};
pub use verify::{parse_verdict, verify_item, ItemVerdict, VerifiedItem};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
