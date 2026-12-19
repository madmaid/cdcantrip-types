//! Commands from the server to the agent (architecture.md, "Delivery guarantees").
//!
//! Each command carries an ID, and the agent acknowledges it with [`crate::AgentMessage::CommandAck`].
//! A command left unacknowledged when the connection drops is resent with the same ID after reconnecting. The agent
//! records the IDs it has processed and never runs the same command twice (it only acknowledges again).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

// Commands are few and short-lived, so boxing the large variant is not worth the noise
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    /// Writing tags and placing the files on a storage target (storage.md, "Placement").
    Place(Place),
    /// Stop processing the disc and delete its spool, pending directory and local state
    /// (ripping.md, "Cancelling a rip and deleting a disc"). Answered with [`crate::Report::Discarded`].
    Discard { disc_id: Uuid },
    /// Settle an interrupted rip with the tracks ripped so far. Answered with
    /// [`crate::Report::RipFinished`]; encoding then goes on as usual.
    SettleInterrupted { disc_id: Uuid, result: SettleResult },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettleResult {
    PartiallyDone,
    Failed,
}

/// A placement command. The server decides paths, tags and sidecar contents; the agent writes them as given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub disc_id: Uuid,
    pub storage_target_id: Uuid,
    pub files: Vec<PlaceFile>,
    /// Names of the TOC, log and sidecar for each disc root.
    pub disc_roots: Vec<DiscRoot>,
    /// Sidecar contents (the agent fills in `written_at` and the file list).
    pub sidecar: SidecarBase,
    /// Artwork (M4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork: Option<ArtworkRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceFile {
    pub track_number: u8,
    pub format: String,
    /// Path relative to `pending_dir` (as given in the encoding report).
    pub source: String,
    /// Path relative to the storage target root.
    pub dest: String,
    pub tags: Tags,
}

/// Tags to write: the server's conversion of the internal model into keys and values for each format (metadata.md, "Writing").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "container", rename_all = "snake_case")]
pub enum Tags {
    /// FLAC. Multiple values are written by repeating the key. All existing comments are replaced.
    VorbisComment { fields: Vec<TagField> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagField {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscRoot {
    /// Path relative to the storage target root.
    pub dir: String,
    /// File name from the expanded disc template (with extension).
    pub toc_name: String,
    pub log_name: String,
    pub sidecar_name: String,
}

/// The part of the sidecar (`{disc_template}.cdcantrip.json`) that the server decides (disc-management.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarBase {
    pub schema_version: u32,
    /// The software that created it, with version (e.g. `cdcantrip 0.1.0`).
    pub created_by: String,
    pub disc_id: Uuid,
    #[serde(default)]
    pub mb_disc_id: Option<String>,
    /// Disc-level metadata (resolved values; field name → list of values).
    pub disc: BTreeMap<String, Vec<String>>,
    pub tracks: Vec<SidecarTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarTrack {
    pub track_number: u8,
    pub metadata: BTreeMap<String, Vec<String>>,
}

/// The whole sidecar as written. The agent builds it by adding the file list to [`SidecarBase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sidecar {
    #[serde(flatten)]
    pub base: SidecarBase,
    /// When it was written (RFC 3339).
    pub written_at: String,
    pub files: Vec<SidecarFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarFile {
    /// Path relative to the disc root.
    pub path: String,
    pub track_number: u8,
    pub format: String,
    pub size_bytes: u64,
    /// Algorithm name → value. `sha256` is required.
    pub checksums: BTreeMap<String, String>,
}

/// The full-size artwork image. The agent fetches it over HTTP before acknowledging the command (artwork.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtworkRef {
    /// Path relative to the server origin. Fetched with `Authorization: Bearer <agent token>`.
    pub path: String,
    pub content_type: String,
    pub sha256: String,
}
