#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod audio;
mod camera;
mod config;
mod crosshair;
mod editor;
mod hud;
mod modes;
mod raw_input;
mod storage;
mod view;

use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

use macroquad::camera::Camera2D;
use macroquad::miniquad::conf::{Icon, Platform};
use macroquad::prelude::{
    clear_background, draw_line_3d, draw_mesh, is_key_down, is_key_pressed, is_mouse_button_down,
    is_mouse_button_pressed, mouse_position, next_frame, screen_height, screen_width, set_camera,
    set_cursor_grab, set_default_camera, set_fullscreen, show_mouse, vec2, vec3, Color, Conf,
    KeyCode, Mesh, MouseButton, Vec3, Vertex,
};
use macroquad::texture::{
    draw_texture_ex, render_target_ex, DrawTextureParams, RenderTargetParams,
};
use macroquad::window::screen_dpi_scale;

use audio::AudioBank;
use camera::FpsCamera;
use config::{AppConfig, SENS_STEP, SENS_STEP_FAST, TARGET_PLANE_Z};
use editor::Editor;
use hud::{draw_crosshair, draw_hibernating_overlay, draw_hud, hit_test_pause_menu, PauseAction};
use modes::{Session, TrainingMode, PEEK_WALL_EDGE_X, PEEK_WALL_Z};
use raw_input::{
    center_cursor_in_active_window, is_window_focused, is_window_minimized, minimize_game_window,
    trim_process_working_set, RawInputEngine,
};
use storage::ScoreStore;
use view::View;

#[cfg(windows)]
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(u_period: u32) -> u32;
    fn timeEndPeriod(u_period: u32) -> u32;
}

/// Raises Windows timer resolution to 1 ms while active, and releases it during Eco Sleep.
struct HighResTimerGuard {
    active: bool,
}

impl HighResTimerGuard {
    fn enable() -> Self {
        let mut guard = Self { active: false };
        guard.set_high_res(true);
        guard
    }

    fn set_high_res(&mut self, enabled: bool) {
        if self.active == enabled {
            return;
        }
        #[cfg(windows)]
        unsafe {
            if enabled {
                timeBeginPeriod(1);
            } else {
                timeEndPeriod(1);
            }
        }
        self.active = enabled;
    }
}

impl Drop for HighResTimerGuard {
    fn drop(&mut self) {
        self.set_high_res(false);
    }
}

/// Generates an RGBA icon bitmap matching the embedded `.ico`.
fn generate_rgba_icon(size: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let half = (size as f32 - 1.0) * 0.5;
    let max_r = size as f32 * 0.46;
    let border = (size as f32 * 0.065).max(1.0);
    let ring_w = (size as f32 * 0.042).max(0.8);
    let dot_r = (size as f32 * 0.08).max(1.2);
    let tick_w = (size as f32 * 0.036).max(0.75);

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - half;
            let dy = y as f32 - half;
            let dist = (dx * dx + dy * dy).sqrt();

            let (r, g, b, a) = if dist > max_r {
                (0u8, 0u8, 0u8, 0u8)
            } else if dist > max_r - border {
                (0, 229, 255, 255)
            } else {
                let in_ring = (dist - max_r * 0.58).abs() < ring_w;
                let in_dot = dist < dot_r;
                let on_h = dy.abs() < tick_w && dx.abs() > max_r * 0.25 && dx.abs() < max_r * 0.80;
                let on_v = dx.abs() < tick_w && dy.abs() > max_r * 0.25 && dy.abs() < max_r * 0.80;
                if in_dot {
                    (60, 255, 130, 255)
                } else if in_ring || on_h || on_v {
                    (0, 229, 255, 255)
                } else {
                    (18, 24, 34, 255)
                }
            };

            rgba.push(r);
            rgba.push(g);
            rgba.push(b);
            rgba.push(a);
        }
    }
    rgba
}

fn build_window_icon() -> Icon {
    let small: [u8; 16 * 16 * 4] = generate_rgba_icon(16).try_into().expect("16x16 icon");
    let medium: [u8; 32 * 32 * 4] = generate_rgba_icon(32).try_into().expect("32x32 icon");
    let big: [u8; 64 * 64 * 4] = generate_rgba_icon(64).try_into().expect("64x64 icon");
    Icon { small, medium, big }
}

/// Reusable low-poly UV sphere mesh with baked directional shading multipliers.
/// Zero shaders and zero per-frame allocations.
struct SphereRenderer {
    unit_positions: Vec<Vec3>,
    shades: Vec<f32>,
    mesh: Mesh,
}

