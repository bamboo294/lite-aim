use crate::crosshair::{Crosshair, PALETTE};
use crate::hud::draw_custom;
use crate::view::View;
use macroquad::miniquad::window::{clipboard_get, clipboard_set};
use macroquad::prelude::*;

const ACCENT: Color = Color::new(0.19, 0.89, 0.87, 1.);
const DIM: Color = Color::new(0.65, 0.73, 0.81, 1.);
const PANEL: Color = Color::new(0.08, 0.115, 0.16, 1.);
const FIELD: Color = Color::new(0.14, 0.19, 0.25, 1.);
const BG: Color = Color::new(0.044, 0.062, 0.089, 1.);
const WIDTH: f32 = 824.;
const HEIGHT: f32 = 544.;

pub enum Action {
    Editing,
    Apply(Crosshair),
    Cancel,
}

#[derive(Default)]
pub struct Editor {
    draft: Crosshair,
    status: &'static str,
    invalid: bool,
    dragging: Option<(i32, i32)>,
    bright: bool,
}

impl Editor {
    pub fn new(draft: Crosshair) -> Self {
        Self {
            draft,
            status: "Static Primary   /   Edit below or paste a Valorant code.",
            ..Default::default()
        }
    }

    fn paste(&mut self) {
        if let Some(ch) = clipboard_get().as_deref().and_then(Crosshair::parse) {
            self.draft = ch;
            self.status = "Primary loaded. Apply to save.";
            self.invalid = false;
        } else {
            self.status = "Invalid code. Preview unchanged.";
            self.invalid = true;
        }
    }

    pub fn draw(&mut self, ctrl: bool, view: View) -> Action {
        let (w, h) = (screen_width(), screen_height());
        let scale = (w / WIDTH).min(h / HEIGHT).min(1.).max(0.01);
        let origin = vec2((w / scale - WIDTH) * 0.5, (h / scale - HEIGHT) * 0.5);
        let (mx, my) = mouse_position();
        let ui = Ui {
            mouse: vec2(mx, my) / scale - origin,
            click: is_mouse_button_pressed(MouseButton::Left),
        };
        draw_rectangle(0., 0., w, h, Color::new(0., 0., 0., 0.58));
        // Positive zoom on the screen camera keeps Y increasing downwards
        // in the same coordinates as the mouse and all controls.
        set_camera(&Camera2D {
            target: vec2(WIDTH * 0.5, HEIGHT * 0.5),
            zoom: vec2(2. * scale / w.max(1.), 2. * scale / h.max(1.)),
            ..Default::default()
        });
        let action = self.panel(&ui, ctrl, view, scale);
        set_default_camera();
        action
    }

