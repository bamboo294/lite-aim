use macroquad::prelude::{
    draw_circle, draw_line, draw_rectangle, draw_rectangle_lines, draw_text, mouse_position,
    screen_height, screen_width, Color, WHITE,
};

use crate::config::{AppConfig, CrosshairStyle, TargetColor};
use crate::crosshair::Crosshair;
use crate::modes::{RoundState, Session};
use crate::storage::ModeStats;
use crate::view::View;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    Outside,
    InsidePanel,
    Resume,
    Hibernate,
    Quit,
    SetColor(TargetColor),
    EditCrosshair,
    ToggleStretch,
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

fn pause_panel_rect() -> ButtonRect {
    let w = screen_width();
    let h = screen_height();
    let panel_w = 640.0;
    let panel_h = 378.0;
    ButtonRect {
        x: (w - panel_w) * 0.5,
        y: (h - panel_h) * 0.5,
        w: panel_w,
        h: panel_h,
    }
}

fn color_swatch_buttons(panel: ButtonRect) -> [(TargetColor, ButtonRect); 4] {
    let start_x = panel.x + 148.0;
    let y = panel.y + 150.0;
    let gap = 10.0;
    let btn_w = 108.0;
    let btn_h = 30.0;
    [
        (
            TargetColor::Default,
            ButtonRect {
                x: start_x,
                y,
                w: btn_w,
                h: btn_h,
            },
        ),
        (
            TargetColor::Yellow,
            ButtonRect {
                x: start_x + (btn_w + gap),
                y,
                w: btn_w,
                h: btn_h,
            },
        ),
        (
            TargetColor::Red,
            ButtonRect {
                x: start_x + 2.0 * (btn_w + gap),
                y,
                w: btn_w,
                h: btn_h,
            },
        ),
        (
            TargetColor::Purple,
            ButtonRect {
                x: start_x + 3.0 * (btn_w + gap),
                y,
                w: btn_w,
                h: btn_h,
            },
        ),
    ]
}

fn settings_buttons(panel: ButtonRect) -> [ButtonRect; 2] {
    [28., 327.].map(|offset| ButtonRect {
        x: panel.x + offset,
        y: panel.y + 193.,
        w: 285.,
        h: 34.,
    })
}

