//! Musicus transport, model picker and session view. Inference and file operations
//! run off the UI thread. Closing a window cancels the associated worker.
use crate::widgets::*;
use eframe::egui::*;
use musicus_stems::{
    PRESETS, RATE, Result, Session, Sound, Task, audio,
    engine::{self, Mode},
    export::{self, Formats},
    grid,
    midi::{self, Detail, Plan, Route},
    models,
    player::{Monitor, Output, Transport},
};
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};
mod art;
mod dialogs;
mod layout;
mod mixer;
#[cfg(windows)]
mod gpu;
#[cfg(target_os = "macos")]
#[path = "ui/metal.rs"]
mod gpu;
#[cfg(test)]
mod tests;

pub fn run(files: Vec<PathBuf>) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Musicus Stem Separator")
            .with_inner_size([1280., 830.])
            .with_min_inner_size([980., 680.])
            .with_drag_and_drop(true)
            .with_icon(art::icon_image(256)),
        ..Default::default()
    };
    eframe::run_native(
        "Musicus Stem Separator",
        options,
        Box::new(move |cc| {
            let mut app = Separator::new(&cc.egui_ctx);
            app.setup_pending = models::prompt();
            if !files.is_empty() {
                app.load(files)
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string().into())
}
pub fn save_icon(path: &Path, size: u32) -> Result<()> {
    let image = art::icon_image(size);
    let mut encoder = png::Encoder::new(std::fs::File::create(path)?, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&image.rgba)?;
    Ok(())
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Lang {
    #[default]
    German,
    English,
}
impl Lang {
    fn guide_url(self) -> String {
        format!(
            "https://github.com/Skyfish1/Musicus-Stem-Separator/blob/v{}/docs/{}",
            env!("CARGO_PKG_VERSION"),
            self.t("Guide-DE.md", "Guide.md")
        )
    }

    fn t<'a>(self, de: &'a str, en: &'a str) -> &'a str {
        if self == Self::German { de } else { en }
    }
    fn flip(&mut self) {
        *self = if *self == Self::German {
            Self::English
        } else {
            Self::German
        }
    }
}
fn clock(samples: usize) -> String {
    let sec = samples / RATE;
    format!("{:02}:{:02}", sec / 60, sec % 60)
}
fn precise(samples: usize) -> String {
    let n = (samples * 1000 + RATE / 2) / RATE;
    let mut s = format!("{:02}:{:02}.{:03}", n / 60000, n / 1000 % 60, n % 1000);
    if n.is_multiple_of(1000) {
        s.truncate(s.len() - 4)
    }
    s
}
fn parse_time(value: &str) -> Option<usize> {
    let text = value.trim().replace(',', ".");
    let (m, s) = if let Some((a, b)) = text.split_once(':') {
        let min = a.parse::<u32>().ok()?;
        let sec = b.parse::<f64>().ok()?;
        if !(0.0..60.0).contains(&sec) {
            return None;
        }
        (min, sec)
    } else {
        (0, text.parse::<f64>().ok()?)
    };
    let sec = m as f64 * 60. + s;
    if !sec.is_finite() || !(0.0..=1800.).contains(&sec) {
        return None;
    }
    Some((sec * RATE as f64).round() as usize)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dialog {
    About,
    Models,
    Info,
    Range,
    Rename(usize),
    Midi,
    Export,
    Saved,
    Error,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Read,
    Separate(Mode),
    Midi,
    Save,
}
enum Done {
    Audio(Session),
    Transcribed(Session),
    Files(PathBuf),
}
struct Job {
    task: Arc<Task>,
    start: Instant,
    kind: Action,
    result: Receiver<Result<Done>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.task.cancel()
    }
}
struct Separator {
    lang: Lang,
    cover: TextureHandle,
    mode: Mode,
    boost: bool,
    #[cfg(any(windows, target_os = "macos"))]
    gpu: gpu::Choice,
    source: Option<Session>,
    mix: Option<Session>,
    editing_source: bool,
    source_range: Range<usize>,
    region: Range<usize>,
    zoom: Option<Range<usize>>,
    drag: Option<usize>,
    focus: usize,
    repeat: bool,
    meter: f32,
    monitor: Monitor,
    transport: Arc<Transport>,
    output: Option<Output>,
    job: Option<Job>,
    dialog: Option<Dialog>,
    setup_pending: bool,
    download: Option<Receiver<models::Update>>,
    downloaded: u64,
    model_error: String,
    first_focus: bool,
    error: String,
    entry: String,
    end: String,
    formats: Formats,
    bpm: f64,
    saved: Option<PathBuf>,
    last_dir: Option<PathBuf>,
    elapsed: Option<Duration>,
    changed: bool,
    key: Option<grid::Key>,
    signature: grid::Meter,
    plan: Plan,
}
impl Separator {
    fn new(ctx: &Context) -> Self {
        fonts(ctx);
        #[cfg(any(windows, target_os = "macos"))]
        let gpu = gpu::Choice::detect();
        Self {
            #[cfg(windows)]
            boost: gpu.enabled,
            #[cfg(any(windows, target_os = "macos"))]
            gpu,
            #[cfg(not(windows))]
            boost: false,
            lang: Lang::default(),
            cover: ctx.load_texture("Ribbon", art::cover(1600, 580), TextureOptions::LINEAR),
            mode: Mode::default(),
            source: None,
            mix: None,
            editing_source: true,
            source_range: 0..0,
            region: 0..0,
            zoom: None,
            drag: None,
            focus: 0,
            repeat: false,
            meter: 0.,
            monitor: Monitor::default(),
            transport: Arc::default(),
            output: None,
            job: None,
            dialog: None,
            setup_pending: false,
            download: None,
            downloaded: 0,
            model_error: String::new(),
            first_focus: false,
            error: String::new(),
            entry: String::new(),
            end: String::new(),
            formats: Formats::default(),
            bpm: 120.,
            key: None,
            signature: grid::Meter::default(),
            plan: Plan::default(),
            saved: None,
            last_dir: None,
            elapsed: None,
            changed: false,
        }
    }
    fn current(&self) -> Option<&Session> {
        if self.editing_source {
            self.source.as_ref()
        } else {
            self.mix.as_ref()
        }
    }
    fn monitoring(&self) -> bool {
        !self.editing_source && self.mix.is_some()
    }
    fn show_error(&mut self, e: impl ToString) {
        self.error = e.to_string();
        self.dialog = Some(Dialog::Error)
    }
    fn begin(&mut self, kind: Action, work: impl FnOnce(&Task) -> Result<Done> + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        self.dialog = None;
        self.transport.pause();
        let task = Task::for_inference(self.boost);
        #[cfg(any(windows, target_os = "macos"))]
        let task = {
            let mut task = task;
            let selected = matches!(kind, Action::Separate(mode) if self.gpu.selected(mode));
            #[cfg(windows)]
            {
                task.gpu = selected;
            }
            #[cfg(target_os = "macos")]
            {
                task.metal = Some(selected);
            }
            task
        };
        let task = Arc::new(task);
        let child = task.clone();
        let (send, result) = mpsc::channel();
        match std::thread::Builder::new()
            .name("Musicus audio".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let _ = send.send(work(&child));
            }) {
            Ok(_) => {
                self.job = Some(Job {
                    task,
                    start: Instant::now(),
                    kind,
                    result,
                })
            }
            Err(e) => self.show_error(e),
        }
    }
    fn pick(&mut self) {
        if self.job.is_some() {
            return;
        }
        if let Some(files) = rfd::FileDialog::new()
            .set_title(self.lang.t(
                "Song oder gleich lange Spuren öffnen",
                "Open a song or aligned tracks",
            ))
            .add_filter("Audio", audio::EXTENSIONS)
            .add_filter(self.lang.t("Alle Dateien", "All files"), &["*"])
            .pick_files()
        {
            self.load(files)
        }
    }
    fn load(&mut self, paths: Vec<PathBuf>) {
        self.begin(Action::Read, move |task| {
            Ok(Done::Audio(audio::load(&paths, task)?))
        })
    }
    fn split(&mut self) {
        if let Some(s) = self.source.clone() {
            let mode = self.mode;
            if mode == Mode::Quality && (!models::installed() || !models::available()) {
                self.dialog = Some(Dialog::Models);
                return;
            }
            let selection = self.region.clone();
            self.source_range = selection.clone();
            self.begin(Action::Separate(mode), move |task| {
                Ok(Done::Audio(engine::separate(&s, selection, mode, task)?))
            })
        }
    }
    fn open_midi(&mut self) {
        if let Some(song) = self.current() {
            let mut plan = Plan::for_session(song);
            if self.editing_source {
                let route = Route::for_name(&song.title);
                plan.routes
                    .push(if route == Route::Drums && song.input_rate < 40000 {
                        Route::Skip
                    } else {
                        route
                    });
            } else if song.has_midi() {
                for (r, t) in plan.routes.iter_mut().zip(&song.stems) {
                    if let Some(part) = &t.midi {
                        if part.route != Route::Drums {
                            plan.detail = part.detail
                        }
                    } else {
                        *r = Route::Skip
                    }
                }
            }
            self.plan = plan;
            self.dialog = Some(Dialog::Midi);
        }
    }
    fn transcribe(&mut self) {
        if let Some(mut s) = self.current().cloned() {
            let plan = self.plan.clone();
            s.bpm = self.bpm;
            s.key = self.key;
            s.meter = self.signature;
            let range = self.region.clone();
            self.begin(Action::Midi, move |task| {
                if s.stems.is_empty() {
                    if range.len() != s.frames() {
                        let pcm = s
                            .original
                            .pcm
                            .get(range.clone())
                            .ok_or("Invalid selection.")?;
                        s.original = Sound::new(pcm.to_vec())?;
                        s.start = range.start;
                    }
                    s.engine = "Audio".into();
                    s.stems.push(
                        musicus_stems::Track::new(0, &s.title, s.original.clone())
                            .with_input_rate(s.input_rate),
                    );
                }
                Ok(Done::Transcribed(midi::transcribe(&s, &plan, task)?))
            })
        }
    }
    fn save(&mut self, dir: PathBuf) {
        if let Some(session) = self.mix.as_mut() {
            session.bpm = self.bpm;
            session.key = self.key;
            session.meter = self.signature;
            let song = session.clone();
            let formats = self.formats;
            self.last_dir = Some(dir.clone());
            self.begin(Action::Save, move |task| {
                Ok(Done::Files(export::save(&song, &dir, formats, task)?))
            })
        }
    }
    fn poll(&mut self) {
        let Some(job) = self.job.as_ref() else { return };
        let result = match job.result.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("The audio job stopped unexpectedly.".into()),
        };
        let job = self.job.take().unwrap();
        if job.task.cancelled() && !matches!(result, Ok(Done::Files(_))) {
            return;
        }
        match result {
            Err(e) => self.show_error(e),
            Ok(Done::Files(folder)) => {
                self.saved = Some(folder);
                self.changed = false;
                self.dialog = Some(Dialog::Saved)
            }
            Ok(Done::Transcribed(song)) => {
                self.changed = true;
                self.dialog = None;
                self.saved = None;
                self.mix = Some(song);
                if self.editing_source {
                    self.switch(false)
                } else {
                    let at = self.transport.position();
                    self.output = None;
                    self.transport = Arc::default();
                    self.transport.seek(at);
                }
                self.monitor.original = false;
                self.monitor.midi = true;
                self.formats.midi = true;
                if let Some(s) = &self.mix {
                    for (i, t) in s.stems.iter().enumerate() {
                        if t.midi.is_none() {
                            self.monitor.solo &= !(1 << i)
                        }
                    }
                }
            }
            Ok(Done::Audio(song)) => {
                self.dialog = None;
                self.changed = false;
                self.saved = None;
                if job.kind == Action::Read {
                    self.elapsed = None;
                    self.source_range = 0..song.frames();
                    self.bpm = song.bpm;
                    self.key = song.key;
                    self.signature = song.meter;
                    let mut src = song.clone();
                    src.stems.clear();
                    src.engine.clear();
                    self.source = Some(src);
                    self.mix = None;
                } else {
                    self.elapsed = Some(job.start.elapsed())
                }
                let stems = song.tracks() > 0;
                self.formats.midi = false;
                if self.formats.count() == 0 {
                    self.formats = Formats::default()
                }
                self.plan = Plan::default();
                if stems {
                    self.mix = Some(song)
                }
                self.switch(!stems);
            }
        }
    }
    fn switch(&mut self, source: bool) {
        self.transport.pause();
        self.output = None;
        self.transport = Arc::default();
        self.meter = 0.;
        self.editing_source = source;
        self.monitor.reset();
        self.monitor.midi = false;
        self.zoom = None;
        self.focus = 0;
        self.drag = None;
        self.repeat = false;
        self.region = if source {
            self.source_range.clone()
        } else {
            0..self.mix.as_ref().map_or(0, |s| s.frames())
        };
        self.transport.seek(self.region.start);
    }
    fn toggle_play(&mut self) {
        if self.transport.is_playing() {
            self.transport.pause();
            return;
        }
        let Some(s) = self.current() else { return };
        if self.transport.position() >= s.frames()
            || self.repeat && !self.region.contains(&self.transport.position())
        {
            self.transport.seek(self.region.start)
        }
        self.sync();
        if self.output.is_none() {
            match Output::open(s, self.transport.clone()) {
                Ok(stream) => self.output = Some(stream),
                Err(e) => {
                    self.show_error(e);
                    return;
                }
            }
        }
        self.transport.play()
    }
    fn sync(&self) {
        self.transport.update(
            &self.monitor,
            self.current().map_or(0, Session::tracks),
            self.repeat.then(|| self.region.clone()),
        )
    }
    fn audition(&mut self, i: usize) {
        self.focus = i;
        let active =
            !self.monitor.original && self.monitor.solo == 1 << i && self.transport.is_playing();
        if active {
            self.transport.pause()
        } else {
            self.monitor.audition(i);
            if !self.transport.is_playing() {
                self.toggle_play()
            }
        }
    }
    fn rename(&mut self, i: usize) {
        if let Some(t) = self.mix.as_ref().and_then(|s| s.stems.get(i)) {
            self.focus = i;
            self.entry = t.name.clone();
            self.first_focus = true;
            self.dialog = Some(Dialog::Rename(i));
        }
    }
    fn visible_range(&self, n: usize) -> Range<usize> {
        self.zoom
            .clone()
            .filter(|v| v.end <= n && !v.is_empty())
            .unwrap_or(0..n)
    }
    fn toggle_zoom(&mut self) {
        if self.zoom.is_some() {
            self.zoom = None
        } else if !self.region.is_empty()
            && self
                .current()
                .is_some_and(|s| self.region.len() < s.frames())
        {
            self.zoom = Some(self.region.clone())
        }
    }
    fn set_range(&mut self, r: Range<usize>) {
        if r.is_empty() || self.current().is_none_or(|s| s.frames() < r.end) {
            return;
        }
        if self
            .zoom
            .as_ref()
            .is_some_and(|v| r.start < v.start || r.end > v.end)
        {
            self.zoom = None
        }
        self.region = r;
        if self.editing_source {
            self.source_range = self.region.clone()
        }
        self.transport.seek(self.region.start)
    }
    fn open_range(&mut self) {
        self.entry = precise(self.region.start);
        self.end = precise(self.region.end);
        self.dialog = Some(Dialog::Range);
        self.first_focus = true;
    }
    fn keys(&mut self, ctx: &Context) {
        if self.dialog.is_some() || self.job.is_some() || ctx.wants_keyboard_input() {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k));
        if ctx.input(|i| i.modifiers.command) {
            if pressed(Key::O) {
                self.pick()
            }
            if pressed(Key::E) && self.monitoring() {
                self.dialog = Some(Dialog::Export)
            }
            return;
        }
        if let Some(n) = self.current().map(Session::frames) {
            if pressed(Key::Z) {
                self.toggle_zoom()
            }
            if pressed(Key::N) {
                if self.monitoring() && self.mix.as_ref().is_some_and(Session::has_midi) {
                    self.monitor.midi = self.monitor.original || !self.monitor.midi;
                    self.monitor.original = false;
                } else {
                    self.open_midi();
                    return;
                }
            }
            if pressed(Key::Space) {
                self.toggle_play()
            }
            if pressed(Key::L) {
                self.repeat = !self.repeat
            }
            if pressed(Key::Home) {
                self.transport.seek(self.region.start)
            }
            if pressed(Key::ArrowLeft) {
                self.transport
                    .seek(self.transport.position().saturating_sub(RATE * 5))
            }
            if pressed(Key::ArrowRight) {
                self.transport
                    .seek((self.transport.position() + RATE * 5).min(n - 1))
            }
            if self.monitoring() {
                if pressed(Key::M) {
                    self.monitor.mute(self.focus)
                }
                if pressed(Key::S) {
                    self.monitor.solo(self.focus)
                }
                if pressed(Key::A) {
                    self.monitor.original = !self.monitor.original
                }
                if pressed(Key::F2) {
                    self.rename(self.focus)
                }
                if pressed(Key::ArrowUp) {
                    self.focus = self.focus.saturating_sub(1)
                }
                if pressed(Key::ArrowDown) {
                    self.focus = (self.focus + 1).min(self.current().unwrap().tracks() - 1)
                }
            }
        }
    }
    fn draw(&mut self, ctx: &Context) {
        self.poll();
        if self.transport.failed.swap(false, Ordering::AcqRel) {
            self.output = None;
            self.show_error(self.lang.t(
                "Audioausgang getrennt. Prüfe das Wiedergabegerät.",
                "Audio disconnected. Check the output device.",
            ));
        }
        if self.setup_pending && self.dialog.is_none() && self.job.is_none() {
            self.setup_pending = false;
            self.dialog = Some(Dialog::Models);
        }
        self.keys(ctx);
        let free = self.dialog.is_none() && self.job.is_none();
        let drop = free && ctx.input(|i| !i.raw.hovered_files.is_empty());
        if free {
            let files = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|v| v.path.clone())
                    .collect::<Vec<_>>()
            });
            if !files.is_empty() {
                self.load(files)
            }
        }
        self.meter = (self.meter * 0.92).max(self.transport.peak());
        CentralPanel::default()
            .frame(Frame::NONE.fill(BG))
            .show(ctx, |ui| {
                let bounds = ui.max_rect();
                if self.job.is_some() || self.dialog.is_some() {
                    ui.disable()
                }
                self.page(ui, bounds);
                if drop {
                    self.overlay(ui, bounds)
                }
            });
        if self.job.is_some() {
            self.busy(ctx)
        } else {
            self.dialogs(ctx)
        }
        self.sync();
        if self.transport.is_playing() || self.meter > 0.001 {
            ctx.request_repaint_after(Duration::from_millis(25))
        } else if let Some(job) = self.job.as_ref() {
            ctx.request_repaint_after(Duration::from_millis(if job.task.pause_info().1 {
                500
            } else {
                100
            }))
        }
    }
}
impl eframe::App for Separator {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.draw(ctx)
    }
}
fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    for (name, bytes) in [
        (
            "Lato",
            include_bytes!("../assets/Lato-Regular.ttf").as_slice(),
        ),
        ("Bold", include_bytes!("../assets/Lato-Bold.ttf").as_slice()),
    ] {
        defs.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    defs.families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "Lato".into());
    defs.families.insert(
        FontFamily::Name("Bold".into()),
        vec!["Bold".into(), "Lato".into()],
    );
    ctx.set_theme(Theme::Dark);
    ctx.set_fonts(defs);
    let mut style = (*ctx.style()).clone();
    style.visuals = Visuals::dark();
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = BG;
    style.visuals.selection.bg_fill = rgb(115, 65, 55);
    style.visuals.selection.stroke = Stroke::new(1., ACCENT);
    style.visuals.widgets.active.bg_fill = ACCENT;
    style.visuals.widgets.hovered.bg_fill = HOVER;
    style.visuals.widgets.inactive.bg_fill = LINE;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.window_stroke = Stroke::new(1., HOVER);
    style.text_styles.insert(TextStyle::Body, reg(15.));
    style.text_styles.insert(TextStyle::Button, bold(14.));
    style.spacing.item_spacing = vec2(8., 8.);
    ctx.set_style_of(Theme::Dark, style.clone());
    ctx.set_style_of(Theme::Light, style);
}
