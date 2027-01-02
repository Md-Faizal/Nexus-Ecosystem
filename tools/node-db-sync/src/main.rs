//! Fast, low-overhead Rust replacement for `sync-node-db-to-rust.py`.
//!
//! All paths and peer hosts are configured via environment variables (no hardcoded
//! node names or credentials):
//!   - `SYNC_SOURCE_DB`       : source SQLite DB path (e.g. legacy Node MacOS.db)
//!   - `SYNC_TARGET_DB`       : local target SQLite DB path (e.g. business_suite.db)
//!   - `SYNC_STATE_FILE`      : JSON signature state file path
//!   - `SYNC_LOCK_FILE`       : lock file path (prevents overlapping runs)
//!   - `SYNC_SNAPSHOT_PATH`   : temp snapshot path for peer transfer
//!   - `SYNC_PEERS`           : comma-separated SSH peer hosts
//!   - `SYNC_REMOTE_TARGET`   : target DB path on each peer
//!   - `SYNC_REMOTE_INCOMING` : staging snapshot path on each peer
//!   - `SYNC_REMOTE_BIN`      : optional remote `node-db-sync` binary path (default `node-db-sync`)
//!
//! Usage:
//!   node-db-sync            # incremental sync (exits in <2ms if source unchanged)
//!   node-db-sync --force    # force local + peer sync
//!   node-db-sync --check    # verify schema, integrity, and row counts
//!   node-db-sync apply-local <incoming.db> <target.db>  # apply snapshot on a peer

use chrono::Local;
use rusqlite::{backup::Backup, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, UNIX_EPOCH};

const COUNT_TABLES: &[&str] = &[
    "invoices",
    "payments",
    "orders",
    "estimates",
    "contacts",
    "products",
    "ledger",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct FileSig {
    len: u64,
    mtime_ns: u128,
}

type SourceSig = [Option<FileSig>; 2];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SyncState {
    local: Option<SourceSig>,
    #[serde(default)]
    peers: HashMap<String, SourceSig>,
}

struct Config {
    source: PathBuf,
    target: PathBuf,
    state_file: PathBuf,
    lock_file: PathBuf,
    snapshot_path: PathBuf,
    peers: Vec<String>,
    remote_target: String,
    remote_incoming: String,
    remote_bin: String,
}

impl Config {
    fn from_env() -> Result<Self, String> {
        let req = |k: &str| {
            env::var(k)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("missing required env var {k}"))
        };
        let opt = |k: &str, default: &str| {
            env::var(k)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| default.to_string())
        };

        let peers = env::var("SYNC_PEERS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Ok(Self {
            source: PathBuf::from(req("SYNC_SOURCE_DB")?),
            target: PathBuf::from(req("SYNC_TARGET_DB")?),
            state_file: PathBuf::from(opt("SYNC_STATE_FILE", "/tmp/node-db-sync.state")),
            lock_file: PathBuf::from(opt("SYNC_LOCK_FILE", "/tmp/node-db-sync.lock")),
            snapshot_path: PathBuf::from(opt("SYNC_SNAPSHOT_PATH", "/tmp/node_db_peer_snapshot.db")),
            peers,
            remote_target: opt("SYNC_REMOTE_TARGET", ""),
            remote_incoming: opt("SYNC_REMOTE_INCOMING", ""),
            remote_bin: opt("SYNC_REMOTE_BIN", "node-db-sync"),
        })
    }
}

struct LockGuard {
    path: PathBuf,
    _file: File,
}

impl LockGuard {
    fn try_acquire(path: &Path) -> Result<Option<Self>, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create lock dir: {e}"))?;
        }
        // Clean stale lock older than 10 minutes
        if let Ok(meta) = fs::metadata(path) {
            if let Ok(modified) = meta.modified() {
                if modified.elapsed().unwrap_or_default() > Duration::from_secs(600) {
                    let _ = fs::remove_file(path);
                }
            }
        }
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut f) => {
                let _ = writeln!(f, "{}", std::process::id());
                Ok(Some(Self {
                    path: path.to_path_buf(),
                    _file: f,
                }))
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
            Err(e) => Err(format!("acquire lock: {e}")),
        }
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn log_msg(msg: &str) {
    println!("{} {}", Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false), msg);
}

fn file_sig(path: &Path) -> Option<FileSig> {
    let meta = fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some(FileSig {
        len: meta.len(),
        mtime_ns,
    })
}

fn source_signature(source: &Path) -> SourceSig {
    let wal = PathBuf::from(format!("{}-wal", source.display()));
    [file_sig(source), file_sig(&wal)]
}

