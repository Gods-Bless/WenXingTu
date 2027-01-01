//! The response is untrusted. Never forward raw events, tool calls, provider
//! explanations, or reasoning. A complete answer and a bill are separate facts.
use super::{DeepSeekModel, MAX_OUTPUT, WINDOW};
use crate::stream::failure;
use serde::{Deserialize, Serialize, de::IgnoredAny};
use wxt_domain::Usage;
use wxt_engine::provider::{ModelError, ModelRequest, ModelResponse};

const MAX_TEXT: usize = 64 * 1024;

// On phones the real credential never enters Rust. Reject key-shaped text
// even if the provider split the echo over multiple events.
pub(super) fn leaks(text: &str, secret: Option<&str>) -> bool {
    if let Some(secret) = secret {
        return text.contains(secret);
    }
    text.match_indices("sk-").any(|(index, _)| {
        text.as_bytes()
            .get(index + 3..index + 19)
            .is_some_and(|part| {
                part.iter()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
    })
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'static str,
    content: &'a str,
}

// Explicit wire allowlist. ModelRequest is deliberately not serializable.
pub(super) fn encode(model: DeepSeekModel, req: &ModelRequest) -> Result<Vec<u8>, ModelError> {
    if req.system.trim().is_empty()
        || req.question.trim().is_empty()
        || !(1..=MAX_OUTPUT).contains(&req.max_output_tokens)
    {
        return Err(ModelError::InvalidRequest);
    }
    // Reject oversized histories before producing a second copy of their text.
    let content_len = req.history.iter().fold(
        req.system.len().saturating_add(req.question.len()),
        |len, pair| {
            len.saturating_add(pair.question.len())
                .saturating_add(pair.answer.len())
        },
    );
    if content_len as u64 > WINDOW - req.max_output_tokens {
        return Err(ModelError::TooLarge);
    }
    let mut messages = vec![Message {
        role: "system",
        content: &req.system,
    }];
    for pair in &req.history {
        messages.push(Message {
            role: "user",
            content: &pair.question,
        });
        messages.push(Message {
            role: "assistant",
            content: &pair.answer,
        });
    }
    messages.push(Message {
        role: "user",
        content: &req.question,
    });
    // Prefer stable explanations over sampling several alternative phrasings.
    // This is not a determinism or factuality guarantee.
    let body = serde_json::json!({
        "model": model.id(),
        "messages": messages,
        "max_tokens": req.max_output_tokens,
        "temperature": 0.2,
        "stream": true,
        "stream_options": {"include_usage": true},
        "thinking": {"type": "disabled"},
    });
    let bytes = serde_json::to_vec(&body).map_err(|_| ModelError::InvalidRequest)?;
    if bytes.len() as u64 > WINDOW - req.max_output_tokens {
        return Err(ModelError::TooLarge);
    }
    Ok(bytes)
}

// Typed fields also reject duplicate keys in reports. Never deserialize
// reasoning_content into a string owned by the application.
#[derive(Deserialize)]
struct Chunk {
    id: String,
    model: String,
    choices: Vec<Choice>,
    usage: Option<TokenReport>,
    error: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct Choice {
    index: usize,
    finish_reason: Option<String>,
    delta: Option<Content>,
    message: Option<Content>,
}

#[derive(Deserialize)]
struct Content {
    role: Option<String>,
    content: Option<String>,
    refusal: Option<IgnoredAny>,
    tool_calls: Option<IgnoredAny>,
    function_call: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct TokenReport {
    prompt_tokens: u64,
    completion_tokens: u64,
    total_tokens: u64,
    prompt_cache_hit_tokens: Option<u64>,
    prompt_cache_miss_tokens: Option<u64>,
    prompt_tokens_details: Option<PromptDetails>,
}

#[derive(Deserialize)]
struct PromptDetails {
    cached_tokens: Option<u64>,
}

impl TokenReport {
    fn verified(self, model: DeepSeekModel, limit: u64) -> Result<Usage, ModelError> {
        let input = self.prompt_tokens;
        let output = self.completion_tokens;
        let cached = self.prompt_tokens_details.and_then(|d| d.cached_tokens);
        let hit = self.prompt_cache_hit_tokens.or(cached).unwrap_or(0);
        let miss = input.checked_sub(hit).ok_or(ModelError::Protocol)?;
        if input == 0
            || output > limit
            || input.checked_add(output) != Some(self.total_tokens)
            || self.total_tokens > WINDOW
            || cached.is_some_and(|n| n != hit)
            || self.prompt_cache_miss_tokens.is_some_and(|n| n != miss)
        {
            return Err(ModelError::Protocol);
        }
        Ok(Usage {
            input_tokens: input,
            output_tokens: output,
            cost_micros: model.price(hit, miss, output),
        })
    }
}

#[derive(Default)]
struct Reply {
    identity: Option<(String, String)>,
    text: String,
    finish: Option<Result<(), ModelError>>,
    refused: bool,
    invalid: bool,
    too_large: bool,
    usage: Option<Usage>,
}

impl Reply {
    fn accept(
        &mut self,
        model: DeepSeekModel,
        data: &str,
        streaming: bool,
        limit: u64,
    ) -> Result<(), ModelError> {
        let chunk: Chunk = serde_json::from_str(data).map_err(|_| ModelError::Protocol)?;
        if !model.accepts(&chunk.model)
            || chunk.id.is_empty()
            || chunk.id.len() > 256
            || chunk.id.chars().any(char::is_control)
        {
            return Err(ModelError::Protocol);
        }
        let identity = (chunk.id, chunk.model);
        if self.identity.as_ref().is_some_and(|id| id != &identity) {
            return Err(ModelError::Protocol);
        }
        self.identity = Some(identity);
        self.invalid |= chunk.error.is_some();

        // DeepSeek attaches usage to the final stop chunk. Also support the
        // Chat Completions convention of a following usage-only frame.
        match chunk.choices.len() {
            0 if streaming && self.finish.is_some() && chunk.usage.is_some() => {}
            1 if self.finish.is_none() => {
                let choice = chunk.choices.into_iter().next().expect("one choice");
                self.invalid |= choice.index != 0;
                match (streaming, choice.delta, choice.message) {
                    (true, Some(part), None) | (false, None, Some(part)) => {
                        self.invalid |=
                            part.role.as_deref().is_some_and(|role| role != "assistant")
                                || (!streaming && part.role.is_none())
                                || part.tool_calls.is_some()
                                || part.function_call.is_some();
                        self.refused |= part.refusal.is_some();
                        if let Some(s) = part.content {
                            self.too_large |= self.text.len().saturating_add(s.len()) > MAX_TEXT;
                            if !self.too_large {
                                self.text.push_str(&s);
                            }
                        }
                    }
                    _ => self.invalid = true,
                }
                self.finish = choice.finish_reason.as_deref().map(|reason| match reason {
                    "stop" => Ok(()),
                    "length" => Err(ModelError::Truncated),
                    "content_filter" => Err(ModelError::Refused),
                    "insufficient_system_resource" => Err(ModelError::Unavailable),
                    "aborted" => Err(ModelError::Interrupted),
                    _ => Err(ModelError::Protocol),
                });
            }
            _ => self.invalid = true,
        }
        if let Some(report) = chunk.usage {
            let usage = report.verified(model, limit)?;
            if self.finish.is_none()
                || self.usage.is_some_and(|u| u != usage)
                || (!self.text.is_empty() && usage.output_tokens == 0)
            {
                return Err(ModelError::Protocol);
            }
            self.usage = Some(usage);
        }
        Ok(())
    }

    fn complete(
        self,
        done: bool,
        secret: Option<&str>,
        request_id: &mut Option<String>,
    ) -> ModelResponse {
        if let Some((id, _)) = self.identity
            && id.len() == 36
            && !leaks(&id, secret)
            && id.bytes().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
        {
            *request_id = Some(id);
        }
        let result = if self.invalid {
            Err(ModelError::Protocol)
        } else if !done || self.finish.is_none() {
            Err(ModelError::Interrupted)
        } else if self.refused
            || leaks(&self.text, secret)
            || self.text.contains("<think>")
            || self.text.contains("</think>")
        {
            Err(ModelError::Refused)
        } else if let Some(Err(err)) = self.finish {
            Err(err)
        } else if self.too_large {
            Err(ModelError::TooLarge)
        } else if self.text.trim().is_empty() {
            Err(ModelError::Protocol)
        } else {
            Ok(self.text)
        };
        ModelResponse {
            result,
            usage: self.usage,
        }
    }
}

pub(super) fn decode(
    model: DeepSeekModel,
    bytes: &[u8],
    limit: u64,
    secret: Option<&str>,
    request_id: &mut Option<String>,
) -> ModelResponse {
    if bytes.len() > 2 * 1024 * 1024 {
        return failure(ModelError::TooLarge);
    }
    let Ok(raw) = std::str::from_utf8(bytes) else {
        return failure(ModelError::Protocol);
    };
    let input = raw.trim_start_matches('\u{feff}').trim();
    let mut reply = Reply::default();
    if input.starts_with('{') {
        return match reply.accept(model, input, false, limit) {
            Ok(()) => reply.complete(true, secret, request_id),
            Err(e) => failure(e),
        };
    }
    let mut done = false;
    for line in input.lines() {
        if line.trim().is_empty() || line.starts_with(':') {
            continue;
        }
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            return failure(ModelError::Protocol);
        };
        // A frame after [DONE] may contradict a verified bill, but can never
        // supply a missing one. Leave unverified charges pending.
        if done && reply.usage.is_none() {
            return failure(ModelError::Protocol);
        }
        reply.invalid |= done;
        if data == "[DONE]" {
            done = true;
        } else if let Err(e) = reply.accept(model, data, true, limit) {
            return failure(e);
        }
    }
    reply.complete(done, secret, request_id)
}
