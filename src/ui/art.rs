//! Local artwork for the separator. All detail is drawn at display time.
use super::*;
type Ink = [f32; 3];
fn noise(mut v: u32) -> f32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846ca68b);
    (v ^ (v >> 16)) as f32 / u32::MAX as f32
}
fn tone(a: Ink, b: Ink, t: f32) -> Ink {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn glow(x: f32, y: f32) -> f32 {
    (-x * x - y * y).exp()
}
pub fn cover(w: usize, h: usize) -> ColorImage {
    let mut pixels = Vec::with_capacity(w * h);
    for j in 0..h {
        let v = j as f32 / h as f32;
        for i in 0..w {
            let u = i as f32 / w as f32;
            let a = (u * 12. - v * 3.).sin() * 0.08;
            let mut c = tone([29., 29., 39.], [46., 27., 44.], u + 0.1 * v);
            c = tone(
                c,
                [134., 55., 51.],
                0.96 * glow(4. * (u - 0.60), 2.6 * (v - 0.45 + a)),
            );
            c = tone(
                c,
                [182., 71., 39.],
                0.63 * glow(4. * (u - 0.9), 4. * (v - 0.08 + a)),
            );
            c = tone(
                c,
                [78., 52., 124.],
                0.84 * glow(3. * (u - 0.94), 3. * (v - 0.73 + a)),
            );
            c = tone(
                c,
                [20., 68., 81.],
                0.9 * glow(6. * (u - 0.80), 5. * (v - 1. + a)),
            );
            let grain = (noise((j * w + i) as u32) - 0.5) * (5. + 12. * u);
            let [r, g, b] = c.map(|v| (v + grain) as u8);
            pixels.push(rgb(r, g, b));
        }
    }
    ColorImage::new([w, h], pixels)
}
/// A single waveform branching into the four colours of the first model.
pub fn ribbons(p: &Painter, r: Rect, intensity: f32) {
    let p = &p.with_clip_rect(p.clip_rect().intersect(r.shrink(1.)));
    let point = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.top() + r.height() * y);
    let divs = if intensity > 0.8 { 212 } else { 140 };
    for (i, c) in [
        rgb(255, 158, 103),
        rgb(254, 195, 119),
        rgb(202, 158, 255),
        rgb(115, 235, 215),
    ]
    .into_iter()
    .enumerate()
    {
        let z = i as f32;
        let phase = z * 1.89;
        for j in 0..19 {
            let v = j as f32 / 18.;
            let a = (v - 0.5) * 2.;
            let mut points = vec![];
            for k in 0..=divs {
                let t = k as f32 / divs as f32;
                let x = 0.337 + 0.675 * t;
                let spread = smooth((t - 0.17) / 0.48);
                let wave = (12. * t + 1.6 * a + phase).sin() * 0.059
                    + (19. * t + phase + 1.4 * a).sin() * 0.025;
                let origin = (t * 29. - 6. + a * 1.3).sin()
                    * (0.022 + 0.03 * (t * 16. + 1.3).sin().abs())
                    + a * 0.012;
                let lane = (z - 1.5) * 0.19 + (t * 8.2 + z * 0.3).cos() * 0.045 + wave + 0.035 * a;
                let y = 0.5 + (origin * (1. - spread) + lane * spread) * smooth(t / 0.23);
                points.push(point(x, y));
            }
            let alpha = (0.19 + 0.65 * (1. - a.abs()).powi(3)) * intensity;
            p.add(Shape::line(
                points,
                Stroke::new(1.15, c.gamma_multiply(alpha)),
            ));
        }
    }
    if intensity < 0.8 {
        return;
    }
    for i in 0..340u32 {
        let t = noise(i * 3 + 319);
        let x = 0.42 + 0.578 * t;
        let y = 0.5 + (noise(i * 5) - 0.5) * (0.35 + t * 0.54);
        p.circle_filled(
            point(x, y),
            0.4 + noise(700 + i) * 0.94,
            TEXT.gamma_multiply(0.08 + noise(i + 12) * 0.39),
        );
    }
    let num = (r.width() / 4.3) as usize;
    for i in 0..num {
        let u = i as f32 / num as f32;
        let x = 0.371 + u * 0.215;
        let amp = (u * std::f32::consts::PI).sin()
            * (0.042 + 0.093 * noise(i as u32 + 1))
            * smooth((1. - u) / 0.26);
        let v = point(x, 0.5);
        let size = vec2(1.25, (amp * r.height()).max(1.4));
        p.rect_filled(
            Rect::from_center_size(v, size),
            1,
            rgb(255, 197, 144).gamma_multiply(0.68 * smooth(u / 0.15) * smooth((1. - u) / 0.2)),
        );
    }
}
pub fn icon_image(size: u32) -> IconData {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let n = size as f32;
    let capsule = |dx: f32, dy: f32, r: f32| {
        let d = dx.max(dy).min(0.) + dx.max(0.).hypot(dy.max(0.)) - r;
        (0.5 - n * d).clamp(0., 1.)
    };
    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / n - 0.5;
            let v = (y as f32 + 0.5) / n - 0.5;
            let a = capsule(u.abs() - 0.24, v.abs() - 0.24, 0.211);
            let edge = capsule(u.abs() - 0.24, v.abs() - 0.24, 0.196);
            let mut c = tone([43., 41., 57.], [15., 16., 25.], v + 0.5);
            c = tone([80., 71., 86.], c, edge);
            c = tone(
                c,
                [135., 58., 48.],
                0.5 * glow((u + 0.23) * 4., (v + 0.18) * 3.),
            );
            for (k, (length, color)) in [
                (0.07, [255., 135., 94.]),
                (0.205, [255., 142., 89.]),
                (0.045, [255., 203., 113.]),
                (0.162, [179., 146., 255.]),
                (0.065, [84., 220., 188.]),
            ]
            .into_iter()
            .enumerate()
            {
                let s = u - (k as f32 - 2.) * 0.119;
                let t = capsule(s.abs(), v.abs() - length, 0.044);
                c = tone(c, color, t);
            }
            rgba.extend(c.map(|s| s as u8));
            rgba.push((255. * a) as u8);
        }
    }
    IconData {
        width: size,
        height: size,
        rgba,
    }
}
