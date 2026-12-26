//! Wo ein Ordner auf diesem Gerät liegt.

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

/// Der Standardpfad einer Freigabe beginnt mit `~`, und Syncthings Konfiguration nennt ihn so.
#[tokio::test]
async fn a_folder_below_the_home_directory_is_found_there() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let body = r#"{"folders":[{"id":"st-f","path":"~/Stellwerk/F","type":"receiveonly"}]}"#;
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 4096]).await.unwrap();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all((head + body).as_bytes()).await.unwrap();
        }
    });
    let syncthing = Client::new(url.parse().unwrap(), "unused");
    let home = home_dir().unwrap();
    let root = folder_root(&syncthing, "st-f").await.unwrap();
    assert_eq!(root, home.join("Stellwerk").join("F"));
    assert!(folder_root(&syncthing, "st-other").await.is_err());
}
