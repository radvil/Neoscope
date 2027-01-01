use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use neoscope_plugin_sdk::{run_plugin, Request, Response};
use serde_json::{json, Value};

const DEFAULT_URL: &str = "https://www.google.com/search?q={query}";

/// One web-search provider behind the `google` plugin.
struct Provider {
    id: &'static str,
    label: &'static str,
    domain: &'static str,
    url: &'static str,
    icon: &'static str,
}

/// Built-in providers, Google first (the always-on default).
const PROVIDERS: &[Provider] = &[
    Provider {
        id: "google",
        label: "Google",
        domain: "google.com",
        url: "https://www.google.com/search?q={query}",
        icon: "google.svg",
    },
    Provider {
        id: "wikipedia",
        label: "Wikipedia",
        domain: "wikipedia.org",
        url: "https://en.wikipedia.org/w/index.php?search={query}",
        icon: "wikipedia.svg",
    },
    Provider {
        id: "brave",
        label: "Brave",
        domain: "search.brave.com",
        url: "https://search.brave.com/search?q={query}",
        icon: "brave.svg",
    },
];

fn provider_by_id(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

/// Providers enabled by `options`: `providers` (allowlist, if non-empty)
/// minus `disabledProviders`. Unknown ids are ignored; an empty result
/// falls back to Google alone so search never comes up empty-handed.
fn enabled_providers(options: &Value) -> Vec<&'static Provider> {
    let names = |key: &str| -> Vec<String> {
        options
            .get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let allow = names("providers");
    let deny = names("disabledProviders");
    let mut out: Vec<&'static Provider> = PROVIDERS
        .iter()
        .filter(|p| {
            (allow.is_empty() || allow.iter().any(|a| a == p.id)) && !deny.iter().any(|d| d == p.id)
        })
        .collect();
    if out.is_empty() {
        out.push(&PROVIDERS[0]);
    }
    out
}

/// URL template for `provider`: `options.providerUrls.<id>` wins, then
/// the legacy `options.url` (Google only), then the built-in table.
/// Unknown providers fall back to Google.
fn resolve_template_string(options: &Value, provider: &str) -> String {
    let provider = if provider_by_id(provider).is_some() {
        provider
    } else {
        "google"
    };
    if let Some(url) = options
        .get("providerUrls")
        .and_then(Value::as_object)
        .and_then(|m| m.get(provider))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return url.to_string();
    }
    if provider == "google" {
        if let Some(url) = options
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return url.to_string();
        }
    }
    provider_by_id(provider)
        .map(|p| p.url.to_string())
        .unwrap_or_else(|| DEFAULT_URL.to_string())
}

struct State {
    options: Value,
}

fn main() {
    let mut state = State { options: json!({}) };
    run_plugin(|req| handle(req, &mut state));
}

fn handle(req: &Request, state: &mut State) -> Response {
    match req.method.as_str() {
        "init" => {
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            Response::ok(req.id, json!({"ready": true}))
        }
        "search" => {
            if let Some(opts) = req.params.get("options") {
                state.options = opts.clone();
            }
            let query = req
                .params
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            Response::ok(req.id, json!({"items": search(query, &state.options)}))
        }
        "activate" => {
            let payload = req.params.get("payload").cloned().unwrap_or(Value::Null);
            let secondary = req
                .params
                .get("secondary")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let options = req
                .params
                .get("options")
                .cloned()
                .unwrap_or_else(|| state.options.clone());
            let query = payload
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if query.is_empty() {
                return Response::ok(req.id, json!({"ok": false, "error": "missing query"}));
            }
            let provider = payload
                .get("provider")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("google");
            let template = resolve_template_string(&options, provider);
            let url = template.replace("{query}", &quote_plus(&query));
            let result = open_url(&url, secondary);
            Response::ok(req.id, result)
        }
        "shutdown" => Response::ok(req.id, json!({"ok": true})),
        _ => Response::err(
            req.id,
            "unknown_method",
            format!("unknown method: {}", req.method),
        ),
    }
}

