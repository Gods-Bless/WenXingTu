//! Local, optional discovery. No prompt, message, or teacher request is sent
//! until the student chooses to open a suggestion. Hosts pass only current,
//! authorized, single-student evidence and enforce per-session rate limits.
use crate::Evidence;

/// Automatic invitations are considered only after a complete, confirmed
/// exchange. A manual request may be unrelated to the last question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger<'a> {
    Manual,
    Automatic { question: &'a str, answer: &'a str },
}

/// Reviewed static wording only. Keep the prompt out of the invitation.
/// Source numbers are for local explanation, never for model input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opportunity {
    pub key: &'static str,
    pub title: &'static str,
    pub prompt: &'static str,
    pub why: &'static str,
    pub sources: Vec<i64>,
}

mod bridges;
mod routes;
mod timing;

use crate::{Check, Context, Performance, Source, State, Support, definition, project::grouped};
use routes::{Gate, Link, links};
use std::collections::{BTreeMap, BTreeSet};
use timing::Moment;

/// A necessary timing gate for *all* optional follow-ups after a completed
/// turn, including subject suggestions. Respect host settings separately.
pub fn allow_extension(question: &str, answer: &str) -> bool {
    Moment::after(question, answer).is_some()
}

type Snapshot<'a> = BTreeMap<&'a str, State>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Witness {
    independent: bool,
    level: Performance,
    id: i64,
}

impl Gate {
    fn witnesses(&self, states: &Snapshot) -> Vec<Witness> {
        // Two different record IDs per support class suffice for a two-gate
        // route. A newer record covering both endpoints must not conceal an
        // older valid pairing. Keep the cross product bounded independently
        // of the size of a student's history.
        let mut best = Vec::<Witness>::new();
        for w in self
            .evidence
            .iter()
            .filter_map(|key| states.get(*key))
            // A concept leads directly to a reviewed link. A proposition
            // reaches that link via one of its named members, never farther.
            .filter(|s| {
                s.key == self.member
                    || definition(&s.key)
                        .is_some_and(|d| d.members.iter().any(|m| m.key == self.member))
            })
            .flat_map(|s| &s.traces)
            .filter_map(|trace| {
                let e = &trace.evidence;
                if e.source != Source::Student
                    || e.support == Support::Quoted
                    || e.performance() < self.minimum
                {
                    return None;
                }
                Some(Witness {
                    independent: e.support == Support::Independent,
                    level: e.performance(),
                    id: trace.id,
                })
            })
        {
            if best.iter().any(|v| v.id == w.id && *v >= w) {
                continue;
            }
            best.retain(|v| v.id != w.id);
            best.push(w);
            best.sort_unstable_by(|l, r| r.cmp(l));
            let mut kept = [0usize; 2];
            best.retain(|candidate| {
                let count = &mut kept[usize::from(candidate.independent)];
                *count += 1;
                *count <= 2
            });
        }
        best
    }
}

fn conflict(state: &State) -> bool {
    state.has_conflict
        || state.traces.iter().any(|t| {
            let e = &t.evidence;
            e.source == Source::Student
                && e.support != Support::Quoted
                && (e.conclusion == Check::Conflicting || e.reasoning == Check::Conflicting)
        })
}

// Repeated mentions in a shared turn are a reason to avoid repeating a
// suggestion, never a reason to record that the learner has mastered it.
fn shared(states: &Snapshot, keys: &[&str]) -> bool {
    let Some((first, others)) = keys.split_first() else {
        return false;
    };
    let Some(anchor) = states.get(*first) else {
        return false;
    };
    let mut ids: BTreeSet<_> = anchor
        .traces
        .iter()
        .map(|t| (t.id, t.evidence.source))
        .collect();
    for key in others {
        let Some(next) = states.get(*key) else {
            return false;
        };
        ids = next
            .traces
            .iter()
            .map(|t| (t.id, t.evidence.source))
            .filter(|pair| ids.contains(pair))
            .collect();
        if ids.is_empty() {
            return false;
        }
    }
    !ids.is_empty()
}

impl Link {
    fn covered(self, states: &Snapshot) -> bool {
        match self {
            // The average density of a hull is not the density of the liquid.
            // Mere co-occurrence of these words must not suppress this link.
            Link::Ship => states.contains_key("float_volume"),
            Link::Bridge(b) => states.contains_key(b.target),
            Link::Poem => {
                shared(states, &["moon_poem", "cast_shadow"])
                    || shared(states, &["poem_three", "cast_shadow"])
            }
            Link::Cycle => shared(states, &["evaporation", "condensation"]),
            Link::Dew => {
                let Some(s) = states.get("condense_water") else {
                    return false;
                };
                let mut bottle = false;
                let mut dew = false;
                for t in &s.traces {
                    let e = &t.evidence;
                    if e.context == Context::Both {
                        return true;
                    }
                    if e.source == Source::Student
                        && e.support != Support::Quoted
                        && e.performance() >= Performance::Application
                    {
                        bottle |= matches!(
                            e.context,
                            Context::Bottle | Context::BottleLens | Context::BottleWindow
                        );
                        dew |= matches!(
                            e.context,
                            Context::Dew | Context::DewLens | Context::DewWindow
                        );
                    }
                }
                bottle && dew
            }
        }
    }

