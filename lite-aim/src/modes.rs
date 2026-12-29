use std::f32::consts::TAU;
use std::time::{SystemTime, UNIX_EPOCH};

use macroquad::prelude::{vec2, vec3, Vec2, Vec3};

use crate::camera::ray_sphere_hit;
use crate::config::{EYE_HEIGHT, ROUND_DURATION_SECS, TARGET_PLANE_Z};
use crate::storage::ScoreRecord;

const TRACK_TICK_SECS: f32 = 0.01; // 100 Hz fixed tracking scoring tick
const TRACK_AUDIO_INTERVAL_SECS: f32 = 0.10;
const GRID_COLS: usize = 5;
const GRID_ROWS: usize = 4;

/// Tiny zero-dependency `xorshift64*` PRNG.
#[derive(Debug, Clone)]
pub struct FastRng {
    state: u64,
}

impl FastRng {
    pub fn from_seed(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state }
    }

    pub fn from_clock() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let stack_addr = &nanos as *const u64 as u64;
        Self::from_seed(nanos ^ stack_addr.rotate_left(17))
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Returns a float uniformly distributed in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn gen_range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }

    pub fn gen_usize(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainingMode {
    SquareMicroFlick,
    HorizontalHeadshotFlick,
    Gridshot,
    HorizontalMicroTracking,
    FreeformMicroTracking,
}

impl TrainingMode {
    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::SquareMicroFlick,
            1 => Self::HorizontalHeadshotFlick,
            2 => Self::Gridshot,
            3 => Self::HorizontalMicroTracking,
            4 => Self::FreeformMicroTracking,
            _ => Self::SquareMicroFlick,
        }
    }

    pub fn number(self) -> u8 {
        match self {
            Self::SquareMicroFlick => 1,
            Self::HorizontalHeadshotFlick => 2,
            Self::Gridshot => 3,
            Self::HorizontalMicroTracking => 4,
            Self::FreeformMicroTracking => 5,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::SquareMicroFlick => "square_micro_flick",
            Self::HorizontalHeadshotFlick => "horizontal_headshot_flick",
            Self::Gridshot => "gridshot",
            Self::HorizontalMicroTracking => "horizontal_micro_tracking",
            Self::FreeformMicroTracking => "freeform_micro_tracking",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::SquareMicroFlick => "Square Micro-flick",
            Self::HorizontalHeadshotFlick => "Horizontal Headshot Flick",
            Self::Gridshot => "Gridshot",
            Self::HorizontalMicroTracking => "Horizontal Micro-tracking",
            Self::FreeformMicroTracking => "Freeform Micro-tracking",
        }
    }

    pub fn is_tracking(self) -> bool {
        matches!(
            self,
            Self::HorizontalMicroTracking | Self::FreeformMicroTracking
        )
    }

    /// Returns `(min_xy, max_xy)` playfield bounds on the target plane (`z = -10.0`).
    ///
    /// At `103°` H-FOV (`16:9`, `1920×1080`), the visible plane at `z = -10.0` is
    /// `25.143 m × 14.143 m` (`76.36 px/m`). Micro modes stay inside `10%–20%` of
    /// viewport dimensions with `10–15 px` sphere diameters on 1080p.
    pub fn arena_bounds(self) -> (Vec2, Vec2) {
        match self {
            // 3x smaller than previous 2.60 m square => 0.86 m x 0.86 m centered at (0, EYE_HEIGHT)
            Self::SquareMicroFlick => (vec2(-0.43, EYE_HEIGHT - 0.43), vec2(0.43, EYE_HEIGHT + 0.43)),
            Self::HorizontalHeadshotFlick => (
                vec2(-1.90, EYE_HEIGHT - 0.18),
                vec2(1.90, EYE_HEIGHT + 0.18),
            ),
            Self::Gridshot => (vec2(-3.6, 0.65), vec2(3.6, 3.35)),
            Self::HorizontalMicroTracking => (
                vec2(-1.60, EYE_HEIGHT - 0.18),
                vec2(1.60, EYE_HEIGHT + 0.18),
            ),
            Self::FreeformMicroTracking => (vec2(-1.50, 0.85), vec2(1.50, 2.55)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundState {
    Ready,
    Active,
    Finished,
}

#[derive(Debug, Clone)]
pub struct Target {
    pub pos: Vec3,
    pub radius: f32,
    pub vel: Vec2,
    pub desired_vel: Vec2,
    pub change_timer: f32,
    pub grid_slot: Option<usize>,
    pub is_highlighted: bool,
}

#[derive(Debug, Default)]
pub struct RoundEvents {
    pub hit: bool,
    pub miss: bool,
    pub track_tick: bool,
    pub round_finished: Option<ScoreRecord>,
}

pub struct Session {
    pub mode: TrainingMode,
    pub state: RoundState,
    pub time_remaining: f32,
    pub score: u32,
    pub hits: u32,
    pub shots: u32,
    pub targets: Vec<Target>,
    rng: FastRng,
    track_tick_accum: f32,
    track_audio_accum: f32,
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn grid_slot_position(slot: usize) -> Vec3 {
    let col = slot % GRID_COLS;
    let row = slot / GRID_COLS;
    let min_x = -3.6f32;
    let max_x = 3.6f32;
    let min_y = 0.65f32;
    let max_y = 3.35f32;
    let x = min_x + (max_x - min_x) * (col as f32 / (GRID_COLS - 1) as f32);
    let y = min_y + (max_y - min_y) * (row as f32 / (GRID_ROWS - 1) as f32);
    vec3(x, y, TARGET_PLANE_Z)
}

impl Session {
    pub fn new(mode: TrainingMode) -> Self {
        let mut session = Self {
            mode,
            state: RoundState::Ready,
            time_remaining: ROUND_DURATION_SECS,
            score: 0,
            hits: 0,
            shots: 0,
            targets: Vec::new(),
            rng: FastRng::from_clock(),
            track_tick_accum: 0.0,
            track_audio_accum: 0.0,
        };
        session.spawn_initial_targets();
        session
    }

    #[cfg(test)]
    fn with_seed(mode: TrainingMode, seed: u64) -> Self {
        let mut session = Self {
            mode,
            state: RoundState::Ready,
            time_remaining: ROUND_DURATION_SECS,
            score: 0,
            hits: 0,
            shots: 0,
            targets: Vec::new(),
            rng: FastRng::from_seed(seed),
            track_tick_accum: 0.0,
            track_audio_accum: 0.0,
        };
        session.spawn_initial_targets();
        session
    }

    pub fn set_mode(&mut self, mode: TrainingMode) {
        self.mode = mode;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.state = RoundState::Ready;
        self.time_remaining = ROUND_DURATION_SECS;
        self.score = 0;
        self.hits = 0;
        self.shots = 0;
        self.track_tick_accum = 0.0;
        self.track_audio_accum = 0.0;
        self.spawn_initial_targets();
    }

    pub fn accuracy_pct(&self) -> f32 {
        if self.shots == 0 {
            0.0
        } else {
            (self.hits as f32 * 100.0) / self.shots as f32
        }
    }

    fn spawn_initial_targets(&mut self) {
        self.targets.clear();
        match self.mode {
            TrainingMode::SquareMicroFlick => {
                for _ in 0..3 {
                    let pos = self.pick_square_pos(None);
                    self.targets.push(Target {
                        pos,
                        radius: 0.06, // ~9.2 px diameter @ 1080p, 103° H-FOV
                        vel: Vec2::ZERO,
                        desired_vel: Vec2::ZERO,
                        change_timer: 0.0,
                        grid_slot: None,
                        is_highlighted: false,
                    });
                }
            }
            TrainingMode::HorizontalHeadshotFlick => {
                for _ in 0..3 {
                    let pos = self.pick_horizontal_pos(None);
                    self.targets.push(Target {
                        pos,
                        radius: 0.06, // ~9.2 px diameter @ 1080p, 103° H-FOV
                        vel: Vec2::ZERO,
                        desired_vel: Vec2::ZERO,
                        change_timer: 0.0,
                        grid_slot: None,
                        is_highlighted: false,
                    });
                }
            }
            TrainingMode::Gridshot => {
                for _ in 0..3 {
                    let slot = self.pick_grid_slot(None);
                    self.targets.push(Target {
                        pos: grid_slot_position(slot),
                        radius: 0.42,
                        vel: Vec2::ZERO,
                        desired_vel: Vec2::ZERO,
                        change_timer: 0.0,
                        grid_slot: Some(slot),
                        is_highlighted: false,
                    });
                }
            }
            TrainingMode::HorizontalMicroTracking => {
                let speed = self.rng.gen_range(1.1, 2.5);
                let dir = if self.rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
                let timer = self.rng.gen_range(0.22, 0.85);
                self.targets.push(Target {
                    pos: vec3(0.0, EYE_HEIGHT, TARGET_PLANE_Z),
                    radius: 0.095, // ~14.5 px diameter @ 1080p, 103° H-FOV
                    vel: vec2(speed * dir, 0.0),
                    desired_vel: vec2(speed * dir, 0.0),
                    change_timer: timer,
                    grid_slot: None,
                    is_highlighted: false,
                });
            }
            TrainingMode::FreeformMicroTracking => {
                let angle = self.rng.gen_range(0.0, TAU);
                let speed = self.rng.gen_range(0.9, 2.2);
                let desired = vec2(angle.cos() * speed, angle.sin() * speed);
                let timer = self.rng.gen_range(0.30, 0.90);
                self.targets.push(Target {
                    pos: vec3(0.0, 1.7, TARGET_PLANE_Z),
                    radius: 0.095, // ~14.5 px diameter @ 1080p, 103° H-FOV
                    vel: desired,
                    desired_vel: desired,
                    change_timer: timer,
                    grid_slot: None,
                    is_highlighted: false,
                });
            }
        }
    }

    fn pick_square_pos(&mut self, avoid_pos: Option<Vec3>) -> Vec3 {
        let (min_b, max_b) = TrainingMode::SquareMicroFlick.arena_bounds();
        let radius = 0.06f32;
        let min_other_dist = 2.6 * radius;
        let min_old_dist = 2.8 * radius;

        for _ in 0..80 {
            let x = self.rng.gen_range(min_b.x, max_b.x);
            let y = self.rng.gen_range(min_b.y, max_b.y);
            let candidate = vec3(x, y, TARGET_PLANE_Z);
            if let Some(old) = avoid_pos {
                if candidate.distance(old) < min_old_dist {
                    continue;
                }
            }
            let overlaps = self
                .targets
                .iter()
                .any(|t| t.pos.distance(candidate) < min_other_dist);
            if !overlaps {
                return candidate;
            }
        }
        vec3(
            self.rng.gen_range(min_b.x, max_b.x),
            self.rng.gen_range(min_b.y, max_b.y),
            TARGET_PLANE_Z,
        )
    }

    fn pick_horizontal_pos(&mut self, avoid_pos: Option<Vec3>) -> Vec3 {
        let (min_b, max_b) = TrainingMode::HorizontalHeadshotFlick.arena_bounds();
        let radius = 0.06f32;
        let min_other_dx = 2.8 * radius;
        let min_old_dx = 3.2 * radius;

        for _ in 0..80 {
            let x = self.rng.gen_range(min_b.x, max_b.x);
            if let Some(old) = avoid_pos {
                if (x - old.x).abs() < min_old_dx {
                    continue;
                }
            }
            let overlaps = self
                .targets
                .iter()
                .any(|t| (t.pos.x - x).abs() < min_other_dx);
            if !overlaps {
                return vec3(x, EYE_HEIGHT, TARGET_PLANE_Z);
            }
        }
        vec3(
            self.rng.gen_range(min_b.x, max_b.x),
            EYE_HEIGHT,
            TARGET_PLANE_Z,
        )
    }

    fn pick_grid_slot(&mut self, avoid_slot: Option<usize>) -> usize {
        let total = GRID_COLS * GRID_ROWS;
        let mut free = Vec::with_capacity(total);
        for slot in 0..total {
            if Some(slot) == avoid_slot {
                continue;
            }
            let occupied = self.targets.iter().any(|t| t.grid_slot == Some(slot));
            if !occupied {
                free.push(slot);
            }
        }
        if free.is_empty() {
            self.rng.gen_usize(total)
        } else {
            free[self.rng.gen_usize(free.len())]
        }
    }

    fn respawn_target(&mut self, index: usize) {
        let old_pos = self.targets[index].pos;
        let old_slot = self.targets[index].grid_slot;

        // Temporarily move target far away so overlap checks ignore the replaced slot/pos
        self.targets[index].pos = vec3(9999.0, 9999.0, TARGET_PLANE_Z);
        self.targets[index].grid_slot = None;

        match self.mode {
            TrainingMode::SquareMicroFlick => {
                self.targets[index].pos = self.pick_square_pos(Some(old_pos));
            }
            TrainingMode::HorizontalHeadshotFlick => {
                self.targets[index].pos = self.pick_horizontal_pos(Some(old_pos));
            }
            TrainingMode::Gridshot => {
                let slot = self.pick_grid_slot(old_slot);
                self.targets[index].grid_slot = Some(slot);
                self.targets[index].pos = grid_slot_position(slot);
            }
            TrainingMode::HorizontalMicroTracking | TrainingMode::FreeformMicroTracking => {
                self.targets[index].pos = old_pos;
            }
        }
    }

    fn update_moving_targets(&mut self, dt: f32) {
        let (min_b, max_b) = self.mode.arena_bounds();

        match self.mode {
            TrainingMode::HorizontalMicroTracking => {
                if let Some(target) = self.targets.first_mut() {
                    target.change_timer -= dt;
                    if target.change_timer <= 0.0 {
                        let speed = self.rng.gen_range(1.1, 2.5);
                        let dir = if target.desired_vel.x >= 0.0 {
                            -1.0
                        } else {
                            1.0
                        };
                        target.desired_vel = vec2(speed * dir, 0.0);
                        target.change_timer = self.rng.gen_range(0.22, 0.85);
                    }

                    let blend = (dt * 16.0).min(1.0);
                    target.vel.x += (target.desired_vel.x - target.vel.x) * blend;
                    target.pos.x += target.vel.x * dt;
                    target.pos.y = EYE_HEIGHT;

                    if target.pos.x <= min_b.x {
                        target.pos.x = min_b.x;
                        let speed = target.desired_vel.x.abs().max(1.1);
                        target.desired_vel.x = speed;
                        target.vel.x = target.vel.x.abs().max(speed * 0.6);
                        target.change_timer = self.rng.gen_range(0.22, 0.85);
                    } else if target.pos.x >= max_b.x {
                        target.pos.x = max_b.x;
                        let speed = target.desired_vel.x.abs().max(1.1);
                        target.desired_vel.x = -speed;
                        target.vel.x = -target.vel.x.abs().max(speed * 0.6);
                        target.change_timer = self.rng.gen_range(0.22, 0.85);
                    }
                }
            }
            TrainingMode::FreeformMicroTracking => {
                if let Some(target) = self.targets.first_mut() {
                    target.change_timer -= dt;
                    if target.change_timer <= 0.0 {
                        let angle = self.rng.gen_range(0.0, TAU);
                        let speed = self.rng.gen_range(0.9, 2.2);
                        target.desired_vel = vec2(angle.cos() * speed, angle.sin() * speed);
                        target.change_timer = self.rng.gen_range(0.30, 0.90);
                    }

                    let blend = (dt * 8.0).min(1.0);
                    target.vel += (target.desired_vel - target.vel) * blend;
                    target.pos.x += target.vel.x * dt;
                    target.pos.y += target.vel.y * dt;

                    if target.pos.x <= min_b.x {
                        target.pos.x = min_b.x;
                        target.vel.x = target.vel.x.abs();
                        target.desired_vel.x = target.desired_vel.x.abs();
                    } else if target.pos.x >= max_b.x {
                        target.pos.x = max_b.x;
                        target.vel.x = -target.vel.x.abs();
                        target.desired_vel.x = -target.desired_vel.x.abs();
                    }

                    if target.pos.y <= min_b.y {
                        target.pos.y = min_b.y;
                        target.vel.y = target.vel.y.abs();
                        target.desired_vel.y = target.desired_vel.y.abs();
                    } else if target.pos.y >= max_b.y {
                        target.pos.y = max_b.y;
                        target.vel.y = -target.vel.y.abs();
                        target.desired_vel.y = -target.desired_vel.y.abs();
                    }
                }
            }
            _ => {}
        }
    }

    pub fn update(
        &mut self,
        dt: f32,
        ray_origin: Vec3,
        ray_dir: Vec3,
        lmb_pressed: bool,
        lmb_down: bool,
    ) -> RoundEvents {
        let mut events = RoundEvents::default();

        for target in &mut self.targets {
            target.is_highlighted = false;
        }

        if self.state == RoundState::Finished {
            return events;
        }

        // Compute ray-sphere hit first so Ready only starts after the FIRST HIT
        let closest_hit = self
            .targets
            .iter()
            .enumerate()
            .filter_map(|(idx, t)| {
                ray_sphere_hit(ray_origin, ray_dir, t.pos, t.radius).map(|d| (idx, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx);

        if self.state == RoundState::Ready {
            if self.mode.is_tracking() {
                if lmb_down && closest_hit.is_some() {
                    self.state = RoundState::Active;
                    // Register the opening on-target tick immediately
                    self.track_tick_accum = TRACK_TICK_SECS;
                }
            } else if lmb_pressed && closest_hit.is_some() {
                self.state = RoundState::Active;
            } else {
                // Pre-start misses do not start the timer or affect accuracy/score
                return events;
            }
        }

        if self.state == RoundState::Active {
            if self.mode.is_tracking() {
                if let Some(hit_idx) = closest_hit {
                    if lmb_down {
                        self.targets[hit_idx].is_highlighted = true;
                    }
                }

                if lmb_down {
                    self.track_tick_accum += dt;
                    let on_target = closest_hit.is_some();
                    while self.track_tick_accum >= TRACK_TICK_SECS {
                        self.track_tick_accum -= TRACK_TICK_SECS;
                        self.shots += 1;
                        if on_target {
                            self.hits += 1;
                            self.score += 10;
                        }
                    }

                    if on_target {
                        self.track_audio_accum += dt;
                        if self.track_audio_accum >= TRACK_AUDIO_INTERVAL_SECS {
                            self.track_audio_accum -= TRACK_AUDIO_INTERVAL_SECS;
                            events.track_tick = true;
                        }
                    } else {
                        self.track_audio_accum = 0.0;
                    }
                } else {
                    self.track_tick_accum = 0.0;
                    self.track_audio_accum = 0.0;
                }

                // Move tracking targets after scoring the frame's opening hit
                self.update_moving_targets(dt);
            } else if lmb_pressed {
                self.shots += 1;
                if let Some(hit_idx) = closest_hit {
                    self.hits += 1;
                    self.score += 100;
                    self.respawn_target(hit_idx);
                    events.hit = true;
                } else {
                    events.miss = true;
                }
            }

            self.time_remaining = (self.time_remaining - dt).max(0.0);
            if self.time_remaining <= 0.0 {
                self.state = RoundState::Finished;
                events.round_finished = Some(ScoreRecord {
                    mode: self.mode.id().to_string(),
                    score: self.score,
                    hits: self.hits,
                    shots: self.shots,
                    accuracy: self.accuracy_pct(),
                    timestamp: unix_timestamp_secs(),
                });
            }
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accuracy_handles_zero_shots() {
        let session = Session::with_seed(TrainingMode::SquareMicroFlick, 42);
        assert_eq!(session.accuracy_pct(), 0.0);
    }

    #[test]
    fn all_modes_spawn_expected_counts_within_bounds() {
        let cases = [
            (TrainingMode::SquareMicroFlick, 3),
            (TrainingMode::HorizontalHeadshotFlick, 3),
            (TrainingMode::Gridshot, 3),
            (TrainingMode::HorizontalMicroTracking, 1),
            (TrainingMode::FreeformMicroTracking, 1),
        ];

        for (mode, expected_count) in cases {
            let session = Session::with_seed(mode, 12345);
            assert_eq!(session.targets.len(), expected_count);
            let (min_b, max_b) = mode.arena_bounds();
            for t in &session.targets {
                assert!(t.pos.x >= min_b.x - 1e-4 && t.pos.x <= max_b.x + 1e-4);
                assert!(t.pos.y >= min_b.y - 1e-4 && t.pos.y <= max_b.y + 1e-4);
                assert!((t.pos.z - TARGET_PLANE_Z).abs() < 1e-4);
                if mode == TrainingMode::HorizontalHeadshotFlick
                    || mode == TrainingMode::HorizontalMicroTracking
                {
                    assert!((t.pos.y - EYE_HEIGHT).abs() < 1e-4);
                }
            }
        }
    }

    #[test]
    fn flick_hit_and_round_completion() {
        let mut session = Session::with_seed(TrainingMode::Gridshot, 99);
        let target_pos = session.targets[0].pos;
        let origin = vec3(0.0, EYE_HEIGHT, 0.0);
        let dir = (target_pos - origin).normalize();

        let ev = session.update(0.016, origin, dir, true, true);
        assert!(ev.hit);
        assert_eq!(session.state, RoundState::Active);
        assert_eq!(session.score, 100);
        assert_eq!(session.hits, 1);
        assert_eq!(session.shots, 1);

        let end_ev = session.update(ROUND_DURATION_SECS, origin, dir, false, false);
        assert_eq!(session.state, RoundState::Finished);
        assert_eq!(session.time_remaining, 0.0);
        let rec = end_ev.round_finished.expect("expected score record");
        assert_eq!(rec.score, 100);
        assert_eq!(rec.mode, "gridshot");
    }

    #[test]
    fn tracking_bounds_clamp_and_continuous_score() {
        let mut session = Session::with_seed(TrainingMode::HorizontalMicroTracking, 7);
        let (min_b, max_b) = TrainingMode::HorizontalMicroTracking.arena_bounds();
        let origin = vec3(0.0, EYE_HEIGHT, 0.0);

        for _ in 0..360 {
            let tpos = session.targets[0].pos;
            let dir = (tpos - origin).normalize();
            let _ = session.update(0.016, origin, dir, false, true);
            let p = session.targets[0].pos;
            assert!(p.x >= min_b.x - 1e-4 && p.x <= max_b.x + 1e-4);
            assert!((p.y - EYE_HEIGHT).abs() < 1e-4);
        }

        assert!(session.score > 0);
        assert!(session.hits > 0);
        assert_eq!(session.hits, session.shots);
    }

    #[test]
    fn micro_modes_match_1080p_pixel_and_screen_ratio_targets() {
        let dist = TARGET_PLANE_Z.abs();
        let half_fov_x = 103.0_f32.to_radians() * 0.5;
        let visible_w = 2.0 * dist * half_fov_x.tan();
        let aspect = 1920.0_f32 / 1080.0_f32;
        let visible_h = visible_w / aspect;
        let px_per_m = 1920.0_f32 / visible_w;

        // Mode 1 & Mode 2: r = 0.06 (~9.16 px diameter on 1080p)
        for mode in [
            TrainingMode::SquareMicroFlick,
            TrainingMode::HorizontalHeadshotFlick,
        ] {
            let session = Session::with_seed(mode, 1);
            assert!((session.targets[0].radius - 0.06).abs() < 1e-6);
            let diam_px = session.targets[0].radius * 2.0 * px_per_m;
            assert!(
                (8.5..=10.0).contains(&diam_px),
                "{:?} diameter {:.2}px outside 8.5..=10.0px",
                mode,
                diam_px
            );
        }

        // Mode 1 box is 0.86 m x 0.86 m (3x smaller than previous 2.60 m square)
        let (min_sq, max_sq) = TrainingMode::SquareMicroFlick.arena_bounds();
        assert!(((max_sq.x - min_sq.x) - 0.86).abs() < 1e-4);
        assert!(((max_sq.y - min_sq.y) - 0.86).abs() < 1e-4);

        // Verify repeated respawns inside the tiny box stay within bounds
        let mut sq = Session::with_seed(TrainingMode::SquareMicroFlick, 77);
        for i in 0..50 {
            sq.respawn_target(i % 3);
            for t in &sq.targets {
                assert!(t.pos.x >= min_sq.x - 1e-4 && t.pos.x <= max_sq.x + 1e-4);
                assert!(t.pos.y >= min_sq.y - 1e-4 && t.pos.y <= max_sq.y + 1e-4);
            }
        }

        // Mode 2 width remains within 10-20% of viewport
        let (min_h, max_h) = TrainingMode::HorizontalHeadshotFlick.arena_bounds();
        let h_w_ratio = (max_h.x - min_h.x) / visible_w;
        assert!((0.10..=0.20).contains(&h_w_ratio));

        // Modes 4 & 5: micro tracking 10-15 px diameter and 10-20% bounds
        let check_track = |mode: TrainingMode, check_height: bool| {
            let session = Session::with_seed(mode, 1);
            let diam_px = session.targets[0].radius * 2.0 * px_per_m;
            assert!(
                (10.0..=15.0).contains(&diam_px),
                "{:?} diameter {:.2}px outside 10..=15px",
                mode,
                diam_px
            );

            let (min_b, max_b) = mode.arena_bounds();
            let w_ratio = (max_b.x - min_b.x) / visible_w;
            assert!(
                (0.10..=0.20).contains(&w_ratio),
                "{:?} width ratio {:.3} outside 0.10..=0.20",
                mode,
                w_ratio
            );

            if check_height {
                let h_ratio = (max_b.y - min_b.y) / visible_h;
                assert!(
                    (0.10..=0.20).contains(&h_ratio),
                    "{:?} height ratio {:.3} outside 0.10..=0.20",
                    mode,
                    h_ratio
                );
            }
        };

        check_track(TrainingMode::HorizontalMicroTracking, false);
        check_track(TrainingMode::FreeformMicroTracking, true);
    }

    #[test]
    fn flick_prestart_misses_do_not_start_or_count() {
        let mut session = Session::with_seed(TrainingMode::SquareMicroFlick, 101);
        let origin = vec3(0.0, EYE_HEIGHT, 0.0);
        // Aim far away from the target box
        let miss_dir = vec3(0.0, 0.0, 1.0);

        for _ in 0..5 {
            let ev = session.update(0.25, origin, miss_dir, true, true);
            assert!(!ev.hit);
            assert!(!ev.miss);
            assert_eq!(session.state, RoundState::Ready);
            assert_eq!(session.time_remaining, ROUND_DURATION_SECS);
            assert_eq!(session.shots, 0);
            assert_eq!(session.hits, 0);
            assert_eq!(session.score, 0);
        }

        // First real hit starts timer & counts cleanly at 100% accuracy
        let hit_dir = (session.targets[0].pos - origin).normalize();
        let ev = session.update(0.016, origin, hit_dir, true, true);
        assert!(ev.hit);
        assert_eq!(session.state, RoundState::Active);
        assert_eq!(session.shots, 1);
        assert_eq!(session.hits, 1);
        assert_eq!(session.score, 100);
        assert!((session.accuracy_pct() - 100.0).abs() < 1e-4);
    }

    #[test]
    fn tracking_prestart_off_target_hold_does_not_start_or_count() {
        let mut session = Session::with_seed(TrainingMode::HorizontalMicroTracking, 202);
        let origin = vec3(0.0, EYE_HEIGHT, 0.0);
        let miss_dir = vec3(0.0, 0.0, 1.0);

        for _ in 0..10 {
            let _ = session.update(0.1, origin, miss_dir, false, true);
            assert_eq!(session.state, RoundState::Ready);
            assert_eq!(session.time_remaining, ROUND_DURATION_SECS);
            assert_eq!(session.shots, 0);
            assert_eq!(session.hits, 0);
            assert_eq!(session.score, 0);
        }

        // Moving crosshair onto target while holding LMB begins round & scores
        let hit_dir = (session.targets[0].pos - origin).normalize();
        let _ = session.update(0.016, origin, hit_dir, false, true);
        assert_eq!(session.state, RoundState::Active);
        assert!(session.hits >= 1);
        assert!(session.shots >= 1);
        assert!(session.score >= 10);
    }
}
