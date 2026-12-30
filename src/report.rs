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
    RetagFinished(RetagFinished),
    /// Nothing was changed, unless the reason is [`PlacementFailure::Unfinished`].
    RetagFailed(PlacementFailed),
    RipInterrupted(RipInterrupted),
    RipResumed(RipResumed),
    Discarded(Discarded),
    DiscAbandoned(DiscAbandoned),
    OffsetDetected(OffsetDetected),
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
            Self::PlacementFailed(r) | Self::RetagFailed(r) => {
                format!("command/{}/failed", r.command_id.0)
            }
            Self::RetagFinished(r) => format!("command/{}/finished", r.command_id.0),
            Self::RipInterrupted(r) => {
                format!("rip-interrupted/{}/{}", r.disc_id, r.interruption)
            }
            Self::RipResumed(r) => format!("rip-resumed/{}/{}", r.disc_id, r.interruption),
            Self::Discarded(r) => format!("command/{}/discarded", r.command_id.0),
            Self::DiscAbandoned(r) => format!("abandoned/{}", r.disc_id),
            Self::OffsetDetected(r) => format!("offset/{}/{}", r.disc_id, r.offset),
        })
    }
}

/// Registering a disc (when ripping starts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscRegistered {
    pub disc_id: Uuid,
    pub drive: DriveReport,
    pub toc: Toc,
    pub mb_disc_id: String,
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
    /// AccurateRip CRCs (8 hex digits), corrected by the drive's offset. `None` if the offset is
    /// unknown, AccurateRip is off, or the track failed.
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

/// Ripping finished (every track has been read, or the user settled an interrupted rip).
///
/// The result covers every track of the disc, including those ripped in earlier generations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RipFinished {
    pub disc_id: Uuid,
    pub rip_generation: u32,
    pub result: StageResult,
    /// The agent tried to eject the disc and could not (ripping.md, "Ejecting the disc").
    #[serde(default)]
    pub eject_failed: bool,
}

/// Ripping stopped before every track was read (the disc was taken out, or it was missing after a
/// restart). The agent keeps the ripped tracks and waits for the disc (ripping.md, "Interrupted rips").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RipInterrupted {
    pub disc_id: Uuid,
    /// Counts the interruptions of this disc (1 for the first).
    pub interruption: u32,
}

/// The disc of an interrupted rip was inserted again and ripping goes on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RipResumed {
    pub disc_id: Uuid,
    /// The interruption this resumes (as in [`RipInterrupted`]).
    pub interruption: u32,
    /// The drive ripping from now on (it may differ from the one before).
    pub drive: DriveReport,
}

/// The disc's files and local state were deleted, as the server commanded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Discarded {
    pub command_id: CommandId,
    pub disc_id: Uuid,
}

/// The agent deleted an interrupted disc on its own (`interrupted_rip_default_action = delete`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscAbandoned {
    pub disc_id: Uuid,
}

/// The drive's AccurateRip offset was detected from a disc (accuraterip.md, "Detecting the drive offset").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffsetDetected {
    /// The disc it was detected from.
    pub disc_id: Uuid,
    pub drive: DriveReport,
    /// Read offset correction in samples (as in the AccurateRip drive list).
    pub offset: i32,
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

/// Placement finished, or the placed files were replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementFinished {
    pub command_id: CommandId,
    pub disc_id: Uuid,
    pub files: Vec<PlacedFile>,
    /// The body of the log written to the storage target.
    pub log: String,
}

/// The metadata in the placed files was changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetagFinished {
    pub command_id: CommandId,
    pub disc_id: Uuid,
    pub files: Vec<PlacedFile>,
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

/// Placement failed. When placed files were to be replaced, they are unchanged unless the reason is
/// [`PlacementFailure::Unfinished`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementFailed {
    pub command_id: CommandId,
    pub disc_id: Uuid,
    pub reason: PlacementFailure,
}

/// The kind of an error. The text of the operating system or of a command is a `detail`, which is
/// sent only if the user allowed it: it can contain paths of the agent's machine. An empty `detail`
/// is still written, because servers up to 0.8 need the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCause {
    /// No space is left, or a quota is used up.
    NoSpace,
    PermissionDenied,
    ReadOnly,
    NotFound,
    /// The drive or the file is used by something else.
    Busy,
    /// A device or a server does not answer.
    NotResponding,
    /// The device reported an error, or refused what it was asked.
    Device,
    /// Anything else, also a cause added in a later version.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlacementFailure {
    /// Files of another disc exist at the destination (nothing was written).
    Conflict { paths: Vec<String> },
    /// The agent does not have the storage target named in the command.
    UnknownStorageTarget,
    /// Files in the pending directory (or, for a retag or a replacement, on the storage target) are
    /// missing.
    MissingSource { paths: Vec<String> },
    /// Writing tags failed.
    TagWrite {
        #[serde(default)]
        cause: FailureCause,
        #[serde(default)]
        detail: String,
    },
    /// An I/O error.
    Io {
        #[serde(default)]
        cause: FailureCause,
        #[serde(default)]
        detail: String,
    },
    /// Only for a retag or a replacement: it stopped while the new files were put in their places, so some are new
    /// and some are old. The same content has to be sent again to finish it.
    Unfinished {
        #[serde(default)]
        cause: FailureCause,
        #[serde(default)]
        detail: String,
    },
}

impl PlacementFailure {
    /// Removes the text of the error.
    pub fn clear_detail(&mut self) {
        match self {
            Self::TagWrite { detail, .. }
            | Self::Io { detail, .. }
            | Self::Unfinished { detail, .. } => detail.clear(),
            // Paths within the storage target or the pending directory, which the server knows
            Self::Conflict { .. } | Self::MissingSource { .. } | Self::UnknownStorageTarget => {}
        }
    }
}
