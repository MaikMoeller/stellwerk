use super::*;

fn names(scope: Scope) -> Vec<String> {
    list(scope)["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_read_token_sees_only_tools_that_read() {
    let read = names(Scope::Read);
    assert!(read.contains(&"search_device".to_string()));
    assert!(read.contains(&"preview_shares".to_string()));
    assert!(!read.contains(&"apply_shares".to_string()));
    assert!(!read.contains(&"create_folder".to_string()));
    assert!(read.contains(&"list_activity".to_string()));
    assert!(!read.contains(&"update_folder".to_string()));
    assert_eq!(names(Scope::Manage).len(), TOOLS.len());
}

#[test]
fn every_tool_says_what_it_takes_and_whether_it_changes_anything() {
    for tool in list(Scope::Manage)["tools"].as_array().unwrap() {
        assert_eq!(tool["inputSchema"]["type"], "object", "{}", tool["name"]);
        let annotations = &tool["annotations"];
        let name = tool["name"].as_str().unwrap();
        let changes = ["create_folder", "update_folder", "apply_shares"].contains(&name);
        assert_eq!(annotations["readOnlyHint"], !changes, "{name}");
        assert_eq!(
            annotations["destructiveHint"],
            name == "apply_shares",
            "{name}"
        );
    }
}

#[test]
fn arguments_are_checked() {
    let draft: Result<Draft, _> = arguments(json!({ "changes": [
        { "folder": "Serien", "device": "laptop", "mode": "receiveOnly" }
    ]}));
    assert_eq!(draft.unwrap().changes[0].device, "laptop");
    let wrong: Result<Draft, _> = arguments(json!({ "changes": [
        { "folder": "Serien", "device": "laptop", "mode": "upload" }
    ]}));
    assert!(matches!(wrong, Err(CallError::Failed(m)) if m.starts_with("arguments:")));
    let none: Result<OnDevice, _> = arguments(Value::Null);
    assert!(none.is_err());
    let update: FolderUpdate = arguments(json!({
        "folder": "Projekte", "ignorePatterns": ["node_modules"]
    }))
    .unwrap();
    assert_eq!(
        update.ignore_patterns,
        Some(vec!["node_modules".to_string()])
    );
    assert_eq!(update.label, None);
    let query: ActivityQuery = arguments(Value::Null).unwrap();
    assert_eq!(query.limit, None);
}
