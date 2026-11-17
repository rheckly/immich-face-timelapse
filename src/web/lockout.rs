//! Login lockout shared by all services of the family (design decision 33,
//! format v1, see `docs/family-lockout.md` in Immich Mosaik).
//!
//! Rule: after `LOCK_FAILS` failed sign-ins of one client IP the login is
//! locked until `LOCK_SECONDS` after the newest failure. A success forgets
//! the IP. All services with the same `FAMILY_SECRET` and the same state
//! folder (`FAMILY_STATE_DIR`, default `/family-state`) count together in
//! `login-fails.json`; the IP is only stored as an HMAC. Without family login,
//! without the folder or when the file fails, the service counts in memory by
//! the same rule.

use hmac::{Hmac, Mac};
use serde::Serialize;
use sha2::Sha256;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// After so many failures ...
pub const LOCK_FAILS: usize = 5;
/// ... the login is locked for so long, counted from the newest failure.
pub const LOCK_SECONDS: i64 = 5 * 60;
const LOCK_FILE: &str = "login-fails.json";
const LOCK_LOCKFILE: &str = "login-fails.lock";
const LOCK_KEY_PREFIX: &str = "login-fails.v1:";
const LOCK_VERSION: i64 = 1;
const DEFAULT_STATE_DIR: &str = "/family-state";
/// Same minimum as the family cookie (`web::family`).
const MIN_SECRET: usize = 16;

/// The valid failures of one IP: sorted, nothing older than `LOCK_SECONDS`
/// before the newest, at most `LOCK_FAILS`. Empty when the newest is older
/// than `LOCK_SECONDS`. So a lock lasts the full `LOCK_SECONDS` from the
/// fifth failure, even when the first one lies further back.
pub fn tidy(times: &[i64], now: i64) -> Vec<i64> {
    let mut times = times.to_vec();
    times.sort_unstable();
    let Some(&newest) = times.last() else {
        return times;
    };
    if newest <= now - LOCK_SECONDS {
        return Vec::new();
    }
    times.retain(|&t| t > newest - LOCK_SECONDS);
    let skip = times.len().saturating_sub(LOCK_FAILS);
    times.split_off(skip)
}

/// Seconds until the next allowed attempt, 0 = free.
pub fn retry(times: &[i64], now: i64) -> u64 {
    let times = tidy(times, now);
    if times.len() < LOCK_FAILS {
        return 0;
    }
    (times[times.len() - 1] + LOCK_SECONDS - now).max(1) as u64
}

/// IPv4 written as `a.b.c.d`, IPv6 written out (8 groups of 4 lowercase hex
/// digits, no `::`); IPv4 in IPv6 (`::ffff:a.b.c.d`) counts as IPv4.
pub fn canonical(ip: IpAddr) -> String {
    match normal(ip) {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => v6
            .segments()
            .iter()
            .map(|s| format!("{s:04x}"))
            .collect::<Vec<_>>()
            .join(":"),
    }
}

/// [`canonical`] of a text, a zone (`%eth0`) dropped; no valid address: the
/// trimmed text.
pub fn canonical_ip(text: &str) -> String {
    match parse_ip(text) {
        Some(ip) => canonical(ip),
        None => text.trim().to_string(),
    }
}

/// An address from a text (trimmed, zone dropped).
pub fn parse_ip(text: &str) -> Option<IpAddr> {
    let text = text.trim();
    text.split('%').next().unwrap_or("").parse().ok()
}

/// IPv4 in IPv6 as plain IPv4, so both count as one address.
pub fn normal(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

/// Failed attempts in memory, by the same rule as the file.
#[derive(Default)]
pub struct MemoryFails {
    fails: Mutex<HashMap<IpAddr, Vec<i64>>>,
}

impl MemoryFails {
    pub fn retry_after(&self, ip: IpAddr, now: i64) -> u64 {
        let fails = self.fails.lock().unwrap_or_else(|e| e.into_inner());
        fails.get(&normal(ip)).map_or(0, |t| retry(t, now))
    }

    pub fn failed(&self, ip: IpAddr, now: i64) {
        let mut fails = self.fails.lock().unwrap_or_else(|e| e.into_inner());
        let ip = normal(ip);
        let mut list = fails.remove(&ip).unwrap_or_default();
        list.push(now);
        // Keep the map small: drop IPs without recent failures
        fails.retain(|_, t| !tidy(t, now).is_empty());
        let list = tidy(&list, now);
        if !list.is_empty() {
            fails.insert(ip, list);
        }
    }

    pub fn succeeded(&self, ip: IpAddr) {
        let mut fails = self.fails.lock().unwrap_or_else(|e| e.into_inner());
        fails.remove(&normal(ip));
    }
}

#[derive(Serialize)]
struct FileBody<'a> {
    fails: &'a BTreeMap<String, Vec<i64>>,
    version: i64,
}

