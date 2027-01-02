//! Turns the graph into actions. Pure: no audio, no operating system.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::model::{Graph, Kind, Node, Source};

/// An app only heard through the mixer keeps playing 80 dB lower, so that Windows still lets us
/// capture it (a muted app is captured mute). The mixer gives the level back.
pub const SILENT: f32 = 1e-4;

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Executable -> output it is moved to, without any delay.
    pub routes: BTreeMap<String, String>,
    /// Executables turned down because the mixer plays them.
    pub silent: BTreeSet<String>,
    /// What each output device or recording block receives from us.
    pub mixes: BTreeMap<String, Mix>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mix {
    /// A step only reads from the ones before it.
    pub steps: Vec<Step>,
    pub inputs: Vec<Input>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub node: Node,
    pub sources: Vec<Source>,
    /// Volume at which Windows plays the source.
    pub volume: f32,
    pub gain: f32,
    pub inputs: Vec<Input>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Input {
    pub step: usize,
    pub out: u8,
    pub into: u8,
}

pub struct World<'a> {
    /// (pid, executable) of every process with an audio session.
    pub sessions: &'a [(u32, String)],
    pub parents: &'a HashMap<u32, u32>,
    pub outputs: &'a [String],
    pub cable: Option<&'a str>,
    pub mics: &'a [String],
    /// Browser tabs that send their sound.
    pub tabs: &'a [String],
    /// Windows volume of each executable.
    pub volumes: &'a HashMap<String, f32>,
    /// Apps that Windows did not move: the mixer copies them where they should be.
    pub fixed: &'a HashSet<String>,
    /// Recording blocks that are running.
    pub recording: &'a HashSet<String>,
}

pub fn plan(graph: &Graph, w: &World) -> Plan {
    let mut out = Plan::default();
    let plugged = |n: &&Node| n.kind == Kind::Output && w.outputs.contains(&n.key);

    for app in graph.nodes.iter().filter(|n| n.kind == Kind::App) {
        let straight = graph
            .nodes
            .iter()
            .filter(plugged)
            .filter(|o| direct(graph, app, o));
        // The app itself goes where someone listens (no added delay), the stream gets the copy.
        if let Some(o) = straight.min_by_key(|o| Some(o.key.as_str()) == w.cable) {
            out.routes.insert(app.key.clone(), o.key.clone());
        }
    }

    let mut played = out.routes.clone();
    played.retain(|exe, _| !w.fixed.contains(exe));

    for sink in &graph.nodes {
        let key = match sink.kind {
            Kind::Output if plugged(&sink) => &sink.key,
            Kind::Record if w.recording.contains(&sink.id) => &sink.id,
            _ => continue,
        };
        let mut b = Builder {
            graph,
            w,
            played: &played,
            stream: Some(sink.key.as_str()) == w.cable,
            steps: vec![],
        };
        let inputs = b.inputs(sink);
        // A recording runs even in silence, an output with nothing to play is left alone.
        if sink.kind == Kind::Record || b.steps.iter().any(|s| !s.sources.is_empty()) {
            out.mixes.insert(
                key.clone(),
                Mix {
                    steps: b.steps,
                    inputs,
                },
            );
        }
    }
    for step in out.mixes.values().flat_map(|m| &m.steps) {
        let app = matches!(step.node.kind, Kind::App | Kind::Cast);
        if app && !played.contains_key(&step.node.key) {
            out.silent.insert(step.node.key.clone());
        }
    }
    out
}

/// Exactly left to left and right to right.
fn direct(graph: &Graph, from: &Node, to: &Node) -> bool {
    let mut links = graph
        .links
        .iter()
        .filter(|l| l.from == from.id && l.to == to.id);
    let straight = links.clone().filter(|l| l.out == l.into).map(|l| l.out);
    links.all(|l| l.out == l.into) && straight.collect::<HashSet<_>>().len() == 2
}

struct Builder<'a> {
    graph: &'a Graph,
    w: &'a World<'a>,
    /// What Windows plays without us.
    played: &'a BTreeMap<String, String>,
    stream: bool,
    steps: Vec<Step>,
}

