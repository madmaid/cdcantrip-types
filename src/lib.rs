//! Message types of the cdcantrip agent protocol (the control channel).
//!
//! The control channel uses WebSocket text frames, one JSON value per frame.
//! The outer shape of the JSON is `{"type": "<kind>", ...fields of that kind}`.
//!
//! Compatibility rules (`.claude/rules/implementation-plan/repositories.md` in cdcantrip):
//! within a minor version only fields may be added, and receivers ignore unknown fields.
//! The rules do not apply while the version is 0.x.

mod accuraterip;
mod command;
mod disc;
mod report;
mod scan;
mod settings;

pub use accuraterip::*;
pub use command::*;
pub use disc::*;
pub use report::*;
pub use scan::*;
pub use settings::*;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The protocol version (matches the major version of cdcantrip-types).
pub const PROTOCOL_VERSION: u32 = 0;

/// Default heartbeat interval of the agent (seconds). The actual value comes in [`Welcome`].
pub const DEFAULT_HEARTBEAT_INTERVAL_SECS: u32 = 15;

/// How many missed heartbeats mean the agent is offline.
pub const OFFLINE_AFTER_MISSED_HEARTBEATS: u32 = 3;

/// Upper limit of the reconnect delay (seconds). The delay starts at 1 second and doubles up to this limit.
pub const MAX_RECONNECT_DELAY_SECS: u32 = 60;

/// In [`Hello::capabilities`]: the agent knows [`Command::Retag`].
pub const CAPABILITY_RETAG: &str = "retag";

/// In [`Hello::capabilities`]: the agent knows [`Command::Replace`].
pub const CAPABILITY_REPLACE: &str = "replace";

/// Path of the control channel (relative to the server origin). Authenticated with `Authorization: Bearer <agent token>`.
pub const AGENT_WS_PATH: &str = "/api/agent/ws";

/// ID of a command from the server to the agent. The agent records processed IDs and never runs one twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CommandId(pub Uuid);

/// Idempotency key of an agent report. The server ignores a report whose key it has seen (it still acknowledges it).
///
/// E.g. registering a disc is `disc/{disc_id}`, a track's rip result is `rip/{disc_id}/{track_number}/{generation}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IdempotencyKey(pub String);

/// Agent → server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // Handled as soon as it is received, so the size does not matter
pub enum AgentMessage {
    /// Sent once, right after connecting.
    Hello(Hello),
    /// Sent every [`Welcome::heartbeat_interval_secs`].
    Heartbeat(Heartbeat),
    /// Acknowledges a command.
    CommandAck { command_id: CommandId },
    /// The connected drives changed (USB plugged or unplugged, etc.). Sends every drive at that moment.
    Drives { drives: Vec<DriveReport> },
    /// A disc was inserted. Asks the server for a decision (only while connected).
    DiscInserted(DiscInserted),
    /// A disc was ejected.
    DiscRemoved { drive: DriveReport },
    /// A drive's state changed (may be lost).
    DriveState(DriveStateReport),
    /// Progress (may be lost).
    Progress(Progress),
    /// A report from the outbox. Its idempotency key comes from [`Report::key`].
    Report { report: Report },
    /// What the agent holds (sent after `welcome` and when asked). Used for the consistency check
    /// (ripping.md, "Consistency check").
    Inventory(Inventory),
    /// The result of [`ServerMessage::Eject`].
    EjectResult {
        drive: DriveReport,
        ok: bool,
        /// Why it failed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cause: Option<FailureCause>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        detail: String,
    },
    /// Directories found by a scan, in batches.
    ScanDirs(ScanDirs),
    /// A scan ended. Results of a scan are not resent: if the connection drops, scan again.
    ScanFinished(ScanFinished),
}

impl AgentMessage {
    /// Removes the text of errors, and keeps their kinds.
    #[must_use]
    pub fn without_details(mut self) -> Self {
        match &mut self {
            Self::EjectResult { detail, .. } | Self::ScanFinished(ScanFinished { detail, .. }) => {
                detail.clear();
            }
            Self::Report {
                report: Report::PlacementFailed(r) | Report::RetagFailed(r),
            } => r.reason.clear_detail(),
            _ => {}
        }
        self
    }
}

