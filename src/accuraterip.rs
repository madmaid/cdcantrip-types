//! AccurateRip data passed between the server and the agent (accuraterip.md).
//!
//! The server looks the disc up and compares; the agent computes the CRCs and detects the offset.

use serde::{Deserialize, Serialize};

/// One record of the AccurateRip database for a disc. Different pressings and different CRC
/// versions of the same disc come as separate records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccurateRipPressing {
    /// In the order of the audio tracks.
    pub tracks: Vec<AccurateRipEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccurateRipEntry {
    /// How many rips agreed on the CRC.
    pub confidence: u8,
    /// CRC v1 or v2 of the track (the database does not tell which).
    pub crc: u32,
    /// CRC v1 of the track's 450th sector alone, for detecting the offset (0 if not recorded).
    pub offset_crc: u32,
}

/// The outcome of comparing a disc with the database, written to the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccurateRipCheck {
    pub lookup: AccurateRipLookup,
    #[serde(default)]
    pub tracks: Vec<AccurateRipTrackCheck>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccurateRipLookup {
    Found,
    NotInDatabase,
    /// The server could not reach AccurateRip.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccurateRipTrackCheck {
    pub track_number: u8,
    #[serde(default)]
    pub matched: Option<AccurateRipMatch>,
    /// What the database holds for the track.
    #[serde(default)]
    pub database: Vec<AccurateRipKnown>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccurateRipMatch {
    pub version: AccurateRipVersion,
    pub confidence: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccurateRipVersion {
    V1,
    V2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccurateRipKnown {
    /// 8 hex digits.
    pub crc: String,
    pub confidence: u8,
}
