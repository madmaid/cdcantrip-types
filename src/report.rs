//! エージェントからの報告（architecture.md「配信の保証」節）。
//!
//! 報告はエージェントの outbox に永続化し、冪等キーを付けて発生順に送る。サーバーは
//! [`crate::ServerMessage::ReportAck`] を返し、同じキーの報告は重複として無視する。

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
    /// 報告の冪等キー。種別と対象から決まる。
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

/// Disc の登録（リップを始めるとき）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscRegistered {
    pub disc_id: Uuid,
    pub drive: DriveReport,
    /// TOC を読めなかったら None（`toc_status = failed`）。
    #[serde(default)]
    pub toc: Option<Toc>,
    #[serde(default)]
    pub mb_disc_id: Option<String>,
    /// ディスクから読んだ MCN（全桁 0 は送らない）。
    #[serde(default)]
    pub mcn: Option<String>,
    /// ディスクから読んだトラックごとの ISRC。
    #[serde(default)]
    pub isrcs: Vec<TrackIsrc>,
    pub rip_settings_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackIsrc {
    pub track_number: u8,
    pub isrc: String,
}

/// トラックのリップ結果。`rip_generation` はリップし直しのたびに増える（初回は 0）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackRipped {
    pub disc_id: Uuid,
    pub track_number: u8,
    pub rip_generation: u32,
    pub ok: bool,
    /// リッピング実装が算出する CRC（16 進）。
    #[serde(default)]
    pub crc: Option<String>,
    #[serde(default)]
    pub read_error_count: u32,
    /// トラック単位の読み直しの回数（初回を含まない）。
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

/// リップの終了（全トラックを読み終えた）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RipFinished {
    pub disc_id: Uuid,
    pub rip_generation: u32,
    pub result: StageResult,
}

/// トラック × 形式のエンコードの結果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackEncoded {
    pub disc_id: Uuid,
    pub track_number: u8,
    pub format: String,
    pub rip_generation: u32,
    pub ok: bool,
    /// `pending_dir` からの相対パス（成功時）。
    #[serde(default)]
    pub path: Option<String>,
}

/// エンコードの終了（全トラック × 全形式）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncodeFinished {
    pub disc_id: Uuid,
    pub rip_generation: u32,
    pub result: StageResult,
}

/// 配置の完了。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementFinished {
    pub command_id: CommandId,
    pub disc_id: Uuid,
    pub files: Vec<PlacedFile>,
    /// 保管先に書き込んだ log の本文。
    pub log: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedFile {
    pub track_number: u8,
    pub format: String,
    /// 保管先ルートからの相対パス。
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// 配置の失敗。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementFailed {
    pub command_id: CommandId,
    pub disc_id: Uuid,
    pub reason: PlacementFailure,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlacementFailure {
    /// 配置先に別の Disc の成果物がある（何も書き込んでいない）。
    Conflict { paths: Vec<String> },
    /// 命令が指す保管先をエージェントが持っていない。
    UnknownStorageTarget,
    /// 仮ディレクトリのファイルがない。
    MissingSource { paths: Vec<String> },
    /// タグの書き込みに失敗した。
    TagWrite { detail: String },
    /// 読み書きのエラー。
    Io { detail: String },
}
