use macroquad::prelude::{
    draw_circle, draw_line, draw_rectangle, draw_rectangle_lines, draw_text, mouse_position,
    screen_height, screen_width, Color, WHITE,
};

use crate::config::{AppConfig, CrosshairStyle};
use crate::modes::{RoundState, Session};
use crate::storage::ModeStats;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    None,
    Resume,
    Hibernate,
    Quit,
}

#[derive(Clone, Copy)]
struct ButtonRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl ButtonRect {
    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

fn pause_panel_rect() -> (f32, f32, f32, f32) {
    let w = screen_width();
    let h = screen_height();
    let banner_w = 600.0;
    let banner_h = 200.0;
    let bx = (w - banner_w) * 0.5;
    let by = (h - banner_h) * 0.5;
    (bx, by, banner_w, banner_h)
}

fn pause_buttons() -> (ButtonRect, ButtonRect, ButtonRect) {
    let (bx, by, banner_w, _) = pause_panel_rect();
    let btn_y = by + 132.0;
    let btn_h = 34.0;
    let gap = 14.0;
    let side_pad = 26.0;
    let btn_w = (banner_w - side_pad * 2.0 - gap * 2.0) / 3.0;

    let resume = ButtonRect {
        x: bx + side_pad,
        y: btn_y,
        w: btn_w,
        h: btn_h,
    };
    let hibernate = ButtonRect {
        x: resume.x + btn_w + gap,
        y: btn_y,
        w: btn_w,
        h: btn_h,
    };
    let quit = ButtonRect {
        x: hibernate.x + btn_w + gap,
        y: btn_y,
        w: btn_w,
        h: btn_h,
    };
    (resume, hibernate, quit)
}

pub fn hit_test_pause_buttons(mx: f32, my: f32) -> PauseAction {
    let (resume, hibernate, quit) = pause_buttons();
    if resume.contains(mx, my) {
        PauseAction::Resume
    } else if hibernate.contains(mx, my) {
        PauseAction::Hibernate
    } else if quit.contains(mx, my) {
        PauseAction::Quit
    } else {
        PauseAction::None
    }
}

pub fn draw_hibernating_overlay() {
    let w = screen_width();
    let h = screen_height();
    let panel_w = 500.0;
    let panel_h = 84.0;
    let px = (w - panel_w) * 0.5;
    let py = (h - panel_h) * 0.5;

    draw_rectangle(px, py, panel_w, panel_h, Color::from_rgba(12, 16, 22, 240));
    draw_rectangle_lines(
        px,
        py,
        panel_w,
        panel_h,
        1.5,
        Color::from_rgba(0, 195, 230, 180),
    );
    draw_text(
        "ECO SLEEP — LOW CPU / RAM",
        px + 108.0,
        py + 34.0,
        22.0,
        Color::from_rgba(0, 229, 255, 255),
    );
    draw_text(
        "Click window or Alt+Tab back to resume instantly",
        px + 72.0,
        py + 62.0,
        16.0,
        Color::from_rgba(195, 210, 225, 255),
    );
}

fn draw_button(
    rect: ButtonRect,
    label: &str,
    text_offset_x: f32,
    border: Color,
    fill: Color,
    hover_fill: Color,
    hovered: bool,
) {
    draw_rectangle(
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        if hovered { hover_fill } else { fill },
    );
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.5, border);
    draw_text(label, rect.x + text_offset_x, rect.y + 22.0, 16.0, WHITE);
}

