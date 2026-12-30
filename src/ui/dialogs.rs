use super::layout::segment;
use super::*;
fn modal(id: &str) -> Modal {
    let key = Id::new(id);
    Modal::new(key)
        .area(Modal::default_area(key).fade_in(false))
        .frame(
            Frame::new()
                .fill(PANEL)
                .inner_margin(23)
                .stroke(Stroke::new(1., HOVER))
                .corner_radius(15),
        )
        .backdrop_color(Color32::from_black_alpha(178))
}
fn button(ui: &mut Ui, label: &str, w: f32, ok: bool, primary: bool) -> bool {
    ui.add_enabled(
        ok,
        Button::new(
            RichText::new(label)
                .font(bold(14.))
                .color(if primary { DARK } else { TEXT }),
        )
        .fill(if primary { ACCENT } else { HOVER })
        .corner_radius(7)
        .stroke(Stroke::NONE)
        .min_size(vec2(w, 35.)),
    )
    .clicked()
}
fn note(ui: &mut Ui, text: impl ToString) {
    ui.label(RichText::new(text.to_string()).font(reg(14.)).color(SOFT));
}
fn headline(ui: &mut Ui, text: impl ToString) {
    ui.label(RichText::new(text.to_string()).font(bold(22.)).color(TEXT));
}
fn accent(ui: &mut Ui, text: impl ToString) {
    ui.label(
        RichText::new(text.to_string())
            .font(bold(15.))
            .color(ACCENT),
    );
}
fn elapsed(d: f32) -> String {
    let t = d.round() as usize;
    if t < 60 {
        format!("{t} s")
    } else if t < 3600 {
        format!("{} min {:02} s", t / 60, t % 60)
    } else {
        format!("{} h {:02} min", t / 3600, t / 60 % 60)
    }
}
fn folder(path: &Path) -> std::io::Result<()> {
    let viewer = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    std::process::Command::new(viewer).arg(path).spawn()?;
    Ok(())
}
fn field(ui: &mut Ui, value: &mut String, w: f32, focus: bool) -> Response {
    let mut response = TextEdit::singleline(value)
        .desired_width(w)
        .font(reg(17.))
        .char_limit(64)
        .margin(Margin::symmetric(9, 8))
        .show(ui);
    if focus {
        response.response.request_focus();
        let start = eframe::egui::text::CCursor::default();
        let end = eframe::egui::text::CCursor::new(value.chars().count());
        response
            .state
            .cursor
            .set_char_range(Some(eframe::egui::text::CCursorRange::two(start, end)));
        response.state.store(ui.ctx(), response.response.id);
    }
    response.response
}
impl Separator {
    pub(super) fn busy(&self, ctx: &Context) {
        let Some(job) = self.job.as_ref() else { return };
        let l = self.lang;
        let pct = job.task.progress();
        let (requested, paused, waited) = job.task.pause_info();
        let seconds = job.start.elapsed().saturating_sub(waited).as_secs_f32();
        let running_inference = matches!(job.kind, Action::Separate(_) | Action::Midi);
        modal("busy").show(ctx,|ui|{
            ui.set_width(457.);
            let (head,desc)=match job.kind{
                Action::Read=>(l.t("Audio wird geladen","Loading audio"),l.t("Einlesen und auf 44,1 kHz vorbereiten","Preparing audio at 44.1 kHz").to_string()),
                Action::Save=>(l.t("Export läuft","Exporting tracks"),l.t("Alle Spuren mit gleichem Start und gleicher Länge","Writing aligned tracks of equal length").to_string()),
                Action::Midi=>{
                    let count=self.plan.count();
                    let j=job.task.current_part().min(count.saturating_sub(1));
                    let (i,r)=self.plan.routes.iter().copied().enumerate().filter(|(_,r)|*r!=Route::Skip).nth(j).unwrap_or((0,Route::Notes));
                    let title=self.current().map(|s|s.stems.get(i).map_or(&s.title,|t|&t.name)).map_or("",String::as_str);
                    let model=if r==Route::Drums{"Dettato Drums"}else if self.plan.detail==Detail::Full{"Dettato + Evidence"}else{"Dettato"};
                    (l.t("MIDI wird erstellt","Transcribing MIDI"),format!("{} / {count}    ·    {}    ·    {model}",j+1,title.chars().take(24).collect::<String>()))
                }
                Action::Separate(mode)=>{
                    let info=format!("{}    /    {} {}    /    {} – {}",mode.model(),mode.names().len(),l.t("Spuren","tracks"),precise(self.region.start),precise(self.region.end));
                    (l.t("Stems werden getrennt","Separating stems"),info)
                }
            };
            let title=if job.task.cancelled(){l.t("Abbruch …","Cancelling …")}
                else if paused{l.t("Pausiert","Paused")}
                else if requested{l.t("Pause nach diesem Abschnitt …","Pausing after this block …")}
                else{head};
            headline(ui,title);accent(ui,desc);
            ui.add_space(8.);
            let (r,_)=ui.allocate_exact_size(vec2(457.,11.),Sense::hover());
            ui.painter().rect_filled(r,5,BG);
            if pct==0.{
                let x=(seconds*2.5).sin()*0.5+0.5;
                ui.painter().rect_filled(rect(r.left()+x*387.,r.top(),70.,11.),5,MINT);
            }else{
                ui.painter().rect_filled(rect(r.left(),r.top(),(r.width()*pct).max(5.),11.),5,MINT);
            }
            let ratio=if job.kind==Action::Midi{pct}else{((pct-0.015)/0.965).clamp(0.,1.)};
            ui.horizontal(|ui|{
                let pct=if pct<=0.{l.t("Vorbereitung","Preparing").into()}else{format!("{:.1} %",100.*pct)};
                note(ui,format!("{}    ·    {}",pct,elapsed(seconds)));
                if running_inference&&!requested&&ratio>0.001&&ratio<0.99&&seconds>=6.{
                    let left=elapsed(seconds*(1.-ratio)/ratio);
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{note(ui,format!("{} {left}",l.t("Noch ca.","About")));});
                }
            });
            if job.kind==Action::Separate(Mode::Quality){
                ui.add_space(6.);
                note(ui,l.t("DeFormer-M benötigt viel Rechenzeit. Du kannst abbrechen und für einen ersten Durchlauf Schnell wählen.","DeFormer-M is compute intensive. You can cancel and choose Fast for a first pass."));
            }
            ui.add_space(7.);
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                if button(ui,l.t("Abbrechen","Cancel"),119.,!job.task.cancelled(),false){job.task.cancel()}
                if running_inference{
                    if button(ui,if requested{l.t("Fortsetzen","Resume")}else{"Pause"},106.,!job.task.cancelled(),requested){
                        job.task.request_pause(!requested);
                    }
                    let label=if self.boost{"Boost"}else{"Eco"};
                    #[cfg(windows)]
                    let gpu = job.task.gpu;
                    #[cfg(target_os = "macos")]
                    let gpu = job.task.metal == Some(true);
                    #[cfg(any(windows, target_os = "macos"))]
                    let label=if gpu {if self.boost {"GPU + Boost"} else {"GPU + Eco"}} else {label};
                    note(ui,format!("{label}   ·   {} CPU",job.task.threads()));
                }
            });
        });
    }
    pub(super) fn dialogs(&mut self, ctx: &Context) {
        let Some(which) = self.dialog else { return };
        let l = self.lang;
        let mut close = false;
        let dlg = modal("dialog").show(ctx, |ui| {
            ui.set_width(if which == Dialog::Midi {
                780.
            } else if which == Dialog::Export {
                650.
            } else {
                500.
            });
            let title = match which {
                Dialog::Rename(_) => l.t("Spur umbenennen", "Rename track"),
                Dialog::Midi => l.t("Audio in MIDI umwandeln", "Audio to MIDI"),
                Dialog::Export => l.t("Spuren exportieren", "Export tracks"),
                Dialog::Saved => l.t("Export abgeschlossen", "Export complete"),
                Dialog::About => "Musicus Stem Separator",
                Dialog::Models => l.t("Optionales Modell", "Optional model"),
                Dialog::Info => "Musicus Stem Separator",
                Dialog::Range => {
                    if self.monitoring() {
                        l.t("Loop einstellen", "Set loop")
                    } else {
                        l.t("Ausschnitt festlegen", "Set selection")
                    }
                }
                Dialog::Error => l.t(
                    "Vorgang nicht abgeschlossen",
                    "Could not complete this action",
                ),
            };
            ui.horizontal(|ui| {
                headline(ui, title);
                if matches!(which, Dialog::About | Dialog::Info) {
                    ui.hyperlink_to(l.t("Handbuch", "User guide"), l.guide_url());
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(29.), Sense::hover());
                    if tool(
                        ui,
                        "close",
                        r,
                        Glyph::Close,
                        SOFT,
                        l.t("Schließen", "Close"),
                    ) {
                        close = true
                    }
                });
            });
            ui.add_space(8.);
            match which {
                Dialog::About => {
                    accent(ui,concat!("Version ", env!("CARGO_PKG_VERSION"), "    ·    © 2026 Christian Schrinner"));
                    ui.add_space(8.);
                    note(ui,l.t("Eigener Anwendungscode und Dokumentation unter der MIT-Lizenz. Bitte Copyright und Lizenztext beibehalten.","Original application code and documentation use the MIT License. Retain the copyright and permission notices."));
                    ui.add_space(8.);
                    ScrollArea::vertical().max_height(188.).scroll_bar_visibility(eframe::egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui, |ui| note(ui,include_str!("../../LICENSE")));
                    ui.add_space(10.);
                    note(ui,l.t("Separate Lizenzen für Drittanbieter. DeFormer-Hilfsprogramm und Modell nur für nichtkommerzielle Nutzung (CC BY-NC 4.0). Siehe CREDITS.md.","Third-party terms apply separately. DeFormer helper and model for noncommercial use only (CC BY-NC 4.0). See CREDITS.md."));
                    ui.add_space(10.);
                    if button(ui,l.t("Modell verwalten","Manage model"),180.,true,true) {self.dialog=Some(Dialog::Models)}
                }
                Dialog::Models => self.model_setup(ui,&mut close),
                Dialog::Info => self.info(ui),
                Dialog::Error => {
                    note(ui, &self.error);
                    ui.add_space(7.);
                    if button(ui, "OK", 108., true, true) {
                        close = true
                    }
                }
                Dialog::Saved => {
                    if let Some(path) = self.saved.as_ref() {
                        accent(ui, l.t("Gespeichert in", "Saved in"));
                        note(ui, path.display());
                        ui.add_space(8.);
                        if button(ui, l.t("Ordner öffnen", "Show in folder"), 164., true, true) {
                            match folder(path) {
                                Ok(()) => close = true,
                                Err(e) => self.show_error(e),
                            }
                        }
                    }
                }
                Dialog::Midi => self.midi_dialog(ui, &mut close),
                Dialog::Export => self.export_dialog(ui, &mut close),
                Dialog::Rename(i) => self.rename_dialog(ui, i, &mut close),
                Dialog::Range => self.range_dialog(ui, &mut close),
            }
        });
        self.first_focus = false;
        if (close || dlg.should_close()) && self.dialog == Some(which) {
            self.download = None;
            self.dialog = None
        }
    }
    fn model_setup(&mut self, ui: &mut Ui, close: &mut bool) {
        let l = self.lang;
        ui.horizontal(|ui| {
            accent(ui, "DeFormer-M    ·    610 MB");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, l.t("EN", "DE"), 48., true, false) {
                    self.lang.flip()
                }
            });
        });
        note(ui,l.t("Zwölf Instrumentengruppen für „Beste Qualität“. Schnell, Gitarre & Piano und MIDI funktionieren auch ohne Download.","Separate 12 instrument groups with Best quality. Fast, Guitar & piano and MIDI already work offline."));
        ui.add_space(10.);
        accent(
            ui,
            l.t(
                "Nur für nichtkommerzielle Nutzung",
                "Noncommercial use only",
            ),
        );
        note(ui,l.t("Modell und separates Hilfsprogramm von Meta bzw. nach Metas Vorlage. Der Download erfolgt direkt von Hugging Face. Deine Musik bleibt auf diesem Gerät.","The model and separate helper adapted from Meta’s code use CC BY-NC 4.0. Musicus downloads the model directly from Hugging Face. Your audio stays on this device."));
        ui.horizontal(|ui| {
            ui.hyperlink_to(
                "Meta · Hugging Face",
                "https://huggingface.co/facebook/DeFormer",
            );
            ui.hyperlink_to(
                "CC BY-NC 4.0",
                "https://creativecommons.org/licenses/by-nc/4.0/",
            );
        });
        ui.add_space(12.);
        if let Some(rx) = &self.download {
            loop {
                match rx.try_recv() {
                    Ok(models::Update::Bytes(n)) => self.downloaded = n,
                    Ok(models::Update::Done(result)) => {
                        self.download = None;
                        if let Err(e) = result {
                            self.model_error = e.to_string()
                        }
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(_) => {
                        self.download = None;
                        self.model_error =
                            l.t("Download unterbrochen", "Download interrupted").into();
                        break;
                    }
                }
            }
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        if self.download.is_some() {
            ui.add(
                ProgressBar::new(self.downloaded as f32 / models::BYTES as f32).show_percentage(),
            );
            if button(ui, l.t("Abbrechen", "Cancel"), 130., true, false) {
                self.download = None
            }
            return;
        }
        if !models::available() && !cfg!(test) {
            note(
                ui,
                l.t(
                    "Hilfsprogramm fehlt. Bitte das vollständige Paket entpacken.",
                    "Helper missing. Extract the full application package.",
                ),
            );
            return;
        }
        let installed = models::installed();
        if installed {
            accent(ui, l.t("Installiert", "Installed"))
        }
        if !self.model_error.is_empty() {
            note(ui, &self.model_error)
        }
        ui.horizontal(|ui| {
            if button(
                ui,
                if installed {
                    l.t("Erneut laden", "Reinstall")
                } else {
                    l.t("Herunterladen", "Download")
                },
                160.,
                true,
                true,
            ) {
                self.downloaded = 0;
                self.model_error.clear();
                self.download = Some(models::download());
                ui.ctx().request_repaint();
            }
            if button(ui, l.t("Schließen", "Close"), 110., true, false) {
                *close = true
            }
            if !installed
                && button(
                    ui,
                    l.t("Nicht mehr fragen", "Don’t ask again"),
                    170.,
                    true,
                    false,
                )
            {
                match models::skip() {
                    Ok(()) => *close = true,
                    Err(e) => self.model_error = e.to_string(),
                }
            }
        });
        ui.add_space(6.);
        note(
            ui,
            l.t(
                "Über das Musicus-Logo kannst du dieses Fenster wieder öffnen.",
                "Click the Musicus logo to reopen this setup.",
            ),
        );
    }
    fn rename_dialog(&mut self, ui: &mut Ui, i: usize, close: &mut bool) {
        let l = self.lang;
        let original = self.mix.as_ref().unwrap().stems[i].default_name.clone();
        note(
            ui,
            format!(
                "{:02}    /    {}  ·  {}",
                i + 1,
                original,
                l.t(
                    "Eigener Name oder Vorgabe",
                    "Type a name or choose a preset"
                )
            ),
        );
        field(ui, &mut self.entry, 480., self.first_focus);
        ui.add_space(3.);
        for names in PRESETS.chunks(4) {
            ui.horizontal(|ui| {
                for &name in names {
                    let selected = name == self.entry;
                    if ui
                        .add_sized(
                            [119., 32.],
                            Button::new(RichText::new(name).font(bold(13.)).color(if selected {
                                DARK
                            } else {
                                TEXT
                            }))
                            .fill(if selected { MINT } else { LINE })
                            .corner_radius(6)
                            .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        self.entry = name.to_owned();
                    }
                }
            });
        }
        ui.add_space(8.);
        let ok = !self.entry.trim().is_empty() && !self.entry.chars().any(char::is_control);
        ui.horizontal(|ui| {
            if button(ui, l.t("Originalname", "Default name"), 125., true, false) {
                self.entry = original.clone()
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, l.t("Übernehmen", "Apply"), 113., ok, true)
                    || ok && ui.input(|i| i.key_pressed(Key::Enter))
                {
                    self.mix.as_mut().unwrap().stems[i].name = self.entry.trim().to_string();
                    self.changed = true;
                    *close = true;
                }
                if button(ui, l.t("Abbrechen", "Cancel"), 109., true, false) {
                    *close = true
                }
            });
        });
    }
    fn range_dialog(&mut self, ui: &mut Ui, close: &mut bool) {
        let l = self.lang;
        let end = self.current().unwrap().frames();
        note(
            ui,
            l.t(
                "Sekunden oder Minuten und Sekunden eingeben, z. B. 0:54 bis 1:19.",
                "Enter seconds or minutes and seconds, e.g. 0:54 to 1:19.",
            ),
        );
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(245.);
                accent(ui, l.t("Von", "From"));
                field(ui, &mut self.entry, 214., self.first_focus);
            });
            ui.vertical(|ui| {
                ui.set_width(245.);
                accent(ui, l.t("Bis", "To"));
                field(ui, &mut self.end, 214., false);
            });
        });
        let bound = |s: &str, old: usize| {
            if s == precise(old) {
                Some(old)
            } else if s == precise(end) {
                Some(end)
            } else {
                parse_time(s)
            }
        };
        let interval = bound(&self.entry, self.region.start)
            .zip(bound(&self.end, self.region.end))
            .filter(|(a, b)| *a < *b && *b <= end);
        if let Some((a, b)) = interval {
            note(
                ui,
                format!(
                    "{}    /    {} {}",
                    precise(b - a),
                    l.t("Gesamt", "Total"),
                    precise(end)
                ),
            )
        } else {
            accent(
                ui,
                format!(
                    "{}  00:00 – {}",
                    l.t("Gültiger Bereich", "Valid range"),
                    precise(end)
                ),
            )
        }
        ui.add_space(9.);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if (button(
                ui,
                l.t("Übernehmen", "Apply"),
                120.,
                interval.is_some(),
                true,
            ) || ui.input(|i| i.key_pressed(Key::Enter)))
                && let Some((a, b)) = interval
            {
                self.set_range(a..b);
                self.repeat = true;
                *close = true;
            }
            if button(ui, l.t("Abbrechen", "Cancel"), 109., true, false) {
                *close = true
            }
        });
    }
    fn export_dialog(&mut self, ui: &mut Ui, close: &mut bool) {
        let l = self.lang;
        let Some(s) = self.mix.clone() else {
            *close = true;
            return;
        };
        let options = &mut self.formats;
        ui.horizontal(|ui| {
            accent(
                ui,
                format!(
                    "{} {}   /   44.1 kHz   /   Stereo   /   {}",
                    s.tracks(),
                    l.t("Spuren", "tracks"),
                    precise(s.frames())
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let size = options.size(&s);
                let label = l.t("Dateigröße", "Export size");
                note(
                    ui,
                    if size < 1_000_000 {
                        format!("{label}  ≈ {:.1} kB", size as f64 / 1e3)
                    } else {
                        format!("{label}  ≈ {:.1} MB", size as f64 / 1e6)
                    },
                );
            });
        });
        note(
            ui,
            l.t(
                "Alle Spuren starten synchron. Solo, Mute und Pegel gelten nur für die Vorschau.",
                "All stems start together. Solo, mute and faders only affect monitoring.",
            ),
        );
        ui.add_space(8.);
        let (tabs, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        if let Some(bundle) = segment(
            ui,
            "export-mode",
            tabs,
            l.t("Einzelformate", "Individual formats"),
            "Universal Studio Bundle",
            options.bundle,
        ) {
            options.bundle = bundle;
        }
        ui.add_space(8.);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 33.),
            Layout::left_to_right(Align::Center),
            |ui| {
                if options.bundle {
                    accent(
                        ui,
                        l.t("Audio   /   WAV pro Spur", "Audio   /   WAV per track"),
                    );
                } else {
                    ui.checkbox(&mut options.wav, l.t("WAV pro Spur", "WAV per track"));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(225., 33.), Sense::hover());
                    if let Some(f) =
                        segment(ui, "format", r, "24-bit PCM", "32-bit float", options.float)
                    {
                        options.float = f;
                        if !options.bundle {
                            options.wav = true;
                        }
                    }
                });
            },
        );
        note(
            ui,
            l.t(
                "WAV-Import in Ableton Live, FL Studio, Pro Tools, GarageBand und Logic Pro.",
                "Import WAVs in Ableton Live, FL Studio, Pro Tools, GarageBand and Logic Pro.",
            ),
        );
        ui.add_space(6.);
        if options.bundle {
            accent(
                ui,
                l.t(
                    "DAWproject   /   Eingebettete Audiospuren",
                    "DAWproject   /   Embedded audio tracks",
                ),
            );
        } else {
            ui.checkbox(
                &mut options.apple,
                l.t(
                    "GarageBand / Logic Pro   ·   .band (experimentell)",
                    "GarageBand / Logic Pro   ·   .band (experimental)",
                ),
            );
            ui.checkbox(
                &mut options.dawproject,
                l.t(
                    "DAWproject   ·   Audioprojekt (.dawproject)",
                    "DAWproject   ·   Audio project (.dawproject)",
                ),
            );
        }
        note(
            ui,
            "Bitwig Studio · Studio One · Cubase · Cubasis · VST Live · n-Track Studio",
        );
        ui.add_space(6.);
        if options.bundle {
            accent(
                ui,
                l.t(
                    "Session.json   /   Importanleitung (HTML)",
                    "Session.json   /   Offline import guide (HTML)",
                ),
            );
            if !s.has_midi() {
                note(
                    ui,
                    l.t(
                        "Für MIDI zuerst die gewünschten Spuren transkribieren.",
                        "Audio only for now. Transcribe first to include MIDI.",
                    ),
                );
            }
        }
        if s.has_midi() {
            let parts = s.stems.iter().filter_map(|t| t.midi.as_ref());
            let n = parts.clone().count();
            let notes: usize = parts.map(|p| p.notes.len()).sum();
            let label = if options.bundle {
                l.t("MIDI gesamt und einzeln", "Combined and individual MIDI")
            } else {
                l.t("MIDI-Datei", "MIDI file")
            };
            let summary = format!(
                "{label}    ·    {n} {}    /    {notes} {}    (.mid)",
                l.t("Spuren", "tracks"),
                l.t("Noten", "notes")
            );
            if options.bundle {
                accent(ui, summary)
            } else {
                ui.checkbox(&mut options.midi, summary);
            }
            if notes == 0 && (options.bundle || options.midi) {
                accent(
                    ui,
                    l.t(
                        "Keine Noten erkannt. Die MIDI-Spuren sind leer.",
                        "No notes detected. MIDI tracks are empty.",
                    ),
                )
            }
        } else if button(
            ui,
            l.t("MIDI erstellen …", "Transcribe MIDI …"),
            172.,
            true,
            false,
        ) {
            self.open_midi();
            return;
        }
        ui.separator();
        self.grid_options(ui, s.estimate);
        let options = &self.formats;
        if options.bundle {
            note(
                ui,
                l.t(
                    "Tempo, Takt und Tonart stehen in Session.json.",
                    "Session.json records tempo, meter and key.",
                ),
            );
        } else if options.apple || options.dawproject || options.midi {
            note(
                ui,
                l.t(
                    "Tonart nur in MIDI. Taktart in MIDI und DAWproject. GarageBand verwendet 4/4.",
                    "Key goes to MIDI only. Meter goes to MIDI and DAWproject. GarageBand uses 4/4.",
                ),
            );
        }
        let scale = export::factor(&s);
        if scale < 1.
            && (options.bundle
                || options.apple
                || options.dawproject
                || options.wav && !options.float)
        {
            let msg = l.t(
                "Pegel aller 24-Bit-Spuren zum Schutz vor Clipping",
                "Shared 24-bit gain to prevent clipping",
            );
            note(ui, format!("{msg}   {:.2} dB", 20. * scale.log10()));
        }
        let pick = actions(
            ui,
            l,
            close,
            l.t("Zielordner wählen", "Choose folder"),
            164.,
            options.count() > 0,
        );
        if pick {
            let mut dlg =
                rfd::FileDialog::new().set_title(l.t("Exportordner wählen", "Choose destination"));
            if let Some(dir) = self.last_dir.as_ref() {
                dlg = dlg.set_directory(dir);
            } else if let Some(dir) = s.path.parent() {
                dlg = dlg.set_directory(dir)
            }
            if let Some(dest) = dlg.pick_folder() {
                self.save(dest)
            }
        }
    }
    fn info(&self, ui: &mut Ui) {
        let l = self.lang;
        accent(
            ui,
            concat!(
                env!("CARGO_PKG_VERSION"),
                "    /    HT-Demucs     ·     HT-Demucs 6s     ·     DeFormer-M"
            ),
        );
        #[cfg(target_os = "macos")]
        note(ui,l.t("Beste Qualität wählen und unten links von CPU auf GPU umschalten. Metal benötigt Apple Silicon und macOS 15 oder neuer.","Choose Best quality, then click CPU at the lower left to switch to GPU. Metal requires Apple Silicon and macOS 15 or later."));
        note(ui,l.t("Eine Datei zum Trennen öffnen oder bis zu zwölf gleich lange Spuren laden. Lokal, ohne Aufnahme. Eco nutzt einen CPU-Thread, Boost bis zu vier.","Open a song to split, or load up to twelve aligned tracks. Local processing, no recording. Eco uses one CPU thread. Boost uses up to four."));
        ui.add_space(4.);
        accent(ui, l.t("Modell und Ausschnitt", "Model and selection"));
        note(ui,l.t("Schnell für den ersten Eindruck. Gitarre & Piano für Bands. Beste Qualität bietet zwölf Gruppen, kostet aber viel Zeit. Leise Spuren können Übersprechen enthalten. Ziehe über die Wellenform oder klicke auf die Zeitangabe.","Use Fast for a first pass. Guitar & piano adds two groups. Best quality gives twelve groups and takes much longer. Quiet tracks may contain bleed. Drag on a waveform or click the time range."));
        ui.add_space(4.);
        accent(ui, l.t("Vorhören", "Listening"));
        note(ui,l.t("Dreieck für eine Spur. S kombiniert mehrere Soli. M schaltet stumm. A vergleicht mit dem Original. Leertaste startet oder pausiert. L wiederholt die Auswahl. Z zoomt hinein oder zurück. F2 oder Klick auf den Namen benennt die Spur um.","Use the triangle to hear one track. S combines solos. M mutes. A switches to the original. Space plays or pauses. L loops a selection. Z zooms in or out. F2 or a click on the name renames the track."));
        ui.add_space(4.);
        accent(ui, "MIDI    ·    KobiMusic Dettato + Drums");
        note(ui,l.t("N wechselt zwischen Audio und MIDI. Prüfe Tempo und Tonart, dann höre den Entwurf mit den mitgelieferten Instrumenten. Die erkannten Noten bleiben im Originaltiming.","N switches between audio and MIDI. Check tempo and key, then audition the draft using the included instruments. Notes keep their performance timing."));
        ui.add_space(4.);
        accent(ui, l.t("Nutzung und Lizenzen", "Use and credits"));
        note(ui,l.t("Nur nichtkommerziell nutzbar: DeFormer-M von Meta Platforms, Inc. und verbundenen Unternehmen, CC BY-NC 4.0. Angepasste Inferenz in Rust. Dettato unter Apache 2.0. HT-Demucs und ONNX Runtime unter MIT. Lizenzen liegen der App bei.","Noncommercial only: DeFormer-M by Meta Platforms, Inc. and affiliates, CC BY-NC 4.0. Inference adapted to Rust. Dettato uses Apache 2.0. HT-Demucs and ONNX Runtime use MIT licenses. See included notices."));
    }
}

