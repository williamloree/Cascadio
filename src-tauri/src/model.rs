//! The routing graph and the settings file. No operating system code here.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::sounds::Sound;
use crate::tablet::{self, Does, Tablet};
use crate::voice::Preset;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    App(u32),
    Mic(String),
    /// The soundboard.
    Sounds,
    /// A browser tab, see `tabs.rs`.
    Tab(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    App,
    Mic,
    Sounds,
    /// YouTube, sent by a phone. Its name is the one shown on the phone.
    Cast,
    /// A browser tab. Its key is the name of the site.
    Tab,
    Output,
    Record,
    Gain,
    Balance,
    Eq,
    Compressor,
    Limiter,
    Gate,
    Denoise,
    Saturator,
    Delay,
    Reverb,
    Voice,
    /// Lets one of its inputs through: the block whose id is in `key`, else the first one.
    Switch,
}

/// Name, minimum, maximum, default. Same table as `src/effects.ts`.
pub type Param = (&'static str, f32, f32, f32);

impl Kind {
    pub fn is_source(self) -> bool {
        matches!(
            self,
            Kind::App | Kind::Mic | Kind::Sounds | Kind::Cast | Kind::Tab
        )
    }

    pub fn is_sink(self) -> bool {
        matches!(self, Kind::Output | Kind::Record)
    }

    pub fn params(self) -> &'static [Param] {
        match self {
            Kind::App => &[("stream", 0.0, 2.0, 1.0)],
            Kind::Mic | Kind::Cast | Kind::Tab => &[("volume", 0.0, 2.0, 1.0)],
            // Half by default: these sounds are often recorded very loud.
            Kind::Sounds => &[("volume", 0.0, 2.0, 0.5)],
            Kind::Output | Kind::Record | Kind::Denoise | Kind::Switch => &[],
            Kind::Gain => &[("level", -60.0, 24.0, 0.0)],
            Kind::Balance => &[
                ("position", -100.0, 100.0, 0.0),
                ("left", -24.0, 24.0, 0.0),
                ("right", -24.0, 24.0, 0.0),
            ],
            Kind::Eq => &[
                ("32", -12.0, 12.0, 0.0),
                ("64", -12.0, 12.0, 0.0),
                ("125", -12.0, 12.0, 0.0),
                ("250", -12.0, 12.0, 0.0),
                ("500", -12.0, 12.0, 0.0),
                ("1000", -12.0, 12.0, 0.0),
                ("2000", -12.0, 12.0, 0.0),
                ("4000", -12.0, 12.0, 0.0),
                ("8000", -12.0, 12.0, 0.0),
                ("16000", -12.0, 12.0, 0.0),
            ],
            Kind::Compressor => &[
                ("threshold", -60.0, 0.0, -18.0),
                ("ratio", 1.0, 20.0, 4.0),
                ("attack", 0.1, 200.0, 10.0),
                ("release", 10.0, 1000.0, 100.0),
                ("makeup", 0.0, 24.0, 0.0),
            ],
            Kind::Limiter => &[
                ("ceiling", -24.0, 0.0, -1.0),
                ("release", 10.0, 1000.0, 100.0),
            ],
            Kind::Gate => &[
                ("threshold", -80.0, 0.0, -50.0),
                ("hold", 0.0, 500.0, 100.0),
                ("release", 10.0, 1000.0, 150.0),
            ],
            Kind::Saturator => &[("drive", 0.0, 24.0, 6.0), ("mix", 0.0, 100.0, 100.0)],
            Kind::Delay => &[
                ("time", 1.0, 1000.0, 250.0),
                ("feedback", 0.0, 90.0, 30.0),
                ("mix", 0.0, 100.0, 30.0),
            ],
            Kind::Reverb => &[
                ("size", 0.0, 100.0, 50.0),
                ("damping", 0.0, 100.0, 50.0),
                ("mix", 0.0, 100.0, 25.0),
            ],
            Kind::Voice => &[
                ("pitch", -12.0, 12.0, 0.0),
                ("robot", 0.0, 100.0, 0.0),
                ("radio", 0.0, 100.0, 0.0),
                ("echo", 0.0, 100.0, 0.0),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    /// Lowercase executable name for an app, Windows device id for a device, chosen block for a
    /// switch, else empty.
    pub key: String,
    /// Shown while the app is closed or the device unplugged.
    pub name: String,
    pub x: f64,
    pub y: f64,
    /// Only what differs from the default.
    #[serde(default)]
    pub params: BTreeMap<String, f32>,
    /// Effect left out of the chain.
    #[serde(default)]
    pub off: bool,
}

impl Node {
    pub fn param(&self, name: &str) -> f32 {
        let default = || self.kind.params().iter().find(|p| p.0 == name).map(|p| p.3);
        let set = self.params.get(name).copied();
        set.or_else(default).unwrap_or(0.0)
    }
}

/// A cable carries one channel: 0 is left, 1 is right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub from: String,
    pub to: String,
    #[serde(default = "both")]
    pub out: u8,
    #[serde(default = "both")]
    pub into: u8,
}

/// Links written by version 0.1 had no channel: `Config::load` splits them.
const BOTH: u8 = 255;
fn both() -> u8 {
    BOTH
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

impl Graph {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Blocks that feed this one, in the order of their cables.
    pub fn inputs(&self, id: &str) -> Vec<&str> {
        let mut all: Vec<&str> = vec![];
        for l in self.links.iter().filter(|l| l.to == id) {
            if !all.contains(&l.from.as_str()) {
                all.push(&l.from);
            }
        }
        all
    }

    /// What a switch lets through: the first input when the chosen one is gone.
    pub fn chosen(&self, switch: &Node) -> Option<&str> {
        let all = self.inputs(&switch.id);
        let key = all.iter().find(|i| **i == switch.key);
        key.or(all.first()).copied()
    }

    /// A press on the tablet: a volume is set, a switch goes to its next input, any other effect
    /// is left out or put back.
    pub fn press(&mut self, id: &str, value: Option<f32>) -> Result<(), String> {
        let gone = "ce bloc n'est pas dans le schéma ouvert";
        let node = self.node(id).ok_or(gone)?;
        let kind = node.kind;
        let next = (kind == Kind::Switch).then(|| {
            let all = self.inputs(id);
            let now = self.chosen(node);
            let i = all
                .iter()
                .position(|x| Some(*x) == now)
                .map_or(0, |i| i + 1);
            all.get(i).or(all.first()).map(|s| s.to_string())
        });
        let node = self.nodes.iter_mut().find(|n| n.id == id).ok_or(gone)?;
        if kind.is_source() || kind.is_sink() {
            return Err("ce bloc ne se commande pas d'ici".into());
        } else if let Some(next) = next {
            node.key = next.ok_or("rien n'est branché sur ce sélecteur")?;
        } else if let (Kind::Gain, Some(v)) = (kind, value) {
            let (name, min, max, _) = kind.params()[0];
            node.params.insert(name.into(), v.clamp(min, max));
        } else {
            node.off = !node.off;
        }
        Ok(())
    }

    fn upgrade(&mut self) {
        let old = std::mem::take(&mut self.links);
        for l in old {
            if l.out == BOTH && l.into == BOTH {
                self.links.extend((0..2).map(|c| Link {
                    out: c,
                    into: c,
                    ..l.clone()
                }));
            } else {
                self.links.push(l);
            }
        }
    }

    /// Everything the interface or the file can send is checked here.
    pub fn check(&self) -> Result<(), String> {
        if self.nodes.len() > 200 || self.links.len() > 2000 {
            return Err("schéma trop grand".into());
        }
        let mut kinds = HashMap::new();
        for n in &self.nodes {
            if n.id.is_empty() || n.id.len() > 400 || n.key.len() > 400 || n.name.len() > 400 {
                return Err("bloc invalide".into());
            }
            if !(n.x.is_finite() && n.y.is_finite()) {
                return Err(format!("position invalide : {}", n.id));
            }
            let same = |o: &&Node| o.kind == n.kind && o.key == n.key;
            let device = n.kind.is_source() || n.kind == Kind::Output;
            if kinds.insert(n.id.as_str(), n.kind).is_some()
                || device && self.nodes.iter().filter(same).count() > 1
            {
                return Err(format!("bloc en double : {}", n.id));
            }
            for (name, v) in &n.params {
                let spec = n.kind.params().iter().find(|p| p.0 == name);
                if !spec.is_some_and(|p| (p.1..=p.2).contains(v)) {
                    return Err(format!("réglage hors limites : {name} = {v}"));
                }
            }
        }
        for l in &self.links {
            let ends = (kinds.get(l.from.as_str()), kinds.get(l.to.as_str()));
            let ok = matches!(ends, (Some(a), Some(b)) if !a.is_sink() && !b.is_source());
            if !ok || l.out > 1 || l.into > 1 {
                return Err(format!("lien invalide : {} -> {}", l.from, l.to));
            }
        }
        if self.has_loop() {
            return Err("ce lien ferait une boucle".into());
        }
        Ok(())
    }

    fn has_loop(&self) -> bool {
        // Remove the blocks nothing enters, again and again: what is left is a loop.
        let mut left: HashSet<&str> = self.nodes.iter().map(|n| n.id.as_str()).collect();
        loop {
            let fed: HashSet<&str> = self
                .links
                .iter()
                .filter(|l| left.contains(l.from.as_str()))
                .map(|l| l.to.as_str())
                .collect();
            let next: HashSet<&str> = left.intersection(&fed).copied().collect();
            if next.len() == left.len() {
                return !left.is_empty();
            }
            left = next;
        }
    }
}

/// Works in every program. `keys`: `Ctrl+Alt+KeyA`, `F13`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    pub keys: String,
    pub does: Does,
    /// Same as for a button of the tablet.
    pub target: String,
}

/// Two modifiers, or an F key alone: anything else would take a key away from other programs.
/// Same rule as `src/keys.ts`.
pub fn keys_ok(keys: &str) -> bool {
    let mut parts: Vec<&str> = keys.split('+').collect();
    let key = parts.pop().unwrap_or("");
    let one = |s: &str, ok: fn(&u8) -> bool| s.len() == 1 && s.as_bytes().iter().all(ok);
    let f = key.strip_prefix('F').and_then(|n| n.parse().ok());
    let f = f.is_some_and(|n: u8| (1..=24).contains(&n) && key == format!("F{n}"));
    let letter = key.strip_prefix("Key");
    let letter = letter.is_some_and(|k| one(k, u8::is_ascii_uppercase));
    let digit = key.strip_prefix("Digit");
    let digit = digit.is_some_and(|k| one(k, u8::is_ascii_digit));
    let order: Vec<_> = ["Ctrl", "Alt", "Shift"]
        .into_iter()
        .filter(|m| parts.contains(m))
        .collect();
    (f || letter || digit) && order == parts && (parts.len() >= 2 || f && parts.is_empty())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub graph: Graph,
    pub enabled: bool,
    /// Name of the setup in `graph`; the others wait in `profiles`.
    pub profile: String,
    pub profiles: BTreeMap<String, Graph>,
    /// The soundboard, common to every setup.
    pub sounds: Vec<Sound>,
    /// Made by the user, after the ready-made ones.
    pub voices: Vec<Preset>,
    pub shortcuts: Vec<Shortcut>,
    pub tablet: Tablet,
    /// Receives the sound of browser tabs.
    pub tabs: bool,
    /// Output each moved app had before us (`None`: Windows default), until it is given back.
    pub previous: BTreeMap<String, Option<String>>,
    /// Channel volumes of each app we made silent, until they are given back.
    pub silenced: BTreeMap<String, Vec<f32>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            graph: Graph::default(),
            enabled: true,
            profile: "Principal".into(),
            profiles: BTreeMap::new(),
            sounds: vec![],
            voices: vec![],
            shortcuts: vec![],
            tablet: Tablet::default(),
            tabs: false,
            previous: BTreeMap::new(),
            silenced: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let parsed = serde_json::from_str::<Self>(&text)
            .map_err(|e| e.to_string())
            .and_then(Self::checked);
        parsed.unwrap_or_else(|e| {
            eprintln!("config.json is invalid, set aside: {e}");
            let _ = std::fs::rename(path, path.with_extension("json.invalide"));
            Self::default()
        })
    }

    /// What was read from a file, once it is safe to use.
    pub fn checked(mut self) -> Result<Self, String> {
        for g in std::iter::once(&mut self.graph).chain(self.profiles.values_mut()) {
            g.upgrade();
            g.check()?;
        }
        self.sounds.retain(Sound::valid);
        self.voices.retain(Preset::valid);
        self.clean();
        Ok(self)
    }

    /// Drops the buttons and the shortcuts of what no longer exists.
    pub fn clean(&mut self) {
        let (sounds, voices) = (&self.sounds, &self.voices);
        self.tablet.clean(sounds, voices);
        self.shortcuts.retain(|s| {
            let known = tablet::label(s.does, &s.target, sounds, voices).is_some();
            keys_ok(&s.keys) && (s.does == Does::Mic || known)
        });
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, path))
            .map_err(|e| format!("réglages non enregistrés : {e}"))
    }

    /// Opens another setup, or a new empty one, and keeps the current one.
    pub fn open_profile(&mut self, name: &str) -> Result<(), String> {
        let name = profile_name(name)?;
        if name != self.profile {
            let next = self.profiles.remove(&name).unwrap_or_default();
            let old = std::mem::replace(&mut self.graph, next);
            self.profiles
                .insert(std::mem::replace(&mut self.profile, name), old);
        }
        Ok(())
    }

    pub fn rename_profile(&mut self, name: &str) -> Result<(), String> {
        let name = profile_name(name)?;
        if self.profiles.contains_key(&name) {
            return Err(format!("« {name} » existe déjà"));
        }
        self.profile = name;
        Ok(())
    }
}

