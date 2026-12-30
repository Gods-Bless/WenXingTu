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
        let mut quoted = false;
        let outside: String = question
            .chars()
            .filter(|c| match c {
                '“' | '‘' | '「' | '『' => {
                    quoted = true;
                    false
                }
                '”' | '’' | '」' | '』' => {
                    quoted = false;
                    false
                }
                '"' => {
                    quoted = !quoted;
                    false
                }
                _ => !quoted,
            })
            .collect();
        let has = |words: &str| words.split('|').any(|s| outside.contains(s));
        // Explicit requests can run in either direction at every age.
        // A student's explanation in one part never licenses skipping a
        // different prerequisite in another part.
        let simpler = has(
            "简单点|说简单|讲简单|通俗一点|从头讲|从头说|从基础|从零|讲慢|换个比方|换种说法|能听懂的话|不要公式|不用公式|别用公式|没听懂|没看懂|听不懂|看不懂|还不懂|不太懂|没弄懂|没懂|没学过|还没学|刚开始学|刚学|弄不清|搞不清|想不通|没想通|不太明白|不太理解|分不清|我一直以为|不知道怎么|不知道该|不明白|基础不好|太难了|不理解|别讲太深|别再深入|不用再深入|不要再深入|还是不懂|还不会|我不懂|我不会|不太会|没学到|没接触过",
        ) && !has("不要从头|不用从头|别从头|不必从头|不是没听懂|并非不懂");
        let further = has(
            "再深入|深入一点|讲深一点|再深一点|深入讲|往深|严谨推导|严格证明|详细推导|想看推导|想知道推导|从原理推|不用从头|不要从头|跳过基础|不必从头|别重复基础|别再讲定义|深入分析|更深入|深入一些|深入点|请推导|怎么推导|想推导|推导一下",
        ) && !has(
            "不用再深入|不要再深入|别再深入|不用推导|不必推导|不要推导|不需要推导|不要深入|不用深入|别深入|不想深入|不想再深入|无需深入",
        );
        let known = has(
            "我知道|我已经知道|我懂|我已经懂|已经学过|我已学过|我学过|我会用|我能用|我已经会|我理解|我明白|我掌握|我能算|已经弄懂|已经理解|我能解释|我会算|我看出|我算出|我注意到|我推到|我能看出|我学会|我会求|我可以算|我能证明|我能推|我熟悉|我会画|我已经能",
        ) && !has(
            "让我知道|让我懂|让我明白|帮我理解|帮我弄懂|帮我知道|我知道吗|我能用什么|我能用哪些|我知道自己不|我知道得不",
        );
        match (simpler, known || further) {
            (true, true) => Some(Self::Mixed),
            (true, false) => Some(Self::Reframe),
            (false, true) => Some(Self::Extend),
            _ => None,
        }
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
                "用简短两段先纠正误解或解释卡住的词，再用一个具体情境对比，带着学生从第一步走回原问题。有数量时直接选便于计算的数字，不先设字母。"
            }
            Self::Extend => {
                "核对前提，有误先温和纠正。默认用两个短段。成立就从学生已到的那一步接着推，省去重复计算和定义。用一般关系、反例或证据限度解释关键区别，未说明的基础不可假定。"
            }
            Self::Mixed => {
                "用简短两段，各问分别找起点。已理解的部分一笔带过，重点帮学生跨过卡住的那一步。数量题先选方便的具体数字说明，再解释为何换个数也成立。不要把一科的熟悉程度推到另一科。"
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
                "把关键词与另外两处动作或语境连起来解释感受，说明推断依据。"
            }
            (Self::Mechanism, "历史") => "对照材料的对象和时间，用一项具体可核对的证据解释差异。",
            (Self::Mechanism, "数学") => {
                "说明哪一个量不变，比较改变前后为什么成立。用初中代数或几何说清关键一步的理由，不能用结论证明自己。"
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
            (Self::Mixed | Self::Reframe, "数学" | "物理") => {
                "学生对具体量卡住时先用好算的数走完一遍，不设字母。若缺的量可以自行举例，说明选它只是方便，解释换一个数为什么也行。"
            }
            (Self::Mixed | Self::Reframe, "语文") => {
                "把引文中的叙述者与提问学生分开，先解释困惑的那个细节。"
            }
            (Self::Mixed | Self::Reframe, "生物") => {
                "从每个结构的实际作用解释，先用日常话说清物质走过的路，术语随用随解释。"
            }
            (Self::Extend, "数学" | "物理") => {
                "从学生已得到的量直接推到一般关系，避免再走一遍原来的算法，按题意核对单位或可取范围。"
            }
            (Self::Extend, "语文" | "历史") => {
                "从学生已注意的细节往下推，解释表达手法或材料取舍如何改变读者判断。引用原词，不擅自统计字数。"
            }
            (Self::Extend, "生物" | "化学") => {
                "若比较两个过程，解释表面相似下的机制差别和推论边界。"
            }
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
