//! Lightweight 2D BFS flow-field pathfinder baked over `Arena` geometry so enemies route
//! cleanly around wide U-shaped walls, alleys, and chasms from anywhere in large rooms.

use std::collections::VecDeque;

use glam::Vec2;

use crate::arena::Arena;

/// World-space cell size in metres. Fine enough for 3.2 m corridors, cheap to update.
pub const CELL_SIZE: f32 = 1.6;
/// Clearance padding around walls/pillars so standard walkers don't snag corners.
const NAV_CLEARANCE: f32 = 0.65;
const UNREACHABLE: u16 = u16::MAX;

#[derive(Debug, Clone, Default)]
pub struct NavField {
    origin: Vec2,
    cols: usize,
    rows: usize,
    blocked: Vec<bool>,
    dist: Vec<u16>,
    arena_version: u32,
    last_goal: (i32, i32),
}

impl NavField {
    pub fn bake(&mut self, arena: &Arena) {
        let (min, max) = arena.bounds();
        self.origin = min;
        self.cols = (((max.x - min.x) / CELL_SIZE).ceil() as usize).max(1);
        self.rows = (((max.y - min.y) / CELL_SIZE).ceil() as usize).max(1);
        let len = self.cols * self.rows;
        self.blocked.clear();
        self.blocked.resize(len, false);
        self.dist.clear();
        self.dist.resize(len, UNREACHABLE);
        for row in 0..self.rows {
            for col in 0..self.cols {
                let p = self.cell_center(col, row);
                self.blocked[row * self.cols + col] = !arena.is_free(p, NAV_CLEARANCE);
            }
        }
        self.arena_version = arena.version;
        self.last_goal = (i32::MIN, i32::MIN);
    }

    pub fn update(&mut self, arena: &Arena, goal: Vec2) {
        if self.cols == 0 || self.arena_version != arena.version {
            self.bake(arena);
        }
        let Some((gc, gr)) = self.nearest_open(goal) else {
            return;
        };
        let key = (gc as i32, gr as i32);
        if key == self.last_goal {
            return;
        }
        self.last_goal = key;
        self.dist.fill(UNREACHABLE);
        let mut queue = VecDeque::new();
        let start = gr * self.cols + gc;
        self.dist[start] = 0;
        queue.push_back((gc, gr));
        while let Some((c, r)) = queue.pop_front() {
            let next_d = self.dist[r * self.cols + c].saturating_add(1);
            for (dc, dr) in [(-1_i32, 0), (1, 0), (0, -1), (0, 1)] {
                let nc = c as i32 + dc;
                let nr = r as i32 + dr;
                if nc < 0 || nr < 0 || nc >= self.cols as i32 || nr >= self.rows as i32 {
                    continue;
                }
                let (nc, nr) = (nc as usize, nr as usize);
                let idx = nr * self.cols + nc;
                if self.blocked[idx] || self.dist[idx] != UNREACHABLE {
                    continue;
                }
                self.dist[idx] = next_d;
                queue.push_back((nc, nr));
            }
        }
    }

    /// Whether a walker at `from` has any way to the last goal.
    pub fn reaches(&self, from: Vec2) -> bool {
        self.to_cell(from)
            .is_some_and(|(c, r)| self.dist[r * self.cols + c] != UNREACHABLE)
    }

    /// Returns a unit steering direction toward the lowest-distance neighbor around walls.
    pub fn direction(&self, from: Vec2) -> Option<Vec2> {
        let (c, r) = self.to_cell(from)?;
        let here = self.dist[r * self.cols + c];
        if here == 0 {
            return None;
        }
        let mut best_d = here;
        let mut best_dir = Vec2::ZERO;
        for (dc, dr) in [
            (-1_i32, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            let nc = c as i32 + dc;
            let nr = r as i32 + dr;
            if nc < 0 || nr < 0 || nc >= self.cols as i32 || nr >= self.rows as i32 {
                continue;
            }
            let (nc, nr) = (nc as usize, nr as usize);
            // Prevent diagonal corner clipping through solid walls.
            if dc != 0
                && dr != 0
                && (self.blocked[r * self.cols + nc] || self.blocked[nr * self.cols + c])
            {
                continue;
            }
            let d = self.dist[nr * self.cols + nc];
            if d < best_d {
                best_d = d;
                best_dir = self.cell_center(nc, nr) - from;
            }
        }
        best_dir.try_normalize()
    }

    fn cell_center(&self, col: usize, row: usize) -> Vec2 {
        self.origin
            + Vec2::new(
                (col as f32 + 0.5) * CELL_SIZE,
                (row as f32 + 0.5) * CELL_SIZE,
            )
    }

    fn to_cell(&self, p: Vec2) -> Option<(usize, usize)> {
        if self.cols == 0 || self.rows == 0 {
            return None;
        }
        let c = ((p.x - self.origin.x) / CELL_SIZE).floor() as i32;
        let r = ((p.y - self.origin.y) / CELL_SIZE).floor() as i32;
        if c < 0 || r < 0 || c >= self.cols as i32 || r >= self.rows as i32 {
            return None;
        }
        Some((c as usize, r as usize))
    }

    fn nearest_open(&self, p: Vec2) -> Option<(usize, usize)> {
        let (sc, sr) = self.to_cell(p).unwrap_or((self.cols / 2, self.rows / 2));
        if !self.blocked[sr * self.cols + sc] {
            return Some((sc, sr));
        }
        for rad in 1..=4_i32 {
            for dr in -rad..=rad {
                for dc in -rad..=rad {
                    let nc = sc as i32 + dc;
                    let nr = sr as i32 + dr;
                    if nc < 0 || nr < 0 || nc >= self.cols as i32 || nr >= self.rows as i32 {
                        continue;
                    }
                    let (nc, nr) = (nc as usize, nr as usize);
                    if !self.blocked[nr * self.cols + nc] {
                        return Some((nc, nr));
                    }
                }
            }
        }
        None
    }
}
