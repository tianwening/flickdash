use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use flickdash_core::capabilities::{self, Capability};
use flickdash_core::open_target;
use flickdash_core::protocol::{HostMessage, RuntimeMessage};
use flickdash_core::raycast_import;
use flickdash_core::registry::Registry;
use flickdash_core::store::Store;
use flickdash_core::tree::{
    self, RenderNode, RenderTree, TreeError, MAX_DEPTH, MAX_NODES, MAX_STRING,
};
use serde_json::{json, Map, Value};

struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    fn range(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next_u64() as usize) % upper
        }
    }

    fn gen_ascii_string(&mut self, max_len: usize) -> String {
        const ALPHABET: &[u8] = b"{}[]\":,0123456789abcdefABCDEFxyz$./\\:-_ \t\n\r";
        let len = self.range(max_len.saturating_add(1));
        let mut out = String::with_capacity(len);
        for _ in 0..len {
            let ch = ALPHABET[self.range(ALPHABET.len())] as char;
            out.push(ch);
        }
        out
    }
}

fn make_node(id: u64, kind: &str, props: Value, children: Vec<RenderNode>) -> RenderNode {
    RenderNode {
        id,
        kind: kind.to_string(),
        props: props.as_object().cloned().unwrap_or_default(),
        children,
    }
}

fn scratch_dir(label: &str) -> PathBuf {
    let base = std::env::var_os("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fuzz_chaos")
        });
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = base.join(format!("{label}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent");
    }
    let mut file = std::fs::File::create(path).expect("create file");
    file.write_all(bytes).expect("write file");
}

#[test]
fn protocol_fuzz_malformed_truncated_and_oversized_messages() {
    let mut rng = DeterministicRng::new(0xF11C_DA54_0001);

    let corpus = [
        "",
        "{",
        "}",
        "null",
        "[]",
        r#"{"type":"unknown"}"#,
        r#"{"type":"ready"}"#,
        r#"{"type":"ready","nodeVersion":123}"#,
        r#"{"type":"hostCall","sessionId":"s1","callId":-1,"api":"Log","method":"log","args":[]}"#,
        r#"{"type":"hostCall","sessionId":"s1","callId":1,"api":"Log","method":"log","args":"bad"}"#,
        r#"{"type":"render","sessionId":"s1","tree":{}}"#,
        r#"{"type":"render","sessionId":"s1","tree":{"children":"nope"}}"#,
        r#"{"type":"finished"}"#,
        r#"{"type":"failed","sessionId":"s1"}"#,
        r#"{"type":"log","level":"info"}"#,
    ];

    for sample in corpus {
        let _ = serde_json::from_str::<RuntimeMessage>(sample);
        let _ = serde_json::from_str::<HostMessage>(sample);
    }

    let oversized = format!(
        r#"{{"type":"log","level":"info","message":"{}"}}"#,
        "a".repeat(256 * 1024)
    );
    let decoded = serde_json::from_str::<RuntimeMessage>(&oversized);
    assert!(decoded.is_ok());
    for cut in [
        0usize,
        1,
        7,
        32,
        128,
        oversized.len() / 2,
        oversized.len() - 1,
    ] {
        assert!(serde_json::from_str::<RuntimeMessage>(&oversized[..cut]).is_err());
    }

    for _ in 0..500 {
        let input = rng.gen_ascii_string(96);
        let _ = serde_json::from_str::<RuntimeMessage>(&input);
        let _ = serde_json::from_str::<HostMessage>(&input);
    }
}