    fn panel(&mut self, ui: &Ui, ctrl: bool, view: View, scale: f32) -> Action {
        if !is_mouse_button_down(MouseButton::Left) {
            self.dragging = None;
        }
        draw_rectangle(0., 0., WIDTH, HEIGHT, BG);
        draw_rectangle(0., 0., WIDTH, 3., ACCENT);
        label("CROSSHAIR", 22., 39., 26., WHITE);
        label("PRIMARY", 177., 38., 16., ACCENT);
        if ui.button(474., 15., 162., "Paste code   Ctrl+V", false)
            || (ctrl && is_key_pressed(KeyCode::V))
        {
            self.paste();
        }
        if ui.button(644., 15., 160., "Copy code   Ctrl+C", false)
            || (ctrl && is_key_pressed(KeyCode::C))
        {
            clipboard_set(&self.draft.code());
            self.status = "Static Primary code copied.";
            self.invalid = false;
        }

        let previous = self.draft;
        let ch = &mut self.draft;
        let [r, g, b] = ch.color_rgb();
        draw_rectangle(20., 60., 252., 140., PANEL);
        label(
            &format!("COLOR      #{r:02X}{g:02X}{b:02X}"),
            34.,
            82.,
            16.,
            WHITE,
        );
        for (i, [r, g, b]) in PALETTE.into_iter().enumerate() {
            let x = 34. + i as f32 * 28.;
            let hovered = ui.over(x, 91., 23., 20.);
            draw_rectangle(x, 91., 23., 20., Color::from_rgba(r, g, b, 255));
            if ch.color == i as u8 || hovered {
                draw_rectangle(x, 114., 23., 2., if hovered { WHITE } else { ACCENT });
            }
            if hovered && ui.click {
                ch.color = i as u8;
            }
        }
        let mut rgb = ch.color_rgb();
        for (i, name) in ["R", "G", "B"].iter().enumerate() {
            let y = 130. + i as f32 * 25.;
            label(name, 34., y + 5., 15., DIM);
            label(&rgb[i].to_string(), 222., y + 5., 15., WHITE);
            if let Some(n) = ui.slider(56., y, 152., rgb[i] as f32, 0., 255., &mut self.dragging) {
                rgb[i] = n as u8;
                ch.color = 8;
                ch.rgb = rgb;
            }
        }

        for (column, title) in ["DOT & OUTLINE", "INNER LINES", "OUTER LINES"]
            .into_iter()
            .enumerate()
        {
            let x = 20. + column as f32 * 266.;
            draw_rectangle(x, 212., 252., 267., PANEL);
            label(title, x + 14., 239., 17., ACCENT);
            let mut rows = Rows {
                ui,
                drag: &mut self.dragging,
                x: x + 14.,
                y: 267.,
            };
            if column == 0 {
                rows.toggle("Center dot", &mut ch.dot);
                rows.integer("Dot size", &mut ch.size, 1, 6);
                rows.opacity("Opacity", &mut ch.dot_opacity);
                rows.y += 14.;
                rows.toggle("Outlines", &mut ch.outline);
                rows.integer("Thickness", &mut ch.border, 1, 6);
                rows.opacity("Opacity", &mut ch.outline_opacity);
            } else {
                let line = &mut ch.lines[column - 1];
                rows.toggle("Show lines", &mut line.enabled);
                rows.opacity("Opacity", &mut line.opacity);
                rows.integer(
                    "Length",
                    &mut line.length,
                    0,
                    if column == 1 { 20 } else { 10 },
                );
                rows.toggle("Split H / V", &mut line.split);
                if line.split {
                    rows.integer(
                        "Vertical",
                        &mut line.vertical,
                        0,
                        if column == 1 { 20 } else { 10 },
                    );
                } else {
                    label("Vertical linked", x + 14., rows.y + 5., 15., DIM);
                    rows.y += 32.;
                }
                rows.integer("Thickness", &mut line.width, 0, 10);
                rows.integer(
                    "Offset",
                    &mut line.gap,
                    0,
                    if column == 1 { 20 } else { 40 },
                );
            }
        }
        if previous != *ch {
            self.invalid = false;
            self.status = "Preview updated. Apply to save.";
        }

        let field = if self.bright {
            Color::new(0.76, 0.72, 0.64, 1.)
        } else {
            Color::new(0.14, 0.18, 0.22, 1.)
        };
        let ink = if self.bright { BG } else { DIM };
        let [sx, sy] = view.pixel;
        // Keep long or unusually stretched arms inside the preview.
        let factor = (sx / sy).clamp(0.5, 2.);
        let extent = ch
            .lines
            .iter()
            .filter(|l| l.enabled)
            .map(|l| l.gap + l.length.max(if l.split { l.vertical } else { 0 }))
            .max()
            .unwrap_or(3) as f32
            + ch.border as f32;
        let zoom = (54. / extent).min(4.);
        for (i, (name, pixel)) in [
            ("IN GAME", [sx / scale, sy / scale]),
            ("DETAIL", [zoom * factor, zoom]),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 286. + i as f32 * 261.;
            draw_rectangle(x, 60., 257., 140., field);
            label(name, x + 12., 81., 14., ink);
            draw_custom(ch, x + 128., 130., pixel);
            if ui.click && ui.over(x, 60., 257., 140.) {
                self.bright = !self.bright;
            }
        }
        label("Click preview to change background", 299., 191., 13., ink);
        label(
            self.status,
            20.,
            516.,
            16.,
            if self.invalid {
                Color::new(1., 0.46, 0.4, 1.)
            } else {
                DIM
            },
        );
        if ui.button(500., 493., 142., "Cancel   Esc", false) || is_key_pressed(KeyCode::Escape) {
            return Action::Cancel;
        }
        if (ui.button(652., 493., 152., "Apply   Enter", !self.invalid)
            || is_key_pressed(KeyCode::Enter))
            && !self.invalid
        {
            return Action::Apply(*ch);
        }
        Action::Editing
    }
}

