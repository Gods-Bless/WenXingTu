//! Conservative recognizers for a small, reviewed set of propositions.
//! Every rule runs on a single speaker's words. A correct answer can never
//! fill a gap in the child's reasoning or supply a missing condition.
use crate::*;
use std::collections::BTreeMap;

mod additions;
mod attribution;
mod buoyancy;
pub(crate) mod phrases;
mod topics;
mod v3;
use phrases::{ALIASES, any, before_feedback, guess, normalized, question, quoted, reason};

#[derive(Clone, Copy)]
struct Finding {
    conclusion: Check,
    reasoning: Check,
    application: bool,
    transfer: bool,
}

impl Finding {
    fn unknown() -> Self {
        Self {
            conclusion: Check::Unchecked,
            reasoning: Check::Unchecked,
            application: false,
            transfer: false,
        }
    }
    fn matched(explained: bool) -> Self {
        Self {
            conclusion: Check::Consistent,
            reasoning: if explained {
                Check::Consistent
            } else {
                Check::Unchecked
            },
            ..Self::unknown()
        }
    }
    fn conflict() -> Self {
        Self {
            conclusion: Check::Conflicting,
            ..Self::unknown()
        }
    }
}

fn water_context(t: &str, edition: Edition) -> Context {
    let base = match (any(t, &["瓶", "杯"]), any(t, &["露珠", "露水", "晨露"])) {
        (true, true) => Context::Both,
        (true, false) => Context::Bottle,
        (false, true) => Context::Dew,
        _ => Context::Unspecified,
    };
    if edition == Edition::Current {
        v3::glass_context(t, base)
    } else {
        base
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edition {
    V1,
    V2,
    Current,
}

struct Extractor<'a> {
    edition: Edition,
    role: Source,
    support: Support,
    text: &'a str,
    hits: BTreeMap<String, Evidence>,
}

impl Extractor<'_> {
    fn record(&mut self, key: &str, f: Finding) {
        let def = definition(key).expect("reviewed object id");
        let t = self.text;
        let (action, conclusion, reasoning) = if self.role == Source::Teacher {
            (Action::Shown, Check::Unchecked, Check::Unchecked)
        } else if question(t) {
            (Action::Asked, Check::Unchecked, Check::Unchecked)
        } else if guess(t) {
            (Action::Guessed, f.conclusion, Check::Unchecked)
        } else if any(
            t,
            &[
                "不对",
                "未必",
                "说错",
                "不一定",
                "并非",
                "错误",
                "并不",
                "没有依据",
                "其实不是",
                "误以为",
                "假如不是",
                "并没有",
                "反例",
                "说法不成立",
                "这句话不成立",
                "说反了",
                "不是因为",
                "不是说",
                "错误示范",
                "不符合",
            ],
        ) {
            (Action::Mentioned, Check::Unchecked, Check::Unchecked)
        } else {
            let action = if f.reasoning == Check::Consistent {
                if f.transfer {
                    Action::Transferred
                } else if f.application {
                    Action::Applied
                } else {
                    Action::Explained
                }
            } else if f.conclusion != Check::Unchecked {
                Action::Claimed
            } else {
                Action::Mentioned
            };
            (action, f.conclusion, f.reasoning)
        };
        let e = Evidence {
            key: key.to_owned(),
            kind: def.kind,
            label: def.label.to_owned(),
            source: self.role,
            context: if key == "condense_water" {
                water_context(t, self.edition)
            } else {
                Context::Unspecified
            },
            support: self.support,
            action,
            conclusion,
            reasoning,
            extractor_version: EXTRACTOR_VERSION,
            catalog_version: CATALOG_VERSION,
        };
        self.hits.insert(e.key.clone(), e);
    }

    fn has(&self, key: &str) -> bool {
        self.hits.contains_key(key)
    }

    fn concepts(&mut self) {
        let t = self.text;
        for &(key, aliases) in ALIASES {
            if any(t, aliases) {
                self.record(key, Finding::unknown());
            }
        }
        // "质量" can also mean product quality, which is outside this catalog.
        if t.contains("质量")
            && any(
                t,
                &[
                    "千克",
                    "公斤",
                    "克重",
                    "物体",
                    "体积",
                    "质量守恒",
                    "质量为",
                    "物理质量",
                    "惯性",
                    "质量和重量",
                ],
            )
            && !any(
                t,
                &[
                    "产品质量",
                    "商品质量",
                    "服务质量",
                    "质量很好",
                    "教学质量",
                    "质量差",
                    "质量好",
                ],
            )
        {
            self.record("mass", Finding::unknown());
        }
        if any(
            t,
            &[
                "商品质量",
                "产品质量",
                "服务质量",
                "生活质量",
                "质量好坏",
                "质量怎么样",
                "商品的质量",
            ],
        ) {
            self.hits.remove("mass");
        }
        if any(
            t,
            &[
                "人口密度",
                "像素密度",
                "概率密度",
                "能量密度",
                "交通密度",
                "建筑密度",
                "种群密度",
            ],
        ) {
            self.hits.remove("density");
        }
        if self.has("metaphor")
            && any(
                t,
                &[
                    "换个比喻",
                    "换一个比喻",
                    "用个比喻",
                    "用一个比喻",
                    "打个比喻",
                    "不要用比喻",
                ],
            )
        {
            self.hits.remove("metaphor");
        }
        if self.has("g")
            && !t.replace("重力加速度", "").contains("重力")
            && !any(t, &["总重", "船重", "自身重量"])
        {
            self.hits.remove("gravity");
        }
        if self.has("vapor") && t.contains("液化") {
            self.record("condensation", Finding::unknown());
        }
        if self.has("moon") && t.contains("反射") {
            self.record("reflection", Finding::unknown());
        }
        if self.has("binary_search") && t.contains("有序") {
            self.record("ordered", Finding::unknown());
        }
        if self.has("denominator") && t.contains("分子") {
            self.record("fraction", Finding::unknown());
        }
        if self.has("density")
            && self.has("mass")
            && self.has("volume")
            && question(t)
            && any(t, &["求", "计算", "关系", "比值", "公式"])
        {
            self.record("density_ratio", Finding::unknown());
        }
        if self.has("density")
            && any(
                t,
                &[
                    "单位体积的质量",
                    "单位体积内的质量",
                    "单位体积物质的质量",
                    "质量除以体积",
                    "质量与体积之比",
                    "质量/体积",
                ],
            )
        {
            let def = if any(
                t,
                &[
                    "密度不是",
                    "不等于",
                    "不是质量",
                    "不能用",
                    "不是单位体积",
                    "并不是",
                    "不应该",
                ],
            ) {
                Finding::unknown()
            } else {
                Finding::matched(false)
            };
            self.record("density", def);
            self.record("density_ratio", def);
        }
        if self.has("buoyancy")
            && !any(t, &["不是", "不向", "并不", "没有", "向下"])
            && any(t, &["液体对物体", "水对物体", "液体给物体", "水给物体"])
            && any(t, &["向上的力", "竖直向上"])
        {
            self.record("buoyancy", Finding::matched(false));
        }
    }
}
fn analyze(raw: &str, role: Source, prior_hint: bool, edition: Edition) -> Vec<Evidence> {
    if raw.is_empty() || raw.len() > 64 * 1024 {
        return vec![];
    }
    let normalized = normalized(raw);
    let text = if role == Source::Student {
        before_feedback(&normalized)
    } else {
        &normalized
    };
    let support = if role == Source::Teacher {
        Support::Displayed
    } else if quoted(text) && !question(text) {
        Support::Quoted
    } else if prior_hint
        || any(
            text,
            &[
                "提示",
                "你刚讲",
                "你刚说",
                "跟着你",
                "刚才你说",
                "照你说",
                "按你说",
            ],
        )
    {
        Support::Prompted
    } else {
        Support::Independent
    };
    let mut x = Extractor {
        edition,
        role,
        support,
        text,
        hits: BTreeMap::new(),
    };
    x.concepts();
    x.buoyancy();
    x.optics();
    x.water();
    x.other();
    if edition == Edition::Current {
        x.additional_concepts();
    }
    if edition != Edition::V1 {
        x.extend_catalog();
    }
    if edition != Edition::Current {
        let versions = if edition == Edition::V1 {
            (1, 3)
        } else {
            (2, 4)
        };
        for e in x.hits.values_mut() {
            (e.catalog_version, e.extractor_version) = versions;
        }
    }
    x.hits.into_values().collect()
}