fn open_ro(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("open ro {}: {e}", path.display()))?;
    conn.busy_timeout(Duration::from_secs(30))
        .map_err(|e| format!("busy_timeout: {e}"))?;
    Ok(conn)
}

fn open_rw(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("open rw {}: {e}", path.display()))?;
    conn.busy_timeout(Duration::from_secs(60))
        .map_err(|e| format!("busy_timeout: {e}"))?;
    Ok(conn)
}

fn quick_check(conn: &Connection) -> Result<(), String> {
    let res: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| format!("quick_check failed: {e}"))?;
    if res.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(format!("integrity check failed: {res}"))
    }
}

fn read_schema(conn: &Connection) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .map_err(|e| format!("read tables: {e}"))?;
    let names: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| format!("query tables: {e}"))?
        .filter_map(Result::ok)
        .collect();
    drop(stmt);

    let mut out = BTreeMap::new();
    for name in names {
        let escaped = name.replace('"', "\"\"");
        let mut cstmt = conn
            .prepare(&format!("PRAGMA table_info(\"{escaped}\")"))
            .map_err(|e| format!("table_info({name}): {e}"))?;
        let cols: Vec<String> = cstmt
            .query_map([], |r| r.get(1))
            .map_err(|e| format!("cols({name}): {e}"))?
            .filter_map(Result::ok)
            .collect();
        out.insert(name, cols);
    }
    Ok(out)
}

fn read_counts(conn: &Connection) -> BTreeMap<String, i64> {
    let mut map = BTreeMap::new();
    for &t in COUNT_TABLES {
        if let Ok(cnt) = conn.query_row(&format!("SELECT COUNT(*) FROM \"{t}\""), [], |r| r.get::<_, i64>(0)) {
            map.insert(t.to_string(), cnt);
        }
    }
    map
}

fn backup_db(src: &Connection, dst: &mut Connection, pages: i32, sleep_ms: u64) -> Result<(), String> {
    let backup = Backup::new(src, dst).map_err(|e| format!("init backup: {e}"))?;
    backup
        .run_to_completion(pages, Duration::from_millis(sleep_ms), None)
        .map_err(|e| format!("backup run: {e}"))?;
    Ok(())
}

