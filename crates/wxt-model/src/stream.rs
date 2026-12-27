//! M0 统一流契约。适配器先把厂商事件转成这里的事件，再按一轮尝试聚合。

use serde::Deserialize;
use wxt_domain::Usage;
use wxt_engine::provider::{ModelError, ModelResponse};

/// 防止错误分块或无终止标志的流无界占用内存。
const MAX_ANSWER_BYTES: usize = 64 * 1024;

/// 归一化后的 usage 表示累计值。只有明确标为 final_report 的值才能结算。
#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Frame {
    Start,
    Text {
        value: String,
    },
    /// M0 仅接受文本。结构片段必须与学生可见文字完全分隔。
    Structured {
        #[serde(rename = "value")]
        _value: String,
    },
    Usage {
        input_tokens: u64,
        output_tokens: u64,
        cost_micros: u64,
        final_report: bool,
    },
    Complete,
    Truncated,
    Refused,
    Interrupted,
    Error,
}

impl Frame {
    pub(crate) fn final_usage(u: Usage) -> Self {
        Self::Usage {
            input_tokens: u.input_tokens,
            output_tokens: u.output_tokens,
            cost_micros: u.cost_micros,
            final_report: true,
        }
    }
}

pub(crate) fn failure(error: ModelError) -> ModelResponse {
    ModelResponse {
        result: Err(error),
        usage: None,
    }
}

/// 只有正常终止且非空的文本可以交给下一层审核。无论分块是否恰好构成一句
/// 完整的话，缺失终止事件都视为断流。模型错误和本地拒收不会抹掉已确认用量。
pub(crate) fn aggregate(frames: &[Frame], max_output_tokens: u64) -> ModelResponse {
    let Some((Frame::Start, rest)) = frames.split_first() else {
        return failure(if frames.is_empty() {
            ModelError::Interrupted
        } else {
            ModelError::Protocol
        });
    };

    let mut text = String::new();
    let mut previous: Option<Usage> = None;
    let mut usage = None;
    let mut stop = None;
    let mut too_large = false;
    let mut invalid_body = false;
    for frame in rest {
        // 正文一旦违反协议就永久拒绝展示，仍需检查后面的累计报告。
        // 这样既不会漏掉唯一的结算值，也不会漏查终止事件之后的冲突。
        invalid_body |= stop.is_some();
        match frame {
            Frame::Start | Frame::Structured { .. } => invalid_body = true,
            Frame::Text { value } => {
                if text.len().saturating_add(value.len()) > MAX_ANSWER_BYTES {
                    too_large = true;
                } else if !too_large {
                    text.push_str(value);
                }
            }
            Frame::Usage {
                input_tokens,
                output_tokens,
                cost_micros,
                final_report,
            } => {
                let next = Usage {
                    input_tokens: *input_tokens,
                    output_tokens: *output_tokens,
                    cost_micros: *cost_micros,
                };
                // 不累加累计值，冲突报告不能作为可信用量。
                if previous.is_some_and(|old| {
                    old.input_tokens > next.input_tokens
                        || old.output_tokens > next.output_tokens
                        || old.cost_micros > next.cost_micros
                }) || usage.is_some_and(|confirmed| confirmed != next)
                {
                    return failure(ModelError::Protocol);
                }
                previous = Some(next);
                if *final_report {
                    usage = Some(next);
                }
            }
            Frame::Complete => stop = Some(Ok(())),
            Frame::Truncated => stop = Some(Err(ModelError::Truncated)),
            Frame::Refused => stop = Some(Err(ModelError::Refused)),
            Frame::Interrupted => stop = Some(Err(ModelError::Interrupted)),
            Frame::Error => stop = Some(Err(ModelError::Failed)),
        }
    }

    let result = match stop {
        _ if invalid_body => Err(ModelError::Protocol),
        None => Err(ModelError::Interrupted),
        Some(Err(error)) => Err(error),
        Some(Ok(())) if too_large || text.chars().count() as u64 > max_output_tokens => {
            Err(ModelError::TooLarge)
        }
        Some(Ok(())) if text.trim().is_empty() => Err(ModelError::Protocol),
        Some(Ok(())) => Ok(text),
    };
    ModelResponse { result, usage }
}
