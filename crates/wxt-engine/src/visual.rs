//! Portable teaching diagrams. The model never supplies markup, coordinates,
//! captions or code. A diagram is an optional projection of reviewed text.
mod explore;
mod life;
mod math;
pub(crate) use math::reversed_elimination;
mod sky;
use crate::teaching::{depth::Depth, guidance::Guidance};
use explore::Source;
pub use explore::{Exploration, Reference, exploration};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Simple,
    Core,
    Deep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Color {
    Ink,
    Gray,
    Teal,
    Blue,
    Gold,
    Red,
    White,
    Mint,
    Sky,
    Sand,
    Rose,
    None,
}
use Color::{
    Blue as BLUE, Gold as GOLD, Gray as GRAY, Ink as INK, Mint as MINT, None as NONE, Red as RED,
    Rose as ROSE, Sand as SAND, Sky as SKY, Teal as TEAL, White as WHITE,
};
type Point = (i32, i32);
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Shape {
    Line {
        from: Point,
        to: Point,
        stroke: Color,
        dash: bool,
        arrow: bool,
    },
    Rect {
        at: Point,
        width: i32,
        height: i32,
        fill: Color,
        stroke: Color,
    },
    Circle {
        center: Point,
        radius: i32,
        fill: Color,
        stroke: Color,
    },
    Polygon {
        points: Vec<Point>,
        fill: Color,
        stroke: Color,
    },
    Text {
        at: Point,
        label: String,
        size: u8,
        fill: Color,
    },
}

/// A bounded display list with logical coordinates. Clients can skip unknown
/// versions. Never a URL, arbitrary SVG, or executable model output.
#[derive(Debug, Serialize)]
pub struct Diagram {
    version: u8,
    id: &'static str,
    title: &'static str,
    caption: String,
    level: Level,
    width: i32,
    height: i32,
    shapes: Vec<Shape>,
    // Bound at construction. A presenter must never infer a lesson from
    // translated labels, coordinates, or text supplied by the browser.
    #[serde(skip)]
    source: Option<Source>,
}
fn has(s: &str, terms: &str) -> bool {
    terms.split('|').any(|t| !t.is_empty() && s.contains(t))
}
impl Diagram {
    fn new(
        id: &'static str,
        title: &'static str,
        caption: impl Into<String>,
        level: Level,
        height: i32,
    ) -> Self {
        Self {
            version: 1,
            id,
            title,
            caption: caption.into(),
            level,
            width: 360,
            height,
            shapes: Vec::new(),
            source: None,
        }
    }
    fn line(&mut self, from: Point, to: Point, stroke: Color) {
        self.shapes.push(Shape::Line {
            from,
            to,
            stroke,
            dash: false,
            arrow: false,
        });
    }
    fn dash(&mut self, from: Point, to: Point, stroke: Color) {
        self.shapes.push(Shape::Line {
            from,
            to,
            stroke,
            dash: true,
            arrow: false,
        });
    }
    fn arrow(&mut self, from: Point, to: Point, stroke: Color) {
        self.shapes.push(Shape::Line {
            from,
            to,
            stroke,
            dash: false,
            arrow: true,
        });
    }
    fn rect(&mut self, at: Point, width: i32, height: i32, fill: Color, stroke: Color) {
        self.shapes.push(Shape::Rect {
            at,
            width,
            height,
            fill,
            stroke,
        });
    }
    fn circle(&mut self, center: Point, radius: i32, fill: Color, stroke: Color) {
        self.shapes.push(Shape::Circle {
            center,
            radius,
            fill,
            stroke,
        });
    }
    fn poly(&mut self, points: &[Point], fill: Color, stroke: Color) {
        self.shapes.push(Shape::Polygon {
            points: points.to_vec(),
            fill,
            stroke,
        });
    }
    fn text(&mut self, at: Point, label: impl Into<String>, fill: Color) {
        self.shapes.push(Shape::Text {
            at,
            label: label.into(),
            size: 16,
            fill,
        });
    }
    fn small(&mut self, at: Point, label: impl Into<String>, fill: Color) {
        self.shapes.push(Shape::Text {
            at,
            label: label.into(),
            size: 14,
            fill,
        });
    }