    fn candidate(self, states: &Snapshot, skipped: &[String]) -> Option<(Opportunity, usize)> {
        let mut result = self.wording(Vec::new());
        if skipped.iter().any(|k| k == result.key)
            || self
                .conflicts()
                .iter()
                .chain(self.gates().iter().flat_map(|g| g.evidence))
                .filter_map(|k| states.get(*k))
                .any(conflict)
            || self.covered(states)
        {
            return None;
        }
        let (first, second) = self.gates().split_first()?;
        let first = first.witnesses(states);
        let Some(second) = second.first() else {
            let w = first.iter().find(|w| w.independent)?;
            result.sources.push(w.id);
            return Some((result, w.level as usize));
        };
        let second = second.witnesses(states);
        let mut best = None;
        for l in &first {
            for r in &second {
                if l.id == r.id || !(l.independent || r.independent) {
                    continue;
                }
                let explained = |w: &Witness| w.independent && w.level >= Performance::Explanation;
                if matches!(self, Link::Bridge(_)) {
                    if !explained(l) && !explained(r) {
                        continue;
                    }
                } else if (!l.independent || !r.independent)
                    && l.level.max(r.level) < Performance::Explanation
                {
                    continue;
                }
                let strength = l.level as usize
                    + r.level as usize
                    + usize::from(l.independent)
                    + usize::from(r.independent);
                let pair = (strength, l.id.max(r.id), l.id.min(r.id));
                best = Some(best.unwrap_or(pair).max(pair));
            }
        }
        let (strength, latest, earliest) = best?;
        result.sources = vec![earliest, latest];
        Some((result, strength))
    }
}

/// Offer at most one connection. A skip is keyed by idea, not by wording.
/// An automatic opportunity must match the topic chosen by the student.
/// An explicit request can draw on older, unrelated contexts.
pub fn discover(
    items: &[(i64, Evidence)],
    trigger: Trigger<'_>,
    skipped: &[String],
) -> Option<Opportunity> {
    let moment = match trigger {
        Trigger::Manual => None,
        Trigger::Automatic { question, answer } => Some(Moment::after(question, answer)?),
    };
    let mut candidates = links()
        .filter(|link| moment.as_ref().is_none_or(|m| m.relevant(*link)))
        .peekable();
    // Skip rebuilding histories when the current topic has no relevant link.
    candidates.peek()?;
    let states = grouped(items, true)?;
    candidates
        .filter_map(|link| link.candidate(&states, skipped))
        // Eligibility already requires a relevant subject. Prefer strong
        // evidence. Never let click history or subject diversity break ties.
        .max_by_key(|(o, strength)| (*strength, std::cmp::Reverse(o.key)))
        .map(|(o, _)| o)
}

/// Revalidate on acceptance against a fresh, authorized projection. Do not
/// silently substitute a different question or different source records.
pub fn is_current(items: &[(i64, Evidence)], pending: &Opportunity, skipped: &[String]) -> bool {
    let Some(states) = grouped(items, true) else {
        return false;
    };
    links()
        .filter_map(|link| link.candidate(&states, skipped))
        .any(|(candidate, _)| candidate == *pending)
}

/// Student-facing question text for history and detail views. Strips the
/// internal suggestion prefix and maps known discovery prompts back to their
/// short invitation title so saved records never expose raw prompt directives.
pub fn display_question(question: &str) -> &str {
    let Some(body) = question.strip_prefix(crate::SUGGESTED) else {
        return question;
    };
    let trimmed = body.trim();
    links()
        .map(|link| link.wording(Vec::new()))
        .find(|item| item.prompt == trimmed)
        .map_or(trimmed, |item| item.title)
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn display_question_maps_known_discovery_prompts_and_strips_prefix() {
        let sunset = links()
            .map(|l| l.wording(Vec::new()))
            .find(|o| o.key == "sky_twilight")
            .unwrap();
        let stored = format!("{}{}", crate::SUGGESTED, sunset.prompt);
        assert_eq!(display_question(&stored), sunset.title);
        let detour = format!("{}月光真的能照出影子吗？", crate::SUGGESTED);
        assert_eq!(display_question(&detour), "月光真的能照出影子吗？");
        assert_eq!(
            display_question("为什么天空是蓝色的？"),
            "为什么天空是蓝色的？"
        );
    }
}
