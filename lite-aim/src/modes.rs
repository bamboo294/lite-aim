use std::time::{SystemTime, UNIX_EPOCH};

use macroquad::prelude::{vec2, vec3, Vec2, Vec3};

use crate::camera::ray_sphere_hit;
use crate::config::{EYE_HEIGHT, ROUND_DURATION_SECS, TARGET_PLANE_Z};
use crate::storage::ScoreRecord;

const TRACK_TICK_SECS: f32 = 0.01; // 100 Hz fixed tracking scoring tick
const TRACK_AUDIO_INTERVAL_SECS: f32 = 0.10;
const GRID_COLS: usize = 5;
const GRID_ROWS: usize = 4;

pub const PEEK_LANE_HALF_W: f32 = 1.60;
pub const PEEK_TARGET_RADIUS: f32 = 0.06; // ~9.2 px diameter @ 1080p, 103° H-FOV
pub const PEEK_WALL_Z: f32 = TARGET_PLANE_Z + 0.10; // -9.90, cleanly in front of target sphere front
pub const PEEK_WALL_EDGE_X: f32 = PEEK_LANE_HALF_W * 0.990; // Exact camera sightline to ±PEEK_LANE_HALF_W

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
    AngleHoldLeft,
    AngleHoldRight,
}

impl TrainingMode {
    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::SquareMicroFlick,
            1 => Self::HorizontalHeadshotFlick,
            2 => Self::Gridshot,
            3 => Self::HorizontalMicroTracking,
            4 => Self::AngleHoldLeft,
            5 => Self::AngleHoldRight,
            _ => Self::SquareMicroFlick,
        }
    }

    pub fn number(self) -> u8 {
        match self {
            Self::SquareMicroFlick => 1,
            Self::HorizontalHeadshotFlick => 2,
            Self::Gridshot => 3,
            Self::HorizontalMicroTracking => 4,
            Self::AngleHoldLeft => 5,
            Self::AngleHoldRight => 6,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::SquareMicroFlick => "square_micro_flick",
            Self::HorizontalHeadshotFlick => "horizontal_headshot_flick",
            Self::Gridshot => "gridshot",
            Self::HorizontalMicroTracking => "horizontal_micro_tracking",
            Self::AngleHoldLeft => "angle_hold_left",
            Self::AngleHoldRight => "angle_hold_right",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::SquareMicroFlick => "Square Micro-flick",
            Self::HorizontalHeadshotFlick => "Horizontal Headshot Flick",
            Self::Gridshot => "Gridshot",
            Self::HorizontalMicroTracking => "Horizontal Micro-tracking",
            Self::AngleHoldLeft => "Angle Hold - Left Peek",
            Self::AngleHoldRight => "Angle Hold - Right Peek",
        }
    }

    pub fn is_tracking(self) -> bool {
        matches!(self, Self::HorizontalMicroTracking)
    }

    pub fn is_angle_hold(self) -> bool {
        matches!(self, Self::AngleHoldLeft | Self::AngleHoldRight)
    }

    /// `+1.0` when peeking from the left wall toward the right, `-1.0` from right toward left.
    pub fn peek_direction(self) -> f32 {
        match self {
            Self::AngleHoldLeft => 1.0,
            Self::AngleHoldRight => -1.0,
            _ => 0.0,
        }
    }

    /// Returns `(min_xy, max_xy)` playfield bounds on the target plane (`z = -10.0`).
    pub fn arena_bounds(self) -> (Vec2, Vec2) {
        match self {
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
            Self::AngleHoldLeft | Self::AngleHoldRight => (
                vec2(-PEEK_LANE_HALF_W, EYE_HEIGHT - 0.18),
                vec2(PEEK_LANE_HALF_W, EYE_HEIGHT + 0.18),
            ),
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

#[derive(Debug, Clone, Copy)]
enum PeekStep {
    MoveTo { target_x: f32, speed: f32 },
    Hold { remaining: f32 },
}

#[derive(Debug, Clone)]
struct PeekPlan {
    steps: Vec<PeekStep>,
    step_idx: usize,
    wait_timer: f32,
    /// When `true`, finishing the final exposed hold disappears as a punish (reaction too slow).
    punish_on_finish: bool,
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
    peek_plan: Option<PeekPlan>,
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

#[inline]
fn peek_x(dir: f32, dist_from_wall: f32) -> f32 {
    (-dir * PEEK_LANE_HALF_W) + dir * dist_from_wall
}

#[inline]
fn peek_hidden_x(dir: f32) -> f32 {
    peek_x(dir, -(PEEK_TARGET_RADIUS + 0.04))
}

/// Checks if a camera ray hits either solid cover wall at `z = PEEK_WALL_Z`
/// before reaching the target plane.
pub fn is_ray_occluded_by_peek_wall(origin: Vec3, dir: Vec3) -> bool {
    if dir.z >= -1e-5 {
        return true;
    }
    let t_wall = (PEEK_WALL_Z - origin.z) / dir.z;
    if t_wall < 0.0 {
        return true;
    }
    let wall_x = origin.x + dir.x * t_wall;
    wall_x.abs() > PEEK_WALL_EDGE_X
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
            peek_plan: None,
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
            peek_plan: None,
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
        self.peek_plan = None;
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
        self.peek_plan = None;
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
            TrainingMode::AngleHoldLeft | TrainingMode::AngleHoldRight => {
                let dir = self.mode.peek_direction();
                // Place starter target visibly beside the active peek edge so first hit starts the run
                self.targets.push(Target {
                    pos: vec3(peek_x(dir, 0.28), EYE_HEIGHT, TARGET_PLANE_Z),
                    radius: PEEK_TARGET_RADIUS,
                    vel: Vec2::ZERO,
                    desired_vel: Vec2::ZERO,
                    change_timer: 0.0,
                    grid_slot: None,
                    is_highlighted: false,
                });
            }
        }
    }

    fn queue_next_peek(&mut self) {
        let dir = self.mode.peek_direction();
        if let Some(target) = self.targets.first_mut() {
            target.pos = vec3(peek_hidden_x(dir), EYE_HEIGHT, TARGET_PLANE_Z);
            target.vel = Vec2::ZERO;
        }
        self.peek_plan = Some(self.build_random_peek_plan(dir));
    }

    /// Generates one of 7 realistic long-range Valorant peek patterns.
    ///
    /// At `z = -10.0 m`, angular velocity is capped at `11.0°–13.5°/s` (`1.95–2.38 m/s`)
    /// for peak Ferrari wide swings, matching long-distance Valorant engagements.
    fn build_random_peek_plan(&mut self, dir: f32) -> PeekPlan {
        let hidden = peek_hidden_x(dir);
        let wait_timer = self.rng.gen_range(0.30, 1.05);

        let pattern = self.rng.gen_usize(7);
        let (steps, punish_on_finish) = match pattern {
            // 0. Shoulder / Info Jiggle Peek: peeks partially/tightly out then ducks back behind wall
            0 => {
                let out_dist = self.rng.gen_range(0.09, 0.24);
                let out_speed = self.rng.gen_range(1.55, 1.90);
                let hold = self.rng.gen_range(0.03, 0.08);
                let back_speed = self.rng.gen_range(1.60, 1.95);
                (
                    vec![
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, out_dist),
                            speed: out_speed,
                        },
                        PeekStep::Hold { remaining: hold },
                        PeekStep::MoveTo {
                            target_x: hidden,
                            speed: back_speed,
                        },
                    ],
                    false,
                )
            }
            // 1. Bait Jiggle -> Swing: fakes a shoulder peek, pauses, then swings & stops
            1 => {
                let jiggle_dist = self.rng.gen_range(0.09, 0.20);
                let jiggle_out = self.rng.gen_range(1.60, 1.95);
                let jiggle_back = self.rng.gen_range(1.65, 2.00);
                let pause = self.rng.gen_range(0.16, 0.34);
                let swing_dist = self.rng.gen_range(0.55, 1.25);
                let swing_speed = self.rng.gen_range(1.85, 2.25);
                let hold = self.rng.gen_range(0.28, 0.48);
                (
                    vec![
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, jiggle_dist),
                            speed: jiggle_out,
                        },
                        PeekStep::MoveTo {
                            target_x: hidden,
                            speed: jiggle_back,
                        },
                        PeekStep::Hold { remaining: pause },
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, swing_dist),
                            speed: swing_speed,
                        },
                        PeekStep::Hold { remaining: hold },
                    ],
                    true,
                )
            }
            // 2. Counter-Strafe Peek & Stop: swings out, dead-stops to shoot; disappears if too slow
            2 => {
                let stop_dist = self.rng.gen_range(0.22, 0.85);
                let speed = self.rng.gen_range(1.50, 1.90);
                let hold = self.rng.gen_range(0.28, 0.52);
                (
                    vec![
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, stop_dist),
                            speed,
                        },
                        PeekStep::Hold { remaining: hold },
                    ],
                    true,
                )
            }
            // 3. Stutter / Slice-the-Pie Peek: peeks, pauses briefly, then steps wider or retreats
            3 => {
                let d1 = self.rng.gen_range(0.22, 0.50);
                let s1 = self.rng.gen_range(1.40, 1.80);
                let h1 = self.rng.gen_range(0.18, 0.36);
                if self.rng.next_f32() < 0.5 {
                    let d2 = self.rng.gen_range(0.75, 1.45);
                    let s2 = self.rng.gen_range(1.60, 2.05);
                    let h2 = self.rng.gen_range(0.24, 0.42);
                    (
                        vec![
                            PeekStep::MoveTo {
                                target_x: peek_x(dir, d1),
                                speed: s1,
                            },
                            PeekStep::Hold { remaining: h1 },
                            PeekStep::MoveTo {
                                target_x: peek_x(dir, d2),
                                speed: s2,
                            },
                            PeekStep::Hold { remaining: h2 },
                        ],
                        true,
                    )
                } else {
                    let back_speed = self.rng.gen_range(1.55, 1.90);
                    (
                        vec![
                            PeekStep::MoveTo {
                                target_x: peek_x(dir, d1),
                                speed: s1,
                            },
                            PeekStep::Hold { remaining: h1 },
                            PeekStep::MoveTo {
                                target_x: hidden,
                                speed: back_speed,
                            },
                        ],
                        false,
                    )
                }
            }
            // 4. Silent Shift-Walk Peek: creeps out slowly (~4.8°–6.7°/s), holds, then retreats
            4 => {
                let walk_dist = self.rng.gen_range(0.28, 0.85);
                let walk_speed = self.rng.gen_range(0.85, 1.18);
                let hold = self.rng.gen_range(0.30, 0.52);
                let back_speed = self.rng.gen_range(1.55, 1.90);
                (
                    vec![
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, walk_dist),
                            speed: walk_speed,
                        },
                        PeekStep::Hold { remaining: hold },
                        PeekStep::MoveTo {
                            target_x: hidden,
                            speed: back_speed,
                        },
                    ],
                    false,
                )
            }
            // 5. Ferrari Wide Swing + Micro-Strafe (peak 11.0°–13.5°/s => 1.95–2.38 m/s)
            5 => {
                let d1 = self.rng.gen_range(0.95, 1.75);
                let s1 = self.rng.gen_range(1.95, 2.38);
                let h1 = self.rng.gen_range(0.24, 0.42);
                let d2 = (d1 - self.rng.gen_range(0.18, 0.38)).max(0.20);
                let s2 = self.rng.gen_range(1.50, 1.85);
                let h2 = self.rng.gen_range(0.22, 0.38);
                (
                    vec![
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, d1),
                            speed: s1,
                        },
                        PeekStep::Hold { remaining: h1 },
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, d2),
                            speed: s2,
                        },
                        PeekStep::Hold { remaining: h2 },
                    ],
                    true,
                )
            }
            // 6. A-D Counter-Strafe Duel: peeks out, stops, counter-strafes left/right, holds
            _ => {
                let d1 = self.rng.gen_range(0.35, 0.90);
                let s1 = self.rng.gen_range(1.65, 2.05);
                let h1 = self.rng.gen_range(0.18, 0.30);
                let shift = self.rng.gen_range(0.25, 0.55);
                let d2 = if self.rng.next_f32() < 0.5 {
                    (d1 + shift).min(1.55)
                } else {
                    (d1 - shift).max(0.18)
                };
                let s2 = self.rng.gen_range(1.60, 1.95);
                let h2 = self.rng.gen_range(0.22, 0.38);
                (
                    vec![
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, d1),
                            speed: s1,
                        },
                        PeekStep::Hold { remaining: h1 },
                        PeekStep::MoveTo {
                            target_x: peek_x(dir, d2),
                            speed: s2,
                        },
                        PeekStep::Hold { remaining: h2 },
                    ],
                    true,
                )
            }
        };

        PeekPlan {
            steps,
            step_idx: 0,
            wait_timer,
            punish_on_finish,
        }
    }

    fn update_angle_hold(&mut self, dt: f32) -> bool {
        let mut timed_out_punish = false;
        let mut finished_plan = false;

        if let (Some(plan), Some(target)) = (self.peek_plan.as_mut(), self.targets.first_mut()) {
            target.pos.y = EYE_HEIGHT;
            target.pos.z = TARGET_PLANE_Z;

            if plan.wait_timer > 0.0 {
                plan.wait_timer = (plan.wait_timer - dt).max(0.0);
                return false;
            }

            let mut rem_dt = dt;
            while rem_dt > 0.0 {
                if plan.step_idx >= plan.steps.len() {
                    finished_plan = true;
                    timed_out_punish = plan.punish_on_finish;
                    break;
                }

                match plan.steps[plan.step_idx] {
                    PeekStep::MoveTo { target_x, speed } => {
                        let diff = target_x - target.pos.x;
                        let step_dist = speed * rem_dt;
                        if diff.abs() <= step_dist {
                            let used_dt = if speed > 1e-5 {
                                diff.abs() / speed
                            } else {
                                0.0
                            };
                            target.pos.x = target_x;
                            rem_dt -= used_dt;
                            plan.step_idx += 1;
                        } else {
                            target.pos.x += diff.signum() * step_dist;
                            target.vel.x = diff.signum() * speed;
                            rem_dt = 0.0;
                        }
                    }
                    PeekStep::Hold { ref mut remaining } => {
                        target.vel.x = 0.0;
                        if *remaining <= rem_dt {
                            rem_dt -= *remaining;
                            *remaining = 0.0;
                            plan.step_idx += 1;
                        } else {
                            *remaining -= rem_dt;
                            rem_dt = 0.0;
                        }
                    }
                }
            }
        }

        if finished_plan {
            self.queue_next_peek();
        }
        timed_out_punish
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
            TrainingMode::HorizontalMicroTracking
            | TrainingMode::AngleHoldLeft
            | TrainingMode::AngleHoldRight => {
                self.targets[index].pos = old_pos;
            }
        }
    }

    fn update_moving_targets(&mut self, dt: f32) {
        let (min_b, max_b) = self.mode.arena_bounds();

        if self.mode == TrainingMode::HorizontalMicroTracking {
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
    }

    pub fn update(
        &mut self,
        dt: f32,
        ray_origin: Vec3,
        ray_dir: Vec3,
        lmb_pressed: bool,
        _lmb_down: bool,
    ) -> RoundEvents {
        let mut events = RoundEvents::default();

        for target in &mut self.targets {
            target.is_highlighted = false;
        }

        if self.state == RoundState::Finished {
            return events;
        }

        // Compute visible ray-sphere hit (cover walls occlude shots in Angle Hold modes)
        let wall_occluded =
            self.mode.is_angle_hold() && is_ray_occluded_by_peek_wall(ray_origin, ray_dir);
        let closest_hit = if wall_occluded {
            None
        } else {
            self.targets
                .iter()
                .enumerate()
                .filter_map(|(idx, t)| {
                    ray_sphere_hit(ray_origin, ray_dir, t.pos, t.radius).map(|d| (idx, d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(idx, _)| idx)
        };

        // Every mode starts strictly after a single left-click hits the target.
        if self.state == RoundState::Ready {
            if lmb_pressed && closest_hit.is_some() {
                self.state = RoundState::Active;
                if self.mode.is_tracking() {
                    self.track_tick_accum = TRACK_TICK_SECS;
                }
            } else {
                return events;
            }
        }

        if self.state == RoundState::Active {
            if self.mode.is_tracking() {
                // Hover tracking: keep crosshair on target without holding mouse button
                let on_target = closest_hit.is_some();
                if let Some(hit_idx) = closest_hit {
                    self.targets[hit_idx].is_highlighted = true;
                }

                self.track_tick_accum += dt;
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

                self.update_moving_targets(dt);
            } else if self.mode.is_angle_hold() {
                if self.peek_plan.is_none() {
                    // Opening starter hit starts the run and queues the first hidden peek
                    if lmb_pressed && closest_hit.is_some() {
                        self.shots += 1;
                        self.hits += 1;
                        self.score += 100;
                        self.queue_next_peek();
                        events.hit = true;
                    }
                } else {
                    let timed_out_punish = self.update_angle_hold(dt);
                    if lmb_pressed {
                        self.shots += 1;
                        if closest_hit.is_some() {
                            self.hits += 1;
                            self.score += 100;
                            self.queue_next_peek();
                            events.hit = true;
                        } else {
                            events.miss = true;
                        }
                    } else if timed_out_punish {
                        events.miss = true;
                    }
                }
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
            (TrainingMode::AngleHoldLeft, 1),
            (TrainingMode::AngleHoldRight, 1),
        ];

        for (mode, expected_count) in cases {
            let session = Session::with_seed(mode, 12345);
            assert_eq!(session.targets.len(), expected_count);
            let (min_b, max_b) = mode.arena_bounds();
            for t in &session.targets {
                assert!(t.pos.x >= min_b.x - 1e-4 && t.pos.x <= max_b.x + 1e-4);
                assert!(t.pos.y >= min_b.y - 1e-4 && t.pos.y <= max_b.y + 1e-4);
                assert!((t.pos.z - TARGET_PLANE_Z).abs() < 1e-4);
                if matches!(
                    mode,
                    TrainingMode::HorizontalHeadshotFlick
                        | TrainingMode::HorizontalMicroTracking
                        | TrainingMode::AngleHoldLeft
                        | TrainingMode::AngleHoldRight
                ) {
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
    fn tracking_hover_single_click_start_no_hold_needed() {
        let mut session = Session::with_seed(TrainingMode::HorizontalMicroTracking, 7);
        let (min_b, max_b) = TrainingMode::HorizontalMicroTracking.arena_bounds();
        let origin = vec3(0.0, EYE_HEIGHT, 0.0);
        let miss_dir = vec3(0.0, 0.0, 1.0);

        // Off-target click does NOT start round
        let _ = session.update(0.016, origin, miss_dir, true, true);
        assert_eq!(session.state, RoundState::Ready);
        assert_eq!(session.shots, 0);

        // Single click on target starts round
        let start_dir = (session.targets[0].pos - origin).normalize();
        let _ = session.update(0.016, origin, start_dir, true, false);
        assert_eq!(session.state, RoundState::Active);
        assert!(session.hits >= 1);

        // Subsequent frames WITHOUT holding mouse button still score continuously when hovering
        for _ in 0..360 {
            let tpos = session.targets[0].pos;
            let dir = (tpos - origin).normalize();
            let _ = session.update(0.016, origin, dir, false, false);
            let p = session.targets[0].pos;
            assert!(p.x >= min_b.x - 1e-4 && p.x <= max_b.x + 1e-4);
            assert!((p.y - EYE_HEIGHT).abs() < 1e-4);
        }

        assert!(session.score > 0);
        assert_eq!(session.hits, session.shots);

        // Hovering off target increments shots without incrementing hits
        let hits_before = session.hits;
        let shots_before = session.shots;
        let _ = session.update(0.05, origin, miss_dir, false, false);
        assert_eq!(session.hits, hits_before);
        assert!(session.shots > shots_before);
    }

    #[test]
    fn micro_modes_match_1080p_pixel_and_screen_ratio_targets() {
        let dist = TARGET_PLANE_Z.abs();
        let half_fov_x = 103.0_f32.to_radians() * 0.5;
        let visible_w = 2.0 * dist * half_fov_x.tan();
        let px_per_m = 1920.0_f32 / visible_w;

        for mode in [
            TrainingMode::SquareMicroFlick,
            TrainingMode::HorizontalHeadshotFlick,
            TrainingMode::AngleHoldLeft,
            TrainingMode::AngleHoldRight,
        ] {
            let session = Session::with_seed(mode, 1);
            assert!((session.targets[0].radius - 0.06).abs() < 1e-6);
            let diam_px = session.targets[0].radius * 2.0 * px_per_m;
            assert!((8.5..=10.0).contains(&diam_px));
        }

        let (min_sq, max_sq) = TrainingMode::SquareMicroFlick.arena_bounds();
        assert!(((max_sq.x - min_sq.x) - 0.86).abs() < 1e-4);
        assert!(((max_sq.y - min_sq.y) - 0.86).abs() < 1e-4);

        let mut sq = Session::with_seed(TrainingMode::SquareMicroFlick, 77);
        for i in 0..50 {
            sq.respawn_target(i % 3);
            for t in &sq.targets {
                assert!(t.pos.x >= min_sq.x - 1e-4 && t.pos.x <= max_sq.x + 1e-4);
                assert!(t.pos.y >= min_sq.y - 1e-4 && t.pos.y <= max_sq.y + 1e-4);
            }
        }

        for mode in [
            TrainingMode::HorizontalMicroTracking,
            TrainingMode::AngleHoldLeft,
            TrainingMode::AngleHoldRight,
        ] {
            let (min_b, max_b) = mode.arena_bounds();
            let w_ratio = (max_b.x - min_b.x) / visible_w;
            assert!((0.10..=0.20).contains(&w_ratio));
        }

        let track = Session::with_seed(TrainingMode::HorizontalMicroTracking, 1);
        let track_diam_px = track.targets[0].radius * 2.0 * px_per_m;
        assert!((10.0..=15.0).contains(&track_diam_px));
    }

    #[test]
    fn flick_prestart_misses_do_not_start_or_count() {
        let mut session = Session::with_seed(TrainingMode::SquareMicroFlick, 101);
        let origin = vec3(0.0, EYE_HEIGHT, 0.0);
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
    fn angle_hold_wall_occlusion_and_peek_cycle() {
        let mut session = Session::with_seed(TrainingMode::AngleHoldLeft, 303);
        let origin = vec3(0.0, EYE_HEIGHT, 0.0);
        let miss_dir = vec3(0.0, 0.0, 1.0);

        // Pre-start miss ignored
        let ev = session.update(0.1, origin, miss_dir, true, false);
        assert!(!ev.hit && !ev.miss);
        assert_eq!(session.state, RoundState::Ready);

        // First hit starts run and hides target behind left cover wall
        let start_dir = (session.targets[0].pos - origin).normalize();
        let ev = session.update(0.016, origin, start_dir, true, false);
        assert!(ev.hit);
        assert_eq!(session.state, RoundState::Active);
        assert_eq!(session.score, 100);
        assert!(session.targets[0].pos.x < -PEEK_LANE_HALF_W);

        // Half-exposed target at x = -PEEK_LANE_HALF_W: hidden half occluded, visible half hittable
        let hidden_dir = (vec3(-PEEK_LANE_HALF_W - 0.04, EYE_HEIGHT, TARGET_PLANE_Z) - origin).normalize();
        let visible_dir = (vec3(-PEEK_LANE_HALF_W + 0.04, EYE_HEIGHT, TARGET_PLANE_Z) - origin).normalize();
        assert!(is_ray_occluded_by_peek_wall(origin, hidden_dir));
        assert!(!is_ray_occluded_by_peek_wall(origin, visible_dir));

        // Advancing time runs peek sequences smoothly at fixed head-height Y
        let mut saw_exposed = false;
        for _ in 0..400 {
            let _ = session.update(0.02, origin, miss_dir, false, false);
            let p = session.targets[0].pos;
            assert!((p.y - EYE_HEIGHT).abs() < 1e-4);
            if p.x > -PEEK_LANE_HALF_W + 0.05 {
                saw_exposed = true;
            }
        }
        assert!(saw_exposed, "expected target to peek out from behind left wall");

        // Symmetric check for right peek starter position
        let right = Session::with_seed(TrainingMode::AngleHoldRight, 404);
        assert!(right.targets[0].pos.x > 0.0 && right.targets[0].pos.x < PEEK_LANE_HALF_W);
    }

    #[test]
    fn angle_hold_speeds_respect_valorant_angular_velocity_cap() {
        let dist = TARGET_PLANE_Z.abs();
        let mut saw_slow_walk = false;
        let mut saw_ferrari_peak = false;

        for mode in [TrainingMode::AngleHoldLeft, TrainingMode::AngleHoldRight] {
            let dir = mode.peek_direction();
            let mut session = Session::with_seed(mode, 9001);

            for _ in 0..250 {
                let plan = session.build_random_peek_plan(dir);
                for step in plan.steps {
                    if let PeekStep::MoveTo { target_x, speed } = step {
                        // Must never exceed ~13.5 deg/s (2.38 m/s at z = -10.0)
                        assert!(
                            speed <= 2.38 + 1e-5,
                            "peek speed {speed:.3} m/s exceeds 2.38 m/s cap"
                        );
                        let deg_per_sec = (speed / dist).atan().to_degrees();
                        assert!(
                            deg_per_sec <= 13.5 + 0.1,
                            "angular speed {deg_per_sec:.2}°/s exceeds 13.5°/s"
                        );
                        if deg_per_sec < 7.5 {
                            saw_slow_walk = true;
                        }
                        if (11.0..=13.6).contains(&deg_per_sec) {
                            saw_ferrari_peak = true;
                        }

                        // No full-cross: target never crosses past the opposite wall
                        if dir > 0.0 {
                            assert!(
                                target_x < PEEK_LANE_HALF_W,
                                "left peek crossed far wall: {target_x}"
                            );
                        } else {
                            assert!(
                                target_x > -PEEK_LANE_HALF_W,
                                "right peek crossed far wall: {target_x}"
                            );
                        }
                    }
                }
            }
        }

        assert!(saw_slow_walk, "expected slow shift-walk peeks (<7.5°/s)");
        assert!(
            saw_ferrari_peak,
            "expected Ferrari wide swings inside 11.0°–13.5°/s"
        );
    }
}