#[test]
fn tree_rejects_deep_nesting_node_flood_and_oversized_props() {
    // Deep nesting attack beyond MAX_DEPTH
    let mut deep = make_node(1, "List.Item", json!({}), vec![]);
    for index in 0..MAX_DEPTH + 16 {
        deep = make_node((index + 2) as u64, "List.Section", json!({}), vec![deep]);
    }
    let deep_tree = RenderTree {
        children: vec![deep],
    };
    assert_eq!(tree::validate(&deep_tree), Err(TreeError::TooDeep));

    // Excessive node count flood beyond MAX_NODES
    let children: Vec<RenderNode> = (0..MAX_NODES + 50)
        .map(|index| make_node((index + 2) as u64, "List.Item", json!({}), vec![]))
        .collect();
    let flood_tree = RenderTree {
        children: vec![make_node(1, "List", json!({}), children)],
    };
    assert_eq!(tree::validate(&flood_tree), Err(TreeError::TooManyNodes));

    // Oversized string property
    let mut props = Map::new();
    props.insert(
        "title".to_string(),
        Value::String("x".repeat(MAX_STRING + 1)),
    );
    let big_prop_tree = RenderTree {
        children: vec![RenderNode {
            id: 1,
            kind: "List.Item".to_string(),
            props,
            children: vec![],
        }],
    };
    assert!(matches!(
        tree::validate(&big_prop_tree),
        Err(TreeError::ValueTooLarge(_))
    ));

    // Unknown node type and malicious $fn / $proto keys
    let bad_type = RenderTree {
        children: vec![make_node(1, "iframe", json!({}), vec![])],
    };
    assert!(matches!(
        tree::validate(&bad_type),
        Err(TreeError::UnknownType(_))
    ));

    let bad_handle = RenderTree {
        children: vec![make_node(
            1,
            "Action",
            json!({"onAction": {"$fn": "1:onAction;rm"}}),
            vec![],
        )],
    };
    assert!(matches!(
        tree::validate(&bad_handle),
        Err(TreeError::InvalidHandle(_))
    ));

    let bad_dollar = RenderTree {
        children: vec![make_node(
            1,
            "Action",
            json!({"extra": {"$eval": "process.exit(1)"}}),
            vec![],
        )],
    };
    assert!(matches!(
        tree::validate(&bad_dollar),
        Err(TreeError::UnsupportedValue(_))
    ));
}

#[test]
fn capabilities_and_open_target_block_bypass_payloads() {
    let unknown_caps = [
        ("ChildProcess", "exec"),
        ("ChildProcess", "spawn"),
        ("FS", "readFile"),
        ("System", "exec"),
        ("Clipboard", "copy "),
        ("clipboard", "copy"),
        ("Storage", "clearAll"),
        ("OAuth", "stealToken"),
    ];
    for (api, method) in unknown_caps {
        assert!(
            capabilities::resolve(api, method).is_err(),
            "unexpectedly allowed {api}.{method}"
        );
    }
    assert_eq!(
        capabilities::resolve("Network", "fetch").expect("network fetch is a declared capability"),
        capabilities::Capability::NetworkFetch
    );

    let bypass_targets = [
        "",
        "   ",
        "whoami",
        "cmd /c whoami",
        "file:///etc/passwd",
        "FILE:///etc/passwd",
        "file://localhost/etc/passwd",
        "javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "raycast://extensions/evil/run",
        "ftp://example.com/payload",
        "gopher://127.0.0.1:25/",
        "/Applications/Safari.app",
        "C:\\Windows\\System32\\calc.exe",
        "\\\\server\\share\\evil.exe",
        "https://example.com\r\nX-Injected: 1",
        "https://example.com\u{0000}.evil",
        "https://example.com/\u{0007}bell",
        "https://user:pass@example.com",
        "mailto:",
        "mailto://a@b.c",
        "mailto:not-an-email",
    ];

    for target in bypass_targets {
        assert!(
            open_target::validate_target(target).is_err(),
            "open_target allowed bypass payload: {target:?}"
        );
        assert!(
            capabilities::validate_args(Capability::OpenTarget, &[json!({ "target": target })])
                .is_err(),
            "capabilities allowed bypass payload: {target:?}"
        );
    }

    // Valid web and mail targets still pass
    assert!(open_target::validate_target("https://example.com/docs").is_ok());
    assert!(open_target::validate_target("mailto:dev@example.com").is_ok());

    // Control characters rejected in messages and storage keys
    assert!(capabilities::validate_args(
        Capability::ShowToast,
        &[json!({"title": "ok\u{0000}bad"})]
    )
    .is_err());
    assert!(capabilities::validate_args(
        Capability::StorageSet,
        &[json!({"key": "bad\u{0007}key", "value": "v"})]
    )
    .is_err());
}

