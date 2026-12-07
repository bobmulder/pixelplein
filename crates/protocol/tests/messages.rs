//! Roundtrip and snapshot tests for every message.
//!
//! Each variant of `ClientMsg` and `ServerMsg` has a sample below. The
//! roundtrip tests check that encode → decode gives the same message; the
//! snapshot tests pin the exact JSON on the wire, so a change to the wire
//! format shows up in review (and should raise `PROTOCOL_VERSION`).

use pixelplein_protocol::*;

fn avatar(id: u32, name: &str) -> AvatarState {
    AvatarState {
        id: AvatarId(id),
        user: UserId(1000 + u64::from(id)),
        name: name.to_owned(),
        pos: TilePos::new(3, 4),
        z: 2,
        dir: Direction::SouthEast,
        gesture: None,
    }
}

/// One sample per client message, named after its tag.
fn client_samples() -> Vec<(&'static str, ClientMsg)> {
    vec![
        (
            "hello_guest",
            ClientMsg::Hello {
                version: PROTOCOL_VERSION,
                token: None,
                guest_name: Some("Tegelfan".into()),
            },
        ),
        (
            "hello_token",
            ClientMsg::Hello {
                version: PROTOCOL_VERSION,
                token: Some("abc123".into()),
                guest_name: None,
            },
        ),
        (
            "join_room",
            ClientMsg::JoinRoom {
                room_id: RoomId(1),
                password: None,
            },
        ),
        (
            "join_room_password",
            ClientMsg::JoinRoom {
                room_id: RoomId(42),
                password: Some("geheim".into()),
            },
        ),
        ("leave_room", ClientMsg::LeaveRoom),
        (
            "walk_to",
            ClientMsg::WalkTo {
                pos: TilePos::new(5, 7),
            },
        ),
        (
            "chat_say",
            ClientMsg::Chat {
                text: "Hoi allemaal!".into(),
                mode: ChatMode::Say,
            },
        ),
        (
            "chat_shout",
            ClientMsg::Chat {
                text: "HALLO".into(),
                mode: ChatMode::Shout,
            },
        ),
        (
            "chat_whisper",
            ClientMsg::Chat {
                text: "psst".into(),
                mode: ChatMode::Whisper {
                    target: AvatarId(7),
                },
            },
        ),
        (
            "gesture",
            ClientMsg::Gesture {
                kind: GestureKind::Wave,
            },
        ),
        ("ping", ClientMsg::Ping { nonce: 99 }),
    ]
}

/// One sample per server message, named after its tag.
fn server_samples() -> Vec<(&'static str, ServerMsg)> {
    let mut sitting = avatar(2, "Zitkussen");
    sitting.gesture = Some(GestureKind::Sit);
    vec![
        (
            "welcome",
            ServerMsg::Welcome {
                user: UserInfo {
                    id: UserId(1001),
                    name: "Tegelfan".into(),
                    guest: true,
                },
                protocol: PROTOCOL_VERSION,
            },
        ),
        (
            "room_snapshot",
            ServerMsg::RoomSnapshot {
                room: RoomInfo {
                    id: RoomId(1),
                    name: "Het Plein".into(),
                    description: "Iedereen is welkom.".into(),
                    max_users: 50,
                },
                layout: "x000\nd000\nx011".into(),
                avatars: vec![avatar(1, "Tegelfan"), sitting],
                items: vec![ItemState {
                    id: ItemId(9),
                    def: "kruk".into(),
                    pos: TilePos::new(2, 1),
                    z: 0,
                    rot: 2,
                }],
            },
        ),
        (
            "avatar_joined",
            ServerMsg::AvatarJoined {
                avatar: avatar(3, "Nieuwkomer"),
            },
        ),
        ("avatar_left", ServerMsg::AvatarLeft { id: AvatarId(3) }),
        (
            "avatar_moves",
            ServerMsg::AvatarMoves {
                moves: vec![
                    AvatarStep {
                        id: AvatarId(1),
                        pos: TilePos::new(4, 4),
                        z: 2,
                        dir: Direction::East,
                    },
                    AvatarStep {
                        id: AvatarId(2),
                        pos: TilePos::new(-1, 0),
                        z: 0,
                        dir: Direction::NorthWest,
                    },
                ],
            },
        ),
        (
            "avatar_gesture",
            ServerMsg::AvatarGesture {
                id: AvatarId(1),
                kind: Some(GestureKind::Dance),
            },
        ),
        (
            "avatar_gesture_end",
            ServerMsg::AvatarGesture {
                id: AvatarId(1),
                kind: None,
            },
        ),
        (
            "chat_message",
            ServerMsg::ChatMessage {
                from: AvatarId(1),
                text: "Hoi allemaal!".into(),
                mode: ChatMode::Say,
            },
        ),
        (
            "chat_message_whisper",
            ServerMsg::ChatMessage {
                from: AvatarId(1),
                text: "psst".into(),
                mode: ChatMode::Whisper {
                    target: AvatarId(2),
                },
            },
        ),
        (
            "error",
            ServerMsg::Error {
                code: ErrorCode::RateLimited,
                message: "Rustig aan, je praat te snel.".into(),
            },
        ),
        ("pong", ServerMsg::Pong { nonce: 99 }),
    ]
}