fn search(query: &str, options: &Value) -> Vec<Value> {
    let q = query.trim();
    if q.is_empty() || q.starts_with('/') {
        return vec![];
    }
    enabled_providers(options)
        .into_iter()
        .map(|p| {
            json!({
                "kind": "web",
                "plugin": "google",
                "provider": p.id,
                "title": format!("Search {} for \"{q}\"", p.label),
                "subtitle": format!("{} · Enter: open · Alt+Enter: private window", p.domain),
                "icon": p.icon,
                "searchBarIcon": p.icon,
                "uiSlot": "",
                "payload": {"query": q, "provider": p.id},
                "actions": []
            })
        })
        .collect()
}

fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(hex_upper((b >> 4) & 0xF));
                out.push(hex_upper(b & 0xF));
            }
        }
    }
    out
}

fn hex_upper(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        10..=15 => (b'A' + (n - 10)) as char,
        _ => '0',
    }
}

fn open_url(url: &str, private: bool) -> Value {
    let mut argv = default_browser_argv().unwrap_or_else(|| vec!["xdg-open".to_string()]);
    let browser = argv
        .first()
        .cloned()
        .unwrap_or_else(|| "xdg-open".to_string());
    let mut private_flag_used: Option<String> = None;
    if private {
        if let Some(flag) = private_flag(&browser) {
            if !argv.is_empty() {
                argv.insert(1, flag.clone());
                private_flag_used = Some(flag);
            }
        } else {
            eprintln!(
                "neoscope-plugin-google: private mode unsupported for {}; opening normally",
                browser
            );
        }
    }
    argv.push(url.to_string());

    let dry_run = matches!(
        std::env::var("NEOSCOPE_PLUGIN_DRY_RUN").as_deref(),
        Ok("1") | Ok("true")
    );
    if dry_run {
        eprintln!("neoscope-plugin-google: dry-run argv={:?}", argv);
        return json!({
            "ok": true,
            "dry_run": true,
            "argv": argv,
            "url": url,
            "private": private,
            "private_flag": private_flag_used,
        });
    }

    eprintln!("neoscope-plugin-google: launching argv={:?}", argv);
    let mut cmd = Command::new(&argv[0]);
    if argv.len() > 1 {
        cmd.args(&argv[1..]);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(_) => {
            json!({"ok": true, "argv": argv, "url": url, "private": private, "private_flag": private_flag_used})
        }
        Err(e) => {
            json!({"ok": false, "error": e.to_string(), "argv": argv, "url": url, "private": private})
        }
    }
}

fn private_flag(executable: &str) -> Option<String> {
    let name = Path::new(executable)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(executable)
        .to_lowercase();
    let rules: &[(&[&str], &str)] = &[
        (&["firefox", "librewolf", "zen", "waterfox"], "-private"),
        (
            &["chromium", "chrome", "brave", "vivaldi", "edge"],
            "--incognito",
        ),
    ];
    for (fragments, flag) in rules {
        if fragments.iter().any(|f| name.contains(f)) {
            return Some((*flag).to_string());
        }
    }
    None
}

fn default_browser_argv() -> Option<Vec<String>> {
    if let Ok(browser_env) = std::env::var("BROWSER") {
        if !browser_env.trim().is_empty() {
            if let Some(argv) = split_command(&browser_env) {
                let argv: Vec<String> = argv.into_iter().filter(|tok| !tok.contains('%')).collect();
                if !argv.is_empty() {
                    return Some(argv);
                }
            }
        }
    }
    let desktop_id = default_web_browser_id()?;
    let desktop = find_desktop_file(&desktop_id)?;
    let argv = desktop_exec(&desktop);
    if argv.is_empty() {
        None
    } else {
        Some(argv)
    }
}

fn default_web_browser_id() -> Option<String> {
    let out = Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

fn app_dirs() -> Vec<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/share"))
                .unwrap_or_else(|| PathBuf::from(".local/share"))
        });
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    let mut dirs: Vec<PathBuf> = data_dirs
        .split(':')
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p).join("applications"))
        .collect();
    dirs.push(data_home.join("applications"));
    dirs
}