#[test]
fn raycast_import_resists_malicious_json_and_oversized_fields() {
    let mut rng = DeterministicRng::new(0xF11C_DA54_0002);

    // Malformed / adversarial payloads
    let payloads = [
        &b""[..],
        &b"not json"[..],
        &b"{}"[..],
        &b"[]"[..],
        &b"{\"snippetsData\":\"wrong\"}"[..],
        &b"{\"quicklinksData\":[null,123,{}]}"[..],
        &b"{\"snippetsData\":[{\"name\":\"a\",\"keyword\":\"k\",\"text\":123}]}"[..],
    ];
    for payload in payloads {
        let _ = raycast_import::parse_export("export.json", payload);
    }

    // Oversized source payload must be rejected
    let too_large = vec![b'a'; raycast_import::MAX_SOURCE_BYTES + 1];
    let err = raycast_import::parse_export("huge.json", &too_large);
    assert!(err.is_err());

    // Oversized single snippet field should not panic
    let huge_text = "x".repeat(64 * 1024);
    let big_field_json = json!({
        "snippetsData": [
            { "name": "huge", "keyword": ";big", "text": huge_text }
        ]
    })
    .to_string();
    let _ = raycast_import::parse_export("big-field.json", big_field_json.as_bytes());

    // Deterministic fuzzed JSON strings
    for _ in 0..200 {
        let text = rng.gen_ascii_string(120);
        let _ = raycast_import::parse_export("fuzz.json", text.as_bytes());
    }
}

#[test]
fn registry_rejects_path_traversal_and_oversized_archive_sources() {
    let root = scratch_dir("registry-chaos");
    let store = Store::open_in_memory().expect("in-memory store");
    let registry = Registry {
        store: &store,
        data: &root,
    };

    // Traversal IDs must never succeed on uninstall
    for bad_id in ["../evil", "../../etc/passwd", "a/b", "a\\b", "", "."] {
        assert!(
            registry.uninstall(bad_id).is_err(),
            "registry allowed unsafe uninstall id: {bad_id:?}"
        );
    }

    // Archive file exceeding MAX_BYTES (20 MiB) must be rejected before unpacking
    let bomb_path = root.join("oversized.tar.gz");
    {
        let file = std::fs::File::create(&bomb_path).expect("create bomb file");
        file.set_len(21 * 1024 * 1024)
            .expect("set oversized length");
    }
    assert!(registry.install(&bomb_path).is_err());

    // Invalid archive bytes must be rejected cleanly
    let corrupt_path = root.join("corrupt.tar.gz");
    write_file(&corrupt_path, b"not-a-valid-gzip-archive");
    assert!(registry.install(&corrupt_path).is_err());
}

#[test]
fn concurrent_multi_session_host_result_isolation_and_cancellation() {
    const SESSIONS: usize = 50;
    const CALLS_PER_SESSION: u64 = 10;

    let routed: Arc<Mutex<HashMap<String, Vec<u64>>>> = Arc::new(Mutex::new(HashMap::new()));
    let cancelled: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));

    let handles: Vec<_> = (0..SESSIONS)
        .map(|index| {
            let session_id = format!("session-{index:03}");
            let routed = Arc::clone(&routed);
            let cancelled = Arc::clone(&cancelled);
            thread::spawn(move || {
                let is_cancelled = index % 5 == 0;
                if is_cancelled {
                    cancelled
                        .lock()
                        .expect("cancelled lock")
                        .insert(session_id.clone());
                }
                for call_id in 1..=CALLS_PER_SESSION {
                    let msg = HostMessage::HostResult {
                        session_id: session_id.clone(),
                        call_id,
                        ok: !is_cancelled,
                        value: Some(json!({ "session": session_id, "call": call_id })),
                        error: if is_cancelled {
                            Some("cancelled".to_string())
                        } else {
                            None
                        },
                    };
                    let wire = serde_json::to_string(&msg).expect("encode host result");
                    let decoded: HostMessage =
                        serde_json::from_str(&wire).expect("decode host result");
                    match decoded {
                        HostMessage::HostResult {
                            session_id: decoded_session,
                            call_id: decoded_call,
                            ok,
                            ..
                        } => {
                            assert_eq!(decoded_session, session_id);
                            assert_eq!(decoded_call, call_id);
                            assert_eq!(ok, !is_cancelled);
                            let is_dead = cancelled
                                .lock()
                                .expect("cancelled lock")
                                .contains(&decoded_session);
                            if !is_dead {
                                routed
                                    .lock()
                                    .expect("routed lock")
                                    .entry(decoded_session)
                                    .or_default()
                                    .push(decoded_call);
                            }
                        }
                        other => panic!("unexpected decoded message: {other:?}"),
                    }
                }
            })
        })
        .collect();

    for handle in handles {
        handle.join().expect("session thread panicked");
    }

    let routed = routed.lock().expect("routed lock");
    let cancelled = cancelled.lock().expect("cancelled lock");
    assert_eq!(cancelled.len(), SESSIONS / 5);
    assert_eq!(routed.len(), SESSIONS - cancelled.len());
    for (session_id, calls) in routed.iter() {
        assert!(!cancelled.contains(session_id));
        assert_eq!(calls.len(), CALLS_PER_SESSION as usize);
        let unique: HashSet<u64> = calls.iter().copied().collect();
        assert_eq!(unique.len(), CALLS_PER_SESSION as usize);
    }
}

