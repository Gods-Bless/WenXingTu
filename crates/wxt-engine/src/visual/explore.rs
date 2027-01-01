//! A bounded set of examples tied to a released diagram. All calculations
//! happen here. The browser may select an existing step, never supply a fact.
use super::{Diagram, Level};
use serde::Serialize;
use std::cmp::Ordering;

mod checks;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug)]
pub(super) enum Source {
    Triangle { pair: bool, outside: bool },
    Search,
    Dissolve { material: &'static str },
}

#[derive(Debug, Serialize)]
pub struct Exploration {
    version: u8,
    topic: &'static str,
    level: Level,
    summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    numbers: Option<&'static [u8]>,
    states: Vec<Step>,
    #[serde(skip)]
    original: String,
}

#[derive(Debug, Serialize)]
struct Step {
    id: String,
    summary: String,
    label: String,
    #[serde(flatten)]
    frame: Frame,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(untagged)]
enum Frame {
    Triangle {
        x: u8,
        h: u8,
        area: u8,
    },
    Search {
        target: u8,
        step: usize,
        mid: Option<usize>,
        // The next half-open interval. A hit retains just the found cell.
        lo: usize,
        hi: usize,
        result: Outcome,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Start,
    Left,
    Right,
    Found,
    Missing,
}

/// Frozen at the moment of submission. No student or model text, and no
/// browser-provided values, enter this description.
#[derive(Clone, Debug)]
pub struct Reference {
    topic: &'static str,
    summary: String,
    facts: String,
    frame: Option<Frame>,
}

impl Reference {
    pub fn topic(&self) -> &'static str {
        self.topic
    }
    /// Visible conditions only. No calculated answer or next step.
    pub fn summary(&self) -> &str {
        &self.summary
    }
    pub fn facts(&self) -> &str {
        &self.facts
    }
    pub fn fallback(&self) -> &str {
        self.facts()
    }
}

impl Exploration {
    pub fn reference(&self, state: &str) -> Option<Reference> {
        let (summary, facts, frame) = if state == "original" {
            (&self.summary, self.original.clone(), None)
        } else {
            let step = self.states.iter().find(|s| s.id == state)?;
            (&step.summary, step.facts(), Some(step.frame))
        };
        Some(Reference {
            topic: self.topic,
            summary: summary.clone(),
            facts,
            frame,
        })
    }
}

pub fn exploration(d: &Diagram) -> Option<Exploration> {
    if d.version != 1 || !d.valid() {
        return None;
    }
    let mut states = Vec::new();
    let mut numbers = None;
    let (summary, original) = match d.source? {
        Source::Triangle { pair, outside } => {
            for h in [4, 2] {
                for x in [3, 5, 8] {
                    states.push(triangle(x, h, d.level));
                }
            }
            let drawing = if pair {
                "两个一样的三角形拼合"
            } else {
                "一个三角形的底与高"
            };
            let position = if outside {
                "底边右侧的延长线上"
            } else {
                "底边上"
            };
            let reason = if pair {
                "两个全等三角形拼成同底等高的平行四边形，每个都占一半，所以三角形面积等于底乘高再除以二。"
            } else {
                "高是顶点到底边所在直线的垂直距离，斜着量会更长。"
            };
            (
                format!("三角形原图 · {drawing}，蓝色虚线的下端在{position}，未标尺寸"),
                format!(
                    "原图中，从顶点向底边所在的直线作垂线，垂足在{position}。蓝色虚线段表示高。{reason}"
                ),
            )
        }
        Source::Search => {
            numbers = Some(NUMBERS);
            for target in SEARCH_TARGETS {
                search(target, d.level, &mut states);
            }
            ("二分查找原图 · 七格按从小到大排列，先比较第 4 格，未指定数值或目标".into(),
             "原图中七格从小到大排列。目标比第 4 格小就只看左边三格，比它大就只看右边三格，相等就找到了。带点的格子表示下一轮的查找范围。".into())
        }
        Source::Dissolve { material } => {
            let (view, reason) = match d.level {
                Level::Simple => (
                    "条长表示已溶的量",
                    "搅动时通常溶得快些，条先变长。等到都溶不下更多时，两条就一样长。",
                ),
                Level::Core => (
                    "横轴是时间，纵轴是已溶的质量",
                    "搅动让颗粒周围的浓溶液更快散开，加快溶解，却不改变上限，所以两条曲线最后一样高。",
                ),
                Level::Deep => (
                    "横轴是时间，纵轴是已溶的质量",
                    "搅动加快传质，却不改变饱和时的溶解度。两条曲线最终一样高，溶解和结晶达到动态平衡。",
                ),
            };
            (
                format!("溶解原图 · 同温、等量水、{material}过量，比较搅动与静置，{view}"),
                format!(
                    "图里水一样多，温度相同，两杯的{material}都多到有剩余。绿色表示搅动，棕色表示静置。{view}。{reason}"
                ),
            )
        }
    };
    Some(Exploration {
        version: 1,
        topic: d.id,
        level: d.level,
        summary,
        numbers,
        states,
        original,
    })
}

fn triangle(x: u8, h: u8, level: Level) -> Step {
    let area = 6 * h / 2;
    let foot = match x {
        3 => "底边中点",
        5 => "底边上距左端 5 格处",
        _ => "底边右侧延长线上，距右端 2 格",
    };
    // Steps are snapshots. Do not invent the order in which the controls
    // were used (a horizontal move can equally happen at either height).
    let summary = format!("三角形示例 · 底 6 格，初始高 4 格，现高 {h} 格，垂足在{foot}");
    let label = match (level, h, x) {
        (Level::Simple, 2, _) => "和最初比，高和面积都只有一半。只往旁边挪，面积不变。",
        (Level::Simple, _, 8) => "把底边往右延长，竖着量下来还是 4 格。",
        (Level::Simple, _, 5) => "顶点往右走了，竖着量下来的高度没变。",
        (Level::Simple, _, _) => "从顶点竖着量到底边，有 4 格高。",
        (Level::Core, 2, _) => "和初始图相比，高减半，面积也减半。只横移不改变面积。",
        (Level::Core, _, 8) => "垂足落在底边的延长线上，垂直距离仍是 4 格。",
        (Level::Core, _, _) => "沿平行于底边的直线移动顶点，底和高都不变。",
        (Level::Deep, 2, _) => "固定底 b，面积与高 h 成正比。现面积为初始的一半。",
        (Level::Deep, _, _) => "S = bh ÷ 2。顶点沿平行线移动时，垂直距离 h 不变。",
    };
    Step {
        id: format!("t{x}-{h}"),
        summary,
        label: label.into(),
        frame: Frame::Triangle { x, h, area },
    }
}

const NUMBERS: &[u8] = &[2, 4, 6, 8, 10, 12, 14];
const SEARCH_TARGETS: [u8; 4] = [10, 8, 2, 9];

fn values(ns: &[u8]) -> String {
    ns.iter().map(u8::to_string).collect::<Vec<_>>().join("、")
}

impl Reference {
    /// Keep the worked example on the same path as the initial interactive
    /// search. Neither a previous model answer nor the client supplies values.
    pub(crate) fn search_example() -> String {
        let target = SEARCH_TARGETS[0];
        let mut path = Vec::new();
        search(target, Level::Core, &mut path);
        let mut example = format!("例如，从小到大排好 {}，要找 {target}。", values(NUMBERS));
        for step in &path {
            if let Frame::Search {
                step: n,
                mid: Some(i),
                result,
                ..
            } = step.frame
            {
                if result == Outcome::Found {
                    example.push_str(&step.label);
                } else {
                    let action = if n == 1 {
                        "先看正中间的"
                    } else {
                        "再看剩下这些数中间的"
                    };
                    example.push_str(&format!("{action} {}。{}", NUMBERS[i], step.label));
                }
            }
        }
        example
    }
}

fn search(target: u8, level: Level, states: &mut Vec<Step>) {
    use Outcome::*;
    let base = format!("查找示例 · {} 升序，找 {target}", values(NUMBERS));
    let (mut lo, mut hi) = (0, NUMBERS.len());
    let mut compared = vec![];
    let mut mid = None;
    let mut result = Start;
    loop {
        let step = compared.len();
        let (summary, label) = if let Some(&pivot) = compared.last() {
            let label = match result {
                Found => format!("第 {step} 次比较，正好找到 {target}。"),
                Missing => format!("最后一格是 {pivot}，也不等于 {target}。已经没有候选了。"),
                _ => {
                    let (size, side) = if result == Left {
                        ("小", "左")
                    } else {
                        ("大", "右")
                    };
                    let keep = values(&NUMBERS[lo..hi]);
                    match level {
                        Level::Simple => format!(
                            "{target} 比 {pivot} {size}，只在它{side}边剩下的 {keep} 里找。"
                        ),
                        Level::Core => format!(
                            "{target} 比 {pivot} {size}。按升序，只保留它{side}侧的 {keep}。"
                        ),
                        Level::Deep if hi == lo + 1 => format!(
                            "{target} 比 {pivot} {size}，只保留{side}侧第 {hi} 格的 {keep}。"
                        ),
                        Level::Deep => format!(
                            "{target} 比 {pivot} {size}，候选缩至{side}侧第 {} 至 {hi} 格，即 {keep}。",
                            lo + 1
                        ),
                    }
                }
            };
            (format!("{base}，已依次比较 {}", values(&compared)), label)
        } else {
            let label = match level {
                Level::Simple => "先看正中间的一格。",
                Level::Core => "数已从小到大排好，每次只比较剩余范围的中间值。",
                Level::Deep => "每次未命中，候选数至多减到一半。七格至多比较三次。",
            };
            (format!("{base}，尚未比较"), label.into())
        };
        states.push(Step {
            id: format!("b{target}-{step}"),
            summary,
            label,
            frame: Frame::Search {
                target,
                step,
                mid,
                lo,
                hi,
                result,
            },
        });
        if matches!(result, Found | Missing) {
            break;
        }
        let i = lo + (hi - lo) / 2;
        mid = Some(i);
        compared.push(NUMBERS[i]);
        result = match target.cmp(&NUMBERS[i]) {
            Ordering::Less => {
                hi = i;
                Left
            }
            Ordering::Greater => {
                lo = i + 1;
                Right
            }
            Ordering::Equal => {
                lo = i;
                hi = i + 1;
                Found
            }
        };
        if lo == hi {
            result = Missing;
        }
    }
}

impl Step {
    fn facts(&self) -> String {
        match self.frame {
            Frame::Triangle { x, h, area } => {
                let outline = if (x, h) == (3, 4) {
                    ""
                } else {
                    "灰色虚线是起始轮廓。"
                };
                let foot = if x > 6 {
                    "垂足落在底边右侧的延长线上。"
                } else {
                    ""
                };
                let change = if h == 4 {
                    "和初始图相比，高和面积都相同。"
                } else {
                    "和初始图相比，高和面积都只有一半，面积比最初的 12 平方格少了 6 平方格。"
                };
                format!(
                    "这个示例的底为 6 格，高为 {h} 格，面积为 6 × {h} ÷ 2 = {area} 平方格。{outline}蓝色虚线段的长度是顶点到底边所在直线的垂直距离。{foot}{change}只横移顶点时，底和高都不变，面积也不变。"
                )
            }
            Frame::Search {
                target,
                mid,
                lo,
                hi,
                result,
                ..
            } => {
                let last = mid.map_or_else(String::new, |i| {
                    let pivot = NUMBERS[i];
                    match result {
                        Outcome::Right => format!(
                            "刚比较的是 {pivot}。它和左边的数都小于 {target}，所以能一起排除。"
                        ),
                        Outcome::Left => format!(
                            "刚比较的是 {pivot}。它和右边的数都大于 {target}，所以能一起排除。"
                        ),
                        _ => format!("刚比较的是 {pivot}。"),
                    }
                });
                let next = match result {
                    Outcome::Found => "这次就可以停下。".to_owned(),
                    Outcome::Missing if lo > 0 && lo < NUMBERS.len() => format!(
                        "目标 {target} 介于 {} 和 {} 之间，两格相邻，所以序列中没有它。",
                        NUMBERS[lo - 1],
                        NUMBERS[lo]
                    ),
                    Outcome::Missing => "已经检查到序列的边界。".to_owned(),
                    _ => {
                        let i = lo + (hi - lo) / 2;
                        format!(
                            "带点的是当前候选。下一次取这些候选的中间值，比较第 {} 格的 {}，这次还没比它。",
                            i + 1,
                            NUMBERS[i]
                        )
                    }
                };
                format!(
                    "示例从小到大排列，目标是 {target}。{last}{}{next}",
                    self.label
                )
            }
        }
    }
}
