use super::*;

#[test]
fn folder_ids_are_one_encoded_path_segment() {
    let client = Client::new("http://127.0.0.1:41384".parse().unwrap(), "key");
    let url = client.url(&["rest", "config", "folders", "a b/c"]);
    assert_eq!(
        url.as_str(),
        "http://127.0.0.1:41384/rest/config/folders/a%20b%2Fc"
    );
}

#[test]
fn debug_output_leaves_the_key_out() {
    let client = Client::new("http://127.0.0.1:41384".parse().unwrap(), "s3cr3t");
    let shown = format!("{client:?}");
    assert!(shown.contains("127.0.0.1:41384") && !shown.contains("s3cr3t"));
}

/// Firmennetze setzen `HTTP_PROXY` für alle Programme. In einem eigenen Prozess, weil die Umgebung
/// hier allen Tests gehört.
#[tokio::test]
async fn the_own_syncthing_is_asked_without_the_proxy() {
    const BASE: &str = "STELLWERK_TEST_API";
    if let Ok(base) = std::env::var(BASE) {
        return Client::new(base.parse().unwrap(), "key")
            .ping()
            .await
            .unwrap();
    }
    let base = answering(r#"{"ping":"pong"}"#).await;
    let nobody = format!("http://127.0.0.1:{}", crate::process::free_port().unwrap());
    let output = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "client::tests::the_own_syncthing_is_asked_without_the_proxy",
        ])
        .env(BASE, base)
        .envs(["http_proxy", "HTTP_PROXY", "all_proxy"].map(|name| (name, &nobody)))
        .env_remove("no_proxy")
        .env_remove("NO_PROXY")
        .output()
        .await
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(stdout.contains("1 passed"), "{stdout}");
}

/// Auf einem nur lesbaren Datenträger scheitert schon das Entfernen einer `.stignore`, die es nicht
/// gibt. Ohne Muster ist dort nichts zu tun; liegen welche, bleibt es ein Fehler.
#[tokio::test]
async fn no_patterns_need_no_write_where_there_are_none() {
    for (found, accepted) in [
        (r#"{"ignore":null}"#, true),
        (r#"{"ignore":["*.sav"]}"#, false),
        (r#"{"ignore":null,"error":"unreadable"}"#, false),
    ] {
        let client = Client::new(answering(found).await.parse().unwrap(), "key");
        let set = client.set_ignores("games", &[]).await;
        assert_eq!(set.is_ok(), accepted, "{found}: {set:?}");
    }
}

/// Ein Server, der jede Anfrage mit `body` beantwortet und ein `POST` ablehnt.
async fn answering(body: &'static str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            let _ = socket.read(&mut request).await.unwrap();
            let refused = request.starts_with(b"POST");
            let status = if refused { "500 Refused" } else { "200 OK" };
            let length = body.len();
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    base
}