/// The lockout of the family: shared through the file when the family login
/// is on and the folder is writable, always also in memory for failures the
/// file could not take (like `FamilyLockout` in Mosaik `app/family.py`).
pub struct FamilyLockout {
    secret: Vec<u8>,
    dir: PathBuf,
    shared: bool,
    mem: MemoryFails,
    warned: AtomicBool,
    broken_warned: AtomicBool,
}

impl FamilyLockout {
    pub fn new(secret: &str, state_dir: &str, sso: bool) -> Self {
        let secret = secret.trim();
        let dir = PathBuf::from(state_dir);
        let reason = if !sso {
            Some("FAMILY_SSO is off".to_string())
        } else if secret.chars().count() < MIN_SECRET {
            Some("FAMILY_SECRET is missing or too short".to_string())
        } else if state_dir.is_empty() || !dir.is_dir() {
            Some(format!("folder {} is missing", display(state_dir)))
        } else if !writable(&dir) {
            Some(format!("folder {state_dir} is not writable"))
        } else {
            None
        };
        match &reason {
            Some(r) => tracing::warn!("Login lockout: {r}, counting failures in this service only"),
            None => tracing::info!("Login lockout shared with the family in {state_dir}"),
        }
        Self {
            secret: secret.as_bytes().to_vec(),
            dir,
            shared: reason.is_none(),
            mem: MemoryFails::default(),
            warned: AtomicBool::new(false),
            broken_warned: AtomicBool::new(false),
        }
    }

    /// Only in memory, without a hint (login off, tests).
    pub fn local() -> Self {
        Self {
            secret: Vec::new(),
            dir: PathBuf::new(),
            shared: false,
            mem: MemoryFails::default(),
            warned: AtomicBool::new(false),
            broken_warned: AtomicBool::new(false),
        }
    }

    /// `FAMILY_SECRET`, `FAMILY_STATE_DIR` (default `/family-state`) and
    /// `FAMILY_SSO` (off with off/0/false/no/aus).
    pub fn from_env() -> Self {
        let sso = std::env::var("FAMILY_SSO")
            .ok()
            .map(|v| v.trim().to_lowercase())
            .filter(|v| !v.is_empty())
            .is_none_or(|v| !matches!(v.as_str(), "off" | "0" | "false" | "no" | "aus"));
        let dir =
            std::env::var("FAMILY_STATE_DIR").unwrap_or_else(|_| DEFAULT_STATE_DIR.to_string());
        Self::new(
            &std::env::var("FAMILY_SECRET").unwrap_or_default(),
            &dir,
            sso,
        )
    }

    /// Whether the failures are counted in the shared file.
    pub fn shared(&self) -> bool {
        self.shared
    }

    /// Key in the file: HMAC-SHA256 (key `FAMILY_SECRET`) over
    /// `login-fails.v1:<canonical IP>`, lowercase hex.
    pub fn key(&self, ip: IpAddr) -> String {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.secret).expect("HMAC takes any key length");
        mac.update(LOCK_KEY_PREFIX.as_bytes());
        mac.update(canonical(ip).as_bytes());
        mac.finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// 0 when `ip` may try, else the seconds until the next attempt (at
    /// least 1): the larger of file and memory; a failing file counts as 0.
    pub fn retry_after(&self, ip: IpAddr, now: i64) -> u64 {
        let mut shared = 0;
        if self.shared {
            match self.read() {
                Ok(fails) => shared = fails.get(&self.key(ip)).map_or(0, |t| retry(t, now)),
                Err(e) => self.fallback(&e),
            }
        }
        shared.max(self.mem.retry_after(ip, now))
    }

    /// Counts a failure in the file; only when it fails, in memory.
    pub fn failed(&self, ip: IpAddr, now: i64) {
        if self.shared {
            let key = self.key(ip);
            match self.update(|fails| fails.entry(key).or_default().push(now), now) {
                Ok(()) => return,
                Err(e) => self.fallback(&e),
            }
        }
        self.mem.failed(ip, now);
    }

