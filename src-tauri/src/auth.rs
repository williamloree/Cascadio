//! Who may use the tablet page: a 5-digit code, then a session kept by the browser.
//! Wrong codes are limited per address and overall.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::updater::sha256_hex;

pub const SESSION_SECONDS: u64 = 30 * 86_400;
const TRIES: u32 = 5;
const FIRST_BLOCK: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);
const MAX_WRONG_PER_HOUR: usize = 50;
const MAX_SESSIONS: usize = 100;

#[derive(Serialize, Deserialize)]
struct Session {
    /// Never the token itself.
    hash: String,
    created: u64,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    code: String,
    sessions: Vec<Session>,
    locked: bool,
}

#[derive(Default, Clone, Copy)]
struct Visitor {
    wrong: u32,
    blocks: u32,
    until: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    Wrong,
    /// Seconds left.
    Blocked(u64),
    /// Until a new code is asked for on the PC.
    Locked,
}

pub struct Auth {
    path: PathBuf,
    kept: Stored,
    visitors: HashMap<IpAddr, Visitor>,
    wrong: VecDeque<Instant>,
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("Windows gives random numbers");
    b
}

fn new_code() -> String {
    format!("{:05}", u64::from_le_bytes(random()) % 100_000)
}

fn now() -> u64 {
    let t = SystemTime::now().duration_since(UNIX_EPOCH);
    t.map_or(0, |d| d.as_secs())
}

/// Takes the same time wherever the difference is.
fn same(a: &str, b: &str) -> bool {
    let pairs = a.bytes().zip(b.bytes());
    a.len() == b.len() && pairs.fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

impl Auth {
    pub fn load(path: PathBuf) -> Self {
        let read = |p: &Path| serde_json::from_slice::<Stored>(&std::fs::read(p).ok()?).ok();
        let good = |s: &Stored| s.code.len() == 5 && s.code.bytes().all(|c| c.is_ascii_digit());
        let found = read(&path).filter(good);
        let mut a = Self {
            path,
            kept: Stored {
                code: new_code(),
                sessions: vec![],
                locked: false,
            },
            visitors: HashMap::new(),
            wrong: VecDeque::new(),
        };
        match found {
            Some(s) => a.kept = s,
            None => a.save(),
        }
        a
    }

    fn save(&self) {
        let tmp = self.path.with_extension("tmp");
        let text = serde_json::to_vec(&self.kept).unwrap_or_default();
        let done = std::fs::create_dir_all(self.path.parent().unwrap_or(Path::new(".")))
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, &self.path));
        if let Err(e) = done {
            eprintln!("tablet access not saved: {e}");
        }
    }

    pub fn code(&self) -> &str {
        &self.kept.code
    }

    pub fn locked(&self) -> bool {
        self.kept.locked
    }

    /// The token to keep in the cookie, or why it is refused.
    pub fn login(&mut self, ip: IpAddr, code: &str, at: Instant) -> Result<String, Refused> {
        let mut v = self.visitors.get(&ip).copied().unwrap_or_default();
        if let Some(until) = v.until.filter(|u| *u > at) {
            let left = until.duration_since(at).as_millis().div_ceil(1000);
            return Err(Refused::Blocked(left as u64));
        }
        if self.kept.locked {
            return Err(Refused::Locked);
        }
        if same(code, &self.kept.code) {
            self.visitors.remove(&ip);
            let token: String = random::<32>().iter().map(|b| format!("{b:02x}")).collect();
            if self.kept.sessions.len() == MAX_SESSIONS {
                self.kept.sessions.remove(0);
            }
            self.kept.sessions.push(Session {
                hash: sha256_hex(token.as_bytes()),
                created: now(),
            });
            self.save();
            return Ok(token);
        }
        v.wrong += 1;
        if v.wrong == TRIES {
            // 1 minute, then 2, 4… up to an hour.
            v.until = Some(at + (FIRST_BLOCK * (1 << v.blocks.min(6))).min(HOUR));
            v.blocks += 1;
            v.wrong = 0;
        }
        self.visitors.insert(ip, v);
        self.wrong
            .retain(|t| at.saturating_duration_since(*t) < HOUR);
        self.wrong.push_back(at);
        if self.wrong.len() >= MAX_WRONG_PER_HOUR {
            // Every guess so far was for a code that no longer exists.
            self.kept.code = new_code();
            self.kept.locked = true;
            self.wrong.clear();
            self.visitors.clear();
            self.save();
        }
        Err(Refused::Wrong)
    }

    pub fn known(&self, token: &str) -> bool {
        let (hash, now) = (sha256_hex(token.as_bytes()), now());
        let young = |s: &Session| now.saturating_sub(s.created) < SESSION_SECONDS;
        let mut all = self.kept.sessions.iter();
        all.any(|s| young(s) && same(&s.hash, &hash))
    }

    /// Every tablet has to type the new one.
    pub fn renew(&mut self) {
        self.kept = Stored {
            code: new_code(),
            sessions: vec![],
            locked: false,
        };
        self.wrong.clear();
        self.visitors.clear();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> Auth {
        let dir = std::env::temp_dir().join(format!("cascadio-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Auth::load(dir.join("tablette.json"))
    }

    fn ip(n: u8) -> IpAddr {
        [192, 168, 1, n].into()
    }

    #[test]
    fn five_wrong_codes_block_longer_and_longer() {
        let (mut a, t) = (fresh("block"), Instant::now());
        let good = a.code().to_string();
        let after = |s| t + Duration::from_secs(s);
        for _ in 0..5 {
            assert_eq!(a.login(ip(2), "x", t), Err(Refused::Wrong));
        }
        assert_eq!(a.login(ip(2), &good, t), Err(Refused::Blocked(60)));
        assert!(a.login(ip(3), &good, t).is_ok(), "only that address");
        for _ in 0..5 {
            assert_eq!(a.login(ip(2), "x", after(61)), Err(Refused::Wrong));
        }
        let again = a.login(ip(2), &good, after(61));
        assert_eq!(again, Err(Refused::Blocked(120)));
        assert!(a.login(ip(2), &good, after(200)).is_ok());
        let _ = std::fs::remove_dir_all(a.path.parent().unwrap());
    }

    #[test]
    fn too_many_wrong_codes_lock_until_a_new_one_and_sessions_survive() {
        let (mut a, t) = (fresh("lock"), Instant::now());
        let old = a.code().to_string();
        let token = a.login(ip(1), &old, t).unwrap();
        for n in 0..50 {
            let _ = a.login(ip(10 + n), "x", t);
        }
        assert!(a.locked());
        // After a restart too, and the token is not in the file.
        let text = std::fs::read_to_string(&a.path).unwrap();
        assert!(!text.contains(&token));
        let mut a = Auth::load(a.path.clone());
        let code = a.code().to_string();
        assert_eq!(a.login(ip(99), &code, t), Err(Refused::Locked));
        assert!(a.known(&token) && !a.known("") && !a.known(&"0".repeat(64)));
        a.renew();
        assert!(!a.known(&token));
        let code = a.code().to_string();
        assert!(a.login(ip(99), &code, t).is_ok());
        let _ = std::fs::remove_dir_all(a.path.parent().unwrap());
    }
}
