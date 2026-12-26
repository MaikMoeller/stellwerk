//! What changed between two states, as a JSON merge patch (RFC 7386): only the fields that differ,
//! `null` for one that is gone, lists as a whole. `web/src/backend/patch.ts` puts it back together.
//! Neither state may hold a `null` outside a list: it would read as "gone".

use serde_json::{Map, Value};

pub fn diff(before: &Value, after: &Value) -> Value {
    let (Value::Object(before), Value::Object(after)) = (before, after) else {
        return after.clone();
    };
    let gone = before.keys().filter(|key| !after.contains_key(*key));
    let gone = gone.map(|key| (key.clone(), Value::Null));
    let new = after.iter().filter_map(|(key, value)| {
        let known = before.get(key);
        (known != Some(value)).then(|| {
            let changed = known.map_or_else(|| value.clone(), |known| diff(known, value));
            (key.clone(), changed)
        })
    });
    Value::Object(gone.chain(new).collect::<Map<_, _>>())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The same cases as in `web/src/backend/patch.test.ts`, which goes the other way.
    #[test]
    fn a_patch_holds_only_what_changed() {
        for (before, after, patch) in [
            (json!({ "a": 1 }), json!({ "a": 1 }), json!({})),
            (
                json!({ "a": { "x": 1, "y": 2 }, "b": 3 }),
                json!({ "a": { "x": 1, "y": 4 }, "b": 3 }),
                json!({ "a": { "y": 4 } }),
            ),
            (
                json!({ "a": { "x": 1 }, "b": {} }),
                json!({ "b": { "z": { "n": 1 } } }),
                json!({ "a": null, "b": { "z": { "n": 1 } } }),
            ),
            (
                json!({ "l": [1, { "k": 2 }] }),
                json!({ "l": [{ "k": null }] }),
                json!({ "l": [{ "k": null }] }),
            ),
        ] {
            assert_eq!(diff(&before, &after), patch, "{before} to {after}");
        }
    }
}