impl SphereRenderer {
    fn new(rings: usize, slices: usize) -> Self {
        let light_dir = vec3(0.38, 0.72, 0.58).normalize();
        let mut unit_positions = Vec::with_capacity((rings + 1) * (slices + 1));
        let mut shades = Vec::with_capacity((rings + 1) * (slices + 1));
        let mut vertices = Vec::with_capacity((rings + 1) * (slices + 1));
        let mut indices = Vec::with_capacity(rings * slices * 6);

        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * PI;
            let sin_phi = phi.sin();
            let cos_phi = phi.cos();

            for s in 0..=slices {
                let u = s as f32 / slices as f32;
                let theta = u * TAU;
                let pos = vec3(sin_phi * theta.cos(), cos_phi, sin_phi * theta.sin());

                let ndotl = pos.dot(light_dir).max(0.0);
                let rim = (1.0 - pos.z.abs()).powi(2) * 0.10;
                let shade = (0.48 + 0.48 * ndotl + rim).clamp(0.35, 1.0);

                unit_positions.push(pos);
                shades.push(shade);
                vertices.push(Vertex::new2(
                    pos,
                    vec2(u, v),
                    Color::new(1.0, 1.0, 1.0, 1.0),
                ));
            }
        }

        let stride = slices + 1;
        for r in 0..rings {
            for s in 0..slices {
                let a = (r * stride + s) as u16;
                let b = a + 1;
                let c = ((r + 1) * stride + s) as u16;
                let d = c + 1;

                indices.push(a);
                indices.push(c);
                indices.push(b);

                indices.push(b);
                indices.push(c);
                indices.push(d);
            }
        }

        Self {
            unit_positions,
            shades,
            mesh: Mesh {
                vertices,
                indices,
                texture: None,
            },
        }
    }

    fn draw(&mut self, center: Vec3, radius: f32, base_rgb: [u8; 3]) {
        for i in 0..self.unit_positions.len() {
            let p = self.unit_positions[i];
            let s = self.shades[i];
            let v = &mut self.mesh.vertices[i];
            v.position = center + p * radius;
            v.color = [
                (base_rgb[0] as f32 * s) as u8,
                (base_rgb[1] as f32 * s) as u8,
                (base_rgb[2] as f32 * s) as u8,
                255,
            ];
        }
        draw_mesh(&self.mesh);
    }
}