impl Separator {
    fn grid_options(&mut self, ui: &mut Ui, estimate: grid::Estimate) {
        let l = self.lang;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 29.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().interact_size.y = 29.;
                ui.spacing_mut().item_spacing.x = 6.;
                ui.label(RichText::new("BPM").font(bold(14.)).color(SOFT));
                ui.add(
                    DragValue::new(&mut self.bpm)
                        .range(30.0..=300.)
                        .speed(0.10)
                        .max_decimals(2)
                        .min_decimals(0),
                );
                if ui
                    .add_enabled(
                        self.bpm >= 60.,
                        Button::new("½").min_size(vec2(35., 29.)).corner_radius(6),
                    )
                    .on_hover_text(l.t("Halbes Tempo", "Half tempo"))
                    .clicked()
                {
                    self.bpm = (self.bpm * 50.).round() / 100.;
                }
                if ui
                    .add_enabled(
                        self.bpm <= 150.,
                        Button::new("×2").min_size(vec2(35., 29.)).corner_radius(6),
                    )
                    .on_hover_text(l.t("Doppeltes Tempo", "Double tempo"))
                    .clicked()
                {
                    self.bpm = (self.bpm * 200.).round() / 100.;
                }
                ui.add_space(9.);
                note(ui, l.t("Tonart", "Key"));
                let none = l.t("Keine", "None");
                ComboBox::from_id_salt("key")
                    .width(77.)
                    .selected_text(self.key.map_or_else(|| none.to_string(), |k| k.name()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.key, None, none);
                        ui.horizontal(|ui| {
                            for mode in [false, true] {
                                ui.vertical(|ui| {
                                    for k in grid::Key::all().filter(|x| x.minor() == mode) {
                                        ui.selectable_value(&mut self.key, Some(k), k.name());
                                    }
                                });
                            }
                        });
                    });
                note(ui, l.t("Takt", "Meter"));
                ComboBox::from_id_salt("time_signature")
                    .width(64.)
                    .selected_text(self.signature.label())
                    .show_ui(ui, |ui| {
                        use grid::Meter::*;
                        for sig in [Four, Three, Six, Twelve] {
                            ui.selectable_value(&mut self.signature, sig, sig.label());
                        }
                    });
                if ui
                    .button(l.t("Schätzung", "Reset"))
                    .on_hover_text(l.t("Schätzung übernehmen", "Use the estimated values"))
                    .clicked()
                {
                    self.bpm = estimate.bpm.unwrap_or(120.);
                    self.key = estimate.key;
                }
            },
        );
        let tempo = estimate.bpm.map_or_else(
            || l.t("Tempo offen", "No tempo").into(),
            |v| format!("{v} BPM"),
        );
        let keys = match (estimate.key, estimate.alternative) {
            (Some(key), Some(other)) if estimate.key_margin < 0.10 => format!(
                "{} {} {}   ·   {}",
                key.name(),
                l.t("oder", "or"),
                other.name(),
                l.t("Tonart unsicher", "uncertain key")
            ),
            (Some(key), _) => key.name(),
            _ => l.t("Tonart offen", "No clear key").into(),
        };
        note(
            ui,
            format!(
                "{}    /    {tempo}    /    {keys}",
                l.t("Vorschlag", "Estimate")
            ),
        );
    }
    fn midi_dialog(&mut self, ui: &mut Ui, close: &mut bool) {
        let l = self.lang;
        let Some(s) = self.current().cloned() else {
            *close = true;
            return;
        };
        let source = self.editing_source;
        let input = if source {
            self.region.len()
        } else {
            s.frames()
        };
        let n = self.plan.routes.len();
        let entry = |i: usize| {
            if source {
                (s.title.as_str(), s.original.rms, ACCENT)
            } else {
                let t = &s.stems[i];
                (
                    t.name.as_str(),
                    t.audio.rms,
                    Color32::from_rgb(t.color[0], t.color[1], t.color[2]),
                )
            }
        };
        let quiet = |i: usize| entry(i).1 < 0.008;
        let can_drum = |i: usize| s.stems.get(i).map_or(s.input_rate, |t| t.input_rate) >= 40000;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(256., 35.), Sense::hover());
            let full = self.plan.detail == Detail::Full;
            if let Some(value) = segment(
                ui,
                "detail",
                r,
                l.t("Schnell", "Quick"),
                l.t("Detailliert", "Detailed"),
                full,
            ) {
                self.plan.detail = if value { Detail::Full } else { Detail::Quick };
            }
            ui.add_space(6.);
            if full {
                accent(ui, "Dettato + Evidence    /    Dettato Drums")
            } else {
                accent(ui, "Dettato    /    Dettato Drums")
            }
        });
        note(
            ui,
            if source {
                l.t("Eine MIDI-Spur für den Ausschnitt. Trenne zuerst die Stems, wenn du mehrere Instrumente brauchst.",
              "One MIDI track for the selection. Separate stems first to get individual instruments.")
            } else if self.plan.detail == Detail::Full {
                l.t("Der zweite Durchlauf prüft Tonhöhe und Länge der Noten. Das dauert länger. Schlagzeug nutzt ein eigenes Modell.",
                "A second pass checks the notes and their timing. This takes longer. Drums use a separate model.")
            } else {
                l.t("Weniger Überlappung zwischen den Abschnitten. Kein zweiter Durchlauf. Schlagzeug nutzt ein eigenes Modell.",
                "Less overlap between windows and a single pass for notes. Drums use a separate model.")
            },
        );
        ui.separator();
        ui.horizontal(|ui| {
            accent(
                ui,
                format!(
                    "{} {}    /    {}",
                    self.plan.count(),
                    l.t("MIDI-Spuren", "MIDI tracks"),
                    precise(input)
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !source {
                    if ui.button(l.t("Alle", "All")).clicked() {
                        for i in 0..n {
                            let route = Route::for_name(entry(i).0);
                            self.plan.routes[i] = if route == Route::Drums && !can_drum(i) {
                                Route::Skip
                            } else {
                                route
                            }
                        }
                    }
                    if ui.button(l.t("Keine", "None")).clicked() {
                        self.plan.routes.fill(Route::Skip)
                    }
                    let weak = (0..n).filter(|&i| quiet(i)).count();
                    if weak > 0
                        && ui
                            .button(format!(
                                "{}  ({weak})",
                                l.t("Leise überspringen", "Skip quiet")
                            ))
                            .on_hover_text(l.t(
                                "Spuren unter −42 dBFS RMS ausschließen",
                                "Exclude tracks below −42 dBFS RMS",
                            ))
                            .clicked()
                    {
                        for i in 0..n {
                            if quiet(i) {
                                self.plan.routes[i] = Route::Skip
                            }
                        }
                    }
                }
            });
        });
        let rows = n.div_ceil(2);
        let (area, _) = ui.allocate_exact_size(vec2(780., rows as f32 * 37.), Sense::hover());
        for i in 0..n {
            let x = area.left() + 396. * (i / rows) as f32;
            let y = area.top() + (i % rows) as f32 * 37.;
            let (name, rms, col) = entry(i);
            let v = &mut self.plan.routes[i];
            let row = rect(x, y, 384., 33.);
            let p = ui.painter();
            p.rect_filled(row, 6, BAR_BG);
            p.rect_filled(rect(x + 5., y + 6., 3., 21.), 2, col);
            let hint = if let Some(part) = s.stems.get(i).and_then(|t| t.midi.as_ref()) {
                format!(
                    "{name}    ·    {} · {} {}",
                    part.engine,
                    part.notes.len(),
                    l.t("Noten", "notes")
                )
            } else {
                format!("{name}   ·   {:.1} dBFS RMS", 20. * rms.max(1e-8).log10())
            };
            ui.interact(
                rect(x + 10., y, 135., 33.),
                Id::new(("midi_name", i)),
                Sense::hover(),
            )
            .on_hover_text(hint);
            layout::clipped(
                p,
                pos2(x + 15., y + 16.5),
                130.,
                name,
                bold(13.5),
                if *v == Route::Skip { DIM } else { TEXT },
            );
            if quiet(i) {
                p.circle_filled(pos2(x + 149., y + 16.), 2.5, rgb(244, 191, 90));
            }
            let items = [
                (Route::Notes, l.t("Noten", "Notes")),
                (Route::Bass, "Bass"),
                (Route::Drums, "Drums"),
                (Route::Skip, l.t("Aus", "Skip")),
            ];
            for (j, (route, label)) in items.iter().enumerate() {
                let r = rect(x + 158. + j as f32 * 56., y + 4., 54., 25.);
                let disabled = *route == Route::Drums && !can_drum(i);
                let text = if disabled {
                    l.t(
                        "Für Drums braucht diese Spur mindestens 40 kHz.",
                        "Drums require a source of at least 40 kHz.",
                    )
                } else {
                    match route {
                        Route::Bass => l.t(
                            "Einstimmige Basslinie. Filtert Übersprechen und Obertöne.",
                            "Monophonic bass line. Filter chord bleed and overtones.",
                        ),
                        Route::Notes => l.t(
                            "Alle erkannten Tonhöhen, auch Akkorde.",
                            "All detected pitches, including chords.",
                        ),
                        Route::Drums => l.t(
                            "Schlagzeug auf MIDI-Kanal 10.",
                            "Drum kit on MIDI channel 10.",
                        ),
                        Route::Skip => l.t(
                            "Diese Spur aus der MIDI-Datei weglassen.",
                            "Leave this track out of the MIDI file.",
                        ),
                    }
                };
                let hit = click(ui, ("midi-route", i, j), r).on_hover_text(text);
                if !disabled && hit.clicked() {
                    *v = *route
                }
                let selected = *v == *route;
                let fill = if selected && *route != Route::Skip {
                    col.gamma_multiply(0.22)
                } else if selected || hit.hovered() && !disabled {
                    HOVER
                } else {
                    BAR_BG
                };
                p.rect_filled(r, 5, fill);
                center(
                    p,
                    r.center(),
                    label,
                    bold(13.),
                    if disabled {
                        LINE
                    } else if selected && *route != Route::Skip {
                        col
                    } else if selected {
                        TEXT
                    } else {
                        DIM
                    },
                );
            }
        }
        if (0..n).any(|i| !can_drum(i)) {
            accent(
                ui,
                l.t(
                    "Dettato Drums benötigt eine Aufnahme mit mindestens 40 kHz.",
                    "Dettato Drums needs source audio recorded at 40 kHz or higher.",
                ),
            );
        } else if (0..n).any(quiet) {
            note(ui,l.t("Goldener Punkt   ·   Sehr leise Spur. Hier können Reste anderer Instrumente als Noten erscheinen.",
                        "Gold dot   ·   Very quiet track. Bleed from other instruments can appear as notes."));
        }
        ui.separator();
        self.grid_options(ui, s.estimate);
        note(
            ui,
            l.t(
                "Originaltiming bleibt erhalten. Keine Quantisierung.",
                "Performance timing is preserved. No quantization.",
            ),
        );
        if actions(
            ui,
            l,
            close,
            l.t("MIDI erstellen", "Transcribe"),
            149.,
            self.plan.count() > 0,
        ) {
            self.transcribe()
        }
    }
}

fn actions(
    ui: &mut Ui,
    l: Lang,
    close: &mut bool,
    primary: &str,
    width: f32,
    enabled: bool,
) -> bool {
    ui.add_space(6.);
    ui.separator();
    ui.add_space(6.);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 35.),
        Layout::right_to_left(Align::Center),
        |ui| {
            let clicked = button(ui, primary, width, enabled, true);
            if button(ui, l.t("Abbrechen", "Cancel"), 112., true, false) {
                *close = true
            }
            clicked
        },
    )
    .inner
}