impl Builder<'_> {
    /// Adds everything that feeds `node`. `Graph::check` guarantees that there is no loop.
    fn inputs(&mut self, node: &Node) -> Vec<Input> {
        let graph = self.graph;
        let mut out = Vec::new();
        let chosen = (node.kind == Kind::Switch)
            .then(|| graph.chosen(node))
            .flatten();
        for l in graph.links.iter().filter(|l| l.to == node.id) {
            let Some(from) = graph.node(&l.from) else {
                continue;
            };
            // Windows already plays it there.
            if node.kind == Kind::Output
                && from.kind == Kind::App
                && self.played.get(&from.key) == Some(&node.key)
            {
                continue;
            }
            let step = match self.steps.iter().position(|s| s.node.id == from.id) {
                Some(i) => i,
                None => self.add(from),
            };
            // The others stay captured: changing is instant, and Windows does not play them.
            if chosen.is_some_and(|c| c != l.from) {
                continue;
            }
            let input = Input {
                step,
                out: l.out,
                into: l.into,
            };
            if !out.contains(&input) {
                out.push(input);
            }
        }
        out
    }

    fn add(&mut self, node: &Node) -> usize {
        let inputs = self.inputs(node);
        let (mut sources, mut volume, mut gain) = (vec![], 1.0, 1.0);
        match node.kind {
            Kind::App => {
                sources = self.processes(&node.key);
                if !self.played.contains_key(&node.key) {
                    volume = SILENT;
                }
                // The stream has its own volume, whatever the one you listen at.
                if self.stream {
                    volume *= self.w.volumes.get(&node.key).copied().unwrap_or(1.0);
                    gain = node.param("stream");
                }
            }
            Kind::Mic => {
                if self.w.mics.contains(&node.key) {
                    sources = vec![Source::Mic(node.key.clone())];
                }
                gain = node.param("volume");
            }
            Kind::Tab => {
                if self.w.tabs.contains(&node.key) {
                    sources = vec![Source::Tab(node.key.clone())];
                }
                gain = node.param("volume");
            }
            // Always through the mixer: moving it would move every app with a page like ours.
            Kind::Cast => {
                sources = self.processes(&node.key);
                volume = SILENT;
                gain = node.param("volume");
            }
            Kind::Sounds => {
                sources = vec![Source::Sounds];
                gain = node.param("volume");
            }
            _ => {}
        }
        self.steps.push(Step {
            node: node.clone(),
            sources,
            volume,
            gain,
            inputs,
        });
        self.steps.len() - 1
    }

    fn processes(&self, exe: &str) -> Vec<Source> {
        let all = self.w.sessions.iter().filter(|(_, e)| e == exe);
        let pids: BTreeSet<u32> = all.map(|(pid, _)| *pid).collect();
        let root = |p: &&u32| !has_ancestor(**p, &pids, self.w.parents);
        pids.iter().filter(root).map(|p| Source::App(*p)).collect()
    }
}

