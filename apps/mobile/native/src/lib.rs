//! C boundary used by a single Flutter engine. Only copied UTF-8 JSON crosses it.
//! No native pointer is used as a session id. Reloads replace the old host and
//! its in-flight turn. A stale isolate cannot close, acknowledge or submit
//! requests to the new host.
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    panic::catch_unwind,
    ptr,
    sync::Mutex,
};
use wxt_host::{Mobile, MobileService};

struct Slot {
    serial: u64,
    host: Option<Mobile>,
}

static SESSION: Mutex<Slot> = Mutex::new(Slot {
    serial: 0,
    host: None,
});
const INVALID: &str = "无效的本机操作。";
const CLOSED: &str = "本次连接已结束。";

fn exchange(message: &str) -> Result<String, &'static str> {
    if message.len() > 16 * 1024 * 1024 {
        return Err(INVALID);
    }
    let data: Value = serde_json::from_str(message).map_err(|_| INVALID)?;
    let op = data["op"].as_str().ok_or(INVALID)?;
    let mut slot = SESSION.lock().map_err(|_| CLOSED)?;
    if op == "/open" {
        let root = data["root"]
            .as_str()
            .filter(|r| std::path::Path::new(r).is_absolute() && !r.contains('\0'))
            .ok_or(INVALID)?;
        let online = data["online"].as_bool().ok_or(INVALID)?;
        // A malformed reconfiguration must not close the current writer.
        let limits = match (&data["maxRequests"], &data["budgetFen"]) {
            (Value::Null, Value::Null) => None,
            (requests, budget) if online => Some((
                requests
                    .as_u64()
                    .filter(|r| (1..=1000).contains(r))
                    .ok_or(INVALID)?,
                budget
                    .as_u64()
                    .filter(|b| (1..=10000).contains(b))
                    .ok_or(INVALID)?,
            )),
            _ => return Err(INVALID),
        };
        let provider = match &data["provider"] {
            Value::Null => None,
            Value::String(s) => Some(s.clone()),
            _ => return Err(INVALID),
        };
        let model = match &data["model"] {
            Value::Null => None,
            Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
            Value::String(_) => None,
            _ => return Err(INVALID),
        };
        let base_url = match &data["baseUrl"] {
            Value::Null => None,
            Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
            Value::String(_) => None,
            _ => return Err(INVALID),
        };
        let max_tokens = match &data["maxTokens"] {
            Value::Null => None,
            v if online => Some(
                v.as_u64()
                    .filter(|t| (1_000..=100_000_000).contains(t))
                    .ok_or(INVALID)?,
            ),
            _ => return Err(INVALID),
        };
        if !online && (provider.is_some() || model.is_some() || base_url.is_some()) {
            return Err(INVALID);
        }
        // Validate non-secret service configuration before closing the current writer.
        let service_plan = if online
            && (provider.is_some()
                || model.is_some()
                || base_url.is_some()
                || max_tokens.is_some())
        {
            let service = MobileService {
                provider: provider.unwrap_or_else(|| "deepseek".into()),
                model,
                base_url,
                max_requests: limits.map(|(r, _)| r),
                budget_fen: limits.map(|(_, b)| b),
                max_tokens,
            };
            service.validate()?;
            Some(service)
        } else {
            None
        };
        if let Some(old) = slot.host.take() {
            old.close()?;
        }
        slot.serial = slot.serial.checked_add(1).ok_or(CLOSED)?;
        slot.host = Some(match (service_plan, limits) {
            (Some(service), _) => Mobile::open_service(root.into(), service)?,
            (None, None) => Mobile::open(root.into(), online)?,
            (None, Some((requests, budget))) => {
                Mobile::open_with_limits(root.into(), true, requests, budget)?
            }
        });
        return Ok(json!({"host":slot.serial}).to_string());
    }
    if data["host"].as_u64() != Some(slot.serial) {
        return Err(CLOSED);
    }
    if op == "/close" {
        slot.host.take().ok_or(CLOSED)?.close()?;
        return Ok("{}".into());
    }
    let host = slot.host.as_ref().ok_or(CLOSED)?;
    host.exchange(op, &data["body"].to_string())
}

/// Execute on the background isolate, never on the platform UI thread.
///
/// # Safety
/// The caller owns an immutable NUL-terminated input for the duration of this
/// call. A non-null result must be released exactly once with wxt_free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wxt_call(request: *const c_char) -> *mut c_char {
    if request.is_null() {
        return ptr::null_mut();
    }
    catch_unwind(|| {
        // SAFETY: the C ABI requires a readable UTF-8 string until we return.
        let bytes = unsafe { CStr::from_ptr(request) };
        let result = bytes
            .to_str()
            .map_err(|_| INVALID)
            .and_then(exchange)
            .unwrap_or_else(|error| json!({"error": error}).to_string());
        CString::new(result).map_or(ptr::null_mut(), CString::into_raw)
    })
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// Pass null or an unmodified, still-owned pointer returned by wxt_call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wxt_free(response: *mut c_char) {
    if !response.is_null() {
        // SAFETY: allocation and deallocation both use this library's CString.
        drop(unsafe { CString::from_raw(response) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(request: &[u8]) -> Value {
        let input = CString::new(request).unwrap();
        // SAFETY: input lives through the call, and output is read before a single free.
        unsafe {
            let out = wxt_call(input.as_ptr());
            assert!(!out.is_null());
            let result = serde_json::from_slice(CStr::from_ptr(out).to_bytes()).unwrap();
            wxt_free(out);
            result
        }
    }

    #[test]
    fn rejects_bad_encoding_and_unopened_handles() {
        for data in [
            b"\xff".as_slice(),
            b"{",
            br#"{"op":"/open","root":"relative","online":false}"#,
            br#"{"host":3,"op":"/state"}"#,
        ] {
            assert!(call(data)["error"].is_string());
        }
        // SAFETY: null is explicitly allowed and never dereferenced.
        unsafe {
            assert!(wxt_call(ptr::null()).is_null());
            wxt_free(ptr::null_mut());
        }
    }
}
