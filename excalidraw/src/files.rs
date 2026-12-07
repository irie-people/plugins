//! Drawings on disk: which paths open here, each file's version, writes that
//! never leave half a file and keep a backup, and the recent drawings.

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A drawing's extension.
pub const EXT: &str = "excalidraw";
/// The largest drawing read or written: pictures pasted in make them big.
pub const MAX_BYTES: u64 = 64 << 20;
/// The version of a file that isn't there.
pub const NONE: &str = "none";
/// Backups kept for each drawing, at most one an hour.
const BACKUPS_KEPT: usize = 20;
const BACKUP_EVERY: Duration = Duration::from_secs(3600);
/// Recent drawings remembered.
const RECENT_KEPT: usize = 40;

/// Where drawings may be: the home folder, and folders `--allow` adds.
#[derive(Clone, Debug)]
pub struct Roots {
    pub home: PathBuf,
    allowed: Vec<PathBuf>,
}

impl Roots {
    pub fn new(extra: &[PathBuf]) -> Result<Roots, String> {
        let home = home_dir()?
            .canonicalize()
            .map_err(|e| format!("Can't read the home folder: {e}."))?;
        let mut allowed = vec![home.clone()];
        // The temporary folders, where agents keep scratch work, and the
        // disks plugged in.
        let tmp = std::env::var_os("TMPDIR").map(PathBuf::from);
        for d in [
            Some(PathBuf::from("/private/tmp")),
            tmp,
            Some(PathBuf::from("/Volumes")),
        ]
        .into_iter()
        .flatten()
        {
            if let Ok(c) = d.canonicalize()
                && !allowed.contains(&c)
            {
                allowed.push(c);
            }
        }
        for d in extra {
            let d = expand(&d.to_string_lossy(), &home);
            allowed.push(
                d.canonicalize()
                    .map_err(|e| format!("Can't allow {}: {e}.", d.display()))?,
            );
        }
        Ok(Roots { home, allowed })
    }

    /// The drawing `raw` names, as a full path with its links resolved: a
    /// file ending in .excalidraw in one of the roots. With `may_be_new`
    /// it may not exist yet, but its folder must.
    pub fn drawing(&self, raw: &str, may_be_new: bool) -> Result<PathBuf, String> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err("No drawing named: give its full path, such as ~/Documents/Excalidraw/plan.excalidraw.".into());
        }
        let p = expand(raw, &self.home);
        if !p.is_absolute() {
            return Err(format!(
                "{raw} isn't a full path: give one such as ~/Documents/Excalidraw/plan.excalidraw."
            ));
        }
        if p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return Err(format!(
                "{raw} has . or .. in it: give the drawing's plain path."
            ));
        }
        if !has_ext(&p) {
            return Err(format!(
                "{} isn't a drawing: only .{EXT} files open here.",
                self.tilde(&p)
            ));
        }
        let (Some(parent), Some(name)) = (p.parent(), p.file_name()) else {
            return Err(format!("{raw} names no file."));
        };
        let dir = parent
            .canonicalize()
            .map_err(|_| format!("There is no folder {} for it.", self.tilde(parent)))?;
        let joined = dir.join(name);
        let real = match fs::symlink_metadata(&joined) {
            Ok(m) if m.file_type().is_symlink() => joined
                .canonicalize()
                .map_err(|_| format!("{} links to nothing.", self.tilde(&joined)))?,
            Ok(m) if m.is_file() => joined,
            Ok(_) => return Err(format!("{} isn't a file.", self.tilde(&joined))),
            Err(_) if may_be_new => joined,
            Err(_) => return Err(format!("There is no drawing at {}.", self.tilde(&joined))),
        };
        if real.exists() && !real.is_file() {
            return Err(format!("{} isn't a file.", self.tilde(&real)));
        }
        if !has_ext(&real) {
            return Err(format!(
                "{} links to something that isn't a drawing.",
                self.tilde(&p)
            ));
        }
        if !self.allowed.iter().any(|r| real.starts_with(r)) {
            return Err(format!(
                "{} is outside your home folder: only drawings in it open here (serve --allow DIR adds a folder).",
                real.display()
            ));
        }
        Ok(real)
    }

    /// A path as people read it, with ~ for the home folder.
    pub fn tilde(&self, p: &Path) -> String {
        match p.strip_prefix(&self.home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => p.display().to_string(),
        }
    }
}

pub fn home_dir() -> Result<PathBuf, String> {
    match std::env::var_os("HOME") {
        Some(h) if !h.is_empty() => Ok(PathBuf::from(h)),
        _ => Err("HOME isn't set, so there is no home folder to keep drawings in.".into()),
    }
}

/// A path with a leading ~ made the home folder's.
pub fn expand(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    }
}

pub fn has_ext(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT))
}