/// Server → agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // Handled as soon as it is received, so the size does not matter
pub enum ServerMessage {
    /// The `hello` was accepted.
    Welcome(Welcome),
    /// Acknowledges a report. The agent removes it from the outbox.
    ReportAck { key: IdempotencyKey },
    /// The report is rejected (resending would give the same result). The agent removes it from the outbox and keeps a record.
    ReportRejected {
        key: IdempotencyKey,
        code: ErrorCode,
        #[serde(default)]
        detail: String,
    },
    /// Rip settings. Sent right after `welcome` and whenever the settings change.
    RipSettings(RipSettings),
    /// The decision on an inserted disc.
    InsertDecision {
        disc_id: Uuid,
        decision: InsertDecision,
    },
    /// A command. The agent answers with `command_ack`.
    Command { id: CommandId, command: Command },
    /// Why the server is closing the connection. The server closes it right after sending this.
    Disconnect { reason: DisconnectReason },
    /// Eject the disc in the drive now. Not resent: sent only while the agent is connected.
    Eject { drive: DriveReport },
    /// Send an [`AgentMessage::Inventory`].
    RequestInventory,
    /// Scan a storage target for sidecars (storage.md, "File scan"). Not resent.
    Scan {
        scan_id: Uuid,
        storage_target_id: Uuid,
    },
    /// Put every report about the disc in the outbox again (the server lost them, e.g. its
    /// database was restored from a backup).
    Resync { disc_id: Uuid },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Inventory {
    /// Discs being processed (from insertion until placement or discard).
    pub discs: Vec<InventoryDisc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryDisc {
    pub disc_id: Uuid,
    pub rip_generation: u32,
    /// The rip was interrupted and waits for the disc.
    #[serde(default)]
    pub awaiting_reinsert: bool,
    pub tracks: Vec<InventoryTrack>,
    /// Encoded files in the pending directory.
    #[serde(default)]
    pub encoded: Vec<InventoryFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryTrack {
    pub number: u8,
    pub state: TrackRipState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackRipState {
    Pending,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryFile {
    pub track_number: u8,
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol_version: u32,
    pub agent_version: String,
    /// Public key used to encrypt relayed settings. May be omitted until `rclone` is supported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_key: Option<String>,
    #[serde(default)]
    pub drives: Vec<DriveReport>,
    /// Available encoding formats (`flac` / `mp3` / `wav` / `aiff`).
    #[serde(default)]
    pub encoders: Vec<String>,
    #[serde(default)]
    pub storage_targets: Vec<StorageTargetReport>,
    /// The current state of every drive.
    #[serde(default)]
    pub drive_states: Vec<DriveStateReport>,
    /// What the agent can do beyond the first version of the protocol. The server does not send it
    /// anything that is missing here.
    #[serde(default)]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DriveHardware {
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub revision: Option<String>,
    /// Some drives do not report one. Over USB it may be the serial of the bridge chip.
    #[serde(default)]
    pub serial: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveReport {
    pub hardware: DriveHardware,
    /// Device path on the agent's host (e.g. `/dev/sr0`).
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
    /// Issued by the agent when it creates the storage target.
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
    /// Ripping or encoding is paused until space frees up (architecture.md, "Spool space").
    #[serde(default)]
    pub paused_for_space: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    pub agent_id: Uuid,
    pub heartbeat_interval_secs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisconnectReason {
    /// The protocol versions do not match. The agent does not reconnect and asks to be updated.
    IncompatibleProtocol { supported_versions: Vec<u32> },
    /// A newer connection from the same agent arrived, so the old one is closed.
    Replaced,
    /// Protocol violation, e.g. another message arrived before `hello`.
    ProtocolViolation { detail: String },
}

/// Error codes: language-independent identifiers. Clients build the text shown to users.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The disc named in the report does not exist (e.g. a report before registration).
    UnknownDisc,
    /// The disc or command named in the report does not belong to this agent.
    NotOwned,
    /// The disc was deleted (the agent should wait for the discard command).
    DiscDeleted,
    /// The report content is invalid.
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
            capabilities: vec![CAPABILITY_RETAG.into()],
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
                "drive_states": [],
                "capabilities": ["retag"]
            })
        );
        assert_eq!(serde_json::from_value::<AgentMessage>(v).unwrap(), msg);
    }

    #[test]
    fn details_can_be_removed() {
        let failed = |detail: &str| AgentMessage::Report {
            report: Report::PlacementFailed(PlacementFailed {
                command_id: CommandId(Uuid::nil()),
                disc_id: Uuid::nil(),
                reason: PlacementFailure::Io {
                    cause: FailureCause::NoSpace,
                    detail: detail.into(),
                },
            }),
        };
        assert_eq!(failed("copy /home/x: full").without_details(), failed(""));
        let v = serde_json::to_value(failed("")).unwrap();
        assert_eq!(
            v["report"]["reason"],
            json!({"kind": "io", "cause": "no_space", "detail": ""})
        );
    }

    #[test]
    fn failures_of_older_agents_have_an_unknown_cause() {
        let reason: PlacementFailure =
            serde_json::from_value(json!({"kind": "io", "detail": "text"})).unwrap();
        assert_eq!(
            reason,
            PlacementFailure::Io {
                cause: FailureCause::Other,
                detail: "text".into()
            }
        );
        // They sent the text itself, which is dropped
        let scan: ScanFinished =
            serde_json::from_value(json!({"scan_id": Uuid::nil(), "error": "read /home/x"}))
                .unwrap();
        assert_eq!(scan.error, Some(FailureCause::Other));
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
                pending_dir_free_bytes: None,
                paused_for_space: false,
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
                    artwork_name: None,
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
                accuraterip: None,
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
    fn retag_round_trip() {
        let root = |dir: &str| DiscRoot {
            dir: dir.into(),
            toc_name: "A.toc".into(),
            log_name: "A.log".into(),
            sidecar_name: "A.cdcantrip.json".into(),
            artwork_name: Some("cover.jpg".into()),
        };
        let msg = ServerMessage::Command {
            id: CommandId(Uuid::nil()),
            command: Command::Retag(Retag {
                disc_id: Uuid::nil(),
                storage_target_id: Uuid::nil(),
                files: vec![RetagFile {
                    track_number: 1,
                    format: "flac".into(),
                    path: "A/B/01 - T.flac".into(),
                    dest: "A/C/01 - T.flac".into(),
                    tags: Tags::VorbisComment { fields: vec![] },
                }],
                disc_roots: vec![RetagRoot {
                    from: root("A/B"),
                    to: root("A/C"),
                }],
                sidecar: SidecarBase {
                    schema_version: 1,
                    created_by: "cdcantrip 0.1.0".into(),
                    disc_id: Uuid::nil(),
                    mb_disc_id: None,
                    disc: Default::default(),
                    tracks: vec![],
                },
            }),
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["command"]["kind"], "retag");
        assert_eq!(serde_json::from_value::<ServerMessage>(v).unwrap(), msg);
        let report = Report::RetagFinished(RetagFinished {
            command_id: CommandId(Uuid::nil()),
            disc_id: Uuid::nil(),
            files: vec![],
        });
        assert_eq!(
            report.key().0,
            "command/00000000-0000-0000-0000-000000000000/finished"
        );
    }

    #[test]
    fn replace_round_trip() {
        let root = DiscRoot {
            dir: "A/B".into(),
            toc_name: "A.toc".into(),
            log_name: "A.log".into(),
            sidecar_name: "A.cdcantrip.json".into(),
            artwork_name: Some("cover.jpg".into()),
        };
        let msg = ServerMessage::Command {
            id: CommandId(Uuid::nil()),
            command: Command::Replace(Replace {
                disc_id: Uuid::nil(),
                rip_id: Uuid::max(),
                storage_target_id: Uuid::nil(),
                files: vec![PlaceFile {
                    track_number: 1,
                    format: "flac".into(),
                    source: "r/01.flac".into(),
                    dest: "A/B/01 - T.flac".into(),
                    tags: Tags::VorbisComment { fields: vec![] },
                }],
                disc_roots: vec![root.clone()],
                old_files: vec![OldFile {
                    track_number: 1,
                    path: "A/B/01 - T.mp3".into(),
                }],
                old_roots: vec![root],
                sidecar: SidecarBase {
                    schema_version: 1,
                    created_by: "cdcantrip 0.1.0".into(),
                    disc_id: Uuid::nil(),
                    mb_disc_id: None,
                    disc: Default::default(),
                    tracks: vec![],
                },
                accuraterip: None,
            }),
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["command"]["kind"], "replace");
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
            send_error_details: false,
        });
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["formats"][0]["encoder"]["encoder"], "flac");
        assert_eq!(serde_json::from_value::<ServerMessage>(v).unwrap(), s);

        let d = ServerMessage::InsertDecision {
            disc_id: Uuid::nil(),
            decision: InsertDecision::RipAsNew {
                accuraterip: Vec::new(),
            },
        };
        assert_eq!(
            serde_json::to_value(&d).unwrap(),
            json!({"type": "insert_decision", "disc_id": Uuid::nil(), "decision": {"kind": "rip_as_new", "accuraterip": []}})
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

#[cfg(test)]
mod m3_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rerip_decision_shape() {
        let msg = ServerMessage::InsertDecision {
            disc_id: Uuid::nil(),
            decision: InsertDecision::Rerip(Rerip {
                disc_id: Uuid::nil(),
                rip_generation: 2,
                tracks: Some(vec![3]),
                accuraterip: Vec::new(),
            }),
        };
        let v = serde_json::to_value(&msg).unwrap();
        assert_eq!(v["decision"]["kind"], "rerip");
        assert_eq!(v["decision"]["tracks"], json!([3]));
        let back: ServerMessage = serde_json::from_value(v).unwrap();
        assert_eq!(back, msg);
    }

    #[test]
    fn new_commands_round_trip() {
        for command in [
            Command::Discard {
                disc_id: Uuid::nil(),
            },
            Command::SettleInterrupted {
                disc_id: Uuid::nil(),
                result: SettleResult::PartiallyDone,
            },
        ] {
            let msg = ServerMessage::Command {
                id: CommandId(Uuid::nil()),
                command,
            };
            let s = serde_json::to_string(&msg).unwrap();
            assert_eq!(serde_json::from_str::<ServerMessage>(&s).unwrap(), msg);
        }
    }

    #[test]
    fn rip_finished_without_eject_failed_still_parses() {
        let r: RipFinished = serde_json::from_value(json!({
            "disc_id": Uuid::nil(),
            "rip_generation": 0,
            "result": "done",
        }))
        .unwrap();
        assert!(!r.eject_failed);
    }

    #[test]
    fn new_report_keys_differ() {
        let a = Report::RipInterrupted(RipInterrupted {
            disc_id: Uuid::nil(),
            interruption: 1,
        });
        let b = Report::RipInterrupted(RipInterrupted {
            disc_id: Uuid::nil(),
            interruption: 2,
        });
        assert_ne!(a.key(), b.key());
    }

    #[test]
    fn inventory_and_heartbeat_round_trip() {
        let msg = AgentMessage::Inventory(Inventory {
            discs: vec![InventoryDisc {
                disc_id: Uuid::nil(),
                rip_generation: 0,
                awaiting_reinsert: true,
                tracks: vec![InventoryTrack {
                    number: 1,
                    state: TrackRipState::Done,
                }],
                encoded: vec![InventoryFile {
                    track_number: 1,
                    format: "flac".into(),
                }],
            }],
        });
        let s = serde_json::to_string(&msg).unwrap();
        assert_eq!(serde_json::from_str::<AgentMessage>(&s).unwrap(), msg);
        let hb: Heartbeat = serde_json::from_value(json!({})).unwrap();
        assert!(!hb.paused_for_space);
    }

    #[test]
    fn id3_tags_and_accuraterip_round_trip() {
        let tags = Tags::Id3 {
            version: Id3Version::V24,
            frames: vec![
                Id3Frame::Text {
                    id: "TIT2".into(),
                    values: vec!["a".into(), "b".into()],
                },
                Id3Frame::People {
                    id: "TIPL".into(),
                    people: vec![("arranger".into(), "x".into())],
                },
            ],
        };
        let v = serde_json::to_value(&tags).unwrap();
        assert_eq!(v["container"], "id3");
        assert_eq!(v["version"], "v2.4");
        assert_eq!(v["frames"][0]["frame"], "text");
        assert_eq!(serde_json::from_value::<Tags>(v).unwrap(), tags);

        // The decision may come without AccurateRip data
        let d: InsertDecision = serde_json::from_value(json!({"kind": "rip_as_new"})).unwrap();
        assert_eq!(
            d,
            InsertDecision::RipAsNew {
                accuraterip: Vec::new()
            }
        );
    }
}
