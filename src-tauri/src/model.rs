//! The routing graph and the settings file. No operating system code here.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    App(u32),
    Mic(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    App,
    Mic,
    Output,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    /// Lowercase executable name for an app, Windows device id otherwise.
    pub key: String,
    /// Shown while the app is closed or the device unplugged.
    pub name: String,
    pub x: f64,
    pub y: f64,
    /// Only used by microphones: apps and outputs use their own Windows volume.
    #[serde(default = "one")]
    pub gain: f32,
}

fn one() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

impl Graph {
    pub fn check(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for n in &self.nodes {
            if !ids.insert(&n.id) {
                return Err(format!("bloc en double : {}", n.id));
            }
            if !(0.0..=2.0).contains(&n.gain) {
                return Err(format!("gain hors limites : {}", n.gain));
            }
        }
        let kind = |id: &str| self.nodes.iter().find(|n| n.id == id).map(|n| n.kind);
        for l in &self.links {
            if matches!(kind(&l.from), None | Some(Kind::Output))
                || kind(&l.to) != Some(Kind::Output)
            {
                return Err(format!("lien invalide : {} -> {}", l.from, l.to));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub graph: Graph,
    pub enabled: bool,
    /// Output each moved app had before us (`None`: Windows default), until it is given back.
    pub previous: BTreeMap<String, Option<String>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            graph: Graph::default(),
            enabled: true,
            previous: BTreeMap::new(),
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
            .and_then(|c| c.graph.check().map(|()| c));
        parsed.unwrap_or_else(|e| {
            eprintln!("config.json is invalid, set aside: {e}");
            let _ = std::fs::rename(path, path.with_extension("json.invalide"));
            Self::default()
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, path))
            .map_err(|e| format!("réglages non enregistrés : {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_set_aside_and_a_good_one_survives() {
        let dir = std::env::temp_dir().join(format!("aiguillage-model-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut c = Config {
            enabled: false,
            ..Default::default()
        };
        c.previous.insert("chrome.exe".into(), None);
        c.save(&path).unwrap();
        let back = Config::load(&path);
        assert!(!back.enabled && back.previous.contains_key("chrome.exe"));

        std::fs::write(&path, "{oops").unwrap();
        assert!(Config::load(&path).enabled);
        assert!(dir.join("config.json.invalide").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn links_must_go_from_a_source_to_an_output() {
        let node = |id: &str, kind| Node {
            id: id.into(),
            kind,
            key: id.into(),
            name: id.into(),
            x: 0.0,
            y: 0.0,
            gain: 1.0,
        };
        let graph = |from: &str, to: &str| Graph {
            nodes: vec![node("a", Kind::App), node("o", Kind::Output)],
            links: vec![Link {
                from: from.into(),
                to: to.into(),
            }],
        };
        assert!(graph("a", "o").check().is_ok());
        assert!(graph("o", "a").check().is_err());
        assert!(graph("a", "gone").check().is_err());
    }
}
