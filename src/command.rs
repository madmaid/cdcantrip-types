//! Commands from the server to the agent (architecture.md, "Delivery guarantees").
//!
//! Each command carries an ID, and the agent acknowledges it with [`crate::AgentMessage::CommandAck`].
//! A command left unacknowledged when the connection drops is resent with the same ID after reconnecting. The agent
//! records the IDs it has processed and never runs the same command twice (it only acknowledges again).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AccurateRipCheck;

// Commands are few and short-lived, so boxing the large variant is not worth the noise
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    /// Writing tags and placing the files on a storage target (storage.md, "Placement").
    Place(Place),
    /// Change the metadata in files that are already placed (storage.md, "Changing the metadata
    /// after placement"). Only sent to agents with [`crate::CAPABILITY_RETAG`]. Answered with
    /// [`crate::Report::RetagFinished`] or [`crate::Report::RetagFailed`].
    Retag(Retag),
    /// Put a new rip in the place of files that are already placed (ripping.md, "Ripping a placed
    /// disc again"). Only sent to agents with [`crate::CAPABILITY_REPLACE`]. Answered with
    /// [`crate::Report::PlacementFinished`] or [`crate::Report::PlacementFailed`].
    Replace(Replace),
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork: Option<Artwork>,
    /// The outcome of the AccurateRip check, for the log. `None` if it was off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuraterip: Option<AccurateRipCheck>,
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

/// Writes new tags into placed files, and renames them if their paths change. If a file is missing
/// or belongs to another disc, or something is in the way, nothing is changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retag {
    pub disc_id: Uuid,
    pub storage_target_id: Uuid,
    pub files: Vec<RetagFile>,
    pub disc_roots: Vec<RetagRoot>,
    pub sidecar: SidecarBase,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetagFile {
    pub track_number: u8,
    pub format: String,
    /// Where the file is now, relative to the storage target root.
    pub path: String,
    /// Where it goes. The same as `path` if it stays.
    pub dest: String,
    /// The picture in the file is kept: the server does not have it any more.
    pub tags: Tags,
}

/// The files next to the tracks: found under the names in `from`, written under those in `to`.
/// The contents of the TOC, the log and the cover stay as they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetagRoot {
    pub from: DiscRoot,
    pub to: DiscRoot,
}

/// Replaces the placed files of a disc with those of a new rip. If an old file is missing or belongs
/// to another disc, or something is in the way, nothing is changed.
///
/// The new rip was made under a UUID of its own (`rip_id`), so that the agent treats it like any
/// other rip until now. What is written (tags, sidecar, log) carries `disc_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replace {
    /// The placed disc.
    pub disc_id: Uuid,
    /// The disc UUID of the new rip, whose files are in the pending directory.
    pub rip_id: Uuid,
    pub storage_target_id: Uuid,
    /// The new files.
    pub files: Vec<PlaceFile>,
    pub disc_roots: Vec<DiscRoot>,
    /// The files placed now. Those that no new file replaces are deleted at the end.
    pub old_files: Vec<OldFile>,
    /// The files next to the old tracks. The cover, like the pictures in the tracks, is carried
    /// over: the server does not have it any more.
    pub old_roots: Vec<DiscRoot>,
    pub sidecar: SidecarBase,
    /// The outcome of the AccurateRip check of the new rip, for the log. `None` if it was off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuraterip: Option<AccurateRipCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldFile {
    pub track_number: u8,
    /// Path relative to the storage target root.
    pub path: String,
}

/// Tags to write: the server's conversion of the internal model into keys and values for each format (metadata.md, "Writing").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "container", rename_all = "snake_case")]
pub enum Tags {
    /// FLAC. Multiple values are written by repeating the key. All existing comments are replaced.
    VorbisComment { fields: Vec<TagField> },
    /// MP3, WAV and AIFF (in the latter two, an `ID3 ` chunk). Any existing tag is replaced.
    Id3 {
        version: Id3Version,
        frames: Vec<Id3Frame>,
    },
    /// AIFF text chunks (`NAME`, `AUTH`, `(c) `, `ANNO`), in order. ASCII only. They cannot hold a picture.
    AiffText { chunks: Vec<TagField> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Id3Version {
    /// Written in UTF-16.
    #[serde(rename = "v2.3")]
    V23,
    /// Written in UTF-8. Multiple values are separated by NUL.
    #[serde(rename = "v2.4")]
    V24,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
pub enum Id3Frame {
    /// A text frame (`T***`) other than `TXXX`. With v2.3 the server has already joined the values.
    Text { id: String, values: Vec<String> },
    /// `TXXX`.
    UserText {
        description: String,
        values: Vec<String>,
    },
    /// `UFID`.
    UniqueFileId { owner: String, identifier: String },
    /// `COMM`.
    Comment {
        lang: String,
        description: String,
        text: String,
    },
    /// `USLT`.
    Lyrics {
        lang: String,
        description: String,
        text: String,
    },
    /// A URL frame (`W***`) other than `WXXX`.
    Url { id: String, url: String },
    /// People and what they did: `TIPL` / `TMCL` (v2.4) or `IPLS` (v2.3).
    People {
        id: String,
        people: Vec<(String, String)>,
    },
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
    /// File name of the cover image (`cover.jpg`). Used when [`Place::artwork`] is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork_name: Option<String>,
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

/// The front cover (artwork.md, "Writing at placement").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artwork {
    /// Written as a file in each disc root.
    pub cover: ArtworkRef,
    /// Embedded in every track (smaller than the cover file).
    pub embedded: ArtworkRef,
}

/// An artwork image on the server. The agent fetches it over HTTP before acknowledging the command (artwork.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtworkRef {
    /// Path relative to the server origin. Fetched with `Authorization: Bearer <agent token>`.
    pub path: String,
    pub content_type: String,
    pub sha256: String,
}