fn find_desktop_file(desktop_id: &str) -> Option<PathBuf> {
    for dir in app_dirs().into_iter().rev() {
        let candidate = dir.join(desktop_id);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn desktop_exec(path: &Path) -> Vec<String> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return vec![],
    };
    let mut in_desktop_entry = false;
    let mut exec_line: Option<String> = None;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if in_desktop_entry {
            if let Some(rest) = line.strip_prefix("Exec=") {
                exec_line = Some(rest.to_string());
                break;
            }
        }
    }
    let Some(exec_line) = exec_line else {
        return vec![];
    };
    split_command(&exec_line)
        .unwrap_or_default()
        .into_iter()
        .filter(|tok| !tok.contains('%'))
        .collect()
}

fn split_command(s: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    } else {
                        cur.push('\\');
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => quote = Some(c),
                c if c.is_whitespace() => {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                }
                '\\' => {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                }
                _ => cur.push(c),
            },
        }
    }
    if let Some(q) = quote {
        // unmatched quote; best effort: include literal
        let _ = q;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_options_override_search_url_template() {
        let mut state = State { options: json!({}) };
        let init_req = Request {
            id: 1,
            method: "init".to_string(),
            params: json!({
                "options": {"url": "https://search.example/?q={query}"},
                "config": {"url": "https://search.example/?q={query}"}
            }),
        };
        let resp = handle(&init_req, &mut state);
        assert_eq!(resp.result, Some(json!({"ready": true})));
        assert_eq!(
            state.options.get("url").and_then(Value::as_str),
            Some("https://search.example/?q={query}")
        );

        let search_req = Request {
            id: 2,
            method: "search".to_string(),
            params: json!({
                "query": "rust",
                "options": {"url": "https://override.example/?q={query}"}
            }),
        };
        let sresp = handle(&search_req, &mut state);
        assert!(sresp.result.is_some());
        assert_eq!(
            state.options.get("url").and_then(Value::as_str),
            Some("https://override.example/?q={query}")
        );
    }

    #[test]
    fn search_defaults_to_all_providers_google_first() {
        let items = search("rust", &json!({}));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["provider"], json!("google"));
        assert_eq!(items[0]["payload"]["provider"], json!("google"));
        assert_eq!(items[1]["provider"], json!("wikipedia"));
        assert_eq!(items[1]["searchBarIcon"], json!("wikipedia.svg"));
        assert_eq!(items[2]["provider"], json!("brave"));
    }

    #[test]
    fn providers_allowlist_and_denylist() {
        let allow = search("rust", &json!({"providers": ["brave", "google"]}));
        assert_eq!(allow.len(), 2);
        let deny = search(
            "rust",
            &json!({"disabledProviders": ["wikipedia", "brave"]}),
        );
        assert_eq!(deny.len(), 1);
        assert_eq!(deny[0]["provider"], json!("google"));
        // Unknown ids ignored; disabling everything falls back to Google.
        let none = search("rust", &json!({"providers": ["nope"]}));
        assert_eq!(none.len(), 1);
        assert_eq!(none[0]["provider"], json!("google"));
    }

    #[test]
    fn template_resolution_precedence() {
        // Built-in table.
        assert_eq!(
            resolve_template_string(&json!({}), "wikipedia"),
            "https://en.wikipedia.org/w/index.php?search={query}"
        );
        // Legacy `url` overrides Google only.
        let opts = json!({"url": "https://legacy.example/?q={query}"});
        assert_eq!(
            resolve_template_string(&opts, "google"),
            "https://legacy.example/?q={query}"
        );
        assert!(resolve_template_string(&opts, "brave").starts_with("https://search.brave.com"));
        // providerUrls wins over both, unknown provider falls back.
        let opts = json!({
            "url": "https://legacy.example/?q={query}",
            "providerUrls": {"google": "https://custom.example/?q={query}"}
        });
        assert_eq!(
            resolve_template_string(&opts, "google"),
            "https://custom.example/?q={query}"
        );
        assert!(resolve_template_string(&opts, "nope").contains("custom.example"));
    }
}
