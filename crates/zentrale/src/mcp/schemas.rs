//! The JSON Schemas of the tools' arguments, as `tools/list` shows them.

use serde_json::{Value, json};

pub fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn device_property() -> Value {
    json!({ "type": "string", "description": "The device's ID or name." })
}

pub fn browse_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "device": device_property(),
            "path": {
                "type": "string",
                "description": "An absolute path; empty or left out for the home directory.",
            },
        },
        "required": ["device"],
        "additionalProperties": false,
    })
}

pub fn search_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "device": device_property(),
            "query": { "type": "string", "description": "A name, e.g. \"game of thrones\"." },
            "path": {
                "type": "string",
                "description": "Where to start, absolute; the home directory when left out.",
            },
        },
        "required": ["device", "query"],
        "additionalProperties": false,
    })
}

pub fn create_folder_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "label": { "type": "string", "description": "The folder's name, e.g. \"Game of Thrones\"." },
        },
        "required": ["label"],
        "additionalProperties": false,
    })
}

pub fn activity_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "limit": {
                "type": "integer",
                "minimum": 1,
                "maximum": 100,
                "description": "How many events, newest first; 20 when left out.",
            },
        },
        "additionalProperties": false,
    })
}

pub fn update_folder_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "folder": { "type": "string", "description": "The folder's ID or name." },
            "label": { "type": "string", "description": "A new name; left out keeps the name." },
            "ignorePatterns": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Replaces all ignore patterns, one Syncthing .stignore line \
                                each, e.g. \"node_modules\" or \"*.tmp\"; [] removes them. \
                                Left out keeps them. Ignored files are not synced; existing \
                                copies on other devices stay.",
            },
        },
        "required": ["folder"],
        "additionalProperties": false,
    })
}

pub fn draft_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "changes": {
                "type": "array",
                "minItems": 1,
                "items": {
                    "type": "object",
                    "properties": {
                        "folder": { "type": "string", "description": "The folder's ID or name." },
                        "device": device_property(),
                        "mode": {
                            "type": "string",
                            "enum": ["sendReceive", "sendOnly", "receiveOnly", "off"],
                            "description": "sendReceive: both directions; sendOnly: the \
                                            device's changes go out, others' do not come in; \
                                            receiveOnly: the reverse; off: stop syncing it there.",
                        },
                        "path": {
                            "type": "string",
                            "description": "Where the folder is on the device. Left out: the \
                                            current path, or ~/Stellwerk/<folder> for a new one. \
                                            Never the directory of another folder on that \
                                            device, nor inside or above it.",
                        },
                    },
                    "required": ["folder", "device", "mode"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["changes"],
        "additionalProperties": false,
    })
}
