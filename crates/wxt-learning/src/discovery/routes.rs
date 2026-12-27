//! A local selection of teaching links. Each endpoint names a catalog
//! concept and a short list of admissible neighboring propositions. Sharing
//! a topic is not enough: the proposition must support this exact endpoint.
use super::{
    Opportunity,
    bridges::{BRIDGES, Bridge},
};
use crate::Performance;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Link {
    Ship,
    Dew,
    Cycle,
    Poem,
    Bridge(&'static Bridge),
}

pub(super) fn links() -> impl Iterator<Item = Link> {
    [Link::Ship, Link::Dew, Link::Cycle, Link::Poem]
        .into_iter()
        .chain(BRIDGES.iter().map(Link::Bridge))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Gate {
    pub member: &'static str,
    pub evidence: &'static [&'static str],
    pub minimum: Performance,
}

impl Link {
    pub fn gates(self) -> &'static [Gate] {
        use Performance::*;
        match self {
            Self::Bridge(b) => &b.gates,
            Self::Ship => &[
                Gate {
                    member: "buoyancy",
                    evidence: &["float_balance", "buoyancy"],
                    minimum: Recognition,
                },
                Gate {
                    member: "density",
                    evidence: &["density", "density_ratio"],
                    minimum: Recognition,
                },
            ],
            Self::Dew => &[Gate {
                member: "condensation",
                evidence: &["condense_water"],
                minimum: Application,
            }],
            Self::Cycle => &[
                Gate {
                    member: "evaporation",
                    evidence: &["evaporation_heat"],
                    minimum: Recognition,
                },
                Gate {
                    member: "condensation",
                    evidence: &["condense_water"],
                    minimum: Recognition,
                },
            ],
            Self::Poem => &[
                Gate {
                    member: "moon_poem",
                    evidence: &["poem_three"],
                    minimum: Recognition,
                },
                Gate {
                    member: "shadow",
                    evidence: &["cast_shadow"],
                    minimum: Recognition,
                },
            ],
        }
    }

    pub fn conflicts(self) -> &'static [&'static str] {
        match self {
            Self::Ship => &[
                "float_balance",
                "buoyancy_law",
                "fixed_volume",
                "float_load",
                "float_volume",
                "density",
                "density_ratio",
                "buoyancy",
            ],
            Self::Bridge(_) => &[],
            Self::Dew => &["condense_water"],
            Self::Cycle => &["evaporation_heat", "condense_water"],
            Self::Poem => &["poem_three", "cast_shadow", "moon_light"],
        }
    }

    pub fn wording(self, sources: Vec<i64>) -> Opportunity {
        match self {
            Self::Bridge(b) => Opportunity {
                key: b.key,
                title: b.title,
                prompt: b.prompt,
                why: b.why,
                sources,
            },
            Self::Ship => Opportunity {
                key: "ship_waterline",
                title: "同一艘船从河里开到海里，水线会挪动吗？",
                why: "你分别谈过浮力和密度，现在可以把它们放在同一个问题里。",
                prompt: "同一艘船从淡水驶入密度更大的海水，没装卸货物，总重不变，重力加速度相同。在两处都自由静止漂浮，只受浮力和重力。请比较浮力、排开水的体积和船的吃水深度，简短解释原因。",
                sources,
            },
            Self::Dew => Opportunity {
                key: "dew_bottle",
                title: "草叶上的晨露和冷瓶外的小水珠，有什么联系？",
                why: "你用自己的话解释过水珠的来历，换一个地方也可以想一想。",
                prompt: "清晨草叶上的露珠与密封冷瓶外的小水珠分别从哪里来？请对照说明形成条件，区分空气里的水和瓶内的水，不安排动手活动。",
                sources,
            },
            Self::Cycle => Opportunity {
                key: "water_changes",
                title: "湿衣服晾干和窗玻璃起雾，能放在一起理解吗？",
                why: "你分别谈过蒸发和凝结，这一次可以比较水的去向。",
                prompt: "湿衣服晾干、冬天室内一侧的冷窗玻璃起雾，这两种现象里的水分别从哪儿来、变成了什么？请对照解释状态变化和相应条件。",
                sources,
            },
            Self::Poem => Opportunity {
                key: "moon_poetry",
                title: "如果云遮住了月亮，李白诗里的第三位会怎样？",
                why: "你分别谈过李白诗中的同伴和影子的形成，可以试着换个角度读这首诗。",
                prompt: "李白《月下独酌》里说“对影成三人”。假设云遮住了月亮，影子会怎样？请区分有无其他光源，先说光照，再说诗意，不把假设当作诗人的真实经历。",
                sources,
            },
        }
    }
}
