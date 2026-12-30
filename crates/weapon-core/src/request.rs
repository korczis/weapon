//! What a caller hands to weapon to run something, once for HTTP, MCP and Rhai. Whatever is not
//! understood is refused: a program that runs without an argument its caller mistyped does something
//! else than it was asked.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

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

fn schema(required: &str, properties: Value) -> Value {
    json!({ "type": "object", "additionalProperties": false, "required": [required],
        "properties": properties })
}

/// Which capability to run, and its arguments.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invoke {
    pub id: String,
    #[serde(default)]
    pub args: Vec<String>,
}

impl Request for Invoke {
    fn schema() -> Value {
        schema(
            "id",
            json!({
                "id": { "type": "string" },
                "args": { "type": "array", "items": { "type": "string" } },
            }),
        )
    }
}

impl Invoke {
    /// The line of the log: the id and the arguments as they came, also when they cannot be read.
    /// Another key is left out, since it may hold anything; the refusal names it.
    pub fn asked(input: &Value) -> Value {
        let args = input.get("args").cloned();
        json!({ "id": input.get("id"), "args": args.unwrap_or_else(|| json!([])) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invocation_is_read_whole_or_refused() {
        let read = |input: Value| Invoke::read(&input).map(|i| (i.id, i.args));
        assert_eq!(read(json!({ "id": "a" })), Ok(("a".into(), vec![])));
        let whole = json!({ "id": "a", "args": ["x", "80"] });
        assert_eq!(
            read(whole.clone()),
            Ok(("a".into(), vec!["x".into(), "80".into()]))
        );
        assert_eq!(Invoke::asked(&whole), whole);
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
        let secret = json!({ "id": "a", "token": "t" });
        assert_eq!(Invoke::asked(&secret), json!({ "id": "a", "args": [] }));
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
    }
}
