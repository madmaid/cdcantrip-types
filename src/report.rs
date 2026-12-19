//! Reports from the agent (architecture.md, "Delivery guarantees").
//!
//! Reports are persisted in the agent's outbox and sent in order, each with an idempotency key. The server
//! answers with [`crate::ServerMessage::ReportAck`] and ignores a report whose key it has already seen.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{CommandId, DriveReport, IdempotencyKey, Toc};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Report {
    DiscRegistered(DiscRegistered),
    TrackRipped(TrackRipped),
    RipFinished(RipFinished),
    TrackEncoded(TrackEncoded),
    EncodeFinished(EncodeFinished),
    PlacementFinished(PlacementFinished),
    PlacementFailed(PlacementFailed),
}

impl Report {
    /// The idempotency key of the report, derived from its kind and target.
    #[must_use]
    pub fn key(&self) -> IdempotencyKey {
        IdempotencyKey(match self {
            Self::DiscRegistered(r) => format!("disc/{}", r.disc_id),
            Self::TrackRipped(r) => {
                format!("rip/{}/{}/{}", r.disc_id, r.track_number, r.rip_generation)
            }
            Self::RipFinished(r) => format!("rip-finished/{}/{}", r.disc_id, r.rip_generation),
            Self::TrackEncoded(r) => format!(
                "encode/{}/{}/{}/{}",
                r.disc_id, r.track_number, r.format, r.rip_generation
            ),
            Self::EncodeFinished(r) => {
                format!("encode-finished/{}/{}", r.disc_id, r.rip_generation)
            }
            Self::PlacementFinished(r) => format!("command/{}/finished", r.command_id.0),
            Self::PlacementFailed(r) => format!("command/{}/failed", r.command_id.0),
        })
    }
}

/// Registering a disc (when ripping starts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscRegistered {
    pub disc_id: Uuid,
    pub drive: DriveReport,
    /// None if the TOC could not be read (`toc_status = failed`).
    #[serde(default)]
    pub toc: Option<Toc>,
    #[serde(default)]
    pub mb_disc_id: Option<String>,
    /// The MCN read from the disc (not sent when all digits are 0).
    #[serde(default)]
    pub mcn: Option<String>,
    /// The ISRC of each track, read from the disc.
    #[serde(default)]
    pub isrcs: Vec<TrackIsrc>,
    pub rip_settings_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackIsrc {
    pub track_number: u8,
    pub isrc: String,
}

/// The rip result of a track. `rip_generation` increases on every re-rip (0 for the first).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackRipped {
    pub disc_id: Uuid,
    pub track_number: u8,
    pub rip_generation: u32,
    pub ok: bool,
    /// The CRC computed by the ripping implementation (hex).
    #[serde(default)]
    pub crc: Option<String>,
    #[serde(default)]
    pub read_error_count: u32,
    /// Number of track-level re-reads (not counting the first read).
    #[serde(default)]
    pub retry_count: u32,
    #[serde(default)]
    pub accuraterip_v1_crc: Option<String>,
    #[serde(default)]
    pub accuraterip_v2_crc: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageResult {
    Done,
    PartiallyDone,
    Failed,
}

/// Ripping finished (every track has been read).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RipFinished {
    pub disc_id: Uuid,
    pub rip_generation: u32,
    pub result: StageResult,
}

/// The encoding result of one track × format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackEncoded {
    pub disc_id: Uuid,
    pub track_number: u8,
    pub format: String,
    pub rip_generation: u32,
    pub ok: bool,
    /// Path relative to `pending_dir` (on success).
    #[serde(default)]
    pub path: Option<String>,
}

/// Encoding finished (every track × every format).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncodeFinished {
    pub disc_id: Uuid,
    pub rip_generation: u32,
    pub result: StageResult,
}

/// Placement finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementFinished {
    pub command_id: CommandId,
    pub disc_id: Uuid,
    pub files: Vec<PlacedFile>,
    /// The body of the log written to the storage target.
    pub log: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedFile {
    pub track_number: u8,
    pub format: String,
    /// Path relative to the storage target root.
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// Placement failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementFailed {
    pub command_id: CommandId,
    pub disc_id: Uuid,
    pub reason: PlacementFailure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlacementFailure {
    /// Files of another disc exist at the destination (nothing was written).
    Conflict { paths: Vec<String> },
    /// The agent does not have the storage target named in the command.
    UnknownStorageTarget,
    /// Files in the pending directory are missing.
    MissingSource { paths: Vec<String> },
    /// Writing tags failed.
    TagWrite { detail: String },
    /// An I/O error.
    Io { detail: String },
}
