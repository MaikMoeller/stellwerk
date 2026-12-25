use super::*;

#[test]
fn a_status_from_an_older_agent_cannot_update() {
    let status: Status = serde_json::from_str(r#"{"folders":[]}"#).unwrap();
    assert!(!status.can_update);
    assert!(!status.can_explain);
}

#[test]
fn messages_carry_their_type() {
    let json = serde_json::to_string(&ServerMessage::Challenge { nonce: "n".into() }).unwrap();
    assert_eq!(json, r#"{"type":"challenge","nonce":"n"}"#);

    let state = ServerMessage::DesiredState(DesiredState::default());
    let json = serde_json::to_string(&state).unwrap();
    assert!(
        json.starts_with(r#"{"type":"desiredState","revision":0"#),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<ServerMessage>(&json).unwrap(), state);

    let applied = AgentMessage::Applied(Applied {
        revision: 3,
        errors: vec![],
        replaced_ignores: vec![],
    });
    let json = serde_json::to_string(&applied).unwrap();
    // Genau das schicken auch Agenten bis v0.5.1.
    assert_eq!(json, r#"{"type":"applied","revision":3,"errors":[]}"#);
    assert_eq!(
        serde_json::from_str::<AgentMessage>(&json).unwrap(),
        applied
    );
}

#[test]
fn browsing_carries_the_request_id() {
    let json = serde_json::to_string(&ServerMessage::Browse {
        id: 7,
        path: String::new(),
    })
    .unwrap();
    assert_eq!(json, r#"{"type":"browse","id":7,"path":""}"#);

    let failed = AgentMessage::Listing {
        id: 7,
        result: Err("permission denied".into()),
    };
    let json = serde_json::to_string(&failed).unwrap();
    assert_eq!(
        json,
        r#"{"type":"listing","id":7,"result":{"Err":"permission denied"}}"#
    );
    assert_eq!(serde_json::from_str::<AgentMessage>(&json).unwrap(), failed);

    let listed = AgentMessage::Listing {
        id: 8,
        result: Ok(Directory {
            path: "/home/a".into(),
            parent: Some("/home".into()),
            dirs: vec![Entry {
                name: "Fotos".into(),
                path: "/home/a/Fotos".into(),
            }],
            home: Some("/home/a".into()),
            roots: vec!["/".into()],
        }),
    };
    let json = serde_json::to_string(&listed).unwrap();
    assert_eq!(serde_json::from_str::<AgentMessage>(&json).unwrap(), listed);
}

#[test]
fn searching_carries_the_request_id() {
    let json = serde_json::to_string(&ServerMessage::Search {
        id: 9,
        path: String::new(),
        query: "game of thrones".into(),
    })
    .unwrap();
    assert_eq!(
        json,
        r#"{"type":"search","id":9,"path":"","query":"game of thrones"}"#
    );

    let found = AgentMessage::Matches {
        id: 9,
        result: Ok(Matches {
            root: "/home/a".into(),
            dirs: vec![Entry {
                name: "Game.of.Thrones".into(),
                path: "/home/a/Serien/Game.of.Thrones".into(),
            }],
            truncated: false,
        }),
    };
    let json = serde_json::to_string(&found).unwrap();
    assert!(json.starts_with(r#"{"type":"matches","id":9,"#), "{json}");
    assert_eq!(serde_json::from_str::<AgentMessage>(&json).unwrap(), found);
}

#[test]
fn a_hello_with_fields_unknown_here_still_reads() {
    // Agents up to v0.1.1 sent `applied_revision`, which nothing read.
    let json = r#"{"type":"hello","public_key":"k","signature":"s","name":"laptop",
            "os":"linux","agent_version":"0.1.1","syncthing_version":"v2",
            "syncthing_id":"ID","applied_revision":7}"#;
    let AgentMessage::Hello(hello) = serde_json::from_str(json).unwrap() else {
        panic!("not a hello");
    };
    assert_eq!(hello.name, "laptop");
    assert_eq!(hello.enrollment_code, None);
}

#[test]
fn fingerprints_are_short_and_stable() {
    let a = fingerprint("key-a");
    assert_eq!(a.len(), 19);
    assert_eq!(a.split('-').count(), 4);
    assert!(
        a.chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_lowercase())
    );
    assert_eq!(a, fingerprint("key-a"));
    assert_ne!(a, fingerprint("key-b"));
}

#[test]
fn waiting_carries_the_fingerprint() {
    let json = serde_json::to_string(&ServerMessage::Waiting {
        fingerprint: "AB".into(),
    })
    .unwrap();
    assert_eq!(json, r#"{"type":"waiting","fingerprint":"AB"}"#);
}

fn hello() -> Hello {
    Hello {
        public_key: "key".into(),
        signature: String::new(),
        enrollment_code: Some("K7Q2-MX9P-41TZ".into()),
        name: "laptop".into(),
        os: "linux".into(),
        agent_version: "0.1.1".into(),
        syncthing_version: "v2.1.6".into(),
        syncthing_id: DeviceId::new("AAAA"),
    }
}

#[test]
fn the_payload_is_prefixed_and_covers_the_hello() {
    assert_eq!(
        hello_payload("n", &hello()),
        b"stellwerk-agent-auth-v2:1:n3:key14:K7Q2-MX9P-41TZ6:laptop5:linux5:0.1.16:v2.1.64:AAAA"
    );
    let signed = Hello {
        signature: "sig".into(),
        ..hello()
    };
    assert_eq!(hello_payload("n", &signed), hello_payload("n", &hello()));
}

#[test]
fn every_field_changes_the_payload() {
    let base = hello_payload("n", &hello());
    let changed = [
        Hello {
            syncthing_id: DeviceId::new("BBBB"),
            ..hello()
        },
        Hello {
            enrollment_code: Some("K7Q2-MX9P-41TA".into()),
            ..hello()
        },
        Hello {
            enrollment_code: None,
            ..hello()
        },
        Hello {
            public_key: "other".into(),
            ..hello()
        },
        Hello {
            name: "phone".into(),
            ..hello()
        },
        Hello {
            os: "macos".into(),
            ..hello()
        },
    ];
    for hello in &changed {
        assert_ne!(hello_payload("n", hello), base, "{hello:?}");
    }
    assert_ne!(hello_payload("m", &hello()), base);
}

#[test]
fn fields_cannot_shift_into_each_other() {
    let a = Hello {
        name: "ab".into(),
        os: "c".into(),
        ..hello()
    };
    let b = Hello {
        name: "a".into(),
        os: "bc".into(),
        ..hello()
    };
    assert_ne!(hello_payload("n", &a), hello_payload("n", &b));
    let none = Hello {
        enrollment_code: None,
        ..hello()
    };
    let empty = Hello {
        enrollment_code: Some(String::new()),
        ..hello()
    };
    assert_ne!(hello_payload("n", &none), hello_payload("n", &empty));
}
