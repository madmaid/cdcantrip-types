//! cdcantrip のエージェントプロトコル（制御チャネル）のメッセージの型。
//!
//! 制御チャネルは WebSocket のテキストフレームで、1 フレームに 1 つの JSON を送る。
//! JSON の外枠は `{"type": "<種別>", ...種別ごとの項目}`。
//!
//! 互換性の規則（cdcantrip の `.claude/rules/implementation-plan/repositories.md`）:
//! マイナーバージョン内ではフィールドの追加のみを許し、受信側は未知のフィールドを無視する。
//! 0.x の間は互換性の規則を適用しない。

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// プロトコルのバージョン（cdcantrip-protocol のメジャーバージョンと対応させる）。
pub const PROTOCOL_VERSION: u32 = 0;

/// エージェントが送るハートビートの既定の間隔（秒）。実際の値は [`Welcome`] で受け取る。
pub const DEFAULT_HEARTBEAT_INTERVAL_SECS: u32 = 15;

/// ハートビートが何回分途絶えたらオフラインとみなすか。
pub const OFFLINE_AFTER_MISSED_HEARTBEATS: u32 = 3;

/// 再接続の待ち時間の上限（秒）。待ち時間は 1 秒から倍々に増やし、ここで頭打ちにする。
pub const MAX_RECONNECT_DELAY_SECS: u32 = 60;

/// 制御チャネルのパス（サーバーのオリジンからの相対）。認証は `Authorization: Bearer <エージェントトークン>`。
pub const AGENT_WS_PATH: &str = "/api/agent/ws";

/// サーバーからエージェントへの命令の ID。エージェントは処理済みの ID を記録し、二重に実行しない。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CommandId(pub Uuid);

/// エージェントからの報告の冪等キー。サーバーは同じキーの報告を重複として無視する（受領は返す）。
///
/// 例: Disc の登録は `disc/{disc_id}`、トラックのリップ結果は `rip/{disc_id}/{track_number}/{世代}`。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IdempotencyKey(pub String);

/// エージェント → サーバー。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentMessage {
    /// 接続直後に 1 回だけ送る。
    Hello(Hello),
    /// [`Welcome::heartbeat_interval_secs`] ごとに送る。
    Heartbeat(Heartbeat),
    /// 命令の受領。
    CommandAck { command_id: CommandId },
}

/// サーバー → エージェント。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// `hello` を受け入れた。
    Welcome(Welcome),
    /// 報告の受領。エージェントは outbox から該当の報告を削除する。
    ReportAck { key: IdempotencyKey },
    /// サーバーが接続を閉じる理由。送った直後にサーバーは接続を閉じる。
    Disconnect { reason: DisconnectReason },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol_version: u32,
    pub agent_version: String,
    /// 設定中継の暗号化に使う公開鍵。`rclone` の対応までは送らなくてよい。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_key: Option<String>,
    #[serde(default)]
    pub drives: Vec<DriveReport>,
    /// 利用可能なエンコード形式（`flac` / `mp3` / `wav` / `aiff`）。
    #[serde(default)]
    pub encoders: Vec<String>,
    #[serde(default)]
    pub storage_targets: Vec<StorageTargetReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DriveHardware {
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub revision: Option<String>,
    /// 取得できないドライブもある。USB では変換チップのシリアルのことがある。
    #[serde(default)]
    pub serial: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveReport {
    pub hardware: DriveHardware,
    /// エージェントのホスト上のデバイスパス（例: `/dev/sr0`）。
    #[serde(default)]
    pub device_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageKind {
    Filesystem,
    Rclone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageTargetReport {
    /// エージェントが保管先の作成時に発行する。
    pub id: Uuid,
    pub display_name: String,
    pub kind: StorageKind,
    #[serde(default)]
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Heartbeat {
    #[serde(default)]
    pub spool_free_bytes: Option<u64>,
    #[serde(default)]
    pub pending_dir_free_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    pub agent_id: Uuid,
    pub heartbeat_interval_secs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisconnectReason {
    /// プロトコルのバージョンが合わない。エージェントは再接続せず、更新を促す。
    IncompatibleProtocol { supported_versions: Vec<u32> },
    /// 同じエージェントの新しい接続が来たため、古い接続を閉じる。
    Replaced,
    /// `hello` より前に別のメッセージが来た等、手順の誤り。
    ProtocolViolation { detail: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hello_json_shape() {
        let msg = AgentMessage::Hello(Hello {
            protocol_version: PROTOCOL_VERSION,
            agent_version: "0.1.0".into(),
            public_key: None,
            drives: vec![DriveReport {
                hardware: DriveHardware {
                    vendor: Some("TSSTcorp".into()),
                    model: Some("CDDVDW SN-208DN".into()),
                    revision: Some("GT01".into()),
                    serial: None,
                },
                device_path: Some("/dev/sr1".into()),
            }],
            encoders: vec!["flac".into()],
            storage_targets: vec![],
        });
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(
            v,
            json!({
                "type": "hello",
                "protocol_version": 0,
                "agent_version": "0.1.0",
                "drives": [{
                    "hardware": {"vendor": "TSSTcorp", "model": "CDDVDW SN-208DN", "revision": "GT01", "serial": null},
                    "device_path": "/dev/sr1"
                }],
                "encoders": ["flac"],
                "storage_targets": []
            })
        );
        assert_eq!(serde_json::from_value::<AgentMessage>(v).unwrap(), msg);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let msg: AgentMessage = serde_json::from_value(json!({
            "type": "heartbeat",
            "spool_free_bytes": 10,
            "added_in_a_later_minor": true
        }))
        .unwrap();
        assert_eq!(
            msg,
            AgentMessage::Heartbeat(Heartbeat {
                spool_free_bytes: Some(10),
                pending_dir_free_bytes: None
            })
        );
    }

    #[test]
    fn minimal_hello_uses_defaults() {
        let msg: AgentMessage = serde_json::from_value(
            json!({"type": "hello", "protocol_version": 0, "agent_version": "x"}),
        )
        .unwrap();
        let AgentMessage::Hello(h) = msg else {
            panic!()
        };
        assert!(h.drives.is_empty() && h.encoders.is_empty() && h.public_key.is_none());
    }

    #[test]
    fn server_messages_round_trip() {
        let id = Uuid::nil();
        for msg in [
            ServerMessage::Welcome(Welcome {
                agent_id: id,
                heartbeat_interval_secs: DEFAULT_HEARTBEAT_INTERVAL_SECS,
            }),
            ServerMessage::ReportAck {
                key: IdempotencyKey("disc/x".into()),
            },
            ServerMessage::Disconnect {
                reason: DisconnectReason::IncompatibleProtocol {
                    supported_versions: vec![0],
                },
            },
            ServerMessage::Disconnect {
                reason: DisconnectReason::Replaced,
            },
        ] {
            let s = serde_json::to_string(&msg).unwrap();
            assert_eq!(serde_json::from_str::<ServerMessage>(&s).unwrap(), msg);
        }
        assert_eq!(
            serde_json::to_value(ServerMessage::Disconnect {
                reason: DisconnectReason::Replaced
            })
            .unwrap(),
            json!({"type": "disconnect", "reason": {"kind": "replaced"}})
        );
    }
}
