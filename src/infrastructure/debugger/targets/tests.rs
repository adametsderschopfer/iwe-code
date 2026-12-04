use super::*;

#[tokio::test]
async fn nested_sessions_reuse_the_running_adapter_and_its_target() {
    let (sender, mut input) = mpsc::channel(1);
    let requests = Requests {
        adapter: "pwa-node".into(),
        target_key: "pending".into(),
        sender,
    };
    let mut packet = json!({"type":"request","command":"startDebugging","arguments":{"request":"launch","configuration":{"name":"Worker","type":"pwa-node","pending":"worker-1","program":"another-program"}}});
    assert!(requests.accept(&packet));
    let start = input.recv().await.unwrap();
    assert_eq!(start.method, "launch");
    assert_eq!(
        start.config,
        json!({"name":"Worker","type":"pwa-node","pending":"worker-1"})
    );
    packet["arguments"]["configuration"]["type"] = json!("different");
    assert!(!requests.accept(&packet));
    packet["arguments"]["configuration"]["type"] = json!("pwa-node");
    packet["arguments"]["configuration"]["pending"] = Value::Null;
    assert!(!requests.accept(&packet));
}