pub fn draw_crosshair(show: bool, style: CrosshairStyle, hitmarker_timer: f32) {
    let cx = screen_width() * 0.5;
    let cy = screen_height() * 0.5;

    if show {
        let outline = Color::from_rgba(0, 0, 0, 220);
        let fg = Color::from_rgba(60, 255, 130, 255);

        if matches!(style, CrosshairStyle::Cross | CrosshairStyle::DotCross) {
            let gap = if style == CrosshairStyle::DotCross {
                4.5
            } else {
                3.0
            };
            let len = 5.5;
            // Outer dark outline strokes
            draw_line(cx - gap - len - 1.0, cy, cx - gap + 1.0, cy, 4.0, outline);
            draw_line(cx + gap - 1.0, cy, cx + gap + len + 1.0, cy, 4.0, outline);
            draw_line(cx, cy - gap - len - 1.0, cx, cy - gap + 1.0, 4.0, outline);
            draw_line(cx, cy + gap - 1.0, cx, cy + gap + len + 1.0, 4.0, outline);
            // Inner bright strokes
            draw_line(cx - gap - len, cy, cx - gap, cy, 2.0, fg);
            draw_line(cx + gap, cy, cx + gap + len, cy, 2.0, fg);
            draw_line(cx, cy - gap - len, cx, cy - gap, 2.0, fg);
            draw_line(cx, cy + gap, cx, cy + gap + len, 2.0, fg);
        }

        if matches!(style, CrosshairStyle::Dot | CrosshairStyle::DotCross) {
            draw_circle(cx, cy, 2.2, outline);
            draw_circle(cx, cy, 1.5, fg);
        }
    }

    // Crisp diagonal hitmarker flash on flick hits (80 ms fade)
    if hitmarker_timer > 0.0 {
        let alpha = ((hitmarker_timer / 0.08).clamp(0.0, 1.0) * 240.0) as u8;
        let hm_col = Color::from_rgba(255, 225, 130, alpha);
        let d0 = 6.0;
        let d1 = 12.0;
        draw_line(cx - d1, cy - d1, cx - d0, cy - d0, 2.0, hm_col);
        draw_line(cx + d0, cy - d0, cx + d1, cy - d1, 2.0, hm_col);
        draw_line(cx - d1, cy + d1, cx - d0, cy + d0, 2.0, hm_col);
        draw_line(cx + d0, cy + d0, cx + d1, cy + d1, 2.0, hm_col);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_hud(
    session: &Session,
    config: &AppConfig,
    stats: ModeStats,
    fps: f32,
    raw_input_active: bool,
    polling_hz: u32,
    cursor_locked: bool,
    vfov_deg: f32,
) {
    let w = screen_width();
    let h = screen_height();

    // Minimalist top status strip
    let bar_h = 56.0;
    draw_rectangle(0.0, 0.0, w, bar_h, Color::from_rgba(12, 15, 20, 215));
    draw_rectangle(0.0, bar_h - 1.0, w, 1.0, Color::from_rgba(55, 70, 90, 180));

    let state_label = match session.state {
        RoundState::Ready => "READY",
        RoundState::Active => "ACTIVE",
        RoundState::Finished => "DONE",
    };
    let state_color = match session.state {
        RoundState::Ready => Color::from_rgba(180, 200, 225, 255),
        RoundState::Active => Color::from_rgba(70, 240, 150, 255),
        RoundState::Finished => Color::from_rgba(255, 175, 70, 255),
    };

    // Left: Mode & Timer
    let mode_text = format!(
        "[{}] {}",
        session.mode.number(),
        session.mode.display_name()
    );
    draw_text(&mode_text, 14.0, 22.0, 18.0, WHITE);

    let time_text = format!("{:.1}s  [{}]", session.time_remaining, state_label);
    draw_text(&time_text, 14.0, 44.0, 16.0, state_color);

    // Center: Score, Accuracy, High/Avg
    let center_x = (w * 0.28).max(265.0);
    let score_text = format!(
        "Score: {}   |   Acc: {:.1}%  ({}/{})",
        session.score,
        session.accuracy_pct(),
        session.hits,
        session.shots
    );
    draw_text(&score_text, center_x, 22.0, 18.0, WHITE);

    let stats_text = format!(
        "High: {}   |   Avg: {:.0}  ({} runs)",
        stats.high_score, stats.avg_score, stats.runs
    );
    draw_text(
        &stats_text,
        center_x,
        44.0,
        15.0,
        Color::from_rgba(165, 215, 245, 255),
    );

    // Right: FPS, Raw Input badge, Sens / cm/360, FOV
    let right_x = (w - 315.0).max(580.0);
    let raw_label = if raw_input_active {
        format!("RAW ON ({}Hz)", polling_hz)
    } else {
        "RAW FALLBACK".to_string()
    };
    let raw_col = if raw_input_active {
        Color::from_rgba(70, 240, 150, 255)
    } else {
        Color::from_rgba(255, 185, 70, 255)
    };

    let fps_text = format!("FPS: {:>4.0} [{}]", fps, config.fps_cap.label());
    draw_text(
        &fps_text,
        right_x,
        22.0,
        16.0,
        Color::from_rgba(215, 225, 235, 255),
    );
    draw_text(&raw_label, right_x + 170.0, 22.0, 15.0, raw_col);

    let cfg_text = format!(
        "Sens: {:.2} ({:.1}cm)  FOV: {:.0}/{:.1}",
        config.sensitivity,
        config.cm_per_360(),
        config.fov_x_deg,
        vfov_deg
    );
    draw_text(
        &cfg_text,
        right_x,
        44.0,
        15.0,
        Color::from_rgba(175, 190, 205, 255),
    );

    // Bottom hotkey hint strip
    let hint = "[1-5] Mode | [Up/Dn] Sens | [L/R] DPI | [C] Cross | [R] Reset | [F] FPS | [F11] Full | [M] Mute | [H] Sleep | [ESC] Pause";
    draw_text(hint, 12.0, h - 10.0, 14.0, Color::from_rgba(145, 160, 178, 220));

    // Round finished overlay
    if session.state == RoundState::Finished {
        let panel_w = 420.0;
        let panel_h = 228.0;
        let px = (w - panel_w) * 0.5;
        let py = (h - panel_h) * 0.5;

        draw_rectangle(px, py, panel_w, panel_h, Color::from_rgba(14, 18, 25, 238));
        draw_rectangle_lines(
            px,
            py,
            panel_w,
            panel_h,
            2.0,
            Color::from_rgba(0, 220, 255, 220),
        );

        draw_text(
            "ROUND COMPLETE",
            px + 114.0,
            py + 36.0,
            26.0,
            Color::from_rgba(0, 229, 255, 255),
        );
        draw_text(
            &format!("Final Score:  {}", session.score),
            px + 42.0,
            py + 76.0,
            22.0,
            WHITE,
        );
        draw_text(
            &format!(
                "Accuracy:     {:.1}%  ({}/{})",
                session.accuracy_pct(),
                session.hits,
                session.shots
            ),
            px + 42.0,
            py + 106.0,
            19.0,
            Color::from_rgba(220, 230, 240, 255),
        );
        draw_text(
            &format!("High Score:   {}", stats.high_score),
            px + 42.0,
            py + 136.0,
            19.0,
            Color::from_rgba(100, 245, 155, 255),
        );
        draw_text(
            &format!("Average:      {:.0}  ({} runs)", stats.avg_score, stats.runs),
            px + 42.0,
            py + 164.0,
            19.0,
            Color::from_rgba(165, 215, 245, 255),
        );
        draw_text(
            "[R] Play Again    |    [1-5] Switch Mode",
            px + 62.0,
            py + 204.0,
            17.0,
            Color::from_rgba(255, 200, 110, 255),
        );
    } else if !cursor_locked {
        // Pause / settings / eco-hibernate / quit overlay
        let (bx, by, banner_w, banner_h) = pause_panel_rect();
        let (resume_btn, sleep_btn, quit_btn) = pause_buttons();
        let (mx, my) = mouse_position();

        draw_rectangle(bx, by, banner_w, banner_h, Color::from_rgba(12, 16, 22, 240));
        draw_rectangle_lines(
            bx,
            by,
            banner_w,
            banner_h,
            1.5,
            Color::from_rgba(255, 185, 70, 225),
        );
        draw_text(
            "PAUSED — CURSOR UNLOCKED",
            bx + 156.0,
            by + 30.0,
            23.0,
            Color::from_rgba(255, 200, 110, 255),
        );
        draw_text(
            &format!(
                "Valorant Sens: {:.2}  |  DPI: {}  |  eDPI: {:.0}  |  {:.1} cm/360",
                config.sensitivity,
                config.mouse_dpi,
                config.edpi(),
                config.cm_per_360()
            ),
            bx + 26.0,
            by + 64.0,
            17.0,
            WHITE,
        );
        draw_text(
            &format!(
                "FOV: {:.0}° H / {:.1}° V  |  Crosshair: {} ({})  |  Sound: {}",
                config.fov_x_deg,
                vfov_deg,
                if config.show_crosshair { "ON" } else { "OFF" },
                config.crosshair_style.label(),
                if config.sound_enabled { "ON" } else { "OFF" }
            ),
            bx + 26.0,
            by + 88.0,
            15.0,
            Color::from_rgba(195, 210, 225, 255),
        );

        let raw_status = if raw_input_active {
            "Win32 WM_INPUT Raw Input: ACTIVE  |  Auto Eco-Sleep on Alt+Tab/Minimize"
        } else {
            "Win32 WM_INPUT Raw Input: FALLBACK MODE  |  Auto Eco-Sleep ON"
        };
        draw_text(
            raw_status,
            bx + 26.0,
            by + 112.0,
            14.0,
            if raw_input_active {
                Color::from_rgba(70, 240, 150, 255)
            } else {
                Color::from_rgba(255, 185, 70, 255)
            },
        );

        draw_button(
            resume_btn,
            "Resume (ESC)",
            34.0,
            Color::from_rgba(70, 235, 145, 225),
            Color::from_rgba(22, 58, 38, 220),
            Color::from_rgba(32, 86, 56, 240),
            resume_btn.contains(mx, my),
        );
        draw_button(
            sleep_btn,
            "Eco Sleep (H)",
            31.0,
            Color::from_rgba(0, 215, 255, 225),
            Color::from_rgba(18, 48, 66, 220),
            Color::from_rgba(28, 72, 98, 240),
            sleep_btn.contains(mx, my),
        );
        draw_button(
            quit_btn,
            "Quit App (Q)",
            34.0,
            Color::from_rgba(255, 95, 95, 225),
            Color::from_rgba(68, 24, 24, 220),
            Color::from_rgba(98, 36, 36, 240),
            quit_btn.contains(mx, my),
        );

        draw_text(
            "[F11] Fullscreen   |   [M] Mute   |   [Ctrl+Q] Force Quit Anytime",
            bx + 94.0,
            by + 186.0,
            14.0,
            Color::from_rgba(175, 190, 205, 235),
        );
    }
}