/// A drawing's name: its file's name without .excalidraw.
pub fn title(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// FNV-1a, 64 bits: a file's version is the hash of its bytes, so a write
/// can say which version it replaces, and nothing is lost to a race.
pub fn version_of(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// What the file holds now, and its version.
pub fn read(p: &Path) -> Result<(Vec<u8>, String), String> {
    let meta = fs::metadata(p).map_err(|_| format!("There is no drawing at {}.", p.display()))?;
    if meta.len() > MAX_BYTES {
        return Err(format!(
            "{} is over {} MiB, too big to open here.",
            p.display(),
            MAX_BYTES >> 20
        ));
    }
    let bytes = fs::read(p).map_err(|e| format!("Can't read {}: {e}.", p.display()))?;
    let v = version_of(&bytes);
    Ok((bytes, v))
}

/// The version on disk now, NONE for no file.
pub fn current_version(p: &Path) -> Result<String, String> {
    match fs::read(p) {
        Ok(b) => Ok(version_of(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(NONE.into()),
        Err(e) => Err(format!("Can't read {}: {e}.", p.display())),
    }
}

/// Why a write didn't happen.
#[derive(Debug)]
pub enum WriteError {
    /// The file changed since the version the writer had: this one is on
    /// disk now.
    Conflict(String),
    Failed(String),
}

/// Writes a drawing in place of the version `base`, as one step: a file
/// beside it, then renamed over it, so a reader never sees half of one.
/// The old file goes to the backups first, at most once an hour. Answers
/// the new version.
pub fn write(p: &Path, bytes: &[u8], base: &str, state: &Path) -> Result<String, WriteError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(WriteError::Failed(format!(
            "The drawing is over {} MiB, too big to save here.",
            MAX_BYTES >> 20
        )));
    }
    let now = current_version(p).map_err(WriteError::Failed)?;
    if now != base {
        return Err(WriteError::Conflict(now));
    }
    if now != NONE {
        // A backup that fails stops the write: the file is the person's.
        backup(p, state).map_err(WriteError::Failed)?;
    }
    put(p, bytes).map_err(WriteError::Failed)?;
    Ok(version_of(bytes))
}

/// Writes bytes to p through a file beside it, keeping p's permissions.
pub fn put(p: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = p
        .parent()
        .ok_or_else(|| format!("{} has no folder.", p.display()))?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = dir.join(format!(".{name}.{}-{nanos}.tmp", std::process::id()));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(meta) = fs::metadata(p) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        fs::rename(&tmp, p)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Can't save {}: {e}.", p.display()));
    }
    Ok(())
}

/// Copies the drawing into the backups, unless one of it is under an hour
/// old, and keeps the newest BACKUPS_KEPT of it.
fn backup(p: &Path, state: &Path) -> Result<(), String> {
    let dir = state.join("backups");
    fs::create_dir_all(&dir).map_err(|e| format!("Can't make {}: {e}.", dir.display()))?;
    // The name, and a mark of the folder, so two drawings of one name keep
    // their own backups.
    let mark = &version_of(p.to_string_lossy().as_bytes())[..8];
    let prefix = format!("{}.{mark}.", title(p));
    let mut mine: Vec<(PathBuf, SystemTime)> = fs::read_dir(&dir)
        .map_err(|e| format!("Can't read {}: {e}.", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .collect();
    mine.sort_by_key(|(_, t)| *t);
    let recent = mine
        .last()
        .is_some_and(|(_, t)| t.elapsed().unwrap_or_default() < BACKUP_EVERY);
    if !recent {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let to = dir.join(format!("{prefix}{}.{EXT}", stamp(secs)));
        fs::copy(p, &to).map_err(|e| format!("Can't back {} up: {e}.", p.display()))?;
        mine.push((to, SystemTime::now()));
    }
    while mine.len() > BACKUPS_KEPT {
        let (old, _) = mine.remove(0);
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// A UTC time as 20261206-164012, for backups' names.
pub fn stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let (y, m, d) = civil(days);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Days since 1970-01-01 as a date (Howard Hinnant's civil_from_days).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// A new, empty drawing's file.
pub fn empty_scene() -> String {
    let scene = serde_json::json!({
        "type": "excalidraw",
        "version": 2,
        "source": "excalidraw-local",
        "elements": [],
        "appState": { "gridSize": 20, "viewBackgroundColor": "#ffffff" },
        "files": {}
    });
    serde_json::to_string_pretty(&scene).unwrap_or_default()
}

/// Where this program keeps its own files: recent drawings, backups, the
/// library.
pub fn state_dir() -> Result<PathBuf, String> {
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => home_dir()?.join(".local").join("state"),
    };
    Ok(base.join("excalidraw-local"))
}

/// The drawings opened lately, newest first, that are still there.
pub fn recent(state: &Path) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(state.join("recent.json")) else {
        return Vec::new();
    };
    let list: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
    list.into_iter()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .collect()
}

/// Puts a drawing first among the recent ones.
pub fn note_opened(state: &Path, p: &Path) {
    let mut list: Vec<String> = fs::read_to_string(state.join("recent.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let s = p.to_string_lossy().into_owned();
    if list.first() == Some(&s) {
        return;
    }
    list.retain(|x| *x != s);
    list.insert(0, s);
    list.truncate(RECENT_KEPT);
    if fs::create_dir_all(state).is_ok()
        && let Ok(text) = serde_json::to_string_pretty(&list)
    {
        let _ = put(&state.join("recent.json"), text.as_bytes());
    }
}

/// The drawings in a folder, newest first, at most `max`.
pub fn in_folder(dir: &Path, max: usize) -> Vec<(PathBuf, SystemTime)> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, SystemTime)> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| has_ext(p) && p.is_file())
        .filter_map(|p| {
            let t = fs::metadata(&p).ok()?.modified().ok()?;
            Some((p, t))
        })
        .collect();
    out.sort_by_key(|x| std::cmp::Reverse(x.1));
    out.truncate(max);
    out
}

/// Seconds since the epoch of a time, for the page.
pub fn epoch(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "excalidraw-local-test-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    #[test]
    fn stamps_read_as_dates() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(1_796_574_600), "20261206-163000");
        assert_eq!(stamp(951_782_400), "20000229-000000");
    }

    #[test]
    fn versions_follow_the_bytes() {
        assert_eq!(version_of(b""), "cbf29ce484222325");
        assert_ne!(version_of(b"a"), version_of(b"b"));
    }

    #[test]
    fn only_drawings_in_the_roots_open() {
        let d = scratch("roots");
        let roots = Roots {
            home: d.clone(),
            allowed: vec![d.clone()],
        };
        fs::write(d.join("a.excalidraw"), "{}").unwrap();
        fs::write(d.join("notes.txt"), "secret").unwrap();
        assert_eq!(
            roots
                .drawing(&d.join("a.excalidraw").to_string_lossy(), false)
                .unwrap(),
            d.join("a.excalidraw")
        );
        assert_eq!(
            roots.drawing("~/a.excalidraw", false).unwrap(),
            d.join("a.excalidraw")
        );
        assert!(
            roots
                .drawing(&d.join("notes.txt").to_string_lossy(), false)
                .is_err()
        );
        assert!(roots.drawing("a.excalidraw", false).is_err(), "relative");
        assert!(
            roots
                .drawing(&format!("{}/x/../a.excalidraw", d.display()), false)
                .is_err(),
            "dots"
        );
        assert!(
            roots
                .drawing(&d.join("b.excalidraw").to_string_lossy(), false)
                .is_err(),
            "missing"
        );
        assert!(
            roots
                .drawing(&d.join("b.excalidraw").to_string_lossy(), true)
                .is_ok(),
            "new"
        );
        assert!(
            roots.drawing("/etc/passwd.excalidraw", true).is_err(),
            "outside"
        );
        // A link named like a drawing to a file that isn't one.
        std::os::unix::fs::symlink(d.join("notes.txt"), d.join("trick.excalidraw")).unwrap();
        assert!(
            roots
                .drawing(&d.join("trick.excalidraw").to_string_lossy(), false)
                .is_err(),
            "link"
        );
    }

    #[test]
    fn a_write_names_the_version_it_replaces() {
        let d = scratch("write");
        let state = d.join("state");
        let p = d.join("a.excalidraw");
        assert_eq!(write(&p, b"one", NONE, &state).unwrap(), version_of(b"one"));
        match write(&p, b"two", NONE, &state) {
            Err(WriteError::Conflict(v)) => assert_eq!(v, version_of(b"one")),
            other => panic!("wanted a conflict, got {other:?}"),
        }
        let v1 = version_of(b"one");
        assert_eq!(write(&p, b"two", &v1, &state).unwrap(), version_of(b"two"));
        assert_eq!(fs::read(&p).unwrap(), b"two");
        // The first version went to the backups; the second came within the hour.
        let backups: Vec<_> = fs::read_dir(state.join("backups")).unwrap().collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            fs::read(backups[0].as_ref().unwrap().path()).unwrap(),
            b"one"
        );
    }

    #[test]
    fn recent_drawings_come_newest_first() {
        let d = scratch("recent");
        let a = d.join("a.excalidraw");
        let b = d.join("b.excalidraw");
        fs::write(&a, "{}").unwrap();
        fs::write(&b, "{}").unwrap();
        note_opened(&d, &a);
        note_opened(&d, &b);
        note_opened(&d, &a);
        assert_eq!(recent(&d), vec![a.clone(), b.clone()]);
        fs::remove_file(&b).unwrap();
        assert_eq!(recent(&d), vec![a]);
    }
}
