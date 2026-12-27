use std::ffi::{c_char, CStr, CString};

use neoscope_core::ipc;
use serde_json::json;

#[no_mangle]
pub extern "C" fn neoscope_gui_search(query: *const c_char) -> *mut c_char {
    let query = unsafe {
        if query.is_null() {
            ""
        } else {
            CStr::from_ptr(query).to_str().unwrap_or("")
        }
    };
    let resp = ipc::send_request(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd":"search","query": query}),
    );
    let json = match resp {
        Ok(v) => v
            .get("results")
            .cloned()
            .unwrap_or_else(|| json!([]))
            .to_string(),
        Err(_) => "[]".to_string(),
    };
    CString::new(json)
        .unwrap_or_else(|_| CString::new("[]").unwrap())
        .into_raw()
}

#[no_mangle]
pub extern "C" fn neoscope_gui_launch(exec: *const c_char, terminal: bool) -> bool {
    let exec = unsafe {
        if exec.is_null() {
            return false;
        }
        match CStr::from_ptr(exec).to_str() {
            Ok(s) => s,
            Err(_) => return false,
        }
    };
    let resp = ipc::send_request(
        &neoscope_core::paths::socket_path(),
        &json!({"cmd":"launch","exec": exec, "terminal": terminal}),
    );
    matches!(resp, Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true))
}

#[no_mangle]
pub extern "C" fn neoscope_gui_free_string(s: *mut c_char) {
    if s.is_null() {
        return;
    }
    unsafe {
        drop(CString::from_raw(s));
    }
}
