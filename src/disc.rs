//! ディスクの投入・TOC・進捗に関する型。

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::DriveReport;

/// ディスクの TOC。セクタの位置は LBA（プログラム領域の先頭を 0 とする。MusicBrainz の offset から 150 を引いた値）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toc {
    pub first_track: u8,
    pub last_track: u8,
    pub tracks: Vec<TocTrack>,
    /// リードアウトの開始位置。最後のトラックの終わり。
    pub leadout_lba: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TocTrack {
    pub number: u8,
    pub start_lba: u32,
    /// データトラック（CD-Extra 等）なら false。リップしない。
    #[serde(default = "yes")]
    pub is_audio: bool,
}

fn yes() -> bool {
    true
}

impl Toc {
    /// トラックのセクタ数（次のトラックの開始位置またはリードアウトまで）。
    #[must_use]
    pub fn track_sectors(&self, number: u8) -> Option<u32> {
        let i = self.tracks.iter().position(|t| t.number == number)?;
        let end = self
            .tracks
            .get(i + 1)
            .map_or(self.leadout_lba, |t| t.start_lba);
        end.checked_sub(self.tracks[i].start_lba)
    }

    /// リップするトラックの番号。
    pub fn audio_track_numbers(&self) -> impl Iterator<Item = u8> + '_ {
        self.tracks.iter().filter(|t| t.is_audio).map(|t| t.number)
    }
}

/// ディスクの投入（接続中のみ送る。サーバーは [`crate::ServerMessage::InsertDecision`] で答える）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscInserted {
    /// エージェントが発行した仮の Disc の UUID（UUIDv7）。新規としてリップすればこれが Disc の UUID になる。
    pub disc_id: Uuid,
    pub drive: DriveReport,
    /// TOC を読めなかったら None。
    #[serde(default)]
    pub toc: Option<Toc>,
    #[serde(default)]
    pub mb_disc_id: Option<String>,
}

/// ディスク投入時のサーバーの判定（ripping.md「ディスク投入時の判定」節）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InsertDecision {
    /// 新規の Disc としてリップする。
    RipAsNew,
    /// 既存の Disc と一致した。ユーザーの選択を待つ（リップしない）。
    Hold,
    /// 何もしない（ディスクを取り出す）。
    Ignore,
}

/// ドライブの今の状態（cdcantrip の ui.md「ホーム」節の「リッピングの進捗」）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveStateReport {
    pub drive: DriveReport,
    #[serde(flatten)]
    pub state: DriveState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DriveState {
    /// ディスクが入っていない（トレイが開いている場合を含む）。
    NoDisc,
    /// ディスクを読み込んでいる（TOC・Disc ID・ISRC）。
    Reading,
    /// 投入を報告し、サーバーの判定を待っている。
    AwaitingDecision { disc_id: Uuid },
    /// 既知ディスクと一致し、ユーザーの選択を待っている（リップしない）。
    Held { disc_id: Uuid },
    /// スプールの空きを待っている。
    WaitingForSpace { disc_id: Uuid },
    /// リップしている。トラックの進捗は [`Progress`] で送る。
    Ripping { disc_id: Uuid },
    /// リップを終えた（ディスクは入ったまま）。
    Ripped { disc_id: Uuid },
    /// ディスクは入っているが取り込まない（起動前から入っていた、「何もしない」、読めない等）。
    Idle,
}

/// リップ・エンコードの進捗。失われてよい（outbox に入れない）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub disc_id: Uuid,
    #[serde(flatten)]
    pub stage: ProgressStage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum ProgressStage {
    /// トラックを読み出し中。`fraction` はそのトラックの中での割合（0〜1）。
    Rip { track_number: u8, fraction: f32 },
    /// エンコードを終えたトラック × 形式の数と、全体の数。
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
        };
        assert_eq!(toc.track_sectors(1), Some(1000));
        assert_eq!(toc.track_sectors(2), Some(1500));
        assert_eq!(toc.track_sectors(3), None);
    }
}
