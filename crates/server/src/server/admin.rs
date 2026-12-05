//! Simple file-backed admin lists: ops, bans, whitelist.
//!
//! Files are line-based, one entry per line. Lines starting with '#' and empty
//! lines are ignored. Entries are matched case-insensitively.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

fn norm_name(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

fn load_names(path: &Path) -> HashSet<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return HashSet::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            // support "name|reason" or "name reason" formats; take first token/name
            let name = l.split('|').next().unwrap_or(l).trim();
            norm_name(name)
        })
        .filter(|n| !n.is_empty())
        .collect()
}

fn save_names(path: &Path, names: &HashSet<String>) -> io::Result<()> {
    let mut list: Vec<&String> = names.iter().collect();
    list.sort();
    let mut out = String::new();
    for n in list {
        out.push_str(n);
        out.push('\n');
    }
    fs::write(path, out)
}

fn load_lines(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.to_string())
        .collect()
}

fn save_lines(path: &Path, lines: &[String]) -> io::Result<()> {
    let mut out = String::new();
    for l in lines {
        out.push_str(l);
        out.push('\n');
    }
    fs::write(path, out)
}

#[derive(Debug, Clone, Default)]
pub struct BanEntry {
    pub name: String, // normalized
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct IpBanEntry {
    pub ip: String, // normalized
    pub reason: String,
}

#[derive(Debug)]
pub struct AdminLists {
    dir: PathBuf,
    ops: HashSet<String>,
    whitelist: HashSet<String>,
    whitelist_enabled: bool,
    banned_players: Vec<BanEntry>,
    banned_ips: Vec<IpBanEntry>,
}

impl AdminLists {
    pub fn load(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref().to_path_buf();
        let ops = load_names(&dir.join("ops.txt"));
        let whitelist = load_names(&dir.join("white-list.txt"));
        let banned_players = load_ban_entries(&dir.join("banned-players.txt"));
        let banned_ips = load_ip_ban_entries(&dir.join("banned-ips.txt"));
        Self {
            dir,
            ops,
            whitelist,
            whitelist_enabled: false,
            banned_players,
            banned_ips,
        }
    }

    pub fn set_whitelist_enabled(&mut self, enabled: bool) {
        self.whitelist_enabled = enabled;
    }

    pub fn whitelist_enabled(&self) -> bool {
        self.whitelist_enabled
    }

    // --- ops ---
    pub fn is_op(&self, name: &str) -> bool {
        self.ops.contains(&norm_name(name))
    }

    pub fn add_op(&mut self, name: &str) -> bool {
        let n = norm_name(name);
        if n.is_empty() {
            return false;
        }
        let added = self.ops.insert(n);
        let _ = save_names(&self.dir.join("ops.txt"), &self.ops);
        added
    }

    pub fn remove_op(&mut self, name: &str) -> bool {
        let n = norm_name(name);
        let removed = self.ops.remove(&n);
        let _ = save_names(&self.dir.join("ops.txt"), &self.ops);
        removed
    }

    pub fn ops(&self) -> Vec<String> {
        let mut v: Vec<String> = self.ops.iter().cloned().collect();
        v.sort();
        v
    }

    // --- whitelist ---
    pub fn is_whitelisted(&self, name: &str) -> bool {
        self.whitelist.contains(&norm_name(name))
    }

    pub fn add_whitelist(&mut self, name: &str) -> bool {
        let n = norm_name(name);
        if n.is_empty() {
            return false;
        }
        let added = self.whitelist.insert(n);
        let _ = save_names(&self.dir.join("white-list.txt"), &self.whitelist);
        added
    }

    pub fn remove_whitelist(&mut self, name: &str) -> bool {
        let n = norm_name(name);
        let removed = self.whitelist.remove(&n);
        let _ = save_names(&self.dir.join("white-list.txt"), &self.whitelist);
        removed
    }

    pub fn whitelist(&self) -> Vec<String> {
        let mut v: Vec<String> = self.whitelist.iter().cloned().collect();
        v.sort();
        v
    }

    // --- bans ---
    pub fn is_name_banned(&self, name: &str) -> Option<&str> {
        let n = norm_name(name);
        self.banned_players
            .iter()
            .find(|e| e.name == n)
            .map(|e| e.reason.as_str())
    }

