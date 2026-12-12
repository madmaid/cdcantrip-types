//! リップ設定（ripping.md「リップ設定の同期」節）。サーバーが接続時と変更時に送り、エージェントがキャッシュする。

use serde::{Deserialize, Serialize};

use crate::DriveHardware;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RipSettings {
    /// 設定を変えるたびに増える。エージェントは Disc の登録にリップしたときのバージョンを含める。
    pub version: u32,
    /// 出力する形式。
    pub formats: Vec<OutputFormat>,
    pub accuraterip_enabled: bool,
    /// セクタ単位の読み直しの上限（cdparanoia の `-z`）。
    pub sector_retries: u32,
    /// トラックを読む回数の上限（初回を含む）。
    pub track_attempts: u32,
    /// 読み直すたびに読み出しの速度を下げるか。
    pub retry_speed_reduction: bool,
    pub encode_concurrency: u32,
    pub tag_concurrency: u32,
    pub interrupted_rip_default_action: InterruptedRipAction,
    /// ドライブごとの AccurateRip の offset（確定しているもののみ）。
    #[serde(default)]
    pub drive_offsets: Vec<DriveOffset>,
}

/// 1 つの出力形式。識別子と拡張子はサーバーが決める（encoder-settings.md「format の識別子」節）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputFormat {
    /// `format` の識別子（`flac`、`mp3-v0` 等）。
    pub format: String,
    /// 拡張子（`.` を含まない）。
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
