//! Turns the graph into actions. Pure: no audio, no operating system.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::model::{Graph, Kind, Source};

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Executable -> output it is moved to.
    pub routes: BTreeMap<String, String>,
    pub bridges: Vec<(Source, String, f32)>,
}

pub struct World<'a> {
    /// (pid, executable) of every process with an audio session.
    pub sessions: &'a [(u32, String)],
    pub parents: &'a HashMap<u32, u32>,
    pub outputs: &'a [String],
    pub cable: Option<&'a str>,
    pub mics: &'a [String],
}

pub fn plan(graph: &Graph, w: &World) -> Plan {
    let mut out = Plan::default();
    for n in graph.nodes.iter().filter(|n| n.kind != Kind::Output) {
        let mut seen = HashSet::new();
        let mut targets: Vec<&str> = graph
            .links
            .iter()
            .filter(|l| l.from == n.id)
            .filter_map(|l| graph.nodes.iter().find(|o| o.id == l.to))
            .map(|o| o.key.as_str())
            .filter(|k| w.outputs.iter().any(|o| o == k) && seen.insert(*k))
            .collect();
        // The app itself goes where someone listens (no added delay), the stream gets the copy.
        targets.sort_by_key(|t| Some(*t) == w.cable);

        if n.kind == Kind::Mic {
            if w.mics.contains(&n.key) {
                let copies = targets
                    .iter()
                    .map(|t| (Source::Mic(n.key.clone()), t.to_string(), n.gain));
                out.bridges.extend(copies);
            }
            continue;
        }
        let Some((main, copies)) = targets.split_first() else {
            continue;
        };
        out.routes.insert(n.key.clone(), main.to_string());

        let pids: HashSet<u32> = w
            .sessions
            .iter()
            .filter(|(_, exe)| *exe == n.key)
            .map(|(pid, _)| *pid)
            .collect();
        let mut roots: Vec<u32> = pids
            .iter()
            .copied()
            .filter(|p| !has_ancestor(*p, &pids, w.parents))
            .collect();
        roots.sort();
        for t in copies {
            out.bridges
                .extend(roots.iter().map(|p| (Source::App(*p), t.to_string(), 1.0)));
        }
    }
    out
}

/// Capturing a process includes its children: capturing both would double the sound.
fn has_ancestor(pid: u32, set: &HashSet<u32>, parents: &HashMap<u32, u32>) -> bool {
    let mut p = pid;
    // Bounded: Windows reuses pids, so the chain may loop.
    for _ in 0..32 {
        match parents.get(&p) {
            Some(up) if *up != pid && set.contains(up) => return true,
            Some(up) => p = *up,
            None => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Link, Node};

    fn graph(links: &[(&str, &str)]) -> Graph {
        let node = |id: &str, kind| Node {
            id: id.into(),
            kind,
            key: id.into(),
            name: id.into(),
            x: 0.0,
            y: 0.0,
            gain: 0.5,
        };
        Graph {
            nodes: vec![
                node("game", Kind::App),
                node("mic", Kind::Mic),
                node("cable", Kind::Output),
                node("headset", Kind::Output),
                node("speaker", Kind::Output),
            ],
            links: links
                .iter()
                .map(|(f, t)| Link {
                    from: (*f).into(),
                    to: (*t).into(),
                })
                .collect(),
        }
    }

    fn run(links: &[(&str, &str)], outputs: &[&str], parents: &[(u32, u32)]) -> Plan {
        plan(
            &graph(links),
            &World {
                sessions: &[
                    (10, "game".into()),
                    (11, "game".into()),
                    (20, "other".into()),
                ],
                parents: &parents.iter().copied().collect(),
                outputs: &outputs.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                cable: Some("cable"),
                mics: &["mic".into()],
            },
        )
    }

    const ALL: &[&str] = &["cable", "headset", "speaker"];

    #[test]
    fn one_output_is_a_move_without_any_copy() {
        let p = run(&[("game", "speaker")], ALL, &[]);
        assert_eq!(p.routes["game"], "speaker");
        assert!(p.bridges.is_empty());
        assert_eq!(run(&[("game", "cable")], ALL, &[]).routes["game"], "cable");
    }

    #[test]
    fn the_stream_gets_the_copy_even_when_linked_first() {
        let p = run(&[("game", "cable"), ("game", "headset")], ALL, &[]);
        assert_eq!(p.routes["game"], "headset");
        assert_eq!(
            p.bridges,
            [
                (Source::App(10), "cable".into(), 1.0),
                (Source::App(11), "cable".into(), 1.0),
            ]
        );
    }

    #[test]
    fn a_child_process_is_not_captured_twice() {
        let p = run(
            &[("game", "headset"), ("game", "cable")],
            ALL,
            &[(11, 5), (5, 10), (10, 1)],
        );
        assert_eq!(p.bridges, [(Source::App(10), "cable".into(), 1.0)]);
        // A loop left by reused pids must neither hang nor drop everything.
        let p = run(
            &[("game", "headset"), ("game", "cable")],
            ALL,
            &[(10, 5), (5, 10)],
        );
        assert_eq!(p.bridges.len(), 2);
    }

    #[test]
    fn unplugged_outputs_are_ignored() {
        let links = &[("game", "headset"), ("game", "speaker")];
        let p = run(links, &["speaker"], &[]);
        assert_eq!(p.routes["game"], "speaker");
        assert!(p.bridges.is_empty());
        assert_eq!(run(links, &[], &[]), Plan::default());
    }

    #[test]
    fn a_microphone_is_always_copied_and_keeps_its_gain() {
        let p = run(&[("mic", "cable")], ALL, &[]);
        assert!(p.routes.is_empty());
        assert_eq!(
            p.bridges,
            [(Source::Mic("mic".into()), "cable".into(), 0.5)]
        );
    }
}
