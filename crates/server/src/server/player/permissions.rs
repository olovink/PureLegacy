//! Permissions (`is_op`, `*`, `prefix.*`) for `Player`.

use std::collections::HashSet;

use super::Player;

impl Player {
    pub fn set_op(&mut self, op: bool) {
        self.is_op = op;
    }

    pub fn has_permission(&self, perm: &str) -> bool {
        if self.is_op || self.permissions.contains("*") {
            return true;
        }
        if self.permissions.contains(perm) {
            return true;
        }
        let mut prefix = String::new();
        for part in perm.split('.') {
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(part);
            let wc = format!("{prefix}.*");
            if self.permissions.contains(&wc) {
                return true;
            }
        }
        false
    }
}

pub fn default_permissions() -> HashSet<String> {
    [
        "purelegacy.command.help",
        "purelegacy.command.list",
        "purelegacy.command.ver",
        "purelegacy.command.plugins",
        "purelegacy.command.pos",
        "purelegacy.command.spawn",
        "purelegacy.command.time",
        "purelegacy.command.say",
        "purelegacy.command.me",
        "purelegacy.command.msg",
        "purelegacy.command.seed",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}
