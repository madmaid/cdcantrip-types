//! サーバーからエージェントへの命令（architecture.md「配信の保証」節）。
//!
//! 命令は ID 付きで送り、エージェントは [`crate::AgentMessage::CommandAck`] で受領を返す。
//! 受領が返らないまま切断した命令は、再接続後に同じ ID で再送する。エージェントは処理済みの ID を
//! 記録し、同じ命令を二重に実行しない（受領だけ返し直す）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    /// タグ書込と保管先への配置（storage.md「配置」節）。
    Place(Place),
}

/// 配置の命令。パス・タグ・サイドカーの内容はサーバーが決め、エージェントはそのとおりに書く。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub disc_id: Uuid,
    pub storage_target_id: Uuid,
    pub files: Vec<PlaceFile>,
    /// ディスクルートごとの TOC・log・サイドカーの名前。
    pub disc_roots: Vec<DiscRoot>,
    /// サイドカーの内容（`written_at` とファイル一覧はエージェントが埋める）。
    pub sidecar: SidecarBase,
    /// アートワーク（M4）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork: Option<ArtworkRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceFile {
    pub track_number: u8,
    pub format: String,
    /// `pending_dir` からの相対パス（エンコード完了の報告のとおり）。
    pub source: String,
    /// 保管先ルートからの相対パス。
    pub dest: String,
    pub tags: Tags,
}

/// 書き込むタグ。サーバーが内部モデルから各形式のキーと値に変換したもの（metadata.md「書き出し」節）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "container", rename_all = "snake_case")]
pub enum Tags {
    /// FLAC。同じキーを繰り返して複数の値を書く。既存のコメントはすべて置き換える。
    VorbisComment { fields: Vec<TagField> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagField {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscRoot {
    /// 保管先ルートからの相対パス。
    pub dir: String,
    /// ディスクテンプレートを展開したファイル名（拡張子を含む）。
    pub toc_name: String,
    pub log_name: String,
    pub sidecar_name: String,
}

/// サイドカー（`{disc_template}.cdcantrip.json`）のうち、サーバーが決める部分（disc-management.md）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarBase {
    pub schema_version: u32,
    /// 作成したソフトとバージョン（例: `cdcantrip 0.1.0`）。
    pub created_by: String,
    pub disc_id: Uuid,
    #[serde(default)]
    pub mb_disc_id: Option<String>,
    /// ディスク単位のメタデータ（解決後の値。項目名 → 値のリスト）。
    pub disc: BTreeMap<String, Vec<String>>,
    pub tracks: Vec<SidecarTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarTrack {
    pub track_number: u8,
    pub metadata: BTreeMap<String, Vec<String>>,
}

/// サイドカーとして書き込む全体。エージェントが [`SidecarBase`] にファイル一覧を足して作る。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sidecar {
    #[serde(flatten)]
    pub base: SidecarBase,
    /// 書き込んだ日時（RFC 3339）。
    pub written_at: String,
    pub files: Vec<SidecarFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarFile {
    /// ディスクルートからの相対パス。
    pub path: String,
    pub track_number: u8,
    pub format: String,
    pub size_bytes: u64,
    /// 方式名 → 値。`sha256` は必須。
    pub checksums: BTreeMap<String, String>,
}

/// アートワークの原寸の画像。エージェントは受領を返す前に HTTP で取得する（artwork.md）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtworkRef {
    /// サーバーのオリジンからの相対パス。`Authorization: Bearer <エージェントトークン>` で取得する。
    pub path: String,
    pub content_type: String,
    pub sha256: String,
}
