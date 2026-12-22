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