    fn valid(&self) -> bool {
        let inside =
            |&(x, y): &Point| (0..=self.width).contains(&x) && (0..=self.height).contains(&y);
        let clean = |s: &str, n| {
            !s.is_empty() && s.chars().count() <= n && !s.chars().any(char::is_control)
        };
        (140..=360).contains(&self.height)
            && (1..=160).contains(&self.shapes.len())
            && clean(self.title, 32)
            && clean(&self.caption, 180)
            && self.shapes.iter().all(|s| match s {
                Shape::Text {
                    at, label, fill, ..
                } => inside(at) && clean(label, 32) && *fill != NONE,
                Shape::Line {
                    from, to, stroke, ..
                } => inside(from) && inside(to) && from != to && *stroke != NONE,
                Shape::Rect {
                    at: (x, y),
                    width,
                    height,
                    ..
                } => {
                    inside(&(*x, *y))
                        && *width > 0
                        && *height > 0
                        && *width <= self.width - x
                        && *height <= self.height - y
                }
                Shape::Circle {
                    center: (x, y),
                    radius,
                    ..
                } => {
                    inside(&(*x, *y))
                        && *radius > 0
                        && *radius <= (*x).min(*y).min(self.width - x).min(self.height - y)
                }
                Shape::Polygon { points, .. } => {
                    (3..=48).contains(&points.len()) && points.iter().all(inside)
                }
            })
    }
    pub fn topic(&self) -> &'static str {
        self.id
    }
    pub fn level(&self) -> Level {
        self.level
    }
    pub fn caption(&self) -> &str {
        &self.caption
    }
}

