//! Rip settings (ripping.md, "Syncing rip settings"). The server sends them on connect and on change; the agent caches them.

use serde::{Deserialize, Serialize};

use crate::DriveHardware;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RipSettings {
    /// Increases on every change. The agent includes the version it ripped with when registering a disc.
    pub version: u32,
    /// The formats to output.
    pub formats: Vec<OutputFormat>,
    pub accuraterip_enabled: bool,
    /// Upper limit of sector-level re-reads (cdparanoia `-z`).
    pub sector_retries: u32,
    /// Upper limit of attempts to read a track (including the first).
    pub track_attempts: u32,
    /// Whether to lower the read speed on each re-read.
    pub retry_speed_reduction: bool,
    pub encode_concurrency: u32,
    pub tag_concurrency: u32,
    pub interrupted_rip_default_action: InterruptedRipAction,
    /// AccurateRip offset per drive (only those already determined).
    #[serde(default)]
    pub drive_offsets: Vec<DriveOffset>,
    /// Whether the user allowed sending the text of errors (security.md, "What is sent, and
    /// consent"). Without it, call [`crate::AgentMessage::without_details`] on what is sent.
    #[serde(default)]
    pub send_error_details: bool,
}

/// One output format. The server decides the identifier and extension (encoder-settings.md, "Format identifiers").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputFormat {
    /// The `format` identifier (`flac`, `mp3-v0`, etc.).
    pub format: String,
    /// The file extension (without the `.`).
    pub extension: String,
    pub encoder: EncoderParams,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "encoder", rename_all = "snake_case")]
pub enum EncoderParams {
    Flac { compression_level: u8 },
    Mp3 { mode: Mp3Mode },
    Wav,
    Aiff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mp3Mode {
    Cbr { bitrate: u16 },
    Vbr { quality: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterruptedRipAction {
    Prompt,
    Resume,
    MarkPartiallyDone,
    MarkFailed,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveOffset {
    pub hardware: DriveHardware,
    pub offset: i32,
}
