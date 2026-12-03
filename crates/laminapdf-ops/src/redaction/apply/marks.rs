//! Which annotations leave with the applied marks: each mark, its Popup and every reply to it
//! (or to a reply), followed through a map of who answers whom, so a chain of any length costs
//! work in proportion to its links. A mark that isn't applied never goes, even when it answers
//! an applied one.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use laminapdf_model::{AnnotId, AnnotLink, AnnotSubtype};

/// What the follow reads of one annotation.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Link {
    pub(super) id: AnnotId,
    /// What it answers (`/IRT`) and, for a Popup, its `/Parent`.
    pub(super) follows: Vec<AnnotId>,
    /// Its Popup.
    pub(super) popup: Option<AnnotId>,
    /// It is a redaction mark.
    pub(super) mark: bool,
}

impl Link {
    pub(super) fn of(link: &AnnotLink) -> Self {
        Self {
            id: link.id.clone(),
            follows: link.in_reply_to.iter().chain(&link.parent).cloned().collect(),
            popup: link.popup.clone(),
            mark: link.subtype == AnnotSubtype::Redact,
        }
    }
}

/// The applied marks first, then what leaves with them in the order the follow reaches it.
/// `step` is charged once per link followed; it fails when the work runs out.
pub(super) fn doomed<E>(
    links: &[Link],
    applied: &[AnnotId],
    step: &mut dyn FnMut() -> Result<(), E>,
) -> Result<Vec<AnnotId>, E> {
    // Who leaves when each annotation leaves: its replies, and its Popup.
    let mut after: BTreeMap<&AnnotId, Vec<&Link>> = BTreeMap::new();
    let by_id: BTreeMap<&AnnotId, &Link> = links.iter().map(|l| (&l.id, l)).collect();
    for link in links {
        step()?;
        for parent in &link.follows {
            after.entry(parent).or_default().push(link);
        }
        if let Some(popup) = link.popup.as_ref().and_then(|p| by_id.get(p)) {
            after.entry(&link.id).or_default().push(popup);
        }
    }
    let mut seen: BTreeSet<&AnnotId> = applied.iter().collect();
    let mut out: Vec<AnnotId> = applied.to_vec();
    let mut queue: VecDeque<&AnnotId> = applied.iter().collect();
    while let Some(id) = queue.pop_front() {
        for next in after.get(id).map(Vec::as_slice).unwrap_or_default() {
            step()?;
            if !next.mark && seen.insert(&next.id) {
                out.push(next.id.clone());
                queue.push_back(&next.id);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: usize) -> AnnotId {
        format!("a{n}.0").parse().unwrap_or_else(|_| unreachable!())
    }

    fn reply(n: usize, to: usize) -> Link {
        Link {
            id: id(n),
            follows: vec![id(to)],
            popup: None,
            mark: false,
        }
    }

    #[test]
    fn a_long_chain_listed_newest_first_costs_work_in_proportion_to_its_links() {
        let count = 2000;
        // Mark 5; reply k answers k + 1, the last one the mark.
        let mut links: Vec<Link> = (0..count)
            .map(|k| reply(6 + k, if k + 1 == count { 5 } else { 7 + k }))
            .collect();
        links.push(Link {
            id: id(5),
            follows: Vec::new(),
            popup: None,
            mark: true,
        });
        let mut steps = 0_usize;
        let out = doomed(&links, &[id(5)], &mut || {
            steps += 1;
            Ok::<(), ()>(())
        })
        .unwrap_or_default();
        assert_eq!(out.len(), count + 1);
        assert!(steps <= 3 * (count + 1), "{steps} steps");
    }

    #[test]
    fn a_mark_answering_an_applied_one_stays_and_a_popup_goes() {
        let mut other = reply(7, 5);
        other.mark = true;
        let mut applied = reply(5, 1);
        applied.popup = Some(id(9));
        let popup = Link {
            id: id(9),
            follows: vec![id(5)],
            popup: None,
            mark: false,
        };
        let out = doomed(
            &[applied, other, popup, reply(8, 5)],
            &[id(5)],
            &mut || Ok::<(), ()>(()),
        )
        .unwrap_or_default();
        assert_eq!(out, vec![id(5), id(9), id(8)]);
    }

    #[test]
    fn the_follow_stops_when_the_work_runs_out() {
        let links: Vec<Link> = (0..10).map(|k| reply(6 + k, 5 + k)).collect();
        let mut left = 3_usize;
        let out = doomed(&links, &[id(5)], &mut || {
            left = left.checked_sub(1).ok_or("out of work")?;
            Ok(())
        });
        assert_eq!(out, Err("out of work"));
    }
}