fn profile_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("Un nom de 1 à 40 caractères.".into());
    }
    Ok(name.into())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn node(id: &str, kind: Kind) -> Node {
        Node {
            id: id.into(),
            kind,
            key: id.into(),
            name: id.into(),
            x: 0.0,
            y: 0.0,
            params: BTreeMap::new(),
            off: false,
        }
    }

    /// Both channels, straight.
    pub fn stereo(from: &str, to: &str) -> [Link; 2] {
        [0, 1].map(|c| Link {
            from: from.into(),
            to: to.into(),
            out: c,
            into: c,
        })
    }

    #[test]
    fn a_broken_file_is_set_aside_and_an_old_one_is_upgraded() {
        let dir = std::env::temp_dir().join(format!("cascadio-model-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut c = Config {
            enabled: false,
            ..Default::default()
        };
        c.previous.insert("chrome.exe".into(), None);
        c.save(&path).unwrap();
        let back = Config::load(&path);
        assert!(!back.enabled && back.previous.contains_key("chrome.exe"));

        let v1 = r#"{"graph":{"nodes":[
            {"id":"a","kind":"app","key":"a.exe","name":"A","x":0,"y":0,"gain":1},
            {"id":"o","kind":"output","key":"o","name":"O","x":0,"y":0,"gain":1}],
            "links":[{"from":"a","to":"o"}]},"enabled":true,"previous":{}}"#;
        std::fs::write(&path, v1).unwrap();
        assert_eq!(Config::load(&path).graph.links, stereo("a", "o"));

        std::fs::write(&path, "{oops").unwrap();
        assert!(Config::load(&path).graph.nodes.is_empty());
        assert!(dir.join("config.json.invalide").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bad_links_loops_and_settings_are_refused() {
        let graph = |links: &[(&str, &str)]| Graph {
            nodes: vec![
                node("a", Kind::App),
                node("g", Kind::Gain),
                node("h", Kind::Eq),
                node("o", Kind::Output),
            ],
            links: links.iter().flat_map(|(f, t)| stereo(f, t)).collect(),
        };
        assert!(
            graph(&[("a", "g"), ("g", "h"), ("h", "o"), ("a", "o")])
                .check()
                .is_ok()
        );
        for bad in [
            ("o", "a"),
            ("g", "a"),
            ("o", "g"),
            ("a", "gone"),
            ("g", "g"),
        ] {
            assert!(graph(&[bad]).check().is_err(), "{bad:?}");
        }
        assert!(graph(&[("g", "h"), ("h", "g")]).check().is_err());
        for (name, v) in [("level", 99.0), ("level", f32::NAN), ("unknown", 0.0)] {
            let mut g = graph(&[]);
            g.nodes[1].params.insert(name.into(), v);
            assert!(g.check().is_err());
        }
    }

    #[test]
    fn the_tablet_sets_a_volume_changes_a_switch_and_leaves_an_effect_out() {
        let nodes = [
            ("a", Kind::Mic),
            ("b", Kind::Mic),
            ("s", Kind::Switch),
            ("g", Kind::Gain),
            ("e", Kind::Eq),
        ];
        let mut g = Graph {
            nodes: nodes.map(|(id, k)| node(id, k)).into(),
            links: [("a", "s"), ("b", "s")]
                .iter()
                .flat_map(|(f, t)| stereo(f, t))
                .collect(),
        };
        let chosen = |g: &Graph| g.chosen(g.node("s").unwrap()).unwrap().to_string();
        assert_eq!(chosen(&g), "a");
        g.press("s", None).unwrap();
        assert_eq!(chosen(&g), "b");
        g.press("s", None).unwrap();
        assert_eq!(chosen(&g), "a");
        g.press("g", Some(900.0)).unwrap();
        g.press("e", None).unwrap();
        assert_eq!(g.node("g").unwrap().param("level"), 24.0);
        assert!(g.node("e").unwrap().off && !g.node("g").unwrap().off);
        assert!(g.press("a", None).is_err() && g.press("gone", None).is_err());
        g.links.clear();
        assert!(g.press("s", None).is_err() && g.check().is_ok());
    }

    #[test]
    fn shortcuts_leave_ordinary_keys_alone_and_go_with_what_they_do() {
        for ok in ["Ctrl+Alt+KeyA", "Ctrl+Shift+Digit1", "F13", "Alt+Shift+F5"] {
            assert!(keys_ok(ok), "{ok}");
        }
        for bad in [
            "KeyA",
            "Shift+KeyA",
            "Ctrl+KeyC",
            "Alt+F4",
            "F25",
            "F0",
            "F01",
            "Alt+Ctrl+KeyA",
            "Ctrl+Ctrl+KeyA",
            "Ctrl+Alt+",
            "",
            "Ctrl+Alt+Keya",
            "Ctrl+Alt+Enter",
        ] {
            assert!(!keys_ok(bad), "{bad}");
        }
        let key = |keys: &str, does, target: &str| Shortcut {
            keys: keys.into(),
            does,
            target: target.into(),
        };
        let mut c = Config {
            shortcuts: vec![
                key("F13", Does::Mic, ""),
                key("F14", Does::Voice, "Robot"),
                key("F15", Does::Voice, "Partie"),
                key("F16", Does::Sound, "gone"),
                key("KeyA", Does::Stop, ""),
            ],
            ..Default::default()
        };
        c.clean();
        let left: Vec<_> = c.shortcuts.iter().map(|s| s.keys.as_str()).collect();
        assert_eq!(left, ["F13", "F14"]);
    }

    #[test]
    fn changing_setup_keeps_the_other_one() {
        let mut c = Config::default();
        c.graph.nodes.push(node("a", Kind::App));
        c.open_profile("Stream").unwrap();
        assert!(c.graph.nodes.is_empty() && c.rename_profile("Principal").is_err());
        c.rename_profile("Direct").unwrap();
        c.open_profile("Principal").unwrap();
        assert_eq!(c.graph.nodes.len(), 1);
        assert_eq!(c.profiles.keys().collect::<Vec<_>>(), ["Direct"]);
        assert!(c.open_profile("  ").is_err());
    }
}
