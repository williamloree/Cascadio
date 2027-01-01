//! Everything in one file, to change PC: setups, voices, shortcuts, tablet screen, sounds, pictures.
//! The file may come from someone else: nothing is written before all of it has been checked.

use std::collections::BTreeMap;
use std::path::Path;

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};

use crate::model::Config;
use crate::{sounds, tablet};

const FORMAT: u32 = 1;
/// shortcut: read whole into memory, use an archive if soundboards outgrow this.
const MAX_BACKUP: u64 = 500 << 20;

#[derive(Serialize, Deserialize)]
struct Backup {
    cascadio_backup: u32,
    config: Config,
    /// Name without extension -> content.
    sounds: BTreeMap<String, String>,
    images: BTreeMap<String, String>,
}

/// `dir`: where `config.json` is, with the folders `sounds` and `images`.
pub fn write(to: &Path, mut config: Config, dir: &Path) -> Result<(), String> {
    // What is owed to the apps of this PC means nothing elsewhere.
    config.previous.clear();
    config.silenced.clear();
    let mut all = BTreeMap::new();
    for s in &config.sounds {
        let data = std::fs::read(sounds::file_path(&dir.join("sounds"), &s.file))
            .map_err(|e| format!("le son « {} » est illisible : {e}", s.name))?;
        all.insert(s.file.clone(), B64.encode(data));
    }
    let mut images = BTreeMap::new();
    for name in config
        .tablet
        .buttons
        .iter()
        .filter_map(|b| b.image.as_ref())
    {
        let path = tablet::image_path(&dir.join("images"), name);
        if let Some(data) = path.and_then(|p| std::fs::read(p).ok()) {
            images.insert(name.clone(), B64.encode(data));
        }
    }
    let backup = Backup {
        cascadio_backup: FORMAT,
        config,
        sounds: all,
        images,
    };
    let text = serde_json::to_vec(&backup).map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_BACKUP {
        return Err("sauvegarde trop grosse : retire des sons".into());
    }
    let tmp = to.with_extension("tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, to))
        .map_err(|e| format!("sauvegarde non enregistrée : {e}"))
}

/// Puts the sounds and the pictures back in `dir`, and gives the settings to use.
pub fn read(from: &Path, dir: &Path) -> Result<Config, String> {
    let size = std::fs::metadata(from).map_err(|e| e.to_string())?.len();
    if size > MAX_BACKUP {
        return Err("ce fichier est trop gros".into());
    }
    let text = std::fs::read(from).map_err(|e| e.to_string())?;
    let bad = |_| "ce fichier n'est pas une sauvegarde de Cascadio".to_string();
    let b: Backup = serde_json::from_slice(&text).map_err(bad)?;
    if b.cascadio_backup != FORMAT {
        return Err("cette sauvegarde vient d'une version plus récente de Cascadio".into());
    }
    let config = b.config.checked()?;
    let mut files = vec![];
    for s in &config.sounds {
        let data = b.sounds.get(&s.file).and_then(|d| B64.decode(d).ok());
        let data = data.ok_or_else(|| format!("le son « {} » manque ou est abîmé", s.name))?;
        sounds::check(&data).map_err(|e| format!("son « {} » : {e}", s.name))?;
        files.push((&s.file, data));
    }
    let folder = dir.join("sounds");
    let put =
        |(file, data): &(&String, Vec<u8>)| std::fs::write(sounds::file_path(&folder, file), data);
    std::fs::create_dir_all(&folder)
        .and_then(|()| files.iter().try_for_each(put))
        .map_err(|e| format!("son non enregistré : {e}"))?;
    for data in b.images.values().filter_map(|d| B64.decode(d).ok()) {
        // Named after its content: one that lies about its name is never shown.
        let _ = tablet::save_image(&dir.join("images"), &data);
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, tests::node};
    use crate::tablet::{Button, Does};

    #[test]
    fn a_backup_comes_back_on_another_pc_and_a_bad_one_changes_nothing() {
        let root = std::env::temp_dir().join(format!("cascadio-backup-{}", std::process::id()));
        let (here, there) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&here).unwrap();
        let image = tablet::save_image(&here.join("images"), b"RIFF0000WEBP1").unwrap();
        let mut c = Config::default();
        c.graph.nodes.push(node("g", Kind::Gain));
        c.previous.insert("chrome.exe".into(), None);
        c.tablet.buttons.push(Button {
            row: 0,
            col: 0,
            color: "#112233".into(),
            does: Does::Stop,
            target: String::new(),
            image: Some(image.clone()),
        });
        let file = root.join("x.cascadio");
        write(&file, c.clone(), &here).unwrap();
        let back = read(&file, &there).unwrap();
        assert_eq!(back.graph.nodes, c.graph.nodes);
        assert!(back.previous.is_empty());
        let shown = tablet::image_path(&there.join("images"), &image).unwrap();
        assert!(shown.exists());

        let text = std::fs::read_to_string(&file).unwrap();
        let sound = format!(r#""sounds":[{{"name":"x","file":"{}"}}]"#, "a".repeat(64));
        for bad in [
            "{}".to_string(),
            text.replace("\"cascadio_backup\":1", "\"cascadio_backup\":2"),
            text.replace("\"params\":{}", "\"params\":{\"level\":999}"),
            text.replacen("\"sounds\":[]", &sound, 1),
        ] {
            assert_ne!(bad, text);
            std::fs::write(&file, bad).unwrap();
            assert!(read(&file, &root.join("c")).is_err());
        }
        assert!(!root.join("c").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