/// Exhaustive on purpose: adding a variant breaks the build here until it
/// gets a sample and a name in the list below.
fn client_kind(msg: &ClientMsg) -> &'static str {
    match msg {
        ClientMsg::Hello { .. } => "hello",
        ClientMsg::JoinRoom { .. } => "join_room",
        ClientMsg::LeaveRoom => "leave_room",
        ClientMsg::WalkTo { .. } => "walk_to",
        ClientMsg::Chat { .. } => "chat",
        ClientMsg::Gesture { .. } => "gesture",
        ClientMsg::Ping { .. } => "ping",
    }
}
const CLIENT_KINDS: &[&str] = &[
    "hello",
    "join_room",
    "leave_room",
    "walk_to",
    "chat",
    "gesture",
    "ping",
];

fn server_kind(msg: &ServerMsg) -> &'static str {
    match msg {
        ServerMsg::Welcome { .. } => "welcome",
        ServerMsg::RoomSnapshot { .. } => "room_snapshot",
        ServerMsg::AvatarJoined { .. } => "avatar_joined",
        ServerMsg::AvatarLeft { .. } => "avatar_left",
        ServerMsg::AvatarMoves { .. } => "avatar_moves",
        ServerMsg::AvatarGesture { .. } => "avatar_gesture",
        ServerMsg::ChatMessage { .. } => "chat_message",
        ServerMsg::Error { .. } => "error",
        ServerMsg::Pong { .. } => "pong",
    }
}
const SERVER_KINDS: &[&str] = &[
    "welcome",
    "room_snapshot",
    "avatar_joined",
    "avatar_left",
    "avatar_moves",
    "avatar_gesture",
    "chat_message",
    "error",
    "pong",
];

#[test]
fn every_client_message_has_a_sample() {
    for kind in CLIENT_KINDS {
        assert!(
            client_samples()
                .iter()
                .any(|(_, m)| client_kind(m) == *kind),
            "no sample for client message {kind}"
        );
    }
}

#[test]
fn every_server_message_has_a_sample() {
    for kind in SERVER_KINDS {
        assert!(
            server_samples()
                .iter()
                .any(|(_, m)| server_kind(m) == *kind),
            "no sample for server message {kind}"
        );
    }
}

#[test]
fn tag_on_the_wire_matches_kind() {
    for (_, msg) in client_samples() {
        let value: serde_json::Value = serde_json::from_str(&encode(&msg)).expect("valid json");
        assert_eq!(value["t"], client_kind(&msg));
    }
    for (_, msg) in server_samples() {
        let value: serde_json::Value = serde_json::from_str(&encode(&msg)).expect("valid json");
        assert_eq!(value["t"], server_kind(&msg));
    }
}

