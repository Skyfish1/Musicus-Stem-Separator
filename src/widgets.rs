use eframe::egui::*;
use std::hash::Hash;
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub const BG: Color32 = rgb(16, 17, 22);
pub const BAR_BG: Color32 = rgb(22, 23, 30);
pub const PANEL: Color32 = rgb(29, 31, 40);
pub const LINE: Color32 = rgb(46, 49, 60);
pub const HOVER: Color32 = rgb(47, 50, 63);
pub const DIM: Color32 = rgb(147, 152, 172);
pub const SOFT: Color32 = rgb(191, 195, 212);
pub const TEXT: Color32 = rgb(242, 242, 247);
pub const ACCENT: Color32 = rgb(255, 129, 90);
pub const MINT: Color32 = rgb(91, 219, 183);
pub const DARK: Color32 = rgb(31, 21, 22);
pub const LILAC: Color32 = rgb(183, 157, 255);
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bold".into()))
}
pub fn reg(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn panel(p: &Painter, r: Rect, radius: u8, color: Color32) {
    p.rect(r, radius, color, Stroke::new(1., LINE), StrokeKind::Inside);
}
pub fn label(p: &Painter, at: Pos2, text: impl ToString, font: FontId, color: Color32) {
    p.text(at, Align2::LEFT_CENTER, text, font, color);
}
pub fn center(p: &Painter, at: Pos2, text: impl ToString, font: FontId, color: Color32) {
    p.text(at, Align2::CENTER_CENTER, text, font, color);
}
pub fn right(p: &Painter, at: Pos2, text: impl ToString, font: FontId, color: Color32) {
    p.text(at, Align2::RIGHT_CENTER, text, font, color);
}
pub fn fit(p: &Painter, at: Pos2, text: &str, size: f32, width: f32, color: Color32) {
    let galley = p.layout_no_wrap(text.to_string(), bold(size), color);
    let f = (width / galley.size().x).min(1.);
    label(p, at, text, bold(size * f), color);
}
pub fn click(ui: &Ui, id: impl Hash, r: Rect) -> Response {
    ui.interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
#[derive(Clone, Copy)]
pub enum Glyph {
    Notes,
    Dice,
    Play,
    Pause,
    Stop,
    Prev,
    Repeat,
    Undo,
    Redo,
    Search,
    Close,
    Down,
    Save,
    Folder,
    Lock(bool),
    Info,
    Speaker,
    Sliders,
    Check,
    Minus,
    Plus,
}
pub fn icon(p: &Painter, c: Pos2, g: Glyph, size: f32, col: Color32) {
    let at = |x: f32, y: f32| c + vec2(x, y) * size / 20.;
    let stroke = Stroke::new((size * 0.084).max(1.25), col);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    let tri = |pts: Vec<Pos2>| {
        p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    };
    use Glyph::*;
    match g {
        Notes => {
            line(&[(-4., 4.), (-4., -6.), (7., -8.), (7., 2.)]);
            line(&[(-4., -3.), (7., -5.)]);
            for (x, y) in [(-6., 5.), (5., 3.)] {
                p.circle_filled(at(x, y), size * 0.155, col);
            }
        }
        Play => tri(vec![at(-5., -8.), at(8., 0.), at(-5., 8.)]),
        Pause => {
            for x in [-4., 4.] {
                p.rect_filled(
                    Rect::from_center_size(at(x, 0.), vec2(size * 0.2, size * 0.72)),
                    1,
                    col,
                );
            }
        }
        Stop => {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(size * 0.69)), 2, col);
        }
        Prev => {
            tri(vec![at(6., -7.), at(-5., 0.), at(6., 7.)]);
            line(&[(-6., -7.), (-6., 7.)]);
        }
        Dice => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(size * 0.83)),
                4,
                stroke,
                StrokeKind::Middle,
            );
            for (x, y) in [(-4., -4.), (-4., 4.), (4., -4.), (4., 4.), (0., 0.)] {
                p.circle_filled(at(x, y), size * 0.065, col);
            }
        }
        Repeat => {
            line(&[(-8., 0.), (-8., -3.), (-6., -5.), (7., -5.), (4., -8.)]);
            line(&[(7., -5.), (4., -2.)]);
            line(&[(8., 0.), (8., 3.), (6., 5.), (-7., 5.), (-4., 8.)]);
            line(&[(-7., 5.), (-4., 2.)]);
        }
        Undo | Redo => {
            let d = if matches!(g, Undo) { 1. } else { -1. };
            line(&[(-3. * d, -8.), (-8. * d, -3.), (-3. * d, 2.)]);
            line(&[
                (-8. * d, -3.),
                (3. * d, -3.),
                (6. * d, -2.),
                (8. * d, 1.),
                (8. * d, 7.),
            ]);
        }
        Search => {
            p.circle_stroke(at(-2., -2.), size * 0.275, stroke);
            line(&[(2., 2.), (8., 8.)]);
        }
        Down => line(&[(-5., -2.), (0., 3.), (5., -2.)]),
        Close => {
            line(&[(-5., -5.), (5., 5.)]);
            line(&[(-5., 5.), (5., -5.)]);
        }
        Save => {
            let d = 1.;
            line(&[(-8., 3.), (-8., 7.), (8., 7.), (8., 3.)]);
            line(&[(0., -2. - d * 6.), (0., -2. + d * 5.)]);
            line(&[(-4., -2. + d), (0., -2. + d * 5.), (4., -2. + d)]);
        }
        Folder => line(&[
            (-9., -6.),
            (-2., -6.),
            (0., -4.),
            (9., -4.),
            (9., 7.),
            (-9., 7.),
            (-9., -6.),
        ]),
        Lock(closed) => {
            p.rect_stroke(
                Rect::from_min_max(at(-6., -1.), at(6., 8.)),
                2,
                stroke,
                StrokeKind::Middle,
            );
            line(&[
                (-4., -1.),
                (-4., -5.),
                (-3., -7.),
                (0., -8.),
                (3., -7.),
                (4., -5.),
                (4., if closed { -1. } else { -4. }),
            ]);
            if closed {
                line(&[(0., 2.), (0., 5.)]);
            }
        }
        Info => {
            p.circle_stroke(c, size * 0.41, stroke);
            line(&[(0., -1.), (0., 5.)]);
            p.circle_filled(at(0., -4.), size * 0.054, col);
        }
        Speaker => {
            line(&[
                (-8., -3.),
                (-5., -3.),
                (0., -7.),
                (0., 7.),
                (-5., 3.),
                (-8., 3.),
                (-8., -3.),
            ]);
            line(&[(3., -4.), (5., -2.), (5., 2.), (3., 4.)]);
            line(&[(6., -7.), (9., -3.), (9., 3.), (6., 7.)]);
        }
        Sliders => {
            for (i, x) in [-3., 4., 0.].iter().enumerate() {
                let y = i as f32 * 6. - 6.;
                line(&[(-8., y), (8., y)]);
                p.circle_filled(at(*x, y), size * 0.125, col);
            }
        }

        Check => line(&[(-7., 0.), (-2., 5.), (7., -5.)]),
        Minus | Plus => {
            line(&[(-6., 0.), (6., 0.)]);
            if matches!(g, Plus) {
                line(&[(0., -6.), (0., 6.)]);
            }
        }
    }
}
pub fn tool(ui: &Ui, id: impl Hash, r: Rect, g: Glyph, color: Color32, hint: &str) -> bool {
    let resp = click(ui, id, r).on_hover_text(hint);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, 6, HOVER);
    }
    icon(
        p,
        r.center(),
        g,
        r.height().min(34.) * 0.56,
        if resp.hovered() { TEXT } else { color },
    );
    resp.clicked()
}
pub fn btn(ui: &Ui, id: impl Hash, r: Rect, text: &str, ico: Option<Glyph>, primary: bool) -> bool {
    let resp = click(ui, id, r);
    let p = ui.painter();
    let bg = if primary {
        if resp.hovered() {
            rgb(255, 153, 119)
        } else {
            ACCENT
        }
    } else if resp.hovered() {
        HOVER
    } else {
        PANEL
    };
    if primary {
        p.rect_filled(r, 8, bg);
    } else {
        panel(p, r, 8, bg);
    }
    let fg = if primary { DARK } else { TEXT };
    let font = bold(14.);
    if let Some(g) = ico {
        let w = p
            .layout_no_wrap(text.to_string(), font.clone(), fg)
            .size()
            .x;
        icon(p, r.center() - vec2(w * 0.5 + 5., 0.), g, 17., fg);
    }
    center(
        p,
        r.center() + vec2(if ico.is_some() { 12. } else { 0. }, 0.),
        text,
        font,
        fg,
    );
    resp.clicked()
}
pub fn slider(ui: &Ui, id: impl Hash, r: Rect, v: &mut u16, min: u16, max: u16, color: Color32) {
    let resp = ui
        .interact(r, ui.id().with(id), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeHorizontal);
    let p = ui.painter();
    let a = r.left() + 5.;
    let b = r.right() - 5.;
    if let Some(pos) = resp.interact_pointer_pos() {
        *v = min + (((pos.x - a) / (b - a)).clamp(0., 1.) * (max - min) as f32).round() as u16;
    }
    let t = (*v - min) as f32 / (max - min) as f32;
    let x = a + t * (b - a);
    let y = r.center().y;
    p.rect_filled(rect(a, y - 2., b - a, 4.), 2, HOVER);
    p.rect_filled(rect(a, y - 2., x - a, 4.), 2, color);
    if max - min <= 8 {
        for i in min..=max {
            let tt = (i - min) as f32 / (max - min) as f32;
            p.circle_filled(
                pos2(a + tt * (b - a), y),
                2.8,
                if t >= tt { color } else { DIM },
            );
        }
    }
    p.circle_filled(
        pos2(x, y),
        if resp.hovered() || resp.dragged() {
            7.
        } else {
            5.6
        },
        color,
    );
}
pub fn paint_cover(ui: &Ui, tex: &TextureHandle, r: Rect, radius: u8) {
    Image::new(tex)
        .fit_to_exact_size(r.size())
        .corner_radius(radius)
        .paint_at(ui, r);
}