    /// Forgets `ip` in the file and in memory.
    pub fn succeeded(&self, ip: IpAddr, now: i64) {
        if self.shared {
            let key = self.key(ip);
            if let Err(e) = self.update(
                |fails| {
                    fails.remove(&key);
                },
                now,
            ) {
                self.fallback(&e);
            }
        }
        self.mem.succeeded(ip);
    }

    fn path(&self) -> PathBuf {
        self.dir.join(LOCK_FILE)
    }

    fn fallback(&self, error: &io::Error) {
        if !self.warned.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "Login lockout: {} does not work ({error}), counting in this service",
                self.path().display()
            );
        }
    }

    /// The valid entries of the file. Missing, empty or broken: none.
    fn read(&self) -> io::Result<BTreeMap<String, Vec<i64>>> {
        let raw = match std::fs::read(self.path()) {
            Ok(raw) => raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(e) => return Err(e),
        };
        if raw.trim_ascii().is_empty() {
            return Ok(BTreeMap::new());
        }
        match parse_file(&raw) {
            Some(fails) => Ok(fails),
            None => {
                if !self.broken_warned.swap(true, Ordering::Relaxed) {
                    tracing::warn!(
                        "Login lockout: {} is unreadable, counts as empty and is replaced on the next write",
                        self.path().display()
                    );
                }
                Ok(BTreeMap::new())
            }
        }
    }

    /// Under the lock file: read, change, drop expired entries, replace
    /// atomically.
    #[cfg(unix)]
    fn update(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, Vec<i64>>),
        now: i64,
    ) -> io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o666)
            .open(self.dir.join(LOCK_LOCKFILE))?;
        // 0666 so services with another UID can write too (umask aside)
        let _ = lock.set_permissions(std::fs::Permissions::from_mode(0o666));
        lock_file(&lock)?;
        let result = (|| {
            let mut fails = self.read()?;
            change(&mut fails);
            let fails: BTreeMap<String, Vec<i64>> = fails
                .into_iter()
                .map(|(k, t)| (k, tidy(&t, now)))
                .filter(|(_, t)| !t.is_empty())
                .collect();
            let body = serde_json::to_vec(&FileBody {
                fails: &fails,
                version: LOCK_VERSION,
            })
            .map_err(io::Error::other)?;
            let tmp = self.dir.join(format!(
                "{LOCK_FILE}.{}.{:08x}.tmp",
                std::process::id(),
                rand::random::<u32>()
            ));
            let written = (|| {
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o666)
                    .open(&tmp)?;
                f.write_all(&body)?;
                f.sync_all()?;
                let _ = f.set_permissions(std::fs::Permissions::from_mode(0o666));
                drop(f);
                std::fs::rename(&tmp, self.path())
            })();
            if written.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            written
        })();
        // SAFETY: flock on a descriptor this function owns
        unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&lock), libc::LOCK_UN) };
        result
    }

    /// Without flock (only for builds outside Linux): always in memory.
    #[cfg(not(unix))]
    fn update(
        &self,
        _change: impl FnOnce(&mut BTreeMap<String, Vec<i64>>),
        _now: i64,
    ) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no file lock on this system",
        ))
    }
}

/// The `fails` of a file in format v1; `None` for any other content.
fn parse_file(raw: &[u8]) -> Option<BTreeMap<String, Vec<i64>>> {
    let data: serde_json::Value = serde_json::from_slice(raw).ok()?;
    let data = data.as_object()?;
    if data.get("version").and_then(|v| v.as_i64()) != Some(LOCK_VERSION) {
        return None;
    }
    let fails = data.get("fails")?.as_object()?;
    Some(
        fails
            .iter()
            .filter(|(k, _)| is_key(k))
            .filter_map(|(k, v)| {
                // Only whole seconds; anything else is skipped
                let times = v.as_array()?.iter().filter_map(|t| t.as_i64()).collect();
                Some((k.clone(), times))
            })
            .collect(),
    )
}

