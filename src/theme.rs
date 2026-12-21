// The designer's themes from the 1.8.6 Electron version ("verre" and "classique"), plus a light mode.
use eframe::egui::{self, Color32, CornerRadius, Stroke};

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Theme {
    pub classic: bool,
    pub light: bool,
}

pub struct Palette {
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    pub panel: Color32,
    pub line: Color32,
    pub inset: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub ink: Color32,
    pub ink_text: Color32,
    pub red: Color32,
    pub green: Color32,
    pub radius: u8,
}

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

impl Theme {
    pub fn parse(s: &str) -> Self {
        Theme {
            classic: s.contains("classique"),
            light: s.contains("light"),
        }
    }

    pub fn serialize(self) -> String {
        format!(
            "{} {}",
            if self.classic { "classique" } else { "verre" },
            if self.light { "light" } else { "dark" }
        )
    }

    pub fn palette(self) -> Palette {
        // shortcut: egui has no backdrop blur, the glass is approximated with flat translucent-looking fills.
        let mut p = if self.light {
            Palette {
                bg_top: rgb(0xEEF0F5),
                bg_bottom: rgb(0xE4E5EA),
                panel: rgb(0xFBFBFD),
                line: rgb(0xD6D7DE),
                inset: rgb(0xEFEFF3),
                hover: rgb(0xE5E5EB),
                text: rgb(0x1D1D1F),
                weak: rgb(0x6E6E76),
                ink: rgb(0x1D1D1F),
                ink_text: rgb(0xF5F5F7),
                red: rgb(0xC9302C),
                green: rgb(0x1B8A34),
                radius: 12,
            }
        } else {
            Palette {
                bg_top: rgb(0x111216),
                bg_bottom: rgb(0x0A0B0D),
                panel: rgb(0x1C1D22),
                line: rgb(0x2E2F35),
                inset: rgb(0x121317),
                hover: rgb(0x2B2C32),
                text: rgb(0xF5F5F7),
                weak: rgb(0x8A8A91),
                ink: rgb(0xF5F5F7),
                ink_text: rgb(0x1D1D1F),
                red: rgb(0xFF6961),
                green: rgb(0x32D74B),
                radius: 12,
            }
        };
        if self.classic {
            p.radius = 4;
            p.ink = rgb(0xFF6C0E);
            p.ink_text = Color32::WHITE;
            if !self.light {
                (p.bg_top, p.bg_bottom, p.panel) = (rgb(0x1B1B1B), rgb(0x1B1B1B), rgb(0x2A2A2A));
                (p.inset, p.hover, p.line) = (rgb(0x1B1B1B), rgb(0x3B3B3B), rgb(0x3B3B3B));
            }
        }
        p
    }

    pub fn apply(self, ctx: &egui::Context) {
        let p = self.palette();
        ctx.set_theme(if self.light {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        });
        let mut v = if self.light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        v.panel_fill = p.bg_bottom;
        v.window_fill = p.panel;
        v.window_stroke = Stroke::new(1.0, p.line);
        v.extreme_bg_color = p.inset;
        v.text_edit_bg_color = Some(p.inset);
        v.weak_text_color = Some(p.weak);
        v.selection.bg_fill = p.hover;
        v.selection.stroke = Stroke::new(1.0, p.text);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(p.radius);
            w.fg_stroke.color = p.text;
        }
        v.widgets.noninteractive.bg_stroke.color = p.line;
        v.widgets.inactive.weak_bg_fill = p.inset;
        v.widgets.hovered.weak_bg_fill = p.hover;
        v.widgets.active.weak_bg_fill = p.hover;
        ctx.set_visuals(v);
    }
}

// vertical gradient behind the panels
pub fn background(painter: &egui::Painter, r: egui::Rect, p: &Palette) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), p.bg_top);
    m.colored_vertex(r.right_top(), p.bg_top);
    m.colored_vertex(r.right_bottom(), p.bg_bottom);
    m.colored_vertex(r.left_bottom(), p.bg_bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    painter.add(m);
}

// grayscale watermark, as on the Electron home page
pub fn dragon(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let i = eframe::icon_data::from_png_bytes(include_bytes!("assets/dragon.png")).ok()?;
    let mut px = i.rgba;
    for c in px.as_chunks_mut::<4>().0 {
        let g = ((c[0] as u32 * 30 + c[1] as u32 * 59 + c[2] as u32 * 11) / 100) as u8;
        c[..3].fill(g);
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &px);
    Some(ctx.load_texture("dragon", img, egui::TextureOptions::LINEAR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_roundtrip() {
        for classic in [false, true] {
            for light in [false, true] {
                let t = Theme { classic, light };
                assert_eq!(Theme::parse(&t.serialize()), t);
            }
        }
        assert_eq!(Theme::parse(""), Theme::default());
    }
}
