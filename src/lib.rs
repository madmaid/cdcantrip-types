//! cdcantrip のエージェントプロトコル（制御チャネル）のメッセージの型。
//!
//! 制御チャネルは WebSocket のテキストフレームで、1 フレームに 1 つの JSON を送る。
//! JSON の外枠は `{"type": "<種別>", ...種別ごとの項目}`。
//!
//! 互換性の規則（cdcantrip の `.claude/rules/implementation-plan/repositories.md`）:
//! マイナーバージョン内ではフィールドの追加のみを許し、受信側は未知のフィールドを無視する。
//! 0.x の間は互換性の規則を適用しない。

mod command;
mod disc;
mod report;
mod settings;

pub use command::*;
pub use disc::*;
pub use report::*;
pub use settings::*;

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
#[allow(clippy::large_enum_variant)] // 受け取ってすぐ処理する。大きさは問題にならない
pub enum AgentMessage {
    /// 接続直後に 1 回だけ送る。
    Hello(Hello),
    /// [`Welcome::heartbeat_interval_secs`] ごとに送る。
    Heartbeat(Heartbeat),
    /// 命令の受領。
    CommandAck { command_id: CommandId },
    /// 接続しているドライブが変わった（USB の抜き差し等）。その時点の全ドライブを送る。
    Drives { drives: Vec<DriveReport> },
    /// ディスクの投入。サーバーの判定を求める（接続中のみ）。
    DiscInserted(DiscInserted),
    /// ディスクが取り出された。
    DiscRemoved { drive: DriveReport },
    /// ドライブの状態が変わった（失われてよい）。
    DriveState(DriveStateReport),
    /// 進捗（失われてよい）。
    Progress(Progress),
    /// outbox からの報告。冪等キーは [`Report::key`] で決まる。
    Report { report: Report },
}

/// サーバー → エージェント。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // 受け取ってすぐ処理する。大きさは問題にならない
pub enum ServerMessage {
    /// `hello` を受け入れた。
    Welcome(Welcome),
    /// 報告の受領。エージェントは outbox から該当の報告を削除する。
    ReportAck { key: IdempotencyKey },
    /// 報告を受け付けない（送り直しても結果は変わらない）。エージェントは outbox から削除し、記録を残す。
    ReportRejected {
        key: IdempotencyKey,
        code: ErrorCode,
        #[serde(default)]
        detail: String,
    },
    /// リップ設定。`welcome` の直後と、設定が変わったときに送る。
    RipSettings(RipSettings),
    /// ディスク投入時の判定。
    InsertDecision {
        disc_id: Uuid,
        decision: InsertDecision,
    },
    /// 命令。エージェントは `command_ack` を返す。
    Command { id: CommandId, command: Command },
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
    /// 全ドライブの今の状態。
    #[serde(default)]
    pub drive_states: Vec<DriveStateReport>,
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

/// エラーコード。言語によらない識別子で、表示用の文言はクライアントが作る。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// 報告が指す Disc がない（登録前の報告等）。
    UnknownDisc,
    /// 報告が指す Disc・命令が、このエージェントのものでない。
    NotOwned,
    /// Disc は削除された（エージェントは破棄の命令を待つ）。
    DiscDeleted,
    /// 報告の内容が不正。
    Invalid,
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
            drive_states: vec![],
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
                "storage_targets": [],
                "drive_states": []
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

#[cfg(test)]
mod m1_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn report_envelope_shape_and_key() {
        let report = Report::TrackRipped(TrackRipped {
            disc_id: Uuid::nil(),
            track_number: 3,
            rip_generation: 0,
            ok: true,
            crc: Some("deadbeef".into()),
            read_error_count: 0,
            retry_count: 0,
            accuraterip_v1_crc: None,
            accuraterip_v2_crc: None,
        });
        assert_eq!(
            report.key().0,
            "rip/00000000-0000-0000-0000-000000000000/3/0"
        );
        let msg = AgentMessage::Report { report };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["type"], "report");
        assert_eq!(v["report"]["kind"], "track_ripped");
        assert_eq!(serde_json::from_value::<AgentMessage>(v).unwrap(), msg);
    }

    #[test]
    fn command_round_trip() {
        let msg = ServerMessage::Command {
            id: CommandId(Uuid::nil()),
            command: Command::Place(Place {
                disc_id: Uuid::nil(),
                storage_target_id: Uuid::nil(),
                files: vec![PlaceFile {
                    track_number: 1,
                    format: "flac".into(),
                    source: "d/01.flac".into(),
                    dest: "A/B/01 - T.flac".into(),
                    tags: Tags::VorbisComment {
                        fields: vec![TagField {
                            key: "TITLE".into(),
                            value: "T".into(),
                        }],
                    },
                }],
                disc_roots: vec![DiscRoot {
                    dir: "A/B".into(),
                    toc_name: "A - B.toc".into(),
                    log_name: "A - B.log".into(),
                    sidecar_name: "A - B.cdcantrip.json".into(),
                }],
                sidecar: SidecarBase {
                    schema_version: 1,
                    created_by: "cdcantrip 0.1.0".into(),
                    disc_id: Uuid::nil(),
                    mb_disc_id: None,
                    disc: Default::default(),
                    tracks: vec![],
                },
                artwork: None,
            }),
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["command"]["kind"], "place");
        assert_eq!(
            v["command"]["files"][0]["tags"]["container"],
            "vorbis_comment"
        );
        assert_eq!(serde_json::from_value::<ServerMessage>(v).unwrap(), msg);
    }

    #[test]
    fn settings_and_decision_shapes() {
        let s = ServerMessage::RipSettings(RipSettings {
            version: 1,
            formats: vec![OutputFormat {
                format: "flac".into(),
                extension: "flac".into(),
                encoder: EncoderParams::Flac {
                    compression_level: 5,
                },
            }],
            accuraterip_enabled: true,
            sector_retries: 20,
            track_attempts: 5,
            retry_speed_reduction: true,
            encode_concurrency: 2,
            tag_concurrency: 1,
            interrupted_rip_default_action: InterruptedRipAction::Prompt,
            drive_offsets: vec![],
        });
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["formats"][0]["encoder"]["encoder"], "flac");
        assert_eq!(serde_json::from_value::<ServerMessage>(v).unwrap(), s);

        let d = ServerMessage::InsertDecision {
            disc_id: Uuid::nil(),
            decision: InsertDecision::RipAsNew,
        };
        assert_eq!(
            serde_json::to_value(&d).unwrap(),
            json!({"type": "insert_decision", "disc_id": Uuid::nil(), "decision": {"kind": "rip_as_new"}})
        );
    }

    #[test]
    fn progress_is_flat() {
        let p = AgentMessage::Progress(Progress {
            disc_id: Uuid::nil(),
            stage: ProgressStage::Rip {
                track_number: 2,
                fraction: 0.5,
            },
        });
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["stage"], "rip");
        assert_eq!(v["track_number"], 2);
        assert_eq!(serde_json::from_value::<AgentMessage>(v).unwrap(), p);
    }

    #[test]
    fn sidecar_flattens_base() {
        let sc = Sidecar {
            base: SidecarBase {
                schema_version: 1,
                created_by: "x".into(),
                disc_id: Uuid::nil(),
                mb_disc_id: None,
                disc: Default::default(),
                tracks: vec![],
            },
            written_at: "2026-12-12T00:00:00Z".into(),
            files: vec![],
        };
        let v = serde_json::to_value(&sc).unwrap();
        assert_eq!(v["schema_version"], 1);
        assert_eq!(v["written_at"], "2026-12-12T00:00:00Z");
    }
}