fn label(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text(text, x, y, size, color);
}

struct Ui {
    mouse: Vec2,
    click: bool,
}

impl Ui {
    fn over(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        Rect::new(x, y, w, h).contains(self.mouse)
    }
    fn button(&self, x: f32, y: f32, w: f32, text: &str, active: bool) -> bool {
        let over = self.over(x, y, w, 34.);
        draw_rectangle(x, y, w, 34., if active { ACCENT } else { FIELD });
        if over {
            draw_rectangle_lines(x, y, w, 34., 3., WHITE);
        }
        let width = measure_text(text, None, 17, 1.).width;
        label(
            text,
            x + (w - width) / 2.,
            y + 23.,
            17.,
            if active { BG } else { WHITE },
        );
        over && self.click
    }
    #[allow(clippy::too_many_arguments)]
    fn slider(
        &self,
        x: f32,
        y: f32,
        w: f32,
        value: f32,
        min: f32,
        max: f32,
        drag: &mut Option<(i32, i32)>,
    ) -> Option<f32> {
        let id = (x as i32, y as i32);
        let over = self.over(x - 4., y - 10., w + 8., 20.);
        if over && self.click {
            *drag = Some(id);
        }
        let active = *drag == Some(id);
        let t = ((value - min) / (max - min)).clamp(0., 1.);
        draw_rectangle(x, y - 2., w, 4., FIELD);
        draw_rectangle(x, y - 2., w * t, 4., ACCENT);
        draw_circle(x + w * t, y, if active || over { 6. } else { 4. }, WHITE);
        if active {
            Some((min + ((self.mouse.x - x) / w).clamp(0., 1.) * (max - min)).round())
        } else if over && mouse_wheel().1 != 0. {
            Some((value + mouse_wheel().1.signum()).clamp(min, max))
        } else {
            None
        }
    }
}

struct Rows<'a> {
    ui: &'a Ui,
    drag: &'a mut Option<(i32, i32)>,
    x: f32,
    y: f32,
}

impl Rows<'_> {
    fn toggle(&mut self, name: &str, on: &mut bool) {
        label(name, self.x, self.y + 5., 16., WHITE);
        let x = self.x + 180.;
        draw_rectangle(x, self.y - 10., 44., 20., if *on { ACCENT } else { FIELD });
        label(
            if *on { "ON" } else { "OFF" },
            x + 9.,
            self.y + 5.,
            14.,
            if *on { BG } else { WHITE },
        );
        if self.ui.click && self.ui.over(self.x, self.y - 12., 224., 24.) {
            *on = !*on;
        }
        self.y += 32.;
    }
    fn integer(&mut self, name: &str, n: &mut u8, min: u8, max: u8) {
        label(name, self.x, self.y + 5., 16., WHITE);
        label(&n.to_string(), self.x + 194., self.y + 5., 15., DIM);
        if let Some(value) = self.ui.slider(
            self.x + 87.,
            self.y,
            95.,
            *n as f32,
            min as f32,
            max as f32,
            self.drag,
        ) {
            *n = value as u8;
        }
        self.y += 32.;
    }
    fn opacity(&mut self, name: &str, alpha: &mut f32) {
        let mut percent = (*alpha * 100.).round() as u8;
        let old = percent;
        self.integer(name, &mut percent, 0, 100);
        if percent != old {
            *alpha = percent as f32 / 100.;
        }
    }
}