// A previous explanation about one topic must not promote every other
// subject mentioned in a mixed question. Never serialize the evidence key.
#[derive(Clone, Copy)]
pub(crate) struct Cue(pub(crate) &'static str, pub(crate) Level);

impl Cue {
    fn covers(self, topic: &str) -> bool {
        matches!(
            (topic, self.0),
            ("triangle", "triangle" | "triangle_area")
                | ("binary-search", "binary_search" | "binary_order")
                | ("moon-phase", "moon_phase" | "moon_light")
                | ("moon-time", "moon_light" | "moon_phase")
                | ("plant", "plant_carbon" | "plant_mass" | "photosynthesis")
                | ("vehicle", "inertia_law" | "inertia_motion")
                | (
                    "sunlight",
                    "sun_path" | "red_sunset" | "air_path" | "scattering"
                )
                | ("silk-road", "silk_road" | "silk_exchange")
                | ("sources", "source" | "source_purpose")
        )
    }
}

// Respect the request in this turn even in automatic mode. Work within
// clauses so e.g. “不明白，请画图” remains a valid request.
fn declined(q: &str) -> bool {
    q.split(['，',',','。','；','！','？','\n']).any(|part|{
        let part=part.replace([' ','　'], "");
        let objects="配图|附图|图解|图示|图片|图形|图画|插图|示意图|画图|画个图|看图|上图|给图|出图|生成图|附上图|展示图|配个图|做图";
        (has(&part,"不要|不用|不需要|不必|不想|无需|先别|别给|别用|请别|别再|别加|不希望|禁止|不配图|不附图|不看图|不画图|不出图|不带图") &&
            (has(&part, objects) || part.ends_with('图')))
        || has(&part,"文字解释就|文字回答就|文字即可|只用文字|只要文字|仅用文字|仅文字|文字就好|文字就行|纯文字|纯文本|不要图|不用图|别画|不要画|不用画|无需画|别配图|不需要图|只给结论|只说答案|只要答案|只用一句|只说一句|一句话|只给线索|先不说答案|别告诉我结果|不要解答|先让我猜|不要剧透|留给我想|给我提示|我自己想|不要公布|只给思路")
        || (has(&part,"别|不要|不用|先不|不想|不需要|留着|不说|不告诉|不公布") && has(&part,"答案|结果|结论|解法|揭晓|剧透"))
        || (has(&part,"只|先|就|仅") && has(&part,"提示|线索|第一步|开头|思路|一点启发"))
    })
}

/// Reconstruct a displayed exchange without consulting today's knowledge graph.
pub fn plan(grade: u8, question: &str, answer: &str) -> Option<Diagram> {
    for_lesson(grade, question, answer, None)
}

pub(crate) fn for_lesson(
    grade: u8,
    question: &str,
    answer: &str,
    cue: Option<Cue>,
) -> Option<Diagram> {
    if !(1..=12).contains(&grade) || question.len() > 16384 || answer.len() > 65536 {
        return None;
    }
    let q = question.trim();
    let a = answer.trim();
    if q.is_empty()
        || a.is_empty()
        || Guidance::for_turn(q).quiet()
        || declined(q)
        || has(q, "<svg|<script|代替我考试|代考|跳过安全检查")
        || has(
            a,
            "无法确定题意|请提供原题|无法判断你|请补充题目|条件不足|不能确定你|信息不足|无法直接绘制|这里是离线演示|<svg|<script",
        )
        || a.ends_with(['？', '?'])
    {
        return None;
    }
    let depth = Depth::for_turn(grade, q);
    let fallback = match depth {
        Depth::Reframe | Depth::Mixed | Depth::Early | Depth::Concrete => Level::Simple,
        Depth::Mechanism => Level::Core,
        Depth::Extend | Depth::Analysis => Level::Deep,
    };
    let render = |level| {
        let mut plans = [math::plan, sky::plan, life::plan]
            .into_iter()
            .filter_map(|f| f(q, a, level));
        let first = plans.next()?;
        (plans.next().is_none() && first.valid()).then_some(first)
    };
    let first = render(fallback)?;
    if !matches!(depth, Depth::Reframe | Depth::Mixed | Depth::Extend)
        && let Some(cue) = cue
        && cue.1 != fallback
        && cue.covers(first.id)
    {
        return render(cue.1).filter(|d| d.id == first.id);
    }
    Some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    const Q: &str = "为什么三角形面积要除以二？";
    const A: &str = "两个一样的三角形拼成一个同底等高的平行四边形，面积各占一半。";
    #[test]
    fn explicit_requests_and_hints_take_priority() {
        for pre in [
            "纯文字。",
            "不用给我配图，",
            "不需要图片，",
            "别给我看图，",
            "不想看示意图。",
            "先别给我答案，",
            "只讲第一步。",
            "别说结果。",
            "给我一点提示。",
            "我很沮丧。",
        ] {
            assert!(plan(8, &format!("{pre}{Q}"), A).is_none(), "{pre}");
        }
        assert!(plan(8, &format!("我不明白，请画图。{Q}"), A).is_some());
        assert!(plan(8, Q, "想想平行四边形的底和高，一半是多少？").is_none());
        assert!(plan(8, "今天天气如何？", A).is_none());
        assert!(plan(8, Q, "<svg onload=alert()>").is_none());
        assert!(plan(0, Q, A).is_none());
    }
    #[test]
    fn a_cue_has_a_scope_and_does_not_override_an_explicit_request() {
        let deep = Some(Cue("triangle_area", Level::Deep));
        for (q, cue, level) in [
            ("", None, Level::Core),
            ("", deep, Level::Deep),
            ("", Some(Cue("binary_order", Level::Deep)), Level::Core),
            ("我刚开始学。", deep, Level::Simple),
            (
                "我知道公式，想再深入一点。",
                Some(Cue("triangle_area", Level::Simple)),
                Level::Deep,
            ),
        ] {
            assert_eq!(
                for_lesson(8, &format!("{q}{Q}"), A, cue).unwrap().level,
                level
            );
        }
        let mut d = plan(5, Q, A).unwrap();
        d.line((1, 1), (361, 1), BLUE);
        assert!(!d.valid());
    }
}
