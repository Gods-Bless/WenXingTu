//! Credential echo detection across all model providers.
//! On phones, the real key stays in Dart and never enters Rust; reject common
//! API key shapes even if split across streaming events.

pub(crate) fn leaks(text: &str, secret: Option<&str>) -> bool {
    if let Some(secret) = secret
        && !secret.is_empty()
        && text.contains(secret)
    {
        return true;
    }
    let has_sk = text.match_indices("sk-").any(|(index, _)| {
        text.as_bytes()
            .get(index + 3..index + 19)
            .is_some_and(|part| {
                part.iter()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
    });
    if has_sk {
        return true;
    }
    text.match_indices("AIza").any(|(index, _)| {
        text.as_bytes()
            .get(index + 4..index + 24)
            .is_some_and(|part| {
                part.iter()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
    })
}

pub(crate) fn contains_thinking_tags(text: &str) -> bool {
    text.contains("<think>") || text.contains("</think>")
}
