//! Chunk streaming (`chunk_queue`, `sent_chunks`, view radius) for `Player`.

use super::{Player, MAX_RADIUS};
use crate::math::{chunk_of, floor_i32};

impl Player {
    /// Rebuild the current view queue (used on radius change / hard resync).
    pub fn reorder_chunks(&mut self) {
        let (cx, cz) = self.chunk_pos();
        self.order_chunks_around(cx, cz);
    }

    /// On movement, replace pending work with the current view's nearest
    /// chunks. Keeping out-of-view pending entries can starve the current
    /// center during repeated movement.
    pub fn on_chunk_changed(&mut self, old_cx: i32, old_cz: i32) {
        let (cx, cz) = self.chunk_pos();
        if (cx, cz) == (old_cx, old_cz) {
            return;
        }
        self.order_chunks_around(cx, cz);
    }

    /// Prioritise the view around an arbitrary center without moving the
    /// player (used while a teleport waits for its destination chunk).
    pub fn reorder_chunks_at(&mut self, cx: i32, cz: i32) {
        self.order_chunks_around(cx, cz);
    }

    pub fn set_view_radius(&mut self, radius: i32) {
        self.radius = radius.clamp(1, MAX_RADIUS);
        self.reorder_chunks();
    }

    pub fn mark_chunk_sent(&mut self, cx: i32, cz: i32) -> bool {
        let inserted = self.sent_chunks.insert((cx, cz));
        if inserted {
            self.chunk_view_gen = self.chunk_view_gen.wrapping_add(1);
        }
        inserted
    }

    pub fn unmark_chunk_sent(&mut self, cx: i32, cz: i32) -> bool {
        let removed = self.sent_chunks.remove(&(cx, cz));
        if removed {
            self.chunk_view_gen = self.chunk_view_gen.wrapping_add(1);
        }
        removed
    }

    pub fn next_chunks(&mut self, n: usize) -> Vec<(i32, i32)> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let Some(ch) = self.chunk_queue.pop_front() else {
                break;
            };
            if self.mark_chunk_sent(ch.0, ch.1) {
                out.push(ch);
            }
        }
        out
    }

    pub fn requeue_chunks_front(&mut self, chunks: &[(i32, i32)]) {
        for &ch in chunks.iter().rev() {
            self.unmark_chunk_sent(ch.0, ch.1);
            self.chunk_queue.push_front(ch);
        }
    }

    pub fn requeue_chunks_back(&mut self, chunks: &[(i32, i32)]) {
        for &ch in chunks {
            self.unmark_chunk_sent(ch.0, ch.1);
            self.chunk_queue.push_back(ch);
        }
    }

    pub fn request_chunk_resend(&mut self, cx: i32, cz: i32) {
        if self.unmark_chunk_sent(cx, cz) {
            // Duplicates are harmless: next_chunks() skips already-sent chunks.
            self.chunk_queue.push_front((cx, cz));
        }
    }

    pub fn can_spawn(&self, configured_spawn_radius: i32) -> bool {
        let spawn_radius = self.radius.min(configured_spawn_radius).max(0) as f64;
        let spawn_threshold = (spawn_radius * spawn_radius * std::f64::consts::PI) as usize;
        !self.spawned && self.completed_login && self.sent_chunks.len() >= spawn_threshold
    }

    pub fn chunk_pos(&self) -> (i32, i32) {
        (chunk_of(floor_i32(self.x)), chunk_of(floor_i32(self.z)))
    }
}
