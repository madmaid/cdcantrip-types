//! Types for disc insertion, the TOC and progress.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AccurateRipPressing, DriveReport};

/// The TOC of a disc. Sector positions are LBAs (0 is the start of the program area; the MusicBrainz offset minus 150).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toc {
    pub first_track: u8,
    pub last_track: u8,
    pub tracks: Vec<TocTrack>,
    /// Start of the lead-out, i.e. the end of the last track.
    pub leadout_lba: u32,
    /// The TOC as the drive reported it, when it differs from the fields above (a disc whose later
    /// sessions hold data, such as CD-Extra: MusicBrainz leaves them out, CDDB and AccurateRip do not).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full: Option<FullToc>,
}

/// Every track of every session, and the lead-out of the last session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FullToc {
    pub tracks: Vec<TocTrack>,
    pub leadout_lba: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TocTrack {
    pub number: u8,
    pub start_lba: u32,
    /// False for a data track (CD-Extra, etc.). Data tracks are not ripped.
    #[serde(default = "yes")]
    pub is_audio: bool,
}

fn yes() -> bool {
    true
}

impl Toc {
    /// Number of sectors in the track (up to the start of the next track or the lead-out).
    #[must_use]
    pub fn track_sectors(&self, number: u8) -> Option<u32> {
        let i = self.tracks.iter().position(|t| t.number == number)?;
        let end = self
            .tracks
            .get(i + 1)
            .map_or(self.leadout_lba, |t| t.start_lba);
        end.checked_sub(self.tracks[i].start_lba)
    }

    /// Every track and the lead-out as the drive reported them (used by CDDB and AccurateRip).
    #[must_use]
    pub fn as_reported(&self) -> (&[TocTrack], u32) {
        self.full
            .as_ref()
            .map_or((self.tracks.as_slice(), self.leadout_lba), |f| {
                (f.tracks.as_slice(), f.leadout_lba)
            })
    }

    /// Numbers of the audio tracks.
    pub fn audio_track_numbers(&self) -> impl Iterator<Item = u8> + '_ {
        self.tracks.iter().filter(|t| t.is_audio).map(|t| t.number)
    }
}

/// A disc was inserted (sent only while connected; the server answers with [`crate::ServerMessage::InsertDecision`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscInserted {
    /// Provisional disc UUID issued by the agent (UUIDv7). It becomes the disc's UUID if the disc is ripped as new.
    pub disc_id: Uuid,
    pub drive: DriveReport,
    pub toc: Toc,
    pub mb_disc_id: String,
}

/// The server's decision on an inserted disc (ripping.md, "Decisions on disc insertion").
///
/// After [`InsertDecision::Hold`], the server sends another decision for the same provisional
/// `disc_id` once the user has chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InsertDecision {
    /// Rip it as a new disc.
    RipAsNew {
        /// What AccurateRip holds about this disc (empty if it is off, unreachable or does not know
        /// the disc). Used to detect the drive's offset before ripping.
        #[serde(default)]
        accuraterip: Vec<AccurateRipPressing>,
    },
    /// It matched an existing disc. Wait for the user's choice (do not rip).
    Hold,
    /// Do nothing (eject the disc).
    Ignore,
    /// Rip an existing disc of this agent again from the inserted disc (ripping.md, "Conditions
    /// and steps for ripping again"). The provisional `disc_id` is dropped.
    Rerip(Rerip),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rerip {
    /// The existing disc to rip again.
    pub disc_id: Uuid,
    /// The generation of the new rip results (one more than the last).
    pub rip_generation: u32,
    /// Tracks to rip again. `None` means every track (the agent first deletes the disc's files).
    #[serde(default)]
    pub tracks: Option<Vec<u8>>,
    /// As in [`InsertDecision::RipAsNew`].
    #[serde(default)]
    pub accuraterip: Vec<AccurateRipPressing>,
}

/// The current state of a drive ("Ripping progress" in cdcantrip's ui.md, "Home").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveStateReport {
    pub drive: DriveReport,
    #[serde(flatten)]
    pub state: DriveState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DriveState {
    /// No disc (including when the tray is open).
    NoDisc,
    /// Reading the disc (TOC, disc ID, ISRC).
    Reading,
    /// Insertion reported; waiting for the server's decision.
    AwaitingDecision { disc_id: Uuid },
    /// Matched a known disc; waiting for the user's choice (not ripping).
    Held { disc_id: Uuid },
    /// Waiting for free space in the spool.
    WaitingForSpace { disc_id: Uuid },
    /// Ripping. Track progress is sent as [`Progress`].
    Ripping { disc_id: Uuid },
    /// Ripping finished (the disc is still in the drive, e.g. it could not be ejected).
    Ripped { disc_id: Uuid },
    /// The TOC could not be read, so the disc is not ripped (ripping.md, "The TOC cannot be read").
    TocUnreadable,
    /// A disc is in the drive but will not be ripped (it was there before startup, "do nothing" was chosen, it could not be read, etc.).
    Idle,
}

/// Ripping and encoding progress. May be lost (not put in the outbox).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub disc_id: Uuid,
    #[serde(flatten)]
    pub stage: ProgressStage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum ProgressStage {
    /// Reading a track. `fraction` is the share of that track done (0 to 1).
    Rip { track_number: u8, fraction: f32 },
    /// Number of track × format encodings finished, and the total.
    Encode { done: u32, total: u32 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_state_is_flat() {
        let r = DriveStateReport {
            drive: DriveReport {
                hardware: crate::DriveHardware::default(),
                device_path: Some("/dev/sr0".into()),
            },
            state: DriveState::Ripping {
                disc_id: Uuid::nil(),
            },
        };
        let v = serde_json::to_value(crate::AgentMessage::DriveState(r.clone())).unwrap();
        assert_eq!(v["type"], "drive_state");
        assert_eq!(v["state"], "ripping");
        assert_eq!(v["disc_id"], Uuid::nil().to_string());
        assert_eq!(
            serde_json::from_value::<crate::AgentMessage>(v).unwrap(),
            crate::AgentMessage::DriveState(r)
        );
        let idle = serde_json::to_value(DriveState::Idle).unwrap();
        assert_eq!(idle, serde_json::json!({"state": "idle"}));
    }

    #[test]
    fn track_sectors() {
        let toc = Toc {
            first_track: 1,
            last_track: 2,
            tracks: vec![
                TocTrack {
                    number: 1,
                    start_lba: 0,
                    is_audio: true,
                },
                TocTrack {
                    number: 2,
                    start_lba: 1000,
                    is_audio: true,
                },
            ],
            leadout_lba: 2500,
            full: None,
        };
        assert_eq!(toc.track_sectors(1), Some(1000));
        assert_eq!(toc.track_sectors(2), Some(1500));
        assert_eq!(toc.track_sectors(3), None);
    }
}
