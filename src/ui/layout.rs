use super::*;

pub(super) fn clipped(p: &Painter, at: Pos2, width: f32, s: &str, font: FontId, col: Color32) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(s.to_owned(), font, col);
    job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(width);
    let galley = p.layout_job(job);
    p.galley(at - vec2(0., galley.size().y * 0.5), galley, col);
}
pub(super) fn segment(ui: &Ui, id: &str, r: Rect, a: &str, b: &str, second: bool) -> Option<bool> {
    let p = ui.painter();
    panel(p, r, 8, BG);
    let mut changed = None;
    for (i, text) in [a, b].into_iter().enumerate() {
        let w = (r.width() - 6.) * 0.5;
        let part = rect(
            r.left() + 3. + i as f32 * w,
            r.top() + 3.,
            w,
            r.height() - 6.,
        );
        let hit = click(ui, (id, i), part);
        let active = second == (i == 1);
        if active || hit.hovered() {
            p.rect_filled(part, 5, if active { rgb(61, 64, 79) } else { PANEL });
        }
        center(
            p,
            part.center(),
            text,
            bold(13.5),
            if active { TEXT } else { SOFT },
        );
        if hit.clicked() {
            changed = Some(i == 1)
        }
    }
    changed
}
pub(super) fn suggestion(s: &Session, tempo: f64, key: Option<grid::Key>) -> String {
    let tempo_label = if s.estimate.bpm.is_none() && tempo == 120. {
        "120 BPM ?".into()
    } else if tempo.fract() == 0. {
        format!("{tempo:.0} BPM")
    } else {
        format!("{tempo:.2} BPM")
    };
    let mut k = key.map_or_else(|| "–".into(), |v| v.name());
    if key.is_some() && s.estimate.key == key && s.estimate.key_margin < 0.10 {
        k.push_str(" ?")
    }
    format!("{tempo_label}   ·   {k}")
}
fn stroke_dot(p: &Painter, c: Pos2, color: Color32) {
    p.circle_filled(c, 6., color.gamma_multiply(0.12));
    p.circle_filled(c, 3., color);
}
impl Separator {
    pub(super) fn page(&mut self, ui: &mut Ui, r: Rect) {
        let l = self.lang;
        let pad = if r.width() >= 1140. { 28. } else { 20. };
        let bar = rect(r.left(), r.top(), r.width(), 72.);
        let footer = rect(r.left() + pad, r.bottom() - 43., r.width() - pad * 2., 43.);
        let width = (r.width() - 2. * pad).min(1820.);
        let body = rect(
            r.center().x - width / 2.,
            bar.bottom() + 20.,
            width,
            footer.top() - bar.bottom() - 20.,
        );
        self.header(ui, bar);
        let song = self.current().cloned();
        if let Some(s) = song.as_ref().filter(|s| s.tracks() > 0) {
            self.mixer(ui, body, s);
        } else {
            let cards_height = (body.height() * 0.33).clamp(173., 226.);
            let hero = rect(
                body.left(),
                body.top(),
                width,
                body.height() - cards_height - 15.,
            );
            if let Some(s) = &song {
                self.prepare(ui, hero, s)
            } else {
                self.drop_area(ui, hero)
            }
            self.models(
                ui,
                rect(body.left(), hero.bottom() + 15., width, cards_height),
            );
        }
        let p = ui.painter();
        let y = footer.center().y;
        let primary = if self.monitor.midi && !self.monitor.original {
            l.t(
                "MIDI   ·   N wechselt zu Audio",
                "MIDI   ·   N switches to audio",
            )
        } else if self.monitoring() {
            l.t(
                "Vorhören  ·  Export bleibt unverändert",
                "Monitor only  ·  Export stays dry",
            )
        } else {
            l.t(
                "Lokale Verarbeitung  ·  Kein Upload",
                "Local processing  ·  No uploads",
            )
        };
        let energy=click(ui,"energy",rect(footer.left(),y-14.,110.,28.)).on_hover_text(l.t(
            "Eco nutzt einen CPU-Thread. Boost nutzt bis zu vier.",
            "Eco uses one CPU thread. Boost uses up to four."));
        if energy.clicked() {
            self.boost = !self.boost
        }
        let color = if self.boost { ACCENT } else { MINT };
        panel(
            p,
            energy.rect,
            7,
            if energy.hovered() { HOVER } else { BAR_BG },
        );
        stroke_dot(p, pos2(energy.rect.left() + 13., y), color);
        label(
            p,
            pos2(energy.rect.left() + 25., y),
            if self.boost { "Boost" } else if cfg!(any(windows, target_os = "macos")) { "Eco" } else { "Eco · CPU" },
            bold(13.),
            color,
        );
        let offset = 123.;
        #[cfg(any(windows, target_os = "macos"))]
        let offset = if cfg!(target_os = "macos") || self.gpu.available {
            let r = rect(footer.left() + 118., y - 14., 88., 28.);
            let allowed = self.gpu.permits(self.mode);
            let hit = if allowed {
                click(ui, "device", r)
            } else {
                ui.interact(r, ui.id().with("device"), Sense::hover())
            }.on_hover_text(if allowed {
                l.t("GPU oder CPU für die Trennung wählen. Eco und Boost steuern die CPU-Threads.",
                    "Switch separation between GPU and CPU. Eco and Boost control CPU threads.")
            } else if cfg!(target_os = "macos") && self.mode != Mode::Quality {
                l.t("Dieser Modus nutzt die CPU. Für die GPU wähle Beste Qualität (DeFormer-M).",
                    "This mode uses CPU. Choose Best quality (DeFormer-M) to use the GPU.")
            } else if cfg!(target_os = "macos") {
                l.t("Metal ist nicht verfügbar. Erforderlich sind Apple Silicon, macOS 15 oder neuer und der DeFormer-Helfer.",
                    "Metal unavailable. GPU requires Apple Silicon, macOS 15 or later and the DeFormer helper.")
            } else {
                l.t("Dieser Modus ist für diesen Testlauf nur auf der CPU verfügbar.",
                    "This mode is CPU-only for this test launch.")
            });
            if hit.clicked() && allowed {
                self.gpu.enabled = !self.gpu.enabled;
            }
            let gpu = self.gpu.selected(self.mode);
            let color = if !allowed { DIM } else if gpu { ACCENT } else { MINT };
            panel(p, r, 7, if hit.hovered() && allowed { HOVER } else { BAR_BG });
            stroke_dot(p, pos2(r.left() + 13., y), color);
            label(p, pos2(r.left() + 25., y), if gpu || (!allowed && cfg!(target_os = "macos")) { "GPU" } else { "CPU" }, bold(13.), color);
            219.
        } else { offset };
        if footer.width() - offset > 927. || (!self.monitoring() && footer.width() - offset > 740.) {
            label(p, pos2(footer.left() + offset, y), primary, reg(13.), DIM);
        }
        let hints = if self.monitoring() {
            l.t("Leertaste   Play / Pause       L   Loop       A   Vergleich       N   MIDI       Z   Zoom       M / S   Mute / Solo","Space   Play / Pause       L   Loop       A   Compare       N   MIDI       Z   Zoom       M / S   Mute / Solo")
        } else if song.is_some() {
            l.t("Leertaste   Play / Pause        L   Loop        Klicken   Abspielen ab        Ziehen   Bereich","Space   Play / Pause        L   Loop        Click   Seek        Drag   Select range")
        } else {
            l.t(
                "Export     WAV   /   MIDI   /   GarageBand   /   DAWproject   /   Studio Bundle",
                "Export     WAV   /   MIDI   /   GarageBand   /   DAWproject   /   Studio Bundle",
            )
        };
        right(p, pos2(footer.right(), y), hints, reg(13.), DIM)
    }
    fn header(&mut self, ui: &Ui, r: Rect) {
        let l = self.lang;
        let p = ui.painter();
        let y = r.center().y;
        let x = r.left();
        p.rect_filled(r, 0, BAR_BG);
        p.hline(r.x_range(), r.bottom(), Stroke::new(1., LINE));
        for (i, h) in [16., 30., 12., 26., 14.].into_iter().enumerate() {
            p.rect_filled(
                rect(x + 23. + 6.5 * i as f32, y - h / 2., 4.7, h),
                3,
                ACCENT,
            );
        }
        label(p, pos2(x + 64., y - 8.), "Musicus", bold(25.), TEXT);
        label(
            p,
            pos2(x + 65., y + 13.),
            "S T E M   S E P A R A T O R",
            bold(10.),
            ACCENT,
        );
        if click(ui, "about", rect(x + 12., y - 24., 188., 48.))
            .on_hover_text(l.t("Über Musicus und Modelle", "About Musicus and models"))
            .clicked()
        {
            self.dialog = Some(Dialog::About);
        }
        p.vline(x + 207., r.shrink(17.).y_range(), Stroke::new(1., LINE));
        if let Some(n) = self.current().map(Session::frames) {
            let start = x + 220.;
            if tool(
                ui,
                "prev",
                rect(start, y - 17., 32., 34.),
                Glyph::Prev,
                SOFT,
                l.t("Zum Anfang", "To start"),
            ) {
                self.transport.seek(self.region.start)
            }
            let toggle = click(ui, "play", rect(start + 39., y - 21., 42., 42.))
                .on_hover_text(l.t("Play / Pause · Leertaste", "Play / Pause · Space"));
            p.circle_filled(
                toggle.rect.center(),
                21.,
                if toggle.hovered() {
                    rgb(255, 158, 121)
                } else {
                    ACCENT
                },
            );
            icon(
                p,
                toggle.rect.center(),
                if self.transport.is_playing() {
                    Glyph::Pause
                } else {
                    Glyph::Play
                },
                20.,
                DARK,
            );
            if toggle.clicked() {
                self.toggle_play()
            }
            if tool(
                ui,
                "stop",
                rect(start + 87., y - 17., 32., 34.),
                Glyph::Stop,
                SOFT,
                "Stop",
            ) {
                self.transport.pause();
                self.transport.seek(self.region.start)
            }
            if tool(
                ui,
                "loop",
                rect(start + 123., y - 17., 32., 34.),
                Glyph::Repeat,
                if self.repeat { MINT } else { SOFT },
                l.t("Schleife · L", "Loop · L"),
            ) {
                self.repeat = !self.repeat
            }
            p.vline(start + 165., r.shrink(23.).y_range(), Stroke::new(1., LINE));
            label(
                p,
                pos2(start + 180., y),
                clock(self.transport.position()),
                mono(17.),
                TEXT,
            );
            let ready = self.monitoring() && self.current().is_some_and(Session::has_midi);
            let narrow = ready && r.width() < 1060.;
            if !narrow {
                label(
                    p,
                    pos2(start + 244., y),
                    format!("/  {}", clock(n)),
                    mono(14.),
                    DIM,
                )
            }
            if ready {
                let tab = rect(start + if narrow { 249. } else { 325. }, y - 17., 205., 34.);
                panel(p, tab, 8, BG);
                for (i, name) in ["Original", "Stems", "MIDI"].into_iter().enumerate() {
                    let part = rect(tab.left() + 3. + 66.5 * i as f32, tab.top() + 3., 66.5, 28.);
                    let hit = click(ui, ("monitor", i), part);
                    let active = i
                        == if self.monitor.original {
                            0
                        } else if self.monitor.midi {
                            2
                        } else {
                            1
                        };
                    if active || hit.hovered() {
                        p.rect_filled(part, 5, if active { rgb(61, 64, 79) } else { PANEL });
                    }
                    let tint = if active && i == 2 {
                        MINT
                    } else if active {
                        TEXT
                    } else {
                        SOFT
                    };
                    center(p, part.center(), name, bold(13.5), tint);
                    if hit.clicked() {
                        self.monitor.original = i == 0;
                        if i > 0 {
                            self.monitor.midi = i == 2
                        }
                    }
                }
            } else if self.monitoring() {
                let ab = rect(start + 325., y - 17., 148., 34.);
                if let Some(stems) = segment(
                    ui,
                    "compare",
                    ab,
                    "Original",
                    "Stems",
                    !self.monitor.original,
                ) {
                    self.monitor.original = !stems
                }
            }
            if r.width() >= if ready { 1168. } else { 1110. } {
                let dx = r.right() - 383.;
                icon(p, pos2(dx - 14., y), Glyph::Speaker, 17., SOFT);
                let mut value = self.monitor.volume as u16;
                slider(
                    ui,
                    "volume",
                    rect(dx, y - 14., 81., 28.),
                    &mut value,
                    0,
                    100,
                    MINT,
                );
                self.monitor.volume = value as u8;
                if r.width() >= if ready { 1260. } else { 1210. } {
                    for k in 0..16 {
                        let col = if k < self.meter.sqrt().mul_add(16., 0.) as i32 {
                            if k < 13 { MINT } else { ACCENT }
                        } else {
                            LINE
                        };
                        p.rect_filled(rect(dx - 113. + k as f32 * 5., y - 5., 3., 10.), 2, col);
                    }
                }
            }
        } else {
            stroke_dot(p, pos2(x + 233., y), MINT);
            label(
                p,
                pos2(x + 249., y),
                l.t("Bereit zum Trennen", "Ready to separate"),
                bold(15.),
                SOFT,
            );
            label(
                p,
                pos2(x + 410., y),
                "44.1 kHz    /    Stereo",
                mono(12.),
                DIM,
            );
        }
        let right = r.right();
        let hit = click(ui, "lang", rect(right - 289., y - 16., 38., 32.))
            .on_hover_text(l.t("English", "Deutsch"));
        if hit.hovered() {
            p.rect_filled(hit.rect, 6, HOVER);
        }
        center(p, hit.rect.center(), l.t("EN", "DE"), bold(13.), SOFT);
        if hit.clicked() {
            self.lang.flip()
        }
        if tool(
            ui,
            "help",
            rect(right - 246., y - 17., 34., 34.),
            Glyph::Info,
            SOFT,
            l.t("Hilfe und Lizenzen", "Help and licenses"),
        ) {
            self.dialog = Some(Dialog::Info)
        }
        if tool(
            ui,
            "open",
            rect(right - 205., y - 17., 34., 34.),
            Glyph::Folder,
            SOFT,
            l.t("Song oder Spuren laden", "Open song or stems"),
        ) {
            self.pick()
        }
        let save = rect(right - 161., y - 19., 139., 38.);
        let title = l.t("Exportieren", "Export");
        if self.monitoring() {
            if btn(ui, "export", save, title, Some(Glyph::Save), true) {
                self.dialog = Some(Dialog::Export)
            }
        } else if self.mix.is_some() {
            if btn(
                ui,
                "back",
                save,
                l.t("Zu den Spuren", "Back to stems"),
                None,
                false,
            ) {
                self.switch(false)
            }
        } else {
            panel(p, save, 8, PANEL);
            icon(p, save.left_center() + vec2(21., 0.), Glyph::Save, 16., DIM);
            center(p, save.center() + vec2(10., 0.), title, bold(14.), DIM);
        }
    }
    fn drop_area(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter();
        let l = self.lang;
        let x = r.left() + r.width() * 0.042;
        let y = r.center().y;
        let hit = click(ui, "drop", r);
        paint_cover(ui, &self.cover, r, 16);
        art::ribbons(p, r, 1.);
        if hit.hovered() {
            p.rect_stroke(
                r,
                16,
                Stroke::new(1., ACCENT.gamma_multiply(0.7)),
                StrokeKind::Inside,
            );
        }
        label(
            p,
            pos2(x, y - 108.),
            l.t("01    /    A U D I O Q U E L L E", "01    /    S O U R C E"),
            bold(12.),
            ACCENT,
        );
        fit(
            p,
            pos2(x, y - 63.),
            l.t("Song hier ablegen", "Drop a song here"),
            45.,
            r.width() * 0.35,
            TEXT,
        );
        label(
            p,
            pos2(x, y - 16.),
            "WAV  ·  MP3  ·  FLAC  ·  M4A  ·  AIFF  ·  WebM",
            reg(14.),
            SOFT,
        );
        let open = rect(x, y + 19., 164., 45.);
        let pressed = btn(
            ui,
            "choose",
            open,
            l.t("Song laden", "Choose audio"),
            Some(Glyph::Folder),
            true,
        );
        label(
            p,
            pos2(x, y + 97.),
            l.t(
                "Mehrere Dateien als fertige Spuren laden",
                "Open multiple files as ready-made stems",
            ),
            reg(14.),
            SOFT,
        );
        if pressed || hit.clicked() {
            self.pick()
        }
    }
    pub(super) fn overlay(&self, ui: &Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0, Color32::from_black_alpha(206));
        p.rect_stroke(
            r.shrink(20.),
            15,
            Stroke::new(2., ACCENT),
            StrokeKind::Inside,
        );
        center(
            p,
            r.center(),
            self.lang.t("Audio hier ablegen", "Drop audio here"),
            bold(36.),
            TEXT,
        )
    }
    fn models(&mut self, ui: &Ui, r: Rect) {
        let p = ui.painter();
        let l = self.lang;
        let tight = r.height() < 194.;
        let header = if tight { 34. } else { 42. };
        let y = r.top() + header / 2. - 2.;
        label(
            p,
            pos2(r.left(), y),
            l.t("Modell wählen", "Choose a model"),
            bold(19.),
            TEXT,
        );
        right(
            p,
            pos2(r.right(), y),
            l.t(
                "02    /    T R E N N U N G",
                "02    /    S E P A R A T I O N",
            ),
            bold(11.),
            DIM,
        );
        let gap = 13.;
        let w = (r.width() - 2. * gap) / 3.;
        for (i, (mode, tint, title, lines)) in [
            (
                Mode::Fast,
                MINT,
                l.t("Schnell", "Fast"),
                [
                    l.t(
                        "Drums, Bass, Gesang und Rest",
                        "Drums, bass, vocals and other",
                    ),
                    l.t("Für den ersten Hörvergleich", "For a quick listening pass"),
                ],
            ),
            (
                Mode::Six,
                rgb(112, 184, 255),
                l.t("Gitarre & Piano", "Guitar & piano"),
                [
                    l.t(
                        "Zwei weitere Instrumentenspuren",
                        "Two extra instrument tracks",
                    ),
                    l.t("Für Band und Begleitung", "For bands and backing tracks"),
                ],
            ),
            (
                Mode::Quality,
                ACCENT,
                l.t("Beste Qualität", "Best quality"),
                [
                    l.t(
                        "Auch Keys, Streicher, Bläser und FX",
                        "Includes keys, strings, winds and FX",
                    ),
                    l.t(
                        "Hoher Rechenaufwand · kurze Ausschnitte",
                        "Slow on CPU · try a short passage",
                    ),
                ],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let card = rect(
                r.left() + i as f32 * (w + gap),
                r.top() + header,
                w,
                r.height() - header,
            );
            let hit = click(ui, ("model", i), card).on_hover_text(mode.names().join("  ·  "));
            if hit.clicked() {
                self.mode = mode;
            }
            let selected = self.mode == mode;
            let fill = if selected {
                PANEL.lerp_to_gamma(tint, 0.085)
            } else if hit.hovered() {
                HOVER
            } else {
                PANEL
            };
            p.rect(
                card,
                12,
                fill,
                Stroke::new(
                    if selected { 1.6 } else { 1. },
                    if selected { tint } else { LINE },
                ),
                StrokeKind::Inside,
            );
            let x = card.left() + 18.;
            let cy = card.top() + if tight { 23. } else { 29. };
            let top = pos2(card.right() - 25., cy);
            if selected {
                p.circle_filled(top, 10., tint);
                icon(p, top, Glyph::Check, 15., DARK)
            } else {
                p.circle_stroke(top, 9., Stroke::new(1.3, DIM));
            }
            let plur = l.t("SPUREN", "STEMS");
            let chip = format!("{:02}   {}", mode.names().len(), plur);
            label(p, pos2(x, cy), chip, bold(11.5), tint);
            label(p, pos2(x + 95., cy), mode.model(), mono(12.), SOFT);
            fit(
                p,
                pos2(x, card.top() + card.height() * 0.397),
                title,
                if tight { 21. } else { 24. },
                w - 40.,
                TEXT,
            );
            clipped(
                p,
                pos2(x, card.bottom() - if tight { 46. } else { 56. }),
                w - 31.,
                lines[0],
                reg(14.5),
                SOFT,
            );
            clipped(
                p,
                pos2(x, card.bottom() - if tight { 22. } else { 28. }),
                w - 31.,
                lines[1],
                reg(13.),
                if selected { tint } else { DIM },
            );
        }
    }
    fn prepare(&mut self, ui: &Ui, r: Rect, s: &Session) {
        let p = ui.painter();
        let l = self.lang;
        let banner = rect(
            r.left(),
            r.top(),
            r.width(),
            (r.height() * 0.29).clamp(90., 124.),
        );
        paint_cover(ui, &self.cover, banner, 13);
        art::ribbons(p, banner, 0.54);
        let x = r.left() + 22.;
        let y = banner.center().y;
        let meta = format!(
            "{}    /    {:.1} kHz    /    {}    /    {}",
            s.path
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("Audio")
                .to_ascii_uppercase(),
            s.input_rate as f32 * 0.001,
            clock(s.frames()),
            self.mode.model()
        );
        let meta = format!("{meta}    /    {}", suggestion(s, self.bpm, self.key));
        clipped(
            p,
            pos2(x, y - 20.),
            r.width() - 410.,
            &meta,
            bold(13.),
            ACCENT,
        );
        clipped(
            p,
            pos2(x, y + 12.),
            r.width() - 410.,
            &s.title,
            bold(30.),
            TEXT,
        );
        let button = rect(r.right() - 208., y - 22., 185., 44.);
        if btn(
            ui,
            "single-midi",
            rect(button.left() - 161., y - 22., 149., 44.),
            "Audio → MIDI",
            Some(Glyph::Notes),
            false,
        ) {
            self.open_midi()
        }
        if btn(
            ui,
            "split",
            button,
            l.t("Stems trennen", "Separate stems"),
            Some(Glyph::Sliders),
            true,
        ) {
            self.split()
        }
        let controls = banner.bottom() + 29.;
        label(
            p,
            pos2(r.left(), controls),
            l.t("Ausschnitt", "Selection"),
            bold(18.),
            TEXT,
        );
        let secs = (self.region.len() as f64) / RATE as f64;
        label(
            p,
            pos2(r.left() + 106., controls),
            format!("{secs:.2} s"),
            mono(13.),
            MINT,
        );
        if self.zoom.is_some() || self.region.len() < s.frames() {
            let text = if self.zoom.is_some() {
                l.t("Übersicht", "Zoom out")
            } else {
                "Zoom"
            };
            if btn(
                ui,
                "zoom-src",
                rect(r.left() + 214., controls - 16., 114., 32.),
                text,
                Some(Glyph::Search),
                false,
            ) {
                self.toggle_zoom()
            }
        } else if self.mode == Mode::Quality {
            label(
                p,
                pos2(r.left() + 220., controls),
                l.t(
                    "DeFormer-M braucht pro Abschnitt mehrere Minuten.",
                    "DeFormer-M can take minutes per window.",
                ),
                reg(13.5),
                SOFT,
            );
        }
        self.range_tools(ui, r, controls, s.frames());
        let area = rect(
            r.left(),
            controls + 24.,
            r.width(),
            r.bottom() - controls - 24.,
        );
        panel(p, area, 10, BAR_BG);
        let mut track = area.shrink2(vec2(14., 12.));
        track.min.y += 23.;
        self.ruler(ui, track, s.frames());
        self.wave(ui, track, &s.original, ACCENT, 1.);
        self.cursor(ui, track, s.frames());
    }
    pub(super) fn range_tools(&mut self, ui: &Ui, r: Rect, y: f32, n: usize) {
        let l = self.lang;
        let layout = rect(r.right() - 324., y - 16., 230., 32.);
        let label = format!(
            "{}   –   {}",
            precise(self.region.start),
            precise(self.region.end)
        );
        if btn(ui, "duration", layout, &label, None, false) {
            self.open_range()
        }
        if btn(
            ui,
            "entire",
            rect(r.right() - 86., y - 16., 86., 32.),
            l.t("Alles", "All"),
            None,
            false,
        ) {
            self.set_range(0..n)
        }
    }
}
