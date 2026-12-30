//! Scanning a storage target (storage.md, "File scan"). The agent walks the target and reports what
//! it finds; the server matches it with the database.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::FailureCause;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanDirs {
    pub scan_id: Uuid,
    pub dirs: Vec<ScannedDir>,
}

/// A directory with at least one sidecar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedDir {
    /// Path relative to the storage target root (empty for the root itself).
    pub dir: String,
    /// More than one when several discs share the directory.
    pub sidecars: Vec<ScannedSidecar>,
    /// Audio files no sidecar of the directory lists, identified by their tags.
    #[serde(default)]
    pub tagged: Vec<ScannedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedSidecar {
    pub name: String,
    pub disc_id: Uuid,
    /// Album title from the sidecar, to show a disc the server does not know.
    #[serde(default)]
    pub album: Option<String>,
    /// How many files the sidecar lists.
    pub listed: u32,
    /// The listed files that are in the directory.
    pub present: Vec<ScannedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedFile {
    /// File name within the directory.
    pub name: String,
    pub disc_id: Uuid,
    pub track_number: u8,
    /// The `format` identifier (known only for files a sidecar lists).
    #[serde(default)]
    pub format: Option<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanFinished {
    pub scan_id: Uuid,
    /// Why the scan stopped, if it did not reach the end.
    #[serde(default)]
    pub error: Option<FailureCause>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}
