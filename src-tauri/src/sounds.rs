//! The soundboard: finds sounds on myinstants.com, keeps them on disk and plays them.
//! Nothing that comes from the site is trusted: paths, names, sizes and files are checked.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::{TrackType, probe::Hint};
use symphonia::core::io::MediaSourceStream;

use crate::dsp::Frame;
use crate::updater::{get, sha256_hex};

const SITE: &str = "https://www.myinstants.com";
const FOLDER: &str = "/media/sounds/";
const RATE: f64 = 48_000.0;
const MAX_PAGE: usize = 2 << 20;
const MAX_FILE: usize = 10 << 20;
const MAX_SECONDS: usize = 120;
/// More at once is only noise: the oldest one stops.
const MAX_PLAYS: usize = 32;

/// A button of the board. `file` is made by `file_of`, never by the site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub name: String,
    pub file: String,
}

impl Sound {
    pub fn valid(&self) -> bool {
        self.file.len() == 64 && self.file.bytes().all(|b| b.is_ascii_hexdigit())
    }
}

/// A search result.
#[derive(Debug, PartialEq, Serialize)]
pub struct Found {
    name: String,
    path: String,
    file: String,
}

fn file_of(path: &str) -> String {
    sha256_hex(path.as_bytes())
}

/// What is typed is looked for; nothing typed gives what is popular in France.
pub fn search(query: &str) -> Result<Vec<Found>, String> {
    let q: String = query
        .trim()
        .chars()
        .take(100)
        .collect::<String>()
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let url = if q.is_empty() {
        format!("{SITE}/fr/index/fr/")
    } else {
        format!("{SITE}/fr/search/?name={q}")
    };
    let page = match get(&url, MAX_PAGE) {
        // The site's answer when nothing matches.
        Err(e) if e == "HTTP 404" => return Ok(vec![]),
        r => r.map_err(|e| format!("Myinstants ne répond pas : {e}"))?,
    };
    Ok(parse(&String::from_utf8_lossy(&page)))
}

/// There is no public API: each button of the page holds `play('/media/sounds/x.mp3', …)`, then a
/// link with its name.
fn parse(page: &str) -> Vec<Found> {
    let button = |part: &str| {
        let path = part.split_once('\'')?.0;
        let rest = part.split_once("instant-link")?.1.split_once('>')?.1;
        let name = clean_name(rest.split_once('<')?.0);
        (path_ok(path) && !name.is_empty()).then(|| Found {
            name,
            path: path.into(),
            file: file_of(path),
        })
    };
    page.split("play('").skip(1).filter_map(button).collect()
}

fn path_ok(path: &str) -> bool {
    path.strip_prefix(FOLDER).is_some_and(|f| {
        f.len() <= 300
            && !f.starts_with('.')
            && f.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-%".contains(&b))
    })
}

fn clean_name(raw: &str) -> String {
    let text = raw
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let kept = text
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '\\'));
    kept.take(60).collect::<String>().trim().into()
}

fn fetch(path: &str) -> Result<Vec<u8>, String> {
    if !path_ok(path) {
        return Err("ce son n'est pas sur Myinstants".into());
    }
    get(&format!("{SITE}{path}"), MAX_FILE).map_err(|e| format!("son non téléchargé : {e}"))
}

/// Plays a search result without keeping it.
pub fn try_out(path: &str) -> Result<(), String> {
    let frames = decode(fetch(path)?)?;
    BOARD.lock().unwrap().play(frames);
    Ok(())
}

/// Downloads a search result; it is only kept if it can be played.
pub fn download(path: &str, dir: &Path) -> Result<String, String> {
    let data = fetch(path)?;
    check(&data)?;
    let file = file_of(path);
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(file_path(dir, &file), data))
        .map_err(|e| format!("son non enregistré : {e}"))?;
    Ok(file)
}

/// Small enough, and it can be played.
pub fn check(data: &[u8]) -> Result<(), String> {
    if data.len() > MAX_FILE {
        return Err("ce son est trop gros".into());
    }
    decode(data.to_vec()).map(drop)
}

pub fn file_path(dir: &Path, file: &str) -> PathBuf {
    dir.join(format!("{file}.mp3"))
}

/// Adds the sound under a name no other one has, so that buttons can be told apart.
pub fn add(all: &mut Vec<Sound>, name: &str, file: String) {
    if all.iter().any(|s| s.file == file) {
        return;
    }
    let base = match clean_name(name) {
        n if n.is_empty() => "Son".into(),
        n => n,
    };
    let mut name = base.clone();
    let mut i = 2;
    while find(all, &name).is_some() {
        name = format!("{base} {i}");
        i += 1;
    }
    all.push(Sound { name, file });
}