fn pause_action_buttons(panel: ButtonRect) -> (ButtonRect, ButtonRect, ButtonRect) {
    let btn_y = panel.y + 312.0;
    let btn_h = 38.0;
    let gap = 14.0;
    let side_pad = 28.0;
    let btn_w = (panel.w - side_pad * 2.0 - gap * 2.0) / 3.0;

    let resume = ButtonRect {
        x: panel.x + side_pad,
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

pub fn hit_test_pause_menu(mx: f32, my: f32) -> PauseAction {
    let panel = pause_panel_rect();
    let [edit, stretch] = settings_buttons(panel);
    if edit.contains(mx, my) {
        return PauseAction::EditCrosshair;
    }
    if stretch.contains(mx, my) {
        return PauseAction::ToggleStretch;
    }
    for (color, rect) in color_swatch_buttons(panel) {
        if rect.contains(mx, my) {
            return PauseAction::SetColor(color);
        }
    }
    let (resume, hibernate, quit) = pause_action_buttons(panel);
    if resume.contains(mx, my) {
        return PauseAction::Resume;
    }
    if hibernate.contains(mx, my) {
        return PauseAction::Hibernate;
    }
    if quit.contains(mx, my) {
        return PauseAction::Quit;
    }
    if panel.contains(mx, my) {
        PauseAction::InsidePanel
    } else {
        PauseAction::Outside
    }
}

pub fn draw_hibernating_overlay() {
    let w = screen_width();
    let h = screen_height();
    let panel_w = 460.0;
    let panel_h = 78.0;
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
        "ECO SLEEP",
        px + 174.0,
        py + 32.0,
        22.0,
        Color::from_rgba(0, 229, 255, 255),
    );
    draw_text(
        "Click window or Alt+Tab back to resume",
        px + 78.0,
        py + 58.0,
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
    draw_text(label, rect.x + text_offset_x, rect.y + 24.0, 16.0, WHITE);
}

pub fn draw_custom(ch: &Crosshair, cx: f32, cy: f32, [sx, sy]: [f32; 2]) {
    ch.paint(|[x, y, w, h], [r, g, b], alpha| {
        draw_rectangle(
            cx + x * sx,
            cy + y * sy,
            w * sx,
            h * sy,
            Color::from_rgba(r, g, b, (alpha * 255.).round() as u8),
        );
    });
}

// The reticle camera is centered on the shot ray, with one unit per render pixel.
pub fn draw_crosshair(config: &AppConfig, custom: &Crosshair, hitmarker_timer: f32) {
    let (cx, cy) = (0., 0.);
    let style = config.crosshair_style;

    if config.show_crosshair {
        if style == CrosshairStyle::Custom {
            draw_custom(custom, cx, cy, [1.; 2]);
        }
        let outline = Color::from_rgba(0, 0, 0, 220);
        let fg = Color::from_rgba(60, 255, 130, 255);

        if matches!(style, CrosshairStyle::Cross | CrosshairStyle::DotCross) {
            let gap = if style == CrosshairStyle::DotCross {
                4.5
            } else {
                3.0
            };
            let len = 5.5;
            draw_line(cx - gap - len - 1.0, cy, cx - gap + 1.0, cy, 4.0, outline);
            draw_line(cx + gap - 1.0, cy, cx + gap + len + 1.0, cy, 4.0, outline);
            draw_line(cx, cy - gap - len - 1.0, cx, cy - gap + 1.0, 4.0, outline);
            draw_line(cx, cy + gap - 1.0, cx, cy + gap + len + 1.0, 4.0, outline);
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
    view: View,
) {
    let w = screen_width();
    let h = screen_height();

    // Ultra-clean live HUD: ONLY Time | Score | Accuracy while actively training
    if cursor_locked && session.state != RoundState::Finished {
        let pill_w = 340.0;
        let pill_h = 34.0;
        let px = (w - pill_w) * 0.5;
        let py = 10.0;

        draw_rectangle(px, py, pill_w, pill_h, Color::from_rgba(12, 15, 20, 175));
        draw_rectangle_lines(
            px,
            py,
            pill_w,
            pill_h,
            1.0,
            Color::from_rgba(65, 80, 100, 130),
        );

        let time_col = if session.state == RoundState::Active {
            Color::from_rgba(240, 248, 255, 255)
        } else {
            Color::from_rgba(175, 195, 220, 255)
        };
        draw_text(
            &format!("{:.1}s", session.time_remaining),
            px + 26.0,
            py + 23.0,
            21.0,
            time_col,
        );
        draw_text(
            &format!("{}", session.score),
            px + 148.0,
            py + 23.0,
            21.0,
            WHITE,
        );
        draw_text(
            &format!("{:.1}%", session.accuracy_pct()),
            px + 250.0,
            py + 23.0,
            21.0,
            Color::from_rgba(120, 240, 170, 255),
        );
        return;
    }

    // Round finished overlay
    if cursor_locked && session.state == RoundState::Finished {
        let panel_w = 400.0;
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
            px + 104.0,
            py + 36.0,
            26.0,
            Color::from_rgba(0, 229, 255, 255),
        );
        draw_text(
            &format!("Score:      {}", session.score),
            px + 48.0,
            py + 76.0,
            22.0,
            WHITE,
        );
        draw_text(
            &format!(
                "Accuracy:   {:.1}%  ({}/{})",
                session.accuracy_pct(),
                session.hits,
                session.shots
            ),
            px + 48.0,
            py + 106.0,
            19.0,
            Color::from_rgba(220, 230, 240, 255),
        );
        draw_text(
            &format!("High:       {}", stats.high_score),
            px + 48.0,
            py + 136.0,
            19.0,
            Color::from_rgba(100, 245, 155, 255),
        );
        draw_text(
            &format!("Average:    {:.0}  ({} runs)", stats.avg_score, stats.runs),
            px + 48.0,
            py + 164.0,
            19.0,
            Color::from_rgba(165, 215, 245, 255),
        );
        draw_text(
            "[R] Play Again    |    [ESC] Menu",
            px + 78.0,
            py + 204.0,
            17.0,
            Color::from_rgba(255, 200, 110, 255),
        );
        return;
    }

    // Full Menu / Pause Overlay (all settings, stats, telemetry & controls live here)
    let panel = pause_panel_rect();
    let (resume_btn, sleep_btn, quit_btn) = pause_action_buttons(panel);
    let (mx, my) = mouse_position();

    draw_rectangle(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        Color::from_rgba(12, 16, 22, 242),
    );
    draw_rectangle_lines(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        1.5,
        Color::from_rgba(255, 185, 70, 220),
    );

    draw_text(
        "MENU — PAUSED",
        panel.x + 234.0,
        panel.y + 34.0,
        24.0,
        Color::from_rgba(255, 200, 110, 255),
    );

    draw_text(
        &format!(
            "[{}] {}   |   High: {}   |   Avg: {:.0} ({} runs)",
            session.mode.number(),
            session.mode.display_name(),
            stats.high_score,
            stats.avg_score,
            stats.runs
        ),
        panel.x + 28.0,
        panel.y + 68.0,
        16.0,
        Color::from_rgba(165, 215, 245, 255),
    );

    draw_text(
        &format!(
            "Sens: {:.2}  |  DPI: {}  |  eDPI: {:.0}  |  {:.1} cm/360  |  FOV: {:.0}°/{:.1}°",
            config.sensitivity,
            config.mouse_dpi,
            config.edpi(),
            config.cm_per_360(),
            view.hfov_deg,
            view.vfov.to_degrees()
        ),
        panel.x + 28.0,
        panel.y + 96.0,
        16.0,
        WHITE,
    );

    let raw_label = if raw_input_active {
        format!("RAW ON ({}Hz)", polling_hz)
    } else {
        "RAW FALLBACK".to_string()
    };
    draw_text(
        &format!(
            "FPS: {:.0} [{}]  |  {}  |  Cross: {} ({})  |  Sound: {}",
            fps,
            config.fps_cap.label(),
            raw_label,
            if config.show_crosshair { "ON" } else { "OFF" },
            config.crosshair_style.label(),
            if config.sound_enabled { "ON" } else { "OFF" }
        ),
        panel.x + 28.0,
        panel.y + 124.0,
        15.0,
        if raw_input_active {
            Color::from_rgba(120, 240, 170, 255)
        } else {
            Color::from_rgba(255, 190, 90, 255)
        },
    );

    // Target color picker row
    draw_text(
        "Target Color:",
        panel.x + 28.0,
        panel.y + 170.0,
        16.0,
        Color::from_rgba(215, 225, 235, 255),
    );
    for (color, rect) in color_swatch_buttons(panel) {
        let selected = config.target_color == color;
        let hovered = rect.contains(mx, my);
        let [r, g, b] = color.rgb();

        let fill = if selected {
            Color::from_rgba(40, 52, 68, 245)
        } else if hovered {
            Color::from_rgba(30, 40, 54, 240)
        } else {
            Color::from_rgba(20, 26, 36, 225)
        };
        let border = if selected {
            Color::from_rgba(r, g, b, 255)
        } else {
            Color::from_rgba(70, 85, 105, 180)
        };

        draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if selected { 2.0 } else { 1.0 },
            border,
        );
        draw_circle(
            rect.x + 17.0,
            rect.y + 15.0,
            6.0,
            Color::from_rgba(r, g, b, 255),
        );
        draw_text(color.label(), rect.x + 30.0, rect.y + 20.0, 15.0, WHITE);
    }

    let [edit, stretch] = settings_buttons(panel);
    let label = if config.true_stretch {
        "True Stretch 1600x1080   ON"
    } else {
        "True Stretch 1600x1080   OFF"
    };
    for (rect, text, active) in [
        (edit, "Crosshair  /  Paste (Ctrl+V)", true),
        (stretch, label, config.true_stretch),
    ] {
        draw_button(
            rect,
            text,
            39.,
            if active {
                Color::from_rgba(0, 215, 255, 235)
            } else {
                Color::from_rgba(90, 115, 140, 220)
            },
            Color::from_rgba(20, 36, 50, 245),
            Color::from_rgba(30, 65, 85, 255),
            rect.contains(mx, my),
        );
    }

    // Compact hotkey legend inside Menu only
    draw_text(
        "[1-6] Mode   |   [Up/Dn] Sens (+Shift 0.05)   |   [L/R] DPI   |   [T] Color   |   [R] Reset",
        panel.x + 28.0,
        panel.y + 262.0,
        14.0,
        Color::from_rgba(165, 180, 198, 235),
    );
    draw_text(
        "[C / Shift+C] Crosshair   |   [F] FPS Cap   |   [F11] Fullscreen   |   [M] Mute   |   [Ctrl+Q] Quit",
        panel.x + 28.0,
        panel.y + 286.0,
        14.0,
        Color::from_rgba(165, 180, 198, 235),
    );

    // Bottom action buttons
    draw_button(
        resume_btn,
        "Resume (ESC)",
        38.0,
        Color::from_rgba(70, 235, 145, 225),
        Color::from_rgba(22, 58, 38, 220),
        Color::from_rgba(32, 86, 56, 240),
        resume_btn.contains(mx, my),
    );
    draw_button(
        sleep_btn,
        "Eco Sleep (H)",
        36.0,
        Color::from_rgba(0, 215, 255, 225),
        Color::from_rgba(18, 48, 66, 220),
        Color::from_rgba(28, 72, 98, 240),
        sleep_btn.contains(mx, my),
    );
    draw_button(
        quit_btn,
        "Quit App (Q)",
        40.0,
        Color::from_rgba(255, 95, 95, 225),
        Color::from_rgba(68, 24, 24, 220),
        Color::from_rgba(98, 36, 36, 240),
        quit_btn.contains(mx, my),
    );
}
