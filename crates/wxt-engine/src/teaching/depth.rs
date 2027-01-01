//! A starting point for this turn only. The same learner can use a
//! different level in the next question. No prompt fragments come from text.
use super::guidance::Guidance;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Depth {
    Early,
    Concrete,
    Mechanism,
    Analysis,
    Reframe,
    Extend,
    Mixed,
}

impl Depth {
    pub(crate) fn for_turn(grade: u8, question: &str) -> Self {
        Self::requested(question).unwrap_or(match grade {
            1..=3 => Self::Early,
            4..=6 => Self::Concrete,
            7..=9 => Self::Mechanism,
            _ => Self::Analysis,
        })
    }

    pub(crate) fn requested(question: &str) -> Option<Self> {
        // A narrator in a reading passage is not the learner.
        let outside = super::guidance::outside_quotes(question);
        Self::signals(&outside)
            .map(|(_, depth)| depth)
            .reduce(|a, b| if a == b { a } else { Self::Mixed })
    }

    // Keep source and punctuation identical for the lead, subject guides
    // and visuals. A reported claim and a separate request may coexist.
    pub(crate) fn signals(unquoted: &str) -> impl Iterator<Item = (&str, Self)> {
        let mut reported = false;
        unquoted
            .split_inclusive(['，', ',', '。', '？', '?', '！', '!', '；', ';', '\n'])
            .filter_map(move |part| {
                // “同桌说，我会算分数” is still a report. End its scope
                // at the next clause, so a fresh request can take effect.
                let quoted = reported;
                reported = part.strip_suffix(['，', ',']).is_some_and(|lead| {
                    let lead = lead.trim_end();
                    ["说", "说过", "认为", "觉得", "以为"]
                        .iter()
                        .any(|s| lead.ends_with(s))
                        && Self::attribution(lead)
                });
                let part = part.trim();
                if quoted || part.chars().nth(1).is_none() {
                    return None;
                }
                Self::clause(part)
            })
    }

    // No inference of a student's level from another speaker, a disputed
    // attribution, or agreement with a proposed claim.
    pub(super) fn attribution(text: &str) -> bool {
        super::judgment::attributes(text)
            || "同学|同桌|别人|老师认为|老师觉得|原文说|题目说|你觉得我|你认为我|你以为我|你怎么知道|你凭什么|你怎么判断|我没说|我没讲|我没表示|我没提|我没有说|不代表我|同意|赞成|反对|认同|我支持|我不支持|我的思路|我是怎么算|我用的什么方法"
                .split('|')
                .any(|s| text.contains(s))
    }