fn load_state(path: &Path) -> SyncState {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, state: &SyncState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create state dir: {e}"))?;
    }
    let tmp = path.with_extension("state.tmp");
    let json = serde_json::to_string(state).map_err(|e| format!("serialize state: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("write state tmp: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename state: {e}"))?;
    Ok(())
}

fn apply_local(incoming: &Path, target: &Path) -> Result<(), String> {
    let res = (|| {
        let src = open_ro(incoming)?;
        quick_check(&src)?;
        let mut dst = open_rw(target)?;
        backup_db(&src, &mut dst, 256, 50)?;
        quick_check(&dst)?;
        Ok(())
    })();
    for suffix in ["", "-wal", "-shm"] {
        let p = PathBuf::from(format!("{}{}", incoming.display(), suffix));
        let _ = fs::remove_file(p);
    }
    res
}

fn sync_peer(cfg: &Config, peer: &str) -> Result<(), String> {
    let scp = Command::new("scp")
        .args([
            "-q",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            &cfg.snapshot_path.to_string_lossy(),
            &format!("{}:{}", peer, cfg.remote_incoming),
        ])
        .output()
        .map_err(|e| format!("spawn scp: {e}"))?;
    if !scp.status.success() {
        return Err(format!("scp failed: {}", String::from_utf8_lossy(&scp.stderr).trim()));
    }

    let remote_cmd = format!(
        "{} apply-local '{}' '{}'",
        cfg.remote_bin, cfg.remote_incoming, cfg.remote_target
    );
    let ssh = Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", peer, &remote_cmd])
        .output()
        .map_err(|e| format!("spawn ssh: {e}"))?;
    if !ssh.status.success() {
        return Err(format!(
            "remote apply failed: {}",
            String::from_utf8_lossy(&ssh.stderr).trim()
        ));
    }
    Ok(())
}

fn run_check(cfg: &Config) -> Result<(), String> {
    let src = open_ro(&cfg.source)?;
    let dst = open_ro(&cfg.target)?;
    if read_schema(&src)? != read_schema(&dst)? {
        return Err("source and target database schemas differ".into());
    }
    quick_check(&src)?;
    quick_check(&dst)?;
    log_msg(&format!(
        "local check ok: source={:?} target={:?}",
        read_counts(&src),
        read_counts(&dst)
    ));
    Ok(())
}

fn run_sync(cfg: &Config, force: bool) -> Result<(), String> {
    if !cfg.source.is_file() || !cfg.target.is_file() {
        return Err("source or target database file is missing".into());
    }
    if fs::canonicalize(&cfg.source).ok() == fs::canonicalize(&cfg.target).ok() {
        return Err("source and target paths must be different".into());
    }

    let Some(_lock) = LockGuard::try_acquire(&cfg.lock_file)? else {
        log_msg("skipped: previous sync still running");
        return Ok(());
    };

    let current_sig = source_signature(&cfg.source);
    let mut state = load_state(&cfg.state_file);

    let need_local = force || state.local.as_ref() != Some(&current_sig);
    let pending_peers: Vec<String> = if !cfg.remote_target.is_empty() && !cfg.remote_incoming.is_empty() {
        cfg.peers
            .iter()
            .filter(|p| force || state.peers.get(*p) != Some(&current_sig))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    if !need_local && pending_peers.is_empty() {
        return Ok(());
    }

    let mut errors = 0usize;

    if need_local {
        let src = open_ro(&cfg.source)?;
        let mut dst = open_rw(&cfg.target)?;
        if read_schema(&src)? != read_schema(&dst)? {
            return Err("source and target schemas differ; refusing to sync".into());
        }
        backup_db(&src, &mut dst, 256, 80)?;
        quick_check(&dst)?;
        drop(src);
        drop(dst);

        if source_signature(&cfg.source) != current_sig {
            log_msg("source changed during local sync; retrying next tick");
            return Ok(());
        }
        state.local = Some(current_sig.clone());
        save_state(&cfg.state_file, &state)?;
        log_msg("synced local source SQLite -> target SQLite; integrity=ok");
    }

    if !pending_peers.is_empty() {
        let _ = fs::remove_file(&cfg.snapshot_path);
        {
            let src = open_ro(&cfg.source)?;
            let mut snap = open_rw(&cfg.snapshot_path)?;
            backup_db(&src, &mut snap, 256, 40)?;
            quick_check(&snap)?;
        }
        for peer in &pending_peers {
            match sync_peer(cfg, peer) {
                Ok(()) => {
                    state.peers.insert(peer.clone(), current_sig.clone());
                    let _ = save_state(&cfg.state_file, &state);
                    log_msg(&format!("synced snapshot -> peer {peer}; integrity=ok"));
                }
                Err(e) => {
                    errors += 1;
                    log_msg(&format!("peer {peer} sync failed: {e}"));
                }
            }
        }
        let _ = fs::remove_file(&cfg.snapshot_path);
    }

    if errors > 0 {
        Err(format!("{errors} peer sync(s) failed"))
    } else {
        Ok(())
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.get(1).map(String::as_str) == Some("apply-local") {
        let (Some(inc), Some(tgt)) = (args.get(2), args.get(3)) else {
            eprintln!("usage: node-db-sync apply-local <incoming.db> <target.db>");
            return ExitCode::FAILURE;
        };
        return match apply_local(Path::new(inc), Path::new(tgt)) {
            Ok(()) => {
                println!("ok");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("apply-local failed: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            log_msg(&format!("config error: {e}"));
            return ExitCode::FAILURE;
        }
    };

    let result = if args.iter().any(|a| a == "--check") {
        run_check(&cfg)
    } else {
        run_sync(&cfg, args.iter().any(|a| a == "--force"))
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log_msg(&format!("sync failed: {e}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_and_apply_local_round_trips() {
        let dir = env::temp_dir().join(format!("node_db_sync_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let src_path = dir.join("src.db");
        let inc_path = dir.join("incoming.db");
        let tgt_path = dir.join("target.db");

        {
            let src = open_rw(&src_path).unwrap();
            src.execute("CREATE TABLE invoices (id INTEGER PRIMARY KEY, amount INTEGER)", []).unwrap();
            src.execute("INSERT INTO invoices (id, amount) VALUES (1, 500), (2, 900)", []).unwrap();
            let mut inc = open_rw(&inc_path).unwrap();
            backup_db(&src, &mut inc, 64, 0).unwrap();
        }

        apply_local(&inc_path, &tgt_path).unwrap();
        assert!(!inc_path.exists());
        let tgt = open_ro(&tgt_path).unwrap();
        assert_eq!(read_counts(&tgt).get("invoices"), Some(&2));
        let _ = fs::remove_dir_all(&dir);
    }
}