/// Capturing a process includes its children: capturing both would double the sound.
pub fn has_ancestor(pid: u32, set: &BTreeSet<u32>, parents: &HashMap<u32, u32>) -> bool {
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
    use crate::model::Link;
    use crate::model::tests::{node, stereo};

    #[derive(Default)]
    struct Case {
        parents: Vec<(u32, u32)>,
        unplugged: Vec<&'static str>,
        fixed: bool,
        recording: bool,
    }

    fn graph(links: &[(&str, &str)]) -> Graph {
        let mut mic = node("mic", Kind::Mic);
        mic.params.insert("volume".into(), 0.5);
        let mut game = node("game", Kind::App);
        game.params.insert("stream".into(), 0.8);
        Graph {
            nodes: vec![
                game,
                mic,
                node("eq", Kind::Eq),
                node("comp", Kind::Compressor),
                node("rec", Kind::Record),
                node("cable", Kind::Output),
                node("headset", Kind::Output),
                node("speaker", Kind::Output),
            ],
            links: links.iter().flat_map(|(f, t)| stereo(f, t)).collect(),
        }
    }

    fn solve(graph: &Graph, c: Case) -> Plan {
        graph.check().unwrap();
        let outputs = ["cable", "headset", "speaker"]
            .iter()
            .filter(|o| !c.unplugged.contains(o));
        plan(
            graph,
            &World {
                sessions: &[
                    (10, "game".into()),
                    (11, "game".into()),
                    (20, "other".into()),
                ],
                parents: &c.parents.iter().copied().collect(),
                outputs: &outputs.map(|s| s.to_string()).collect::<Vec<_>>(),
                cable: Some("cable"),
                mics: &["mic".into()],
                tabs: &["tab".into()],
                volumes: &[("game".to_string(), 0.25)].into(),
                fixed: &c.fixed.then(|| "game".to_string()).into_iter().collect(),
                recording: &c.recording.then(|| "rec".to_string()).into_iter().collect(),
            },
        )
    }

    fn run(links: &[(&str, &str)]) -> Plan {
        solve(&graph(links), Case::default())
    }

    #[test]
    fn a_switch_lets_one_input_through_and_keeps_the_others_quiet() {
        let mut g = graph(&[("mic", "sw"), ("game", "sw"), ("sw", "headset")]);
        g.nodes.push(node("sw", Kind::Switch));
        for (key, heard) in [
            ("", "mic"),
            ("game", "game"),
            ("mic", "mic"),
            ("gone", "mic"),
        ] {
            g.nodes.last_mut().unwrap().key = key.into();
            let p = solve(&g, Case::default());
            let mix = &p.mixes["headset"];
            let sw = mix.steps.iter().find(|s| s.node.id == "sw").unwrap();
            let from: Vec<_> = sw
                .inputs
                .iter()
                .map(|i| &mix.steps[i.step].node.id)
                .collect();
            assert_eq!(from, [heard, heard], "{key}");
            assert!(p.silent.contains("game") && mix.steps.len() == 3);
        }
    }

    #[test]
    fn a_tab_is_heard_only_where_a_cable_goes() {
        let mut g = graph(&[("tab", "headset"), ("gone", "speaker")]);
        g.nodes.push(node("tab", Kind::Tab));
        g.nodes.push(node("gone", Kind::Tab));
        let p = solve(&g, Case::default());
        assert_eq!(p.mixes.keys().collect::<Vec<_>>(), ["headset"]);
        assert_eq!(
            p.mixes["headset"].steps[0].sources,
            [Source::Tab("tab".into())]
        );
        assert!(p.silent.is_empty() && p.routes.is_empty());
        assert!(solve(&graph(&[]), Case::default()).mixes.is_empty());
    }

    #[test]
    fn one_output_is_a_move_without_any_copy() {
        for out in ["speaker", "cable"] {
            let p = run(&[("game", out)]);
            assert_eq!(p.routes["game"], out);
            assert!(p.mixes.is_empty() && p.silent.is_empty());
        }
    }

    #[test]
    fn the_stream_gets_the_copy_with_its_own_volume() {
        let p = run(&[("game", "cable"), ("game", "headset")]);
        assert_eq!(p.routes["game"], "headset");
        assert!(p.silent.is_empty());
        assert_eq!(p.mixes.keys().collect::<Vec<_>>(), ["cable"]);
        let step = &p.mixes["cable"].steps[0];
        assert_eq!(step.sources, [Source::App(10), Source::App(11)]);
        assert_eq!((step.volume, step.gain), (0.25, 0.8));
        // A second pair of headphones follows the volume of the app.
        let p = run(&[("game", "headset"), ("game", "speaker")]);
        let step = &p.mixes["speaker"].steps[0];
        assert_eq!((step.volume, step.gain), (1.0, 1.0));
    }

    #[test]
    fn an_effect_replaces_the_direct_sound() {
        let p = run(&[
            ("game", "eq"),
            ("eq", "comp"),
            ("comp", "headset"),
            ("mic", "comp"),
        ]);
        assert!(p.routes.is_empty());
        assert_eq!(p.silent.iter().collect::<Vec<_>>(), ["game"]);
        let mix = &p.mixes["headset"];
        let order: Vec<_> = mix.steps.iter().map(|s| s.node.id.as_str()).collect();
        assert_eq!(order, ["game", "eq", "mic", "comp"]);
        assert_eq!(mix.steps[0].volume, SILENT);
        assert_eq!(mix.steps[2].gain, 0.5);
        for (i, s) in mix.steps.iter().enumerate() {
            assert!(s.inputs.iter().all(|x| x.step < i));
        }
    }

    #[test]
    fn youtube_always_goes_through_the_mixer() {
        let mut g = graph(&[]);
        let mut cast = node("tv", Kind::Cast);
        cast.key = "game".into();
        g.nodes.retain(|n| n.kind != Kind::App);
        g.nodes.push(cast);
        g.links = stereo("tv", "headset").into();
        let p = solve(&g, Case::default());
        assert!(p.routes.is_empty());
        assert_eq!(p.silent.iter().collect::<Vec<_>>(), ["game"]);
        let step = &p.mixes["headset"].steps[0];
        assert_eq!((step.volume, step.sources.len()), (SILENT, 2));
    }

    #[test]
    fn the_soundboard_plays_only_where_it_is_linked() {
        let mut g = graph(&[]);
        g.nodes.push(node("board", Kind::Sounds));
        g.links = stereo("board", "cable").into();
        let p = solve(&g, Case::default());
        assert_eq!(p.mixes.keys().collect::<Vec<_>>(), ["cable"]);
        let step = &p.mixes["cable"].steps[0];
        assert_eq!((&step.sources[..], step.gain), (&[Source::Sounds][..], 0.5));
    }

    #[test]
    fn a_clean_sound_and_its_effect_can_go_to_different_outputs() {
        let p = run(&[("game", "headset"), ("game", "eq"), ("eq", "cable")]);
        assert_eq!(p.routes["game"], "headset");
        assert!(p.silent.is_empty());
        assert_eq!(p.mixes["cable"].steps[0].volume, 0.25);
    }

    #[test]
    fn crossed_or_single_channels_go_through_the_mixer() {
        let mut g = graph(&[]);
        g.links = vec![Link {
            from: "game".into(),
            to: "speaker".into(),
            out: 0,
            into: 1,
        }];
        let p = solve(&g, Case::default());
        assert!(p.routes.is_empty() && p.silent.contains("game"));
        assert_eq!(
            p.mixes["speaker"].inputs,
            [Input {
                step: 0,
                out: 0,
                into: 1
            }]
        );
    }

    #[test]
    fn an_app_windows_does_not_move_is_copied_instead() {
        let fixed = Case {
            fixed: true,
            ..Default::default()
        };
        let p = solve(&graph(&[("game", "headset")]), fixed);
        // The move stays asked for: the app may obey the next time it starts playing.
        assert!(p.routes["game"] == "headset" && p.silent.contains("game"));
        assert_eq!(p.mixes["headset"].steps[0].sources.len(), 2);
    }

    #[test]
    fn a_child_process_is_not_captured_twice() {
        let g = graph(&[("game", "headset"), ("game", "cable")]);
        let with = |parents: &[(u32, u32)]| {
            let p = solve(
                &g,
                Case {
                    parents: parents.into(),
                    ..Default::default()
                },
            );
            p.mixes["cable"].steps[0].sources.clone()
        };
        assert_eq!(with(&[(11, 5), (5, 10), (10, 1)]), [Source::App(10)]);
        // A loop left by reused pids must neither hang nor drop everything.
        assert_eq!(with(&[(10, 5), (5, 10)]).len(), 2);
    }

    #[test]
    fn unplugged_outputs_and_stopped_recordings_are_ignored() {
        let g = graph(&[("game", "headset"), ("game", "speaker"), ("mic", "rec")]);
        let p = solve(
            &g,
            Case {
                unplugged: vec!["headset"],
                ..Default::default()
            },
        );
        assert_eq!(p.routes["game"], "speaker");
        assert!(p.mixes.is_empty());
        let all = vec!["headset", "speaker", "cable"];
        assert_eq!(
            solve(
                &g,
                Case {
                    unplugged: all,
                    ..Default::default()
                }
            ),
            Plan::default()
        );
        let p = solve(
            &g,
            Case {
                recording: true,
                ..Default::default()
            },
        );
        assert_eq!(p.mixes["rec"].steps[0].node.id, "mic");
    }
}