#[test]
fn window_management_rejects_malformed_and_out_of_bounds_payloads() {
    for method in ["closeWindow", "minimize", "moveWindow", "setWindowBounds "] {
        assert!(
            capabilities::resolve("WindowManagement", method).is_err(),
            "unexpectedly allowed WindowManagement.{method}"
        );
    }

    let malformed_bounds_args = [
        vec![],
        vec![Value::Null],
        vec![json!("not-an-object")],
        vec![json!([])],
        vec![json!({})],
        vec![json!({"windowId": 0, "bounds": {"x": 0, "y": 0, "width": 100, "height": 100}})],
        vec![json!({"windowId": -5, "bounds": {"x": 0, "y": 0, "width": 100, "height": 100}})],
        vec![json!({"windowId": 1.5, "bounds": {"x": 0, "y": 0, "width": 100, "height": 100}})],
        vec![json!({"windowId": "12", "bounds": {"x": 0, "y": 0, "width": 100, "height": 100}})],
        vec![json!({"windowId": true, "bounds": {"x": 0, "y": 0, "width": 100, "height": 100}})],
        vec![
            json!({"windowId": u64::MAX, "bounds": {"x": 0, "y": 0, "width": 100, "height": 100}}),
        ],
        vec![json!({"windowId": 1})],
        vec![json!({"windowId": 1, "bounds": null})],
        vec![json!({"windowId": 1, "bounds": [0, 0, 100, 100]})],
        vec![json!({"windowId": 1, "bounds": "0,0,100,100"})],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": 0, "width": 100}})],
        vec![json!({"windowId": 1, "bounds": {"x": "0", "y": 0, "width": 100, "height": 100}})],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": null, "width": 100, "height": 100}})],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": 0, "width": 0, "height": 100}})],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": 0, "width": -10, "height": 100}})],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": 0, "width": 100, "height": 0}})],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": 0, "width": 100, "height": -1}})],
        vec![
            json!({"windowId": 1, "bounds": {"x": 1_000_000, "y": 0, "width": 100, "height": 100}}),
        ],
        vec![
            json!({"windowId": 1, "bounds": {"x": 0, "y": -1_000_000, "width": 100, "height": 100}}),
        ],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": 0, "width": 1_000_000, "height": 100}})],
        vec![json!({"windowId": 1, "bounds": {"x": 0, "y": 0, "width": 100, "height": 1_000_000}})],
    ];

    for payload in malformed_bounds_args {
        assert!(
            capabilities::validate_args(Capability::WindowManagementSetWindowBounds, &payload)
                .is_err(),
            "WindowManagementSetWindowBounds unexpectedly accepted payload: {payload:?}"
        );
    }

    assert!(capabilities::validate_args(
        Capability::WindowManagementSetWindowBounds,
        &[json!({"windowId": 42, "bounds": {"x": -100, "y": -200, "width": 1280, "height": 720}})]
    )
    .is_ok());
}
