//! Session lifecycle (`begin_session`, `mark_*`, `is_*`) for `Player`.

use super::Player;

impl Player {
    /// Reset connection-scoped state while keeping persisted player data.
    pub fn begin_session(&mut self, entity_id: i64, runtime_id: u64) {
        self.entity_id = entity_id;
        self.runtime_id = runtime_id;
        self.spawned = false;
        self.completed_login = false;
        self.outbox.clear();
        self.outbox_bytes = 0;
        self.outbox_chunks = 0;
        self.outbox_pressure = 0;
        self.chunk_queue.clear();
        self.sent_chunks.clear();
        self.chunk_view_gen = self.chunk_view_gen.wrapping_add(1);
        self.reset_movement_state();
    }

    pub fn is_logged_in(&self) -> bool {
        self.completed_login
    }

    pub fn is_spawned(&self) -> bool {
        self.spawned
    }

    pub fn mark_logged_in(&mut self) -> bool {
        if self.completed_login {
            return false;
        }
        self.completed_login = true;
        true
    }

    pub fn mark_spawned(&mut self) -> bool {
        if self.spawned {
            return false;
        }
        self.spawned = true;
        true
    }
}