/// Extract local candidates from one saved exchange. An empty answer provides
/// no teacher observations. The caller must not pass draft or hidden text.
pub fn extract(question: &str, answer: &str, prior_hint: bool) -> Vec<Evidence> {
    if question.trim_start().starts_with(SUGGESTED) {
        return analyze(answer, Source::Teacher, false, Edition::Current);
    }
    let mut hits = analyze(question, Source::Student, prior_hint, Edition::Current);
    attribution::limit(question, &mut hits);
    hits.extend(analyze(answer, Source::Teacher, false, Edition::Current));
    hits
}

/// Original catalog-3 / extractor-5 semantics for validating archived
/// observations only. Never apply current authorship rules to old wire data.
pub fn extract_v3(question: &str, answer: &str, prior_hint: bool) -> Vec<Evidence> {
    let mut items = exchange(question, answer, prior_hint, Edition::Current);
    for e in &mut items {
        e.extractor_version = 5;
    }
    items
}

/// Frozen final v1 pipeline for validating historical archives only. Its
/// observations cannot enter the current projector. Re-extract active records.
pub fn extract_v1(question: &str, answer: &str, prior_hint: bool) -> Vec<Evidence> {
    exchange(question, answer, prior_hint, Edition::V1)
}

/// Verify the original catalog 2 observations before rebuilding an archived
/// exchange. No legacy evidence is passed through to current projections.
pub fn extract_v2(question: &str, answer: &str, prior_hint: bool) -> Vec<Evidence> {
    exchange(question, answer, prior_hint, Edition::V2)
}

fn exchange(question: &str, answer: &str, prior_hint: bool, edition: Edition) -> Vec<Evidence> {
    if question.trim_start().starts_with(SUGGESTED) {
        return analyze(answer, Source::Teacher, false, edition);
    }
    let mut hits = analyze(question, Source::Student, prior_hint, edition);
    hits.extend(analyze(answer, Source::Teacher, false, edition));
    hits
}