fn draw_quad_3d(v0: Vec3, v1: Vec3, v2: Vec3, v3: Vec3, color: Color) {
    let uv = vec2(0.0, 0.0);
    let mesh = Mesh {
        vertices: vec![
            Vertex::new2(v0, uv, color),
            Vertex::new2(v1, uv, color),
            Vertex::new2(v2, uv, color),
            Vertex::new2(v3, uv, color),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    };
    draw_mesh(&mesh);
}

fn draw_peek_cover_walls(mode: TrainingMode) {
    let wall_col = Color::from_rgba(26, 32, 42, 255);
    let panel_line = Color::from_rgba(38, 47, 60, 255);
    let edge_x = PEEK_WALL_EDGE_X;
    let z = PEEK_WALL_Z;
    let line_z = z + 0.005;

    // Solid left and right cover walls (Z-buffer clips peeking spheres cleanly per pixel)
    draw_quad_3d(
        vec3(-8.0, 0.0, z),
        vec3(-edge_x, 0.0, z),
        vec3(-edge_x, 5.0, z),
        vec3(-8.0, 5.0, z),
        wall_col,
    );
    draw_quad_3d(
        vec3(edge_x, 0.0, z),
        vec3(8.0, 0.0, z),
        vec3(8.0, 5.0, z),
        vec3(edge_x, 5.0, z),
        wall_col,
    );

    // Subtle vertical panel lines on walls for depth cues
    for x in [-7.0_f32, -6.0, -5.0, -4.0, -3.0, 3.0, 4.0, 5.0, 6.0, 7.0] {
        if x.abs() > edge_x + 0.1 {
            draw_line_3d(vec3(x, 0.0, line_z), vec3(x, 5.0, line_z), panel_line);
        }
    }

    // Muted frame on top, bottom, and opposite wall edge; bright glowing edge on active peek wall
    let (min_b, max_b) = mode.arena_bounds();
    let pad = 0.14;
    let y0 = min_b.y - pad;
    let y1 = max_b.y + pad;
    let muted = Color::from_rgba(65, 82, 102, 200);
    let wall_trim = Color::from_rgba(52, 66, 84, 210);
    let bright_core = Color::from_rgba(170, 250, 255, 255);
    let bright_glow = Color::from_rgba(0, 225, 255, 200);

    // Horizontal spawn-box borders
    draw_line_3d(vec3(-edge_x, y0, line_z), vec3(edge_x, y0, line_z), muted);
    draw_line_3d(vec3(-edge_x, y1, line_z), vec3(edge_x, y1, line_z), muted);

    // Subtle full-height corners
    draw_line_3d(vec3(-edge_x, 0.0, line_z), vec3(-edge_x, 5.0, line_z), wall_trim);
    draw_line_3d(vec3(edge_x, 0.0, line_z), vec3(edge_x, 5.0, line_z), wall_trim);

    let active_x = if mode == TrainingMode::AngleHoldLeft {
        -edge_x
    } else {
        edge_x
    };
    let strip_dir = if mode == TrainingMode::AngleHoldLeft {
        -1.0
    } else {
        1.0
    };
    let strip_z = z + 0.008;

    // Bright peek-side accent strip on the active cover corner
    draw_quad_3d(
        vec3(active_x, y0, strip_z),
        vec3(active_x + strip_dir * 0.032, y0, strip_z),
        vec3(active_x + strip_dir * 0.032, y1, strip_z),
        vec3(active_x, y1, strip_z),
        bright_core,
    );
    draw_quad_3d(
        vec3(active_x + strip_dir * 0.032, y0, strip_z),
        vec3(active_x + strip_dir * 0.075, y0, strip_z),
        vec3(active_x + strip_dir * 0.075, y1, strip_z),
        vec3(active_x + strip_dir * 0.032, y1, strip_z),
        bright_glow,
    );
    draw_line_3d(vec3(active_x, 0.0, strip_z), vec3(active_x, 5.0, strip_z), bright_glow);
}

fn draw_arena(mode: TrainingMode) {
    let floor_line = Color::from_rgba(38, 46, 58, 255);
    let wall_line = Color::from_rgba(34, 42, 54, 255);
    let axis_line = Color::from_rgba(58, 72, 92, 255);
    let frame_line = Color::from_rgba(70, 95, 120, 220);

    for i in -8..=8 {
        let x = i as f32;
        let col = if i == 0 { axis_line } else { floor_line };
        draw_line_3d(vec3(x, 0.0, 2.0), vec3(x, 0.0, -12.0), col);
    }
    for j in -12..=2 {
        let z = j as f32;
        let col = if j == -10 { axis_line } else { floor_line };
        draw_line_3d(vec3(-8.0, 0.0, z), vec3(8.0, 0.0, z), col);
    }

    let wall_z = -12.0;
    for i in -8..=8 {
        let x = i as f32;
        draw_line_3d(vec3(x, 0.0, wall_z), vec3(x, 5.0, wall_z), wall_line);
    }
    for j in 0..=5 {
        let y = j as f32;
        draw_line_3d(vec3(-8.0, y, wall_z), vec3(8.0, y, wall_z), wall_line);
    }

    draw_line_3d(vec3(-8.0, 0.0, 2.0), vec3(-8.0, 0.0, wall_z), axis_line);
    draw_line_3d(vec3(8.0, 0.0, 2.0), vec3(8.0, 0.0, wall_z), axis_line);
    draw_line_3d(vec3(-8.0, 5.0, wall_z), vec3(8.0, 5.0, wall_z), axis_line);
    draw_line_3d(vec3(-8.0, 0.0, wall_z), vec3(-8.0, 5.0, wall_z), axis_line);
    draw_line_3d(vec3(8.0, 0.0, wall_z), vec3(8.0, 5.0, wall_z), axis_line);

    if mode.is_angle_hold() {
        draw_peek_cover_walls(mode);
        return;
    }

    let (min_b, max_b) = mode.arena_bounds();
    let bz = TARGET_PLANE_Z - 0.05;
    let pad = match mode {
        TrainingMode::Gridshot => 0.35,
        TrainingMode::SquareMicroFlick => 0.09,
        _ => 0.14,
    };
    let bl = vec3(min_b.x - pad, min_b.y - pad, bz);
    let br = vec3(max_b.x + pad, min_b.y - pad, bz);
    let tr = vec3(max_b.x + pad, max_b.y + pad, bz);
    let tl = vec3(min_b.x - pad, max_b.y + pad, bz);
    draw_line_3d(bl, br, frame_line);
    draw_line_3d(br, tr, frame_line);
    draw_line_3d(tr, tl, frame_line);
    draw_line_3d(tl, bl, frame_line);
}

fn pace_frame(frame_start: Instant, fps_limit: Option<u32>) {
    let Some(cap) = fps_limit else {
        return;
    };
    let target = Duration::from_secs_f64(1.0 / cap as f64);
    let elapsed = frame_start.elapsed();
    if elapsed >= target {
        return;
    }

    let remaining = target - elapsed;
    if remaining > Duration::from_millis(2) {
        std::thread::sleep(remaining - Duration::from_millis(2));
    }
    while frame_start.elapsed() < target {
        std::hint::spin_loop();
    }
}

fn window_conf() -> Conf {
    let startup_cfg = AppConfig::load();
    Conf {
        window_title: "lite-aim v1.0.0".to_owned(),
        window_width: 1280,
        window_height: 720,
        window_resizable: true,
        fullscreen: startup_cfg.fullscreen,
        high_dpi: true,
        sample_count: 0, // MSAA disabled by default for iGPU performance
        icon: Some(build_window_icon()),
        platform: Platform {
            swap_interval: Some(0), // VSync off for minimal latency & accurate FPS caps
            ..Default::default()
        },
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut timer_guard = HighResTimerGuard::enable();

    let mut config = AppConfig::load();
    let mut custom = config.custom_crosshair().unwrap_or_default();
    let mut editor = None;
    let mut stretch_target = None;

    let raw_input = RawInputEngine::start();
    let mut camera = FpsCamera::default();
    let mut session = Session::new(TrainingMode::SquareMicroFlick);
    let mut store = ScoreStore::load();
    let mut current_stats = store.stats_for_mode(session.mode.id());
    let mut sphere = SphereRenderer::new(14, 20);
    let audio = AudioBank::init().await;

    let mut cursor_locked = true;
    set_cursor_grab(true);
    show_mouse(false);
    raw_input.set_capture(true);
    center_cursor_in_active_window();

    let bg_color = Color::from_rgba(18, 21, 27, 255);

    let mut last_frame = Instant::now();
    let mut smoothed_fps = 0.0f32;
    let mut hibernating = false;
    let mut hitmarker_timer = 0.0f32;

    let mut polling_packets: u64 = 0;
    let mut polling_elapsed = 0.0f32;
    let mut polling_hz: u32 = 0;

    loop {
        let ctrl_held = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if ctrl_held && is_key_pressed(KeyCode::Q) {
            break;
        }

        // Eco Hibernate mode: pause rendering/simulation, release 1ms timer, and trim RAM
        let focused = is_window_focused();
        if !focused {
            if !hibernating {
                hibernating = true;
                cursor_locked = false;
                raw_input.set_capture(false);
                set_cursor_grab(false);
                show_mouse(true);
                timer_guard.set_high_res(false);
                let _ = trim_process_working_set();
            }

            if !is_window_minimized() {
                clear_background(bg_color);
                draw_hibernating_overlay();
            }
            std::thread::sleep(Duration::from_millis(140));
            next_frame().await;
            continue;
        } else if hibernating {
            hibernating = false;
            timer_guard.set_high_res(true);
            last_frame = Instant::now();
            let _ = raw_input.take_delta();
            let _ = raw_input.take_packet_count();
            polling_packets = 0;
            polling_elapsed = 0.0;
        }

        let frame_start = Instant::now();
        let raw_dt = frame_start.duration_since(last_frame).as_secs_f32();
        last_frame = frame_start;
        let sim_dt = raw_dt.clamp(0.0, 0.05);

        if raw_dt > 0.000_01 {
            let inst_fps = 1.0 / raw_dt;
            smoothed_fps = if smoothed_fps == 0.0 {
                inst_fps
            } else {
                smoothed_fps * 0.92 + inst_fps * 0.08
            };
        }

        if hitmarker_timer > 0.0 {
            hitmarker_timer = (hitmarker_timer - raw_dt).max(0.0);
        }

        let mut resumed_this_frame = false;
        let mut config_dirty = false;

        // Keep all editor clicks and key presses out of gameplay and menu shortcuts.
        if !cursor_locked && ctrl_held && is_key_pressed(KeyCode::V) && editor.is_none() {
            editor = Some(Editor::new(custom));
        }
        if let Some(panel) = &mut editor {
            clear_background(bg_color);
            let view = View::new(
                config.fov_x_deg,
                screen_width(),
                screen_height(),
                screen_dpi_scale(),
                config.true_stretch,
            );
            match panel.draw(ctrl_held, view) {
                editor::Action::Editing => {}
                editor::Action::Cancel => editor = None,
                editor::Action::Apply(ch) => {
                    custom = ch;
                    config.apply_crosshair(ch);
                    if let Err(err) = config.save() {
                        eprintln!("warn: failed to save config.json: {err}");
                    }
                    editor = None;
                }
            }
            pace_frame(frame_start, Some(90));
            next_frame().await;
            continue;
        }

        if is_key_pressed(KeyCode::Escape) {
            cursor_locked = !cursor_locked;
            raw_input.set_capture(cursor_locked);
            set_cursor_grab(cursor_locked);
            show_mouse(!cursor_locked);
            if cursor_locked {
                center_cursor_in_active_window();
            }
            resumed_this_frame = cursor_locked;
        }

        if !cursor_locked {
            if is_key_pressed(KeyCode::Q) {
                break;
            }
            if is_key_pressed(KeyCode::H) {
                minimize_game_window();
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                let (mx, my) = mouse_position();
                match hit_test_pause_menu(mx, my) {
                    PauseAction::Quit => break,
                    PauseAction::Hibernate => {
                        minimize_game_window();
                    }
                    PauseAction::SetColor(color) => {
                        config.target_color = color;
                        config_dirty = true;
                    }
                    PauseAction::EditCrosshair => editor = Some(Editor::new(custom)),
                    PauseAction::ToggleStretch => {
                        config.true_stretch = !config.true_stretch;
                        config_dirty = true;
                    }
                    PauseAction::InsidePanel => {}
                    PauseAction::Resume | PauseAction::Outside => {
                        cursor_locked = true;
                        raw_input.set_capture(true);
                        set_cursor_grab(true);
                        show_mouse(false);
                        center_cursor_in_active_window();
                        resumed_this_frame = true;
                    }
                }
            }
        }

        let shift_held = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);

        // Mode hotkeys (1-6)
        let mode_keys = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
        ];
        for (idx, key) in mode_keys.iter().enumerate() {
            if is_key_pressed(*key) {
                let next_mode = TrainingMode::from_index(idx);
                session.set_mode(next_mode);
                camera.recenter();
                current_stats = store.stats_for_mode(next_mode.id());
            }
        }

        // Exact Valorant sensitivity tuning (max 2 decimals: 0.01 step / 0.05 with Shift)
        let sens_step = if shift_held {
            SENS_STEP_FAST
        } else {
            SENS_STEP
        };
        if is_key_pressed(KeyCode::Up) {
            config.adjust_sensitivity(sens_step);
            config_dirty = true;
        }
        if is_key_pressed(KeyCode::Down) {
            config.adjust_sensitivity(-sens_step);
            config_dirty = true;
        }

        // DPI tuning for accurate cm/360 and eDPI readouts
        if is_key_pressed(KeyCode::Right) {
            config.adjust_dpi(100);
            config_dirty = true;
        }
        if is_key_pressed(KeyCode::Left) {
            config.adjust_dpi(-100);
            config_dirty = true;
        }

        // Crosshair toggle / style cycle (Shift+C)
        if !ctrl_held && is_key_pressed(KeyCode::C) {
            if shift_held {
                config
                    .crosshair_style
                    .cycle(config.crosshair_code.is_some());
            } else {
                config.show_crosshair = !config.show_crosshair;
            }
            config_dirty = true;
        }

        // Cycle target color (Default / Yellow / Red / Purple)
        if is_key_pressed(KeyCode::T) {
            config.target_color.cycle();
            config_dirty = true;
        }

        // Reset round immediately
        if is_key_pressed(KeyCode::R) {
            session.reset();
            camera.recenter();
        }

        // Cycle FPS cap (Uncapped -> 100 -> 240)
        if is_key_pressed(KeyCode::F) {
            config.fps_cap.cycle();
            config_dirty = true;
        }

        // Toggle borderless fullscreen
        if is_key_pressed(KeyCode::F11) {
            config.fullscreen = !config.fullscreen;
            set_fullscreen(config.fullscreen);
            config_dirty = true;
        }

        // Mute / unmute procedural audio
        if is_key_pressed(KeyCode::M) {
            config.sound_enabled = !config.sound_enabled;
            config_dirty = true;
        }

        if config_dirty {
            if let Err(err) = config.save() {
                eprintln!("warn: failed to save config.json: {err}");
            }
        }

        // Aimlabs-style Raw Input camera look & gameplay update
        if cursor_locked && focused {
            center_cursor_in_active_window();
            let (dx, dy) = raw_input.take_delta();
            polling_packets += raw_input.take_packet_count();
            polling_elapsed += raw_dt;
            if polling_elapsed >= 0.5 {
                polling_hz = (polling_packets as f32 / polling_elapsed).round() as u32;
                polling_packets = 0;
                polling_elapsed = 0.0;
            }

            if !resumed_this_frame && (dx != 0 || dy != 0) {
                camera.apply_raw_counts(dx, dy, config.sensitivity);
            }

            let lmb_pressed = !resumed_this_frame && is_mouse_button_pressed(MouseButton::Left);
            let lmb_down = !resumed_this_frame && is_mouse_button_down(MouseButton::Left);

            let events = session.update(
                sim_dt,
                camera.position,
                camera.forward(),
                lmb_pressed,
                lmb_down,
            );

            if events.hit {
                hitmarker_timer = 0.08;
                if config.sound_enabled {
                    audio.play_hit();
                }
            }
            if events.miss && config.sound_enabled {
                audio.play_miss();
            }
            if events.track_tick && config.sound_enabled {
                audio.play_tick();
            }
            if let Some(record) = events.round_finished {
                if config.sound_enabled {
                    audio.play_round_end();
                }
                store.add_record(record);
                if let Err(err) = store.save() {
                    eprintln!("warn: failed to save score history: {err}");
                }
                current_stats = store.stats_for_mode(session.mode.id());
            }
        }

        // Render 3D scene
        let sw = screen_width();
        let sh = screen_height();
        let view = View::new(
            config.fov_x_deg,
            sw,
            sh,
            screen_dpi_scale(),
            config.true_stretch,
        );
        // The optional framebuffer is entirely local to the game. Window size
        // and the Windows display mode stay unchanged.
        if config.true_stretch {
            stretch_target.get_or_insert_with(|| {
                render_target_ex(
                    view::WIDTH,
                    view::HEIGHT,
                    RenderTargetParams {
                        depth: true,
                        ..Default::default()
                    },
                )
            });
        } else {
            stretch_target = None;
        }
        let mut cam_3d = camera.to_macroquad_camera(view);
        cam_3d.render_target = stretch_target.clone();
        set_camera(&cam_3d);
        clear_background(bg_color);

        draw_arena(session.mode);
        let base_rgb = config.target_color.rgb();
        let hit_rgb = config.target_color.tracking_hit_rgb();
        for target in &session.targets {
            let rgb = if target.is_highlighted {
                hit_rgb
            } else {
                base_rgb
            };
            sphere.draw(target.pos, target.radius, rgb);
        }

        // Center the reticle in the same buffer as the arena. Macroquad flips
        // the 2D Y axis for render textures, while the 3D projection does not.
        let zoom = if config.true_stretch {
            vec2(2. / view::WIDTH as f32, -2. / view::HEIGHT as f32)
        } else {
            vec2(
                2. * view.pixel[0] / sw.max(1.),
                2. * view.pixel[1] / sh.max(1.),
            )
        };
        set_camera(&Camera2D {
            zoom,
            render_target: stretch_target.clone(),
            ..Default::default()
        });
        draw_crosshair(&config, &custom, hitmarker_timer);
        set_default_camera();
        if let Some(rt) = &stretch_target {
            draw_texture_ex(
                &rt.texture,
                0.,
                0.,
                macroquad::prelude::WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(sw, sh)),
                    flip_y: true,
                    ..Default::default()
                },
            );
        }
        // Text and mouse hit testing remain in native window coordinates.
        draw_hud(
            &session,
            &config,
            current_stats,
            smoothed_fps,
            raw_input.is_active(),
            polling_hz,
            cursor_locked,
            view,
        );

        pace_frame(frame_start, config.fps_cap.limit());
        next_frame().await;
    }

    raw_input.set_capture(false);
    drop(raw_input);
    set_cursor_grab(false);
    show_mouse(true);
    drop(timer_guard);
    std::process::exit(0);
}
