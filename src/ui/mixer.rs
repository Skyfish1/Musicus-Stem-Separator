use super::layout::clipped;
use super::*;
fn db(peak: f32) -> String {
    if peak < 1e-6 {
        "−∞".into()
    } else {
        format!("{:.1}", peak.log10() * 20.)
    }
}
fn ms(ui: &Ui, tag: (&str, usize), r: Rect, on: bool, color: Color32, hint: &str) -> bool {
    let hit = click(ui, tag, r).on_hover_text(hint);
    let p = ui.painter();
    p.rect_filled(
        r,
        5,
        if on {
            color
        } else if hit.hovered() {
            HOVER
        } else {
            rgb(39, 42, 54)
        },
    );
    center(
        p,
        r.center(),
        tag.0,
        bold(12.5),
        if on { DARK } else { SOFT },
    );
    hit.clicked()
}
fn pitch_label(route: Route, n: u8) -> String {
    if route == Route::Drums {
        let label = match n {
            35 | 36 => "Kick",
            37 => "Side stick",
            38 | 40 => "Snare",
            39 => "Clap",
            41 | 43 | 45 | 47 | 48 | 50 => "Tom",
            42 => "Closed hat",
            44 => "Pedal hat",
            46 => "Open hat",
            49 | 57 => "Crash",
            51 | 59 => "Ride",
            54 => "Tambourine",
            56 => "Cowbell",
            70 => "Maracas",
            _ => "Percussion",
        };
        format!("{label}  ({n})")
    } else {
        let scale = [
            "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
        ];
        format!("{}{}  ({n})", scale[n as usize % 12], n as i32 / 12 - 1)
    }
}
fn pitch_span(part: &midi::Part) -> (f32, f32) {
    let (lo, hi) = part
        .notes
        .iter()
        .fold((127u8, 0u8), |(a, b), n| (a.min(n.pitch), b.max(n.pitch)));
    let span = (hi as f32 - lo as f32).max(10.) + 4.;
    ((lo as f32 + hi as f32 - span) * 0.5, span)
}
fn note_y(r: Rect, n: u8, range: (f32, f32)) -> f32 {
    r.bottom() - (n as f32 - range.0) * r.height() / range.1
}
fn roll(p: &Painter, r: Rect, part: &midi::Part, view: Range<usize>, c: Color32, alpha: f32) {
    p.rect_filled(r, 5, c.gamma_multiply(alpha * 0.072));
    let range = pitch_span(part);
    let h = (r.height() / range.1).clamp(1.75, 5.);
    let step = r.width() / view.len() as f32;
    let p = p.with_clip_rect(r);
    for n in &part.notes {
        if n.start >= view.end {
            break;
        }
        if n.end <= view.start {
            continue;
        }
        let y = note_y(r, n.pitch, range);
        let x = r.left() + n.start.saturating_sub(view.start) as f32 * step;
        let w = ((n.end.min(view.end) - n.start.max(view.start)) as f32 * step - 0.45).max(1.45);
        let color = c.gamma_multiply(alpha * (0.35 + 0.65 * n.velocity as f32 / 127.));
        p.rect_filled(rect(x, y - h * 0.5, w, h), 1, color);
    }
}
impl Separator {
    fn note_hint(&self, r: Rect, x: usize, y: f32) -> Option<String> {
        if !self.monitor.midi || self.monitor.original {
            return None;
        }
        let s = self.mix.as_ref()?;
        let rh = r.height() / s.tracks() as f32;
        let i = ((y - r.top()) / rh) as usize;
        let t = s.stems.get(i)?;
        let part = t.midi.as_ref()?;
        let pad = (rh * 0.046).clamp(1., 4.);
        let area = rect(
            r.left(),
            r.top() + rh * i as f32 + pad,
            r.width(),
            rh - 2. * pad,
        );
        let span = pitch_span(part);
        let margin = (self.visible_range(s.frames()).len() as f32 * 3. / r.width())
            .min(0.075 * RATE as f32) as usize;
        let n = part
            .notes
            .iter()
            .filter(|n| x + margin >= n.start && x <= n.end + margin)
            .min_by(|a, b| {
                (note_y(area, a.pitch, span) - y)
                    .abs()
                    .total_cmp(&(note_y(area, b.pitch, span) - y).abs())
            })?;
        let time = precise(n.start + s.start);
        Some(format!(
            "{}   ·   {}\n{}   ·   {:.0} ms   ·   Vel {}",
            t.name,
            pitch_label(part.route, n.pitch),
            time,
            (n.end - n.start) as f32 * 1000. / RATE as f32,
            n.velocity
        ))
    }
    pub(super) fn ruler(&self, ui: &Ui, r: Rect, n: usize) {
        let p = ui.painter();
        let view = self.visible_range(n);
        let start = view.start as f32 / RATE as f32;
        let time = view.len() as f32 / RATE as f32;
        let fractional = self.zoom.is_some() && (start.fract() != 0. || time < 8.);
        let count = (r.width() / if fractional { 94. } else { 70. }).max(1.);
        let step = [
            0.01f32, 0.02, 0.05, 0.1, 0.2, 0.5, 1., 2., 5., 10., 15., 20., 30., 60., 120., 180.,
            240., 300., 600.,
        ]
        .into_iter()
        .find(|v| *v >= time / count)
        .unwrap_or(600.);
        for i in 0..=((time / step).floor() as usize) {
            let t = i as f32 * step;
            let x = r.left() + r.width() * t / time;
            if i > 0 && x > r.right() - if fractional { 89. } else { 54. } {
                break;
            }
            let pos = pos2(x, r.top() - 15.);
            let frame = view.start + (t * RATE as f32).round() as usize;
            let value = if step < 1. || fractional {
                precise(frame)
            } else {
                clock(frame)
            };
            if i == 0 {
                label(p, pos, &value, mono(11.), DIM)
            } else {
                center(p, pos, &value, mono(11.), DIM)
            }
            p.vline(x, (r.top() - 6.)..=(r.top() - 2.), Stroke::new(1., DIM));
        }
        right(
            p,
            pos2(r.right(), r.top() - 15.),
            if step < 1. || fractional {
                precise(view.end)
            } else {
                clock(view.end)
            },
            mono(11.),
            DIM,
        );
    }
    pub(super) fn wave(&self, ui: &Ui, r: Rect, s: &Sound, c: Color32, alpha: f32) {
        let p = ui.painter();
        let cols = (r.width() / 1.7).round().max(1.) as usize;
        let center = r.center().y;
        let view = self.visible_range(s.frames());
        let bin = s.frames().div_ceil(12_000);
        let data = &s.peaks[view.start / bin..view.end.div_ceil(bin)];
        let h = (0.46 * r.height()) / s.peak.clamp(0.22, 1.3);
        let tint = c.gamma_multiply(alpha);
        p.rect_filled(r, 5, c.gamma_multiply(0.092 * alpha));
        p.hline(
            r.x_range(),
            center,
            Stroke::new(0.8, tint.gamma_multiply(0.36)),
        );
        if s.peak < 0.0001 {
            return;
        }
        let step = r.width() / cols as f32;
        for k in 0..cols {
            let lo = k * data.len() / cols;
            let hi = ((k + 1) * data.len() / cols).max(lo + 1);
            let amp = if self.zoom.is_some() && data.len() < cols * 2 && view.len() < RATE * 45 {
                let a = view.start + k * view.len() / cols;
                let b = view.start + (k + 1) * view.len() / cols;
                s.pcm[a..b.max(a + 1)]
                    .as_flattened()
                    .iter()
                    .fold(0f32, |p, &x| p.max(x.abs()))
            } else {
                data[lo..hi].iter().copied().fold(0., f32::max)
            };
            let dx = r.left() + step * (k as f32 + 0.5);
            let height = (amp * h).min(r.height() * 0.48);
            if height >= 0.26 {
                p.vline(
                    dx,
                    (center - height)..=(center + height),
                    Stroke::new(1.27, tint),
                );
            }
        }
    }
    /// The same gestures operate on the source and on every stem.
    pub(super) fn cursor(&mut self, ui: &Ui, r: Rect, n: usize) {
        let p = ui.painter();
        let l = self.lang;
        let view = self.visible_range(n);
        let point_at = |s: usize| {
            r.left()
                + r.width()
                    * (s.clamp(view.start, view.end).saturating_sub(view.start) as f32
                        / view.len() as f32)
        };
        let sample = |x: f32| {
            view.start
                + (((x - r.left()) / r.width()).clamp(0., 1.) * view.len() as f32).round() as usize
        };
        let grab = Rect::from_min_max(r.min - vec2(0., 22.), r.max);
        let hit = ui
            .interact(grab, ui.id().with("wave-seek"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Crosshair);
        if hit.double_clicked() {
            self.set_range(0..n)
        } else if hit.clicked() {
            if let Some(pos) = hit.interact_pointer_pos() {
                let head = sample(pos.x).min(n - 1);
                if self.repeat && !self.region.contains(&head) {
                    self.repeat = false
                }
                self.transport.seek(head)
            }
        } else {
            if hit.drag_started() {
                self.drag = ui
                    .input(|i| i.pointer.press_origin())
                    .map(|p| sample(p.x).min(n));
            }
            if let (Some(start), Some(pos)) = (self.drag, hit.interact_pointer_pos()) {
                let end = sample(pos.x).min(n);
                if end != start {
                    self.region = start.min(end)..start.max(end);
                    if self.editing_source {
                        self.source_range = self.region.clone()
                    }
                }
            }
            if hit.drag_stopped() {
                self.drag = None;
                self.transport.seek(self.region.start);
                if self.monitoring() {
                    self.repeat = true
                }
            }
        }
        if self.region != view {
            let edge_a = point_at(self.region.start);
            let edge_b = point_at(self.region.end);
            for (a, b) in [(r.left(), edge_a), (edge_b, r.right())] {
                p.rect_filled(
                    rect(a, r.top(), b - a, r.height()),
                    2,
                    Color32::from_black_alpha(136),
                );
            }
            p.rect_filled(
                rect(edge_a, r.top(), edge_b - edge_a, r.height()),
                0,
                MINT.gamma_multiply(0.048),
            );
            for edge in [edge_a, edge_b] {
                p.vline(edge, r.y_range(), Stroke::new(1.4, MINT));
                p.rect_filled(rect(edge - 3., r.top() - 4., 6., 9.), 2, MINT);
            }
        }
        if hit.hovered()
            && let Some(pos) = hit.hover_pos()
        {
            p.vline(
                pos.x,
                r.y_range(),
                Stroke::new(1., TEXT.gamma_multiply(0.46)),
            );
            let desc = if self.monitoring() {
                l.t("Ziehen für Loop", "Drag to loop")
            } else {
                l.t("Ziehen für Ausschnitt", "Drag to select")
            };
            let hint = self
                .note_hint(r, sample(pos.x), pos.y)
                .unwrap_or_else(|| format!("{}   ·   {desc}", precise(sample(pos.x))));
            hit.on_hover_text_at_pointer(hint);
        }
        let pos = self.transport.position();
        if pos < view.start || pos > view.end {
            return;
        }
        let x = point_at(pos);
        let y = r.top() - 6.;
        p.vline(x, y..=r.bottom(), Stroke::new(1.45, TEXT));
        p.add(Shape::convex_polygon(
            vec![pos2(x - 5., y), pos2(x + 5., y), pos2(x, y + 7.)],
            TEXT,
            Stroke::NONE,
        ));
    }
    pub(super) fn mixer(&mut self, ui: &Ui, r: Rect, s: &Session) {
        let l = self.lang;
        let p = ui.painter();
        let banner = rect(
            r.left(),
            r.top(),
            r.width(),
            (r.height() * 0.117).clamp(70., 96.),
        );
        paint_cover(ui, &self.cover, banner, 12);
        art::ribbons(p, banner, 0.41);
        let x = r.left() + 19.;
        let y = banner.center().y;
        let source = if s.engine == "WAV" {
            l.t("Mehrspur-Import", "Multitrack import")
        } else {
            &s.engine
        };
        let elapsed = self
            .elapsed
            .map(|d| format!("    /    {:.1} s", d.as_secs_f32()))
            .unwrap_or_default();
        let meta = format!(
            "{}    /    {} {}    /    {} – {}{}",
            source,
            s.tracks(),
            l.t("Spuren", "stems"),
            precise(s.start),
            precise(s.start + s.frames()),
            elapsed
        );
        let meta = format!(
            "{meta}    /    {}",
            layout::suggestion(s, self.bpm, self.key)
        );
        clipped(
            p,
            pos2(x, y - 16.),
            r.width() - 228.,
            &meta,
            bold(12.5),
            ACCENT,
        );
        clipped(
            p,
            pos2(x, y + 10.),
            r.width() - 235.,
            &s.title,
            bold(25.),
            TEXT,
        );
        if btn(
            ui,
            "resplit",
            rect(r.right() - 181., y - 18., 162., 36.),
            l.t("Neu trennen", "Separate again"),
            Some(Glyph::Sliders),
            false,
        ) {
            self.switch(true);
            return;
        }
        let y = banner.bottom() + 27.;
        label(
            p,
            pos2(r.left(), y),
            l.t("Spuren", "Tracks"),
            bold(19.),
            TEXT,
        );
        let reset = rect(r.left() + 86., y - 15., 116., 30.);
        if btn(
            ui,
            "reset",
            reset,
            l.t("Mix zurück", "Reset mix"),
            None,
            false,
        ) {
            self.monitor.reset()
        }
        let ready = s.has_midi();
        let midi_label = if ready {
            l.t("MIDI-Optionen", "MIDI options")
        } else {
            l.t("MIDI erstellen", "Transcribe MIDI")
        };
        let m = rect(reset.right() + 10., y - 15., 160., 30.);
        if btn(ui, "midi", m, midi_label, Some(Glyph::Notes), false) {
            self.open_midi()
        }
        let showing_midi = self.monitor.midi && !self.monitor.original && ready;
        if self.monitor.original {
            label(
                p,
                pos2(m.right() + 15., y),
                l.t("Original aktiv", "Playing original"),
                bold(14.),
                MINT,
            )
        } else if self.monitor.solo != 0 {
            label(
                p,
                pos2(m.right() + 15., y),
                format!("{}   Solo", self.monitor.solo.count_ones()),
                bold(14.),
                rgb(255, 200, 92),
            )
        } else if self.monitor.muted != 0 {
            label(
                p,
                pos2(m.right() + 15., y),
                format!(
                    "{}   {}",
                    self.monitor.muted.count_ones(),
                    l.t("stumm", "muted")
                ),
                bold(14.),
                ACCENT,
            )
        }
        if self.zoom.is_some() || self.region.len() < s.frames() {
            let title = if self.zoom.is_some() {
                l.t("Übersicht", "Zoom out")
            } else {
                "Zoom"
            };
            if btn(
                ui,
                "zoom",
                rect(r.right() - 445., y - 15., 111., 30.),
                title,
                Some(Glyph::Search),
                false,
            ) {
                self.toggle_zoom()
            }
        } else if r.width() > 991. {
            right(
                p,
                pos2(r.right() - 340., y),
                l.t("Loop-Bereich", "Loop region"),
                reg(13.),
                DIM,
            );
        }
        self.range_tools(ui, r, y, s.frames());
        let top = y + 24.;
        let box_r = rect(r.left(), top, r.width(), r.bottom() - top);
        panel(p, box_r, 11, BAR_BG);
        let base = r.left() + 10.;
        let controls = if r.width() > 1080. { 393. } else { 350. };
        let name_w = controls - 233.;
        let tracks = rect(
            base + controls,
            top + 34.,
            r.width() - controls - 99.,
            box_r.height() - 42.,
        );
        let rh = tracks.height() / s.tracks() as f32;
        let axis = tracks.top() - 15.;
        label(p, pos2(base + 7., axis), "#", mono(12.), DIM);
        label(
            p,
            pos2(base + 50., axis),
            l.t("Spurname", "Track name"),
            bold(13.),
            SOFT,
        );
        label(
            p,
            pos2(tracks.left() - 110., axis),
            l.t("Pegel  /  dB", "Level  /  dB"),
            reg(12.),
            SOFT,
        );
        right(
            p,
            pos2(r.right() - 15., axis),
            if showing_midi {
                l.t("Noten", "Notes")
            } else {
                "Peak dBFS"
            },
            reg(12.),
            SOFT,
        );
        self.ruler(ui, tracks, s.frames());
        let pad = (rh * 0.046).clamp(1., 4.);
        for (i, t) in s.stems.iter().enumerate() {
            let [a, b, c] = t.color;
            let col = rgb(a, b, c);
            let row = rect(base, tracks.top() + rh * i as f32, r.width() - 19., rh);
            let y = row.center().y;
            let chosen = self.focus == i;
            let on = self.monitor.active(i) && !self.monitor.original;
            if chosen {
                p.rect_filled(row.shrink2(vec2(0., pad)), 5, col.gamma_multiply(0.057));
            }
            if i != 0 {
                p.hline(base..=r.right() - 11., row.top(), Stroke::new(0.6, LINE));
            }
            let h = (rh - 9.).clamp(12., 34.);
            p.rect_filled(rect(base + 2., y - h / 2., 3., h), 2, col);
            let solo = self.monitor.solo & (1 << i) != 0;
            let mute = self.monitor.muted & (1 << i) != 0;
            let playing = solo
                && self.monitor.solo.count_ones() == 1
                && self.transport.is_playing()
                && !self.monitor.original;
            let size = (rh - 3.).clamp(21., 31.);
            let play = click(
                ui,
                ("listen", i),
                Rect::from_center_size(pos2(base + 27., y), Vec2::splat(size)),
            )
            .on_hover_text(l.t("Nur diese Spur abspielen", "Play this track alone"));
            p.circle_filled(
                play.rect.center(),
                size * 0.44,
                if playing || play.hovered() {
                    col
                } else {
                    col.gamma_multiply(0.13)
                },
            );
            icon(
                p,
                play.rect.center(),
                if playing { Glyph::Pause } else { Glyph::Play },
                size * 0.5,
                if playing || play.hovered() { DARK } else { col },
            );
            if play.clicked() {
                self.audition(i)
            }
            let name = rect(base + 48., y - size / 2., name_w, size);
            let edit = click(ui, ("name", i), name).on_hover_text(format!(
                "{}  ·  {}",
                t.name,
                l.t("Umbenennen", "Rename")
            ));
            clipped(
                p,
                name.left_center(),
                name_w - 18.,
                &t.name,
                bold(if rh < 40. { 13.5 } else { 15. }),
                if on { TEXT } else { DIM },
            );
            icon(
                p,
                name.right_center() - vec2(9., 0.),
                Glyph::Down,
                14.,
                if edit.hovered() { col } else { DIM },
            );
            if edit.clicked() {
                self.rename(i)
            }
            let mx = name.right() + 6.;
            let side = (rh - 5.).clamp(21., 25.);
            let sq = |x| Rect::from_center_size(pos2(x, y), Vec2::splat(side));
            if ms(
                ui,
                ("M", i),
                sq(mx + 12.),
                mute,
                ACCENT,
                l.t("Stummschalten", "Mute"),
            ) {
                self.focus = i;
                self.monitor.mute(i)
            }
            if ms(
                ui,
                ("S", i),
                sq(mx + 42.),
                solo,
                rgb(255, 200, 92),
                l.t("Solo · mehrmals wählbar", "Solo · combine multiple stems"),
            ) {
                self.focus = i;
                self.monitor.solo(i)
            }
            let level = &mut self.monitor.level[i];
            let mut f = (*level + 24) as u16;
            let fader = rect(mx + 65., y - 11., 66., 22.);
            slider(ui, ("trim", i), fader, &mut f, 0, 36, col);
            *level = f as i8 - 24;
            right(
                p,
                pos2(tracks.left() - 11., y),
                if *level == 0 {
                    "0".into()
                } else {
                    format!("{level:+}")
                },
                mono(11.5),
                SOFT,
            );
            let wave = rect(
                tracks.left(),
                row.top() + pad,
                tracks.width(),
                rh - 2. * pad,
            );
            if showing_midi {
                if let Some(part) = &t.midi {
                    roll(
                        p,
                        wave,
                        part,
                        self.visible_range(s.frames()),
                        col,
                        if on { 1. } else { 0.20 },
                    );
                    if part.notes.is_empty() {
                        label(
                            p,
                            wave.left_center() + vec2(9., 0.),
                            l.t("Keine Noten erkannt", "No notes detected"),
                            reg(12.),
                            DIM,
                        )
                    }
                    right(
                        p,
                        pos2(r.right() - 16., y),
                        part.notes.len(),
                        mono(12.),
                        if on { col } else { DIM },
                    );
                } else {
                    label(
                        p,
                        wave.left_center() + vec2(9., 0.),
                        l.t("Übersprungen", "Skipped"),
                        reg(12.),
                        DIM,
                    );
                    right(p, pos2(r.right() - 16., y), "–", mono(12.), DIM);
                }
                continue;
            }
            self.wave(ui, wave, &t.audio, col, if on { 1. } else { 0.20 });
            let peak = t.audio.peak;
            let color = if peak > 1. {
                ACCENT
            } else if on && peak >= 0.01 {
                col
            } else {
                DIM
            };
            right(p, pos2(r.right() - 16., y), db(peak), mono(12.), color);
        }
        self.cursor(ui, tracks, s.frames());
    }
}