pub fn find<'a>(all: &'a [Sound], name: &str) -> Option<&'a Sound> {
    let name = name.trim().to_lowercase();
    all.iter().find(|s| s.name.to_lowercase() == name)
}

fn decode(data: Vec<u8>) -> Result<Vec<Frame>, String> {
    let bad = |e: Error| format!("ce fichier n'est pas un MP3 lisible : {e}");
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(data)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut format = symphonia::default::get_probe()
        .probe(&hint, source, Default::default(), Default::default())
        .map_err(bad)?;
    let track = format.default_track(TrackType::Audio);
    let track = track.ok_or("ce fichier ne contient pas de son")?;
    let id = track.id;
    let codec = track.codec_params.as_ref().and_then(|c| c.audio());
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(
            codec.ok_or("format de son inconnu")?,
            &AudioDecoderOptions::default(),
        )
        .map_err(bad)?;
    let (mut frames, mut rate, mut part): (Vec<Frame>, u32, Vec<f32>) = (vec![], 0, vec![]);
    // A damaged end is common: what was read before it is kept.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let Ok(sound) = decoder.decode(&packet) else {
            continue;
        };
        rate = sound.spec().rate();
        let channels = sound.spec().channels().count().max(1);
        sound.copy_to_vec_interleaved(&mut part);
        frames.extend(
            part.chunks_exact(channels)
                .map(|f| [f[0], f[channels.min(2) - 1]]),
        );
        if frames.len() > MAX_SECONDS * rate as usize {
            return Err(format!("ce son dépasse {MAX_SECONDS} secondes"));
        }
    }
    if frames.is_empty() || rate == 0 {
        return Err("ce fichier ne contient pas de son".into());
    }
    Ok(resample(&frames, rate as f64))
}

/// To 48 kHz, on a curve through the four nearest values (Catmull-Rom).
fn resample(f: &[Frame], rate: f64) -> Vec<Frame> {
    if rate == RATE {
        return f.to_vec();
    }
    let at = |i: isize, c: usize| f[i.clamp(0, f.len() as isize - 1) as usize][c];
    let one = |n: usize| {
        let x = n as f64 * rate / RATE;
        let (i, t) = (x as isize, x.fract() as f32);
        [0, 1].map(|c| {
            let [p, q, r, s] = [-1, 0, 1, 2].map(|k| at(i + k, c));
            q + 0.5
                * t
                * (r - p + t * (2.0 * p - 5.0 * q + 4.0 * r - s + t * (3.0 * (q - r) + s - p)))
        })
    };
    (0..(f.len() as f64 * RATE / rate) as usize)
        .map(one)
        .collect()
}

struct Play {
    id: u64,
    data: Vec<Frame>,
    start: Instant,
}

/// Each mixer reads it at its own pace, see `Voices`.
#[derive(Default)]
pub struct Board {
    next: u64,
    plays: Vec<Arc<Play>>,
}

pub static BOARD: Mutex<Board> = Mutex::new(Board {
    next: 0,
    plays: vec![],
});

impl Board {
    fn play(&mut self, data: Vec<Frame>) {
        // Finished everywhere, even on a slow device.
        self.plays.retain(|p| {
            let length = Duration::from_secs_f64(p.data.len() as f64 / RATE);
            p.start.elapsed() < length + Duration::from_secs(2)
        });
        if self.plays.len() == MAX_PLAYS {
            self.plays.remove(0);
        }
        self.next += 1;
        self.plays.push(Arc::new(Play {
            id: self.next,
            data,
            start: Instant::now(),
        }));
    }

    pub fn stop(&mut self) {
        self.plays.clear();
    }
}

pub fn play(dir: &Path, sound: &Sound) -> Result<(), String> {
    let data = std::fs::read(file_path(dir, &sound.file))
        .map_err(|e| format!("« {} » est introuvable : {e}", sound.name))?;
    let frames = decode(data)?;
    BOARD.lock().unwrap().play(frames);
    Ok(())
}

/// Where one mixer is in each sound being played.
#[derive(Default)]
pub struct Voices(HashMap<u64, usize>);