/// 64 lowercase hex digits.
fn is_key(k: &str) -> bool {
    k.len() == 64 && k.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn display(dir: &str) -> &str {
    if dir.is_empty() {
        "(empty)"
    } else {
        dir
    }
}

#[cfg(unix)]
fn writable(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: access only reads the NUL-terminated path
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

#[cfg(not(unix))]
fn writable(_dir: &Path) -> bool {
    false
}

/// flock exclusive, waiting at most 2 s in short steps; else an error (the
/// service then counts in memory).
#[cfg(unix)]
fn lock_file(file: &std::fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        // SAFETY: flock on an open descriptor
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::WouldBlock {
            return Err(e);
        }
        if std::time::Instant::now() >= end {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "lock file busy for 2 s",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "beispiel-geheimnis-0123456789";

    fn ip(s: &str) -> IpAddr {
        parse_ip(s).unwrap()
    }

    #[test]
    fn checking_values_of_the_format() {
        // docs/family-lockout.md in Immich Mosaik
        let l = FamilyLockout::new(SECRET, "", true);
        let v4 = "3442b8661e6f57ea41f25940f3780940370399a193d8cad5eab70d866c242ca4";
        assert_eq!(l.key(ip("203.0.113.7")), v4);
        assert_eq!(l.key(ip("::ffff:203.0.113.7")), v4);
        assert_eq!(
            l.key(ip("2001:db8::1")),
            "9fdc122ff4bd801d84b4d5c94144d97c7d2b75bf31a1ce8fee0a9076f2b5f4d2"
        );
        assert_eq!(
            l.key(ip("fe80::1%eth0")),
            "7e54fff6f8d1805e261f09678c9481d4c9d1855cc3a2290406fa6732cda1f0db"
        );
        // The secret is trimmed like FAMILY_SECRET everywhere
        let padded = FamilyLockout::new(&format!("  {SECRET}\n"), "", true);
        assert_eq!(padded.key(ip("203.0.113.7")), v4);
    }

    #[test]
    fn canonical_addresses() {
        assert_eq!(canonical_ip(" 203.0.113.7 "), "203.0.113.7");
        assert_eq!(canonical_ip("::ffff:203.0.113.7"), "203.0.113.7");
        assert_eq!(
            canonical_ip("fe80::1%eth0"),
            "fe80:0000:0000:0000:0000:0000:0000:0001"
        );
        assert_eq!(
            canonical_ip("2001:DB8::1"),
            "2001:0db8:0000:0000:0000:0000:0000:0001"
        );
        assert_eq!(canonical_ip(" not-an-ip "), "not-an-ip");
    }

    #[test]
    fn example_of_the_format() {
        // Failures at 0, 60, 120, 180, 290: locked until 590
        let times = [0, 60, 120, 180, 290];
        assert_eq!(retry(&times[..4], 200), 0);
        assert_eq!(retry(&times, 290), 300);
        assert_eq!(retry(&times, 400), 190);
        assert_eq!(retry(&times, 589), 1);
        assert_eq!(retry(&times, 590), 0);
        // A failure at 600 starts a new count
        let mut more = times.to_vec();
        more.push(600);
        assert_eq!(tidy(&more, 600), vec![600]);
        assert_eq!(retry(&more, 600), 0);
    }

    #[test]
    fn tidy_keeps_the_newest_five() {
        assert_eq!(tidy(&[], 10), Vec::<i64>::new());
        assert_eq!(tidy(&[5, 1, 3], 10), vec![1, 3, 5]);
        assert_eq!(tidy(&[1, 2, 3, 4, 5, 6, 7], 10), vec![3, 4, 5, 6, 7]);
        // Older than 300 s before the newest
        assert_eq!(tidy(&[0, 299, 300, 400], 400), vec![299, 300, 400]);
        // The newest itself expired
        assert_eq!(tidy(&[0, 100], 400), Vec::<i64>::new());
    }

    #[test]
    fn memory_counts_by_the_same_rule() {
        let m = MemoryFails::default();
        let a = ip("203.0.113.7");
        for t in [0, 60, 120, 180] {
            m.failed(a, t);
        }
        assert_eq!(m.retry_after(a, 180), 0);
        m.failed(ip("::ffff:203.0.113.7"), 290);
        assert_eq!(m.retry_after(a, 400), 190);
        assert_eq!(m.retry_after(ip("203.0.113.8"), 400), 0);
        m.succeeded(a);
        assert_eq!(m.retry_after(a, 400), 0);
    }

    #[test]
    fn reads_only_valid_entries() {
        let k = "a".repeat(64);
        let raw = format!(
            r#"{{"version":1,"fails":{{"{k}":[3,1.5,"x",true,2],"BAD":[1],"{}":"no"}}}}"#,
            "b".repeat(64)
        );
        let fails = parse_file(raw.as_bytes()).unwrap();
        assert_eq!(fails.len(), 1);
        assert_eq!(fails[&k], vec![3, 2]);
        assert!(parse_file(br#"{"version":2,"fails":{}}"#).is_none());
        assert!(parse_file(br#"[1,2]"#).is_none());
        assert!(parse_file(br#"{"version":1,"fails":[]}"#).is_none());
        assert!(parse_file(b"broken").is_none());
    }

    #[test]
    fn falls_back_without_family_or_folder() {
        assert!(!FamilyLockout::new(SECRET, "", true).shared());
        assert!(!FamilyLockout::new("too-short", "/", true).shared());
        assert!(!FamilyLockout::new(SECRET, "/no/such/family-state", true).shared());
        let off = FamilyLockout::new(SECRET, "/", false);
        assert!(!off.shared());
        // In memory, same rule
        let a = ip("203.0.113.7");
        for t in [0, 60, 120, 180, 290] {
            off.failed(a, t);
        }
        assert_eq!(off.retry_after(a, 400), 190);
        off.succeeded(a, 400);
        assert_eq!(off.retry_after(a, 400), 0);
    }

    #[cfg(unix)]
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ft-lockout-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    #[test]
    fn shares_the_file_between_services() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("share");
        let path = dir.to_str().unwrap();
        let mosaik = FamilyLockout::new(SECRET, path, true);
        let timelapse = FamilyLockout::new(SECRET, path, true);
        assert!(mosaik.shared() && timelapse.shared());
        let a = ip("203.0.113.7");
        for t in [0, 60, 120] {
            mosaik.failed(a, t);
        }
        for t in [180, 290] {
            timelapse.failed(ip("::ffff:203.0.113.7"), t);
        }
        // Both see the lock, nothing in memory
        assert_eq!(mosaik.retry_after(a, 400), 190);
        assert_eq!(timelapse.retry_after(a, 400), 190);
        assert_eq!(timelapse.mem.retry_after(a, 400), 0);
        // The file in format v1, sorted keys, compact
        let body = std::fs::read_to_string(dir.join(LOCK_FILE)).unwrap();
        let key = "3442b8661e6f57ea41f25940f3780940370399a193d8cad5eab70d866c242ca4";
        assert_eq!(
            body,
            format!(r#"{{"fails":{{"{key}":[0,60,120,180,290]}},"version":1}}"#)
        );
        for name in [LOCK_FILE, LOCK_LOCKFILE] {
            let mode = std::fs::metadata(dir.join(name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o666, "{name}");
        }
        // No temp file left
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // A success anywhere frees it everywhere; expired entries go too
        timelapse.failed(ip("198.51.100.1"), 0);
        mosaik.succeeded(a, 400);
        assert_eq!(timelapse.retry_after(a, 400), 0);
        let body = std::fs::read_to_string(dir.join(LOCK_FILE)).unwrap();
        assert_eq!(body, r#"{"fails":{},"version":1}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn broken_file_counts_as_empty_and_is_replaced() {
        let dir = temp_dir("broken");
        std::fs::write(dir.join(LOCK_FILE), b"{not json").unwrap();
        let l = FamilyLockout::new(SECRET, dir.to_str().unwrap(), true);
        let a = ip("2001:db8::1");
        assert_eq!(l.retry_after(a, 0), 0);
        l.failed(a, 10);
        let fails = parse_file(&std::fs::read(dir.join(LOCK_FILE)).unwrap()).unwrap();
        assert_eq!(fails[&l.key(a)], vec![10]);
        // An empty file is empty, without a hint
        std::fs::write(dir.join(LOCK_FILE), b"").unwrap();
        assert_eq!(l.read().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn file_errors_count_in_memory() {
        let dir = temp_dir("gone");
        let l = FamilyLockout::new(SECRET, dir.to_str().unwrap(), true);
        assert!(l.shared());
        // The folder goes away while running: memory takes over
        std::fs::remove_dir_all(&dir).unwrap();
        let a = ip("203.0.113.7");
        for t in [0, 60, 120, 180, 290] {
            l.failed(a, t);
        }
        assert_eq!(l.retry_after(a, 400), 190);
    }
}