#[test]
fn client_messages_roundtrip() {
    for (name, msg) in client_samples() {
        let frame = encode(&msg);
        let back: ClientMsg = decode(&frame).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back, msg, "{name}");
    }
}

#[test]
fn server_messages_roundtrip() {
    for (name, msg) in server_samples() {
        let frame = encode(&msg);
        let back: ServerMsg = decode(&frame).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back, msg, "{name}");
    }
}

#[test]
fn client_wire_format() {
    for (name, msg) in client_samples() {
        insta::assert_snapshot!(format!("client_{name}"), encode(&msg));
    }
}

#[test]
fn server_wire_format() {
    for (name, msg) in server_samples() {
        insta::assert_snapshot!(format!("server_{name}"), encode(&msg));
    }
}

#[test]
fn optional_fields_may_be_left_out() {
    let msg: ClientMsg = decode(r#"{"t":"hello","version":1}"#).expect("decodes");
    assert_eq!(
        msg,
        ClientMsg::Hello {
            version: 1,
            token: None,
            guest_name: None
        }
    );
    let msg: ServerMsg = decode(
        r#"{"t":"room_snapshot","room":{"id":1,"name":"P","max_users":5},"layout":"d0","avatars":[]}"#,
    )
    .expect("decodes");
    let ServerMsg::RoomSnapshot { room, items, .. } = msg else {
        panic!("wrong variant");
    };
    assert!(room.description.is_empty());
    assert!(items.is_empty());
}

#[test]
fn unknown_type_is_refused() {
    let err = decode::<ClientMsg>(r#"{"t":"teleport","pos":{"x":1,"y":1}}"#).expect_err("refused");
    assert!(matches!(err, DecodeError::Invalid(_)), "{err}");
}

#[test]
fn server_messages_are_not_client_messages() {
    let frame = encode(&ServerMsg::Pong { nonce: 1 });
    assert!(decode::<ClientMsg>(&frame).is_err());
}

#[test]
fn missing_tag_or_field_is_refused() {
    assert!(decode::<ClientMsg>(r#"{"nonce":1}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"walk_to"}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"walk_to","pos":{"x":1}}"#).is_err());
}

#[test]
fn wrong_types_and_ranges_are_refused() {
    // x is an i16 on the wire too.
    assert!(decode::<ClientMsg>(r#"{"t":"walk_to","pos":{"x":40000,"y":1}}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"ping","nonce":-1}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"gesture","kind":"backflip"}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"chat","text":"hoi","mode":{"kind":"whisper"}}"#).is_err());
}

#[test]
fn malformed_json_is_refused() {
    for frame in [
        "",
        "{",
        "null",
        "[]",
        "\"ping\"",
        r#"{"t":"ping","nonce":1"#,
    ] {
        assert!(decode::<ClientMsg>(frame).is_err(), "{frame:?}");
    }
}

#[test]
fn oversized_frame_is_refused_before_parsing() {
    let text = "a".repeat(MAX_FRAME_BYTES);
    let frame = encode(&ClientMsg::Chat {
        text,
        mode: ChatMode::Say,
    });
    assert_eq!(
        decode::<ClientMsg>(&frame),
        Err(DecodeError::TooLarge { bytes: frame.len() })
    );
}

#[test]
fn full_room_snapshot_fits_in_a_frame() {
    // 50 visitors (the largest Pleinplek) with long names on a 32×32 floor.
    let layout = vec!["0".repeat(32); 32].join("\n");
    let avatars = (0..50).map(|i| avatar(i, "Zestienletters__")).collect();
    let frame = encode(&ServerMsg::RoomSnapshot {
        room: RoomInfo {
            id: RoomId(1),
            name: "Het Plein".into(),
            description: "x".repeat(200),
            max_users: 50,
        },
        layout,
        avatars,
        items: Vec::new(),
    });
    assert!(frame.len() < MAX_FRAME_BYTES / 2, "{} bytes", frame.len());
}