    fn clause(part: &str) -> Option<(&str, Self)> {
        // “你说的我没听懂” is a report by the learner about an explanation.
        // “你说我没听懂” reports what the guide claimed about the learner.
        let part = ["你说的", "你刚才说的", "你前面说的", "你之前说的"]
            .iter()
            .find_map(|lead| part.strip_prefix(lead))
            .unwrap_or(part);
        // A request about presentation can stand even when the premise
        // is disputed: “我不同意你的说法请你从头讲”. Never use the
        // disputed part to infer missing prerequisites or prior mastery.
        let attributed = Self::attribution(part);
        let outside = if attributed {
            let start = ["请", "但我想", "还是想", "我希望", "你说简单", "能不能讲"]
                .iter()
                .filter_map(|marker| part.rfind(marker))
                .max()?;
            &part[start..]
        } else {
            part
        };
        let has = |words: &str| words.split('|').any(|s| outside.contains(s));
        let self_report = !attributed
            && (!has("吗") || has("能再讲|能再说|能讲讲|能说说|能解释"))
            && !has(
                "如果我|假设我|假如我|假装我|是不是我|我是不是|我不是不|我不是没|并非不|并非没|他不懂|她不懂|他没学|她没学|你怎么确定|你怎么能|说明我|证明我|意味着我|能判断我|表示我|推断我|就算我",
            );
        // Explicit requests can run in either direction at every age.
        // A student's explanation in one part never licenses skipping a
        // different prerequisite in another part.
        let simplify = has(
            "简单点|说简单|讲简单|通俗一点|从头讲|从头说|从基础|从零|讲慢|换个比方|换种说法|能听懂的话|不要公式|不用公式|别用公式|别讲太深|别再深入|不用再深入|不要再深入",
        ) && !has("不要从头|不用从头|别从头|不必从头");
        let unsure = self_report
            && has(
                "没听懂|没看懂|听不懂|看不懂|还不懂|不太懂|没弄懂|没懂|没学过|还没学|刚开始学|刚学|刚入门|才入门|是新手|刚接触|初学者|不拿手|还不熟|弄不清|搞不清|想不通|没想通|不太明白|不太理解|分不清|不知道怎么|不知道该|不明白|基础不好|太难了|不理解|还是不懂|还不会|我不懂|我真不懂|我真的不懂|我不会|不太会|没学到|没接触过",
            )
            && !has("不是没听懂|并非不懂");
        let further = has(
            "再深入|深入一点|讲深一点|再深一点|深入讲|往深|严谨推导|严格证明|详细推导|想看推导|想知道推导|从原理推|不用从头|不要从头|跳过基础|不必从头|别重复基础|别再讲定义|深入分析|更深入|深入一些|深入点|请推导|怎么推导|想推导|推导一下",
        ) && !has(
            "不用再深入|不要再深入|别再深入|不用推导|不必推导|不要推导|不需要推导|不要深入|不用深入|别深入|不想深入|不想再深入|无需深入",
        );
        let known = self_report
            && !outside.ends_with(['?', '？'])
            && has(
                "我已经懂|已经学过|我已学过|我学过|我会用|我能用|我已经会|我已掌握|我掌握了|我能算|已经弄懂|已经理解|我能解释|我会算|我学会|我会求|我可以算|我能证明|我能推|我熟悉|我会画|我已经能|挺拿手|很拿手|很熟练|我擅长|很擅长",
            )
            && !has(
                "我能用什么|我会用什么|我可以算出什么|能不能|我能用哪|我能算出什么|我能证明什么|我会算错|我能算错",
            );
        let depth = match (simplify || unsure, known || further) {
            (true, true) => Self::Mixed,
            (true, false) => Self::Reframe,
            (false, true) => Self::Extend,
            _ => return None,
        };
        Some((outside, depth))
    }

    pub(super) fn append(self, system: &mut String, guidance: Guidance) {
        if guidance.quiet() {
            return;
        }
        let style = match self {
            Self::Early => {
                "默认两三句短句，说结果，再用一个孩子能想象的小画面讲清原因。用常用词，不堆名字或符号。"
            }
            Self::Concrete => {
                "默认约百字，用三四句短话，只讲清一个直观因果。用题中具体东西打比方，像给孩子口头讲故事。用简单算术，不设字母，不堆术语。"
            }
            Self::Mechanism => {
                "默认约一百五十字，分一两个短段。用相连的两三步说清机制，给出最关键的中间证据，解释一个必要的概念。无需提前使用高中方法。"
            }
            Self::Analysis => {
                "越过表层现象，建立可检验的关系，展示推导。解释其适用范围，明示假设或证据限度。优先讲清一个深层机制，省去重复描述。"
            }
            Self::Reframe => {
                "用简短两段解释关键概念或学生明确说卡住的词，再用一个具体情境对比，带着学生从第一步走回原问题。有数量时直接选便于计算的数字，不先设字母。"
            }
            Self::Extend => {
                "核对前提，有误先温和纠正。默认用两个短段。只承接学生明确写出的步骤，省去重复计算和定义。用一般关系、反例或证据限度解释关键区别，只省略已经说明的基础，换到其他学科仍从该科的实际起点讲。"
            }
            Self::Mixed => {
                "用简短两段，各问分别找起点。只略过明确要求跳过的部分，重点讲解学生点出的疑问。数量题可先用具体数字，沿用方法前先核对学生是否实际给出。不要把一科的熟悉程度推到另一科。"
            }
        };
        system.push_str("\n讲解起点（仅供解释题使用，服从本轮要求、篇幅和明确基础，不报学段）：");
        system.push_str(style);
    }

