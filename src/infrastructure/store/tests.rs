use super::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

async fn serve(body: &[u8]) -> String {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/catalog.json", server.local_addr().unwrap());
    let body = body.to_vec();
    tokio::spawn(async move {
        let (mut socket, _) = server.accept().await.unwrap();
        let mut head = [0; 2048];
        assert!(socket.read(&mut head).await.unwrap() > 0);
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        socket.write_all(reply.as_bytes()).await.unwrap();
        socket.write_all(&body).await.unwrap();
    });
    url
}

fn record(bytes: &[u8]) -> Package {
    serde_json::from_value(serde_json::json!({
        "id":"tide","version":"1.0.0","kind":"theme","minAppVersion":"1.0.0","name":{"en":"Tide"},
        "description":{"en":"Theme"},"author":"IWE","source":"https://github.com/org/sample","license":"MIT",
        "dependencies":{},"url":"https://github.com/org/sample/releases/download/v1/tide.json","platforms":["all"],
        "sha256":format!("{:x}",Sha256::digest(bytes))
    })).unwrap()
}

#[tokio::test]
async fn cached_catalog_survives_bad_refresh_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let location = dir.path().to_owned();
    let catalog =
        serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"packages":[record(b"aaa")]}))
            .unwrap();
    let client = reqwest::Client::new();
    let url = serve(&catalog).await;
    let initial = snapshot_at(location.clone(), Some((client.clone(), &url)))
        .await
        .unwrap();
    assert_eq!(initial.catalog.unwrap().packages[0].id, "tide");
    assert_eq!(initial.refresh_error, None);
    let broken = serve(br#"{"schemaVersion":42,"packages":[]}"#).await;
    let stale = snapshot_at(location.clone(), Some((client.clone(), &broken)))
        .await
        .unwrap();
    assert_eq!(stale.refresh_error, Some(Error::Invalid));
    assert_eq!(stale.catalog.unwrap().packages[0].id, "tide");
    let offline = snapshot_at(location.clone(), Some((client, &url)))
        .await
        .unwrap();
    assert_eq!(offline.refresh_error, Some(Error::Network));
    assert_eq!(offline.catalog.unwrap().packages[0].id, "tide");
    let restart = snapshot_at(location, None).await.unwrap();
    assert_eq!(restart.catalog.unwrap().packages[0].id, "tide");
}

#[tokio::test]
async fn download_checks_received_bytes_and_allows_retry() {
    let client = reqwest::Client::new();
    let body = b"theme bytes";
    let item = record(body);
    let broken = response(&client, &serve(b"bad bytes").await, 32)
        .await
        .unwrap();
    assert!(matches!(
        downloaded(item.clone(), broken, 32).await,
        Err(Error::Integrity)
    ));
    let good = response(&client, &serve(body).await, 32).await.unwrap();
    let file = downloaded(item, good, 32).await.unwrap();
    assert_eq!(fs::read(&*file.path).unwrap(), body);
}