    pub fn ban_name(&mut self, name: &str, reason: &str) -> bool {
        let n = norm_name(name);
        if n.is_empty() {
            return false;
        }
        if let Some(e) = self.banned_players.iter_mut().find(|e| e.name == n) {
            e.reason = reason.to_string();
            let _ = save_ban_entries(&self.dir.join("banned-players.txt"), &self.banned_players);
            return false;
        }
        self.banned_players.push(BanEntry {
            name: n,
            reason: reason.to_string(),
        });
        let _ = save_ban_entries(&self.dir.join("banned-players.txt"), &self.banned_players);
        true
    }

    pub fn unban_name(&mut self, name: &str) -> bool {
        let n = norm_name(name);
        let before = self.banned_players.len();
        self.banned_players.retain(|e| e.name != n);
        let removed = self.banned_players.len() != before;
        if removed {
            let _ = save_ban_entries(&self.dir.join("banned-players.txt"), &self.banned_players);
        }
        removed
    }

    pub fn banned_names(&self) -> Vec<(String, String)> {
        self.banned_players
            .iter()
            .map(|e| (e.name.clone(), e.reason.clone()))
            .collect()
    }

    pub fn is_ip_banned(&self, ip: IpAddr) -> Option<&str> {
        let s = ip.to_string();
        self.banned_ips
            .iter()
            .find(|e| e.ip == s)
            .map(|e| e.reason.as_str())
    }

    pub fn ban_ip(&mut self, ip: &str, reason: &str) -> bool {
        let s = ip.trim().to_string();
        if s.parse::<IpAddr>().is_err() {
            return false;
        }
        if let Some(e) = self.banned_ips.iter_mut().find(|e| e.ip == s) {
            e.reason = reason.to_string();
            let _ = save_ip_ban_entries(&self.dir.join("banned-ips.txt"), &self.banned_ips);
            return false;
        }
        self.banned_ips.push(IpBanEntry {
            ip: s,
            reason: reason.to_string(),
        });
        let _ = save_ip_ban_entries(&self.dir.join("banned-ips.txt"), &self.banned_ips);
        true
    }

    pub fn unban_ip(&mut self, ip: &str) -> bool {
        let s = ip.trim().to_string();
        let before = self.banned_ips.len();
        self.banned_ips.retain(|e| e.ip != s);
        let removed = self.banned_ips.len() != before;
        if removed {
            let _ = save_ip_ban_entries(&self.dir.join("banned-ips.txt"), &self.banned_ips);
        }
        removed
    }

    pub fn banned_ips(&self) -> Vec<(String, String)> {
        self.banned_ips
            .iter()
            .map(|e| (e.ip.clone(), e.reason.clone()))
            .collect()
    }
}

fn load_ban_entries(path: &Path) -> Vec<BanEntry> {
    load_lines(path)
        .into_iter()
        .filter_map(|l| {
            let mut parts = l.splitn(2, '|');
            let name = norm_name(parts.next().unwrap_or(""));
            if name.is_empty() {
                return None;
            }
            let reason = parts
                .next()
                .unwrap_or("Banned by operator")
                .trim()
                .to_string();
            Some(BanEntry {
                name,
                reason: if reason.is_empty() {
                    "Banned by operator".into()
                } else {
                    reason
                },
            })
        })
        .collect()
}

fn save_ban_entries(path: &Path, entries: &[BanEntry]) -> io::Result<()> {
    let mut lines: Vec<String> = entries
        .iter()
        .map(|e| format!("{}|{}", e.name, e.reason))
        .collect();
    lines.sort();
    save_lines(path, &lines)
}

fn load_ip_ban_entries(path: &Path) -> Vec<IpBanEntry> {
    load_lines(path)
        .into_iter()
        .filter_map(|l| {
            let mut parts = l.splitn(2, '|');
            let ip = parts.next().unwrap_or("").trim().to_string();
            if ip.parse::<IpAddr>().is_err() {
                return None;
            }
            let reason = parts
                .next()
                .unwrap_or("Banned by operator")
                .trim()
                .to_string();
            Some(IpBanEntry {
                ip,
                reason: if reason.is_empty() {
                    "Banned by operator".into()
                } else {
                    reason
                },
            })
        })
        .collect()
}

fn save_ip_ban_entries(path: &Path, entries: &[IpBanEntry]) -> io::Result<()> {
    let mut lines: Vec<String> = entries
        .iter()
        .map(|e| format!("{}|{}", e.ip, e.reason))
        .collect();
    lines.sort();
    save_lines(path, &lines)
}
