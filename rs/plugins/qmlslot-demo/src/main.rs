use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

fn main() {
    run_plugin(handle);
}

fn handle(req: &Request) -> Response {
    match req.method.as_str() {
        "init" => Response::ok(req.id, json!({"ready": true})),
        "search" => {
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            let prefixes: Vec<String> = req
                .params
                .get("prefixes")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let remainder = req.params.get("remainder").and_then(Value::as_str);
            Response::ok(
                req.id,
                json!({"items": search(query, &prefixes, remainder)}),
            )
        }
        "activate" => Response::ok(req.id, json!({"ok": true})),
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn search(query: &str, prefixes: &[String], remainder: Option<&str>) -> Vec<Value> {
    let Some(rest) = remainder
        .map(ToOwned::to_owned)
        .or_else(|| neoscope_plugin_sdk::extract_prefix(query, prefixes))
    else {
        return vec![];
    };
    let rest = rest.as_str();
    let text = if rest.is_empty() {
        "hello from qml slot".to_string()
    } else {
        rest.to_string()
    };
    vec![json!({
        "kind": "qmlslot-demo",
        "plugin": "qmlslot-demo",
        "provider": "qmlslot-demo",
        "title": "QML slot demo",
        "subtitle": format!("payload: {text}  ·  detail+searchbar+row slots active"),
        "icon": "application-x-executable",
        "searchBarIcon": "",
        "uiSlot": "",
        "payload": {"text": text},
        "actions": []
    })]
}