impl Voices {
    pub fn add_to(&mut self, board: &Mutex<Board>, out: &mut [Frame], gain: f32) {
        // Copied, so that the lock is never held while mixing.
        let plays = board.lock().unwrap().plays.clone();
        self.0.retain(|id, _| plays.iter().any(|p| p.id == *id));
        for p in &plays {
            let at = self.0.entry(p.id).or_insert_with(|| {
                // An output plugged in the middle of a sound joins it there.
                let late = p.start.elapsed().as_secs_f64();
                if late < 0.2 {
                    0
                } else {
                    (late * RATE) as usize
                }
            });
            for (o, f) in out.iter_mut().zip(p.data.iter().skip(*at)) {
                (0..2).for_each(|c| o[c] += f[c] * gain);
            }
            *at += out.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_read_from_the_page_and_strange_ones_are_left_out() {
        let button = |path: &str, name: &str| {
            format!(
                r#"<button onclick="play('{path}', 'loader-1', 'x')"></button>
                <a href="/fr/instant/x/" class="instant-link link-secondary">{name}</a>"#
            )
        };
        let page = [
            button(
                "/media/sounds/a-b.mp3",
                "C&#x27;est &quot;vrai&quot; &amp; bon",
            ),
            button("/media/sounds/../../secret", "Non"),
            button("https://ailleurs.example/x.mp3", "Non"),
            button("/media/sounds/ok.mp3", "Deux"),
        ];
        let found = parse(&page.concat());
        let names: Vec<_> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["C'est vrai & bon", "Deux"]);
        assert_eq!(found[0].path, "/media/sounds/a-b.mp3");
        assert!(parse("<html>play('").is_empty());
    }

    #[test]
    fn names_stay_unique_and_are_found_whatever_the_case() {
        let mut all = vec![];
        add(&mut all, "Bruh", file_of("1"));
        add(&mut all, "bruh", file_of("2"));
        add(&mut all, "Bruh", file_of("1"));
        assert_eq!(all.len(), 2);
        assert_eq!(find(&all, " BRUH 2 ").unwrap().file, file_of("2"));
        assert!(all.iter().all(Sound::valid) && find(&all, "autre").is_none());
        let outside = r"..\..\x".to_string();
        assert!(
            !Sound {
                name: "x".into(),
                file: outside
            }
            .valid()
        );
    }

    #[test]
    fn sounds_overlap_and_stop_together() {
        let board = Mutex::new(Board::default());
        let (mut a, mut b) = (Voices::default(), Voices::default());
        let heard = |v: &mut Voices| {
            let mut out = [[0.0; 2]; 4];
            v.add_to(&board, &mut out, 0.5);
            out.map(|f| f[0])
        };
        board.lock().unwrap().play(vec![[1.0; 2]; 6]);
        assert_eq!(heard(&mut a), [0.5; 4]);
        board.lock().unwrap().play(vec![[1.0; 2]; 6]);
        assert_eq!(heard(&mut a), [1.0, 1.0, 0.5, 0.5]);
        // Another output is not affected by how far the first one is.
        assert_eq!(heard(&mut b), [1.0; 4]);
        board.lock().unwrap().stop();
        assert_eq!(heard(&mut b), [0.0; 4]);
    }

    #[test]
    fn resampling_keeps_the_length_and_the_shape() {
        let sine = |rate: f64| -> Vec<Frame> {
            let s = |i| (i as f64 * 440.0 * std::f64::consts::TAU / rate).sin() as f32;
            (0..rate as usize).map(|i| [s(i); 2]).collect()
        };
        let (got, want) = (resample(&sine(44_100.0), 44_100.0), sine(RATE));
        assert!(got.len().abs_diff(want.len()) <= 1);
        let far = |(g, w): (&Frame, &Frame)| (g[0] - w[0]).abs() > 0.001;
        assert!(!got.iter().zip(&want).take(47_000).any(far));
        assert!(decode(b"not a sound".to_vec()).is_err());
    }

    /// Network: cargo test myinstants -- --ignored
    #[test]
    #[ignore]
    fn myinstants() {
        assert!(search("").unwrap().len() > 10);
        assert!(search("zzqxjkvwpzzqxjk").unwrap().is_empty());
        let found = search("applause").unwrap();
        try_out(&found[0].path).unwrap();
        assert_eq!(BOARD.lock().unwrap().plays.len(), 1);
        assert!(try_out("/media/sounds/../x").is_err());
        let dir = std::env::temp_dir().join(format!("cascadio-sounds-{}", std::process::id()));
        let file = download(&found[0].path, &dir).unwrap();
        let frames = decode(std::fs::read(file_path(&dir, &file)).unwrap()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let peak = frames.iter().fold(0f32, |m, f| m.max(f[0].abs()));
        println!("{} : {} frames, peak {peak}", found[0].name, frames.len());
        assert!(frames.len() > 4_800 && peak > 0.01);
    }
}
