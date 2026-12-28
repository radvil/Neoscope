use std::io::{self, BufRead, Write};

use neoscope_plugin_sdk::{decode_line, encode_line, Request, Response};
use serde_json::{json, Value};

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match decode_line(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(
                    stdout,
                    "{}",
                    json!({"id":0,"error":{"code":"bad_request","message":e.to_string()}})
                );
                let _ = stdout.flush();
                continue;
            }
        };
        let resp = handle(&req);
        let out = match encode_line(&resp) {
            Ok(s) => s,
            Err(_) => continue,
        };
        if stdout.write_all(out.as_bytes()).is_err() {
            break;
        }
        if stdout.flush().is_err() {
            break;
        }
        if req.method == "shutdown" {
            break;
        }
    }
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
            Response::ok(req.id, json!({"items": search(query)}))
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

fn search(query: &str) -> Vec<Value> {
    let q = query.trim();
    let lowered = q.to_lowercase();
    let rest = if lowered == "/slotdemo" {
        ""
    } else if lowered.starts_with("/slotdemo ") || lowered.starts_with("/slotdemo:") {
        q["/slotdemo".len() + 1..].trim()
    } else {
        return vec![];
    };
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
