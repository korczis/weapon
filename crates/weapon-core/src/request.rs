//! What a caller hands to weapon to run something, once for HTTP, MCP and Rhai. Whatever is not
//! understood is refused: a program that runs without an argument its caller mistyped does something
//! else than it was asked.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::secret::Shown;

/// What the audit log holds of an input that cannot be read. The caller gets the reason; the log does
/// not, because the reason quotes the input, and an unknown field may hold anything, a token too.
pub const UNREAD: &str = "the input cannot be read";

/// An input with one way to read it and one schema, for the OpenAPI document and the MCP tool.
pub trait Request: DeserializeOwned {
    fn schema() -> Value;

    fn read(input: &Value) -> Result<Self, String> {
        // serde would also take a list, by the order of the fields.
        if !input.is_object() {
            return Err("the input is not an object".into());
        }
        Self::deserialize(input).map_err(|e| e.to_string())
    }
}

/// Refuse a name that is not among the `known` ones: a misspelt filter that is ignored gives the
/// whole list for a filtered one. For what has no type that refuses it by itself.
pub fn only<'a>(known: &[&str], given: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    let Some(strange) = given.into_iter().find(|name| !known.contains(name)) else {
        return Ok(());
    };
    let known: Vec<_> = known.iter().map(|name| format!("`{name}`")).collect();
    Err(match known.is_empty() {
        true => format!("unknown field `{strange}`, there are no fields"),
        false => format!("unknown field `{strange}`, expected {}", known.join(" or ")),
    })
}

/// The same for an input and the properties its schema names.
pub fn named(schema: &Value, input: &Value) -> Result<(), String> {
    let given = input.as_object().ok_or("the input is not an object")?;
    let known = schema["properties"].as_object();
    let known: Vec<_> = known
        .into_iter()
        .flatten()
        .map(|(k, _)| k.as_str())
        .collect();
    only(&known, given.keys().map(String::as_str))
}

fn schema(required: &str, properties: Value) -> Value {
    json!({ "type": "object", "additionalProperties": false, "required": [required],
        "properties": properties })
}

/// Which capability to run, and its arguments. Written to the audit log as it was read.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Invoke {
    pub id: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// The hash that `manifest` told of it. Another definition is not run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
}

impl Request for Invoke {
    fn schema() -> Value {
        schema(
            "id",
            json!({
                "id": { "type": "string" },
                "args": { "type": "array", "items": { "type": "string" } },
                "expect": { "type": "string", "description":
                    "The sha256 that manifest told of it; another definition is not run" },
            }),
        )
    }
}

/// A script to run or to check.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub script: String,
}

impl Request for Script {
    fn schema() -> Value {
        schema("script", json!({ "script": { "type": "string" } }))
    }
}

/// A command for the shell.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exec {
    pub command: String,
}

impl Request for Exec {
    fn schema() -> Value {
        schema("command", json!({ "command": { "type": "string" } }))
    }
}

/// An input that carries the exec token beside it, for a caller that has no header to put it in.
pub fn with_token(mut schema: Value, about: &str) -> Value {
    schema["properties"]["token"] = json!({ "type": "string", "description": about });
    schema
}

/// The token, taken out of the input. One that is no text stays, and the reading refuses it.
pub fn take_token(input: &mut Value) -> Shown {
    let token = input.get("token").and_then(Value::as_str);
    let token = token.unwrap_or_default().into();
    if input.get("token").is_some_and(Value::is_string) {
        input.as_object_mut().map(|o| o.remove("token"));
    }
    token
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;

    #[test]
    fn an_invocation_is_read_whole_or_refused() {
        let read = |input: Value| Invoke::read(&input).map(|i| (i.id, i.args));
        assert_eq!(read(json!({ "id": "a" })), Ok(("a".into(), vec![])));
        let whole = json!({ "id": "a", "args": ["x", "80"] });
        assert_eq!(
            read(whole.clone()),
            Ok(("a".into(), vec!["x".into(), "80".into()]))
        );
        assert_eq!(json!(Invoke::read(&whole).unwrap()), whole);
        for wrong in [
            json!({ "id": "a", "args": ["x", 80] }),
            json!({ "id": "a", "args": "x" }),
            json!({ "id": "a", "arg": [] }),
            json!({ "args": [] }),
            json!(["a", []]),
            json!(null),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    /// The names a type takes stand in serde's own refusal of another one.
    #[test]
    fn a_schema_names_what_its_type_takes() {
        fn agrees<T: Request>() {
            let schema = T::schema();
            let why = T::read(&json!({ "nothing": 1 })).err().unwrap();
            let taken: Vec<_> = why.split('`').skip(3).step_by(2).collect();
            let named = schema["properties"].as_object().unwrap();
            assert_eq!(taken.len(), named.len(), "{why}");
            assert!(taken.iter().all(|name| named.contains_key(*name)), "{why}");
            assert_eq!(schema["additionalProperties"], false);
            let missing = T::read(&json!({})).err().unwrap();
            assert!(missing.contains(schema["required"][0].as_str().unwrap()));
        }
        agrees::<Invoke>();
        agrees::<Script>();
        agrees::<Exec>();
    }

    #[test]
    fn a_name_the_schema_does_not_know_is_refused_with_the_known_ones() {
        let list = json!({ "properties": { "kind": {}, "tag": {} } });
        assert_eq!(named(&list, &json!({ "tag": "a" })), Ok(()));
        let why = named(&list, &json!({ "knd": "script" })).unwrap_err();
        assert_eq!(why, "unknown field `knd`, expected `kind` or `tag`");
        let none = json!({ "properties": {} });
        assert_eq!(named(&none, &json!({})), Ok(()));
        let why = named(&none, &json!({ "a": 1 })).unwrap_err();
        assert_eq!(why, "unknown field `a`, there are no fields");
        assert!(named(&none, &json!([1])).unwrap_err().contains("object"));
    }

    #[test]
    fn a_token_is_taken_out_of_an_input() {
        let named = with_token(Exec::schema(), "t");
        assert_eq!(named["properties"]["token"]["type"], "string");
        let mut input = json!({ "command": "ls", "token": "t" });
        let kept = Secret::from("t");
        assert!(kept.opens(&take_token(&mut input)));
        assert_eq!(Exec::read(&input).unwrap().command, "ls");
        assert!(!kept.opens(&take_token(&mut input)));
        let mut wrong = json!({ "command": "ls", "token": 7 });
        assert!(!kept.opens(&take_token(&mut wrong)));
        assert!(Exec::read(&wrong).unwrap_err().contains("`token`"));
    }
}