    // The method is picked from the actual division of work, never from a
    // student's grade alone. A second subject may need a different method.
    pub(crate) fn method(self, subject: &str) -> &'static str {
        match (self, subject) {
            (Self::Early | Self::Concrete, "历史") => {
                "用一个假设的小故事说明材料为什么可能同时成立，或条件变化会怎样影响一个普通人。不虚构史实。"
            }
            (Self::Early | Self::Concrete, "语文") => {
                "抓住一句原话，把有它和没它的差别或材料所说的范围讲明白。"
            }
            (Self::Early | Self::Concrete, "数学" | "工程与计算机") => {
                "只用一个形象的例子展示关键一步，讲清为什么，不引入技术名词。避免把举例当成普遍证明。"
            }
            (Self::Early | Self::Concrete, _) => {
                "从孩子能想象的变化解释原因，保留必要条件。参考知识不用逐条复述，不展开微观细节、符号和专门术语。"
            }
            (Self::Mechanism, "语文") => {
                "紧扣原文已有的关键词和语境，说明哪些是文本事实、哪些是可能的解读。不为凑足例子补细节。"
            }
            (Self::Mechanism, "历史") => "对照材料的对象和时间，用一项具体可核对的证据解释差异。",
            (Self::Mechanism, "数学") => {
                "比较前后条件，若有不变量，解释原因。用初中代数或几何说清关键一步的理由，不能用结论证明自己。"
            }
            (Self::Mechanism, "工程与计算机") => {
                "用小例子按顺序走一遍，说明少了关键一步会怎样。"
            }
            (Self::Mechanism, "地理") => {
                "联系地点和时间说明原因，涉及风向时讲清气压差如何起作用。"
            }
            (Self::Mechanism, "化学") => {
                "从可见现象联系到微粒运动，点明影响现象的量和保持不变的条件。"
            }
            (Self::Mechanism, _) => {
                "从条件到过程再到现象，讲透中间环节，说明关键概念的含义，勿只重述现象。"
            }
            (Self::Analysis, "语文") => {
                "从语言细节分析叙述节奏、留白或视角如何改变读者的理解。分清文字能证实的内容与读者推想。"
            }
            (Self::Analysis, "历史") => {
                "结合材料的形成目的和样本代表性。举两种解释，明确哪种补充证据出现时会更支持其中哪一种，不列资料清单。"
            }
            (Self::Analysis, "数学") => {
                "用符号推出普遍关系，再代回原题。比较或求最值时，证明界限和取等条件。"
            }
            (Self::Analysis, "工程与计算机") => {
                "把方案落实为具体的数据约束或算法，推演失败情形说明仅靠表面检查为何不行。"
            }
            (Self::Analysis, "物理") => {
                "可定量时引入符号列出关键量的关系式，推导所比较的量之差或随时间的变化。若用了简化模型，标清附加假设，另说明一般情形。"
            }
            (Self::Analysis, "天文") => {
                "把位置或物理条件与观测结果对应起来。若涉及月相与可见时间，比较两种具体月相的升落时刻，解释角距与亮度对比。"
            }
            (Self::Analysis, "地理") => {
                "从局地到整体。解释热力环流时追踪高空回流怎样重新分配整根空气柱的质量，从而改变地面气压，交代背景风限制。"
            }
            (Self::Analysis, "生物") => {
                "沿物质或能量的路径追到具体的结构与转化。若涉及生长积累，解释呼吸消耗怎样影响净积累。"
            }
            (Self::Analysis, "化学") => {
                "从粒子尺度解释观察结果，涉及平衡时讲清正逆过程和净变化的区别。"
            }
            (Self::Mixed, _) => "按每小问明确说的基础分别讲，没说过会的地方不能跳步。",
            (Self::Reframe, "数学" | "物理") => {
                "学生对具体量卡住时先用好算的数走完一遍，不设字母。若缺的量可以自行举例，说明选它只是方便，解释换一个数为什么也行。"
            }
            (Self::Reframe, "语文") => "把引文中的叙述者与提问学生分开，先解释困惑的那个细节。",
            (Self::Reframe, "生物") => {
                "从每个结构的实际作用解释，先用日常话说清物质走过的路，术语随用随解释。"
            }
            (Self::Extend, "数学" | "物理") => {
                "从题中已知量推到一般关系，核对单位或可取范围。只给结果时，不能据此还原学生的算法。"
            }
            (Self::Extend, "语文" | "历史") => {
                "从原文细节往下推，解释表达手法或材料取舍如何改变读者判断。引用原词，不擅自统计字数。"
            }
            (Self::Extend, "生物" | "化学") => {
                "若比较两个过程，解释表面相似下的机制差别和推论边界。"
            }
            (Self::Reframe, _) => "从题中具体的词或现象讲起，先用一个直观对比说明原因。",
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conclusions_and_reports_do_not_select_a_teaching_level() {
        for q in [
            "我算出来结果是 12，哪一步有问题？",
            "我注意到水位上升了。",
            "我一直以为月亮会发光。",
            "我知道答案，我的思路是什么？",
            "我不同意你说我不会解方程。",
            "我同意你的结论，所以我已经学过了吗？",
            "老师说我会算分数，你同意吗？",
            "你说我没听懂分数。",
            "我支持你说我学过分数的判断。",
            "同桌说，我会算分数。这能证明什么？",
            "我能用相似三角形？",
            "这能说明我已经懂了分数吗？",
            "我已经知道答案是12。",
            "你怎么知道我没学过光学？",
            "我不是没听懂。",
            "如果我会算这题，说明什么？",
        ] {
            assert_eq!(Depth::requested(q), None, "{q}");
        }
        assert_eq!(
            Depth::requested("同桌没学过分数，我想看推导。"),
            Some(Depth::Extend)
        );
        assert_eq!(
            Depth::requested("我不同意你的说法请你从头讲。"),
            Some(Depth::Reframe)
        );
        assert_eq!(
            Depth::requested("你说我不会但我想看推导。"),
            Some(Depth::Extend)
        );
        for q in [
            "请你说简单点。",
            "你说的分数我没听懂。",
            "你刚才说的我真的不懂。",
            "我没学过这个能解释一下吗？",
        ] {
            assert_eq!(Depth::requested(q), Some(Depth::Reframe), "{q}");
        }
        assert_eq!(
            Depth::requested("我不同意，请讲简单点。"),
            Some(Depth::Reframe)
        );
    }

    #[test]
    fn starting_points_change_at_school_transitions_not_on_user_labels() {
        for (grade, expected) in [
            (1, Depth::Early),
            (3, Depth::Early),
            (4, Depth::Concrete),
            (6, Depth::Concrete),
            (7, Depth::Mechanism),
            (9, Depth::Mechanism),
            (10, Depth::Analysis),
            (12, Depth::Analysis),
        ] {
            assert_eq!(Depth::for_turn(grade, "为什么会打雷？"), expected);
            assert_eq!(
                Depth::for_turn(grade, "我没听懂，换个比方。"),
                Depth::Reframe
            );
            assert_eq!(
                Depth::for_turn(grade, "我会用这个公式，想看推导。"),
                Depth::Extend
            );
            assert_eq!(
                Depth::for_turn(grade, "我会算平均数，但还不懂气压。"),
                Depth::Mixed
            );
        }
        assert_eq!(
            Depth::requested("原文“我知道自己还不懂花语。”这句话怎么理解？"),
            None
        );
        assert_eq!(
            Depth::requested("我会算，可我弄不清这一步。"),
            Some(Depth::Mixed)
        );
        assert_ne!(
            Depth::Analysis.method("历史"),
            Depth::Analysis.method("数学")
        );
        assert_ne!(
            Depth::for_turn(8, "不用再深入了，按刚才的长度讲。"),
            Depth::Extend
        );
    }
}
