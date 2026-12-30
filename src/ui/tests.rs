//! Exercise real egui inputs and paint output without creating a native window,
//! opening a file chooser, or touching the system audio device.
use super::*;
use eframe::egui::epaint::{ImageData, Primitive, Vertex};
use musicus_stems::{FINE, Track};
use std::collections::HashMap;
struct Screen {
    ctx: Context,
    app: Separator,
    size: Vec2,
    time: f64,
    textures: HashMap<TextureId, ColorImage>,
}
impl Screen {
    fn new() -> Self {
        let ctx = Context::default();
        let app = Separator::new(&ctx);
        let mut this = Self {
            ctx,
            app,
            size: vec2(1280., 830.),
            time: 0.,
            textures: HashMap::new(),
        };
        this.paint(vec![]);
        this.paint(vec![]);
        this
    }
    fn paint(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 0.08;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let output = self.ctx.run(input, |ctx| self.app.draw(ctx));
        for (id, delta) in &output.textures_delta.set {
            let ImageData::Color(img) = &delta.image;
            if let Some([x, y]) = delta.pos {
                let tex = self.textures.get_mut(id).unwrap();
                for (j, row) in img.pixels.chunks(img.width()).enumerate() {
                    let a = (y + j) * tex.width() + x;
                    tex.pixels[a..a + row.len()].copy_from_slice(row);
                }
            } else {
                self.textures.insert(*id, img.as_ref().clone());
            }
        }
        output
    }
    fn press(&mut self, key: Key) {
        for pressed in [true, false] {
            self.paint(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
    fn click(&mut self, x: f32, y: f32) {
        self.drag(pos2(x, y), pos2(x, y))
    }
    fn drag(&mut self, a: Pos2, b: Pos2) {
        self.paint(vec![Event::PointerMoved(a)]);
        let event = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.paint(vec![event(a, true)]);
        self.paint(vec![Event::PointerMoved(b)]);
        self.paint(vec![event(b, false)]);
        self.paint(vec![]);
    }
    fn setup(&mut self, s: Session) {
        let mut src = s.clone();
        src.stems.clear();
        self.app.bpm = s.bpm;
        self.app.key = s.key;
        self.app.signature = s.meter;
        self.app.source_range = 0..s.frames();
        self.app.source = Some(src);
        if s.tracks() > 0 {
            self.app.mix = Some(s);
            self.app.switch(false);
        } else {
            self.app.switch(true)
        }
        self.paint(vec![]);
    }
    fn save(&mut self, path: &Path) {
        self.paint(vec![Event::PointerGone]);
        self.paint(vec![]);
        let out = self.paint(vec![]);
        let [w, h] = [self.size.x as usize, self.size.y as usize];
        let mut rgba = vec![[0, 0, 0, 255u8]; w * h];
        for primitive in self.ctx.tessellate(out.shapes, out.pixels_per_point) {
            let clip = primitive
                .clip_rect
                .intersect(Rect::from_min_size(Pos2::ZERO, self.size));
            let Primitive::Mesh(m) = primitive.primitive else {
                panic!("Unexpected callback")
            };
            let tex = &self.textures[&m.texture_id];
            for tri in m.indices.chunks_exact(3) {
                let vertices = [0, 1, 2].map(|j| m.vertices[tri[j] as usize]);
                triangle(&mut rgba, w, tex, clip, vertices);
            }
        }
        let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), w as u32, h as u32);
        png.set_depth(png::BitDepth::Eight);
        png.set_color(png::ColorType::Rgba);
        png.write_header()
            .unwrap()
            .write_image_data(rgba.as_flattened())
            .unwrap();
    }
}
fn triangle(
    dst: &mut [[u8; 4]],
    width: usize,
    tex: &ColorImage,
    clip: Rect,
    [a, b, c]: [Vertex; 3],
) {
    let cross = |p: Vec2, q: Vec2| p.x * q.y - p.y * q.x;
    let e = b.pos - a.pos;
    let f = c.pos - a.pos;
    let area = cross(e, f);
    if area.abs() < 1e-7 {
        return;
    }
    let bb = Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
    if !bb.is_positive() {
        return;
    }
    for y in bb.top().floor() as usize..bb.bottom().ceil() as usize {
        for x in bb.left().floor() as usize..bb.right().ceil() as usize {
            let q = pos2(x as f32 + 0.5003, y as f32 + 0.5001) - a.pos;
            let v = cross(q, f) / area;
            let t = cross(e, q) / area;
            let u = 1. - v - t;
            if u < 0. || v < 0. || t < 0. {
                continue;
            }
            let uv = a.uv.to_vec2() * u + b.uv.to_vec2() * v + c.uv.to_vec2() * t;
            let i = (uv.x * tex.width() as f32) as usize;
            let j = (uv.y * tex.height() as f32) as usize;
            let src = tex.pixels[j.min(tex.height() - 1) * tex.width() + i.min(tex.width() - 1)];
            let rgba = |k: usize| {
                src[k] as f32
                    * (u * a.color[k] as f32 + v * b.color[k] as f32 + t * c.color[k] as f32)
                    / 255.
            };
            let keep = 1. - rgba(3) / 255.;
            let d = &mut dst[y * width + x];
            for (k, z) in d.iter_mut().take(3).enumerate() {
                *z = (rgba(k) + *z as f32 * keep).round() as u8
            }
        }
    }
}
fn sample(n: usize) -> Session {
    let audio = Sound::new(
        (0..RATE * 4)
            .map(|i| [(i as f32 * 0.003).sin() * 0.6; 2])
            .collect(),
    )
    .unwrap();
    let mut s = Session::from_mix(Path::new("Song.wav"), audio.clone(), 44100);
    s.stems = FINE
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, name)| Track::new(i, name, audio.clone()))
        .collect();
    s.engine = "DeFormer-M".into();
    s
}
#[test]
fn time_entry() {
    assert_eq!(parse_time("0:54"), Some(54 * RATE));
    assert_eq!(parse_time("1:19.00"), Some(79 * RATE));
    assert_eq!(parse_time("79,5"), Some(RATE * 79 + RATE / 2));
    for t in [
        "-1", "1:60", "2:00:00", "0:60.03", "NaN", "Inf", "", "31:00",
    ] {
        assert!(parse_time(t).is_none(), "{t}")
    }
}
#[cfg(target_os = "macos")]
#[test]
fn metal_device_and_cpu_threads_are_independent() {
    fn job_device(ui: &mut Screen, expected: bool) {
        ui.app
            .begin(Action::Separate(ui.app.mode), |_| Err("probe".into()));
        let job = ui.app.job.take().unwrap();
        assert_eq!(job.task.metal, Some(expected));
        assert!(job.result.recv().unwrap().is_err());
    }
    let mut ui = Screen::new();
    ui.app.gpu.available = true;
    ui.click(1005., 37.);
    ui.click(140., 695.);
    ui.click(186., 808.);
    assert!(!ui.app.gpu.enabled);
    ui.click(1050., 695.);
    ui.click(186., 808.);
    assert!(ui.app.gpu.selected(Mode::Quality));
    assert!(!ui.app.boost);
    job_device(&mut ui, true);
    ui.click(86., 808.);
    assert!(ui.app.gpu.selected(Mode::Quality) && ui.app.boost);
    job_device(&mut ui, true);
    if let Some(path) = std::env::var_os("METAL_PREVIEW") {
        ui.save(Path::new(&path));
    }
    for x in [562., 140.] {
        ui.click(x, 695.);
        ui.click(186., 808.);
        assert!(!ui.app.gpu.selected(ui.app.mode));
        job_device(&mut ui, false);
    }
    ui.click(1050., 695.);
    assert!(ui.app.gpu.selected(ui.app.mode));
    ui.click(186., 808.);
    assert!(!ui.app.gpu.enabled && ui.app.boost);
    job_device(&mut ui, false);
    ui.app.gpu.available = false;
    ui.click(186., 808.);
    assert!(!ui.app.gpu.enabled);
}

#[test]
fn commands_and_layouts() {
    let mut ui = Screen::new();
    assert!(!ui.app.boost);
    ui.click(86., 808.);
    assert!(ui.app.boost);
    ui.click(86., 808.);
    assert!(!ui.app.boost);
    #[cfg(windows)]
    {
        ui.app.gpu.available = true;
        ui.app.gpu.enabled = false;
        ui.click(186., 808.);
        assert!(ui.app.gpu.selected(Mode::Fast));
        assert!(!ui.app.boost);
        ui.click(186., 808.);
        assert!(!ui.app.gpu.selected(Mode::Fast));
    }
    ui.click(140., 695.);
    assert_eq!(ui.app.mode, Mode::Fast);
    ui.click(562., 695.);
    assert_eq!(ui.app.mode, Mode::Six);
    ui.click(1050., 695.);
    assert_eq!(ui.app.mode, Mode::Quality);
    ui.click(1005., 37.);
    assert_eq!(ui.app.lang, Lang::English);
    ui.setup(sample(0));
    ui.drag(pos2(300., 380.), pos2(810., 382.));
    assert!((1.65..1.8).contains(&(ui.app.region.len() as f32 / RATE as f32)));
    let first = ui.app.region.clone();
    ui.press(Key::Z);
    assert_eq!(ui.app.zoom, Some(first.clone()));
    ui.drag(pos2(400., 380.), pos2(910., 380.));
    assert!(ui.app.region.start > first.start && ui.app.region.end < first.end);
    ui.click(1202., 245.);
    assert_eq!(ui.app.region, 0..4 * RATE);
    assert!(ui.app.zoom.is_none());
    ui.app.open_range();
    ui.paint(vec![]);
    ui.paint(vec![]);
    ui.app.entry = "0:01".into();
    ui.app.end = "3.125".into();
    ui.press(Key::Enter);
    assert_eq!(ui.app.region, RATE..RATE * 3 + RATE.div_ceil(8));
    assert!(ui.app.repeat);
    ui.setup(sample(12));
    ui.click(260., 323.);
    assert_eq!(ui.app.monitor.muted, 2);
    ui.click(289., 323.);
    assert_eq!(ui.app.monitor.solo, 2);
    assert_eq!(ui.app.monitor.muted, 0);
    ui.click(580., 35.);
    assert!(ui.app.monitor.original);
    ui.press(Key::A);
    assert!(!ui.app.monitor.original);
    ui.click(131., 323.);
    assert_eq!(ui.app.dialog, Some(Dialog::Rename(1)));
    ui.app.entry = "Sub Bass".into();
    ui.press(Key::Enter);
    assert_eq!(ui.app.mix.as_ref().unwrap().stems[1].name, "Sub Bass");
    ui.paint(vec![]);
    ui.click(1190., 34.);
    assert_eq!(ui.app.dialog, Some(Dialog::Export));
    ui.press(Key::Escape);
    assert!(ui.app.dialog.is_none());
    ui.size = vec2(980., 680.);
    ui.paint(vec![]);
    ui.click(213., 263.);
    assert_ne!(ui.app.monitor.muted, 0);
    ui.click(859., 128.);
    assert!(!ui.app.monitoring());
    ui.click(891., 36.);
    assert!(ui.app.monitoring());
}
#[test]
fn background_and_cancel() {
    let mut ui = Screen::new();
    ui.setup(sample(6));
    ui.app.begin(Action::Read, |task| {
        while !task.cancelled() {
            std::thread::sleep(Duration::from_millis(1))
        }
        task.check()?;
        unreachable!()
    });
    ui.paint(vec![]);
    ui.app.job.as_ref().unwrap().task.cancel();
    let start = Instant::now();
    while ui.app.job.is_some() {
        ui.paint(vec![]);
        assert!(start.elapsed() < Duration::from_secs(4))
    }
    assert_eq!(ui.app.current().unwrap().tracks(), 6);
    assert!(ui.app.dialog.is_none());
}
#[test]
#[ignore = "Capture real egui frames from a local set of stems"]
fn render_ui() {
    let base = PathBuf::from(std::env::var_os("STEM_FIXTURE").unwrap());
    let out = PathBuf::from(std::env::var_os("STEM_PREVIEWS").unwrap());
    let mut screen = Screen::new();
    screen.save(&out.join("Start.png"));
    let mut stems = std::fs::read_dir(base.join("WAV"))
        .unwrap()
        .map(|x| x.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s == "wav"))
        .collect::<Vec<_>>();
    stems.sort();
    let mut song = audio::load(&stems, &Task::default()).unwrap();
    let mode = match song.tracks() {
        4 => Mode::Fast,
        6 => Mode::Six,
        _ => Mode::Quality,
    };
    song.title = base
        .file_name()
        .unwrap()
        .to_string_lossy()
        .split(" - Stems")
        .next()
        .unwrap()
        .replace('-', " ");
    song.engine = mode.model().to_owned();
    screen.setup(song);
    screen.app.mode = mode;
    screen.app.switch(true);
    let n = screen.app.source.as_ref().unwrap().frames();
    screen.app.set_range(n / 5..n * 3 / 4);
    screen.app.repeat = true;
    screen.save(&out.join("Selection.png"));
    screen.app.switch(false);
    screen.app.transport.seek(n * 37 / 100);
    screen.app.focus = 1;
    screen.save(&out.join("Mixer.png"));
    screen.app.open_midi();
    screen.save(&out.join("MIDI-Setup.png"));
    screen.app.dialog = None;
    if let Some(path) = std::env::var_os("STEM_MIDI") {
        let parts: Vec<midi::Part> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let song = screen.app.mix.as_mut().unwrap();
        assert_eq!(parts.len(), song.tracks());
        for (t, m) in song.stems.iter_mut().zip(parts) {
            t.detected = Some(Arc::new(m))
        }
        *song = midi::transcribe(song, &Plan::for_session(song), &Task::default()).unwrap();
        screen.app.monitor.midi = true;
        screen.app.formats.midi = true;
        screen.save(&out.join("MIDI.png"));
        screen.app.set_range(n / 3..n / 2);
        screen.app.toggle_zoom();
        screen.save(&out.join("Zoom.png"));
        screen.app.set_range(0..n);
        screen.app.transport.seek(n * 37 / 100);
        screen.app.lang = Lang::English;
        screen.size = vec2(980., 680.);
        screen.save(&out.join("MIDI-Small.png"));
        screen.app.open_midi();
        screen.save(&out.join("Setup-Small.png"));
        screen.app.dialog = None;
        screen.app.monitor.midi = false;
        screen.size = vec2(1280., 830.);
    }
    screen.app.monitor.solo(0);
    screen.app.monitor.solo(1);
    screen.app.lang = Lang::English;
    screen.app.repeat = true;
    screen.save(&out.join("Bass-Drums.png"));
    screen.app.rename(1);
    screen.save(&out.join("Rename.png"));
    screen.app.dialog = Some(Dialog::Export);
    screen.app.formats = Formats::all();
    screen.app.formats.midi = screen.app.mix.as_ref().is_some_and(Session::has_midi);
    screen.save(&out.join("Export.png"));
    screen.app.formats.bundle = true;
    screen.save(&out.join("Bundle.png"));
    screen.size = vec2(980., 680.);
    screen.app.lang = Lang::German;
    screen.save(&out.join("Bundle-Small.png"));
    screen.app.formats.bundle = false;
    screen.save(&out.join("Formats-Small.png"));
    screen.app.lang = Lang::English;
    screen.app.dialog = None;
    screen.size = vec2(980., 680.);
    screen.save(&out.join("Small.png"));
    screen.app.open_midi();
    screen.save(&out.join("Setup-Small.png"));
    screen.app.dialog = Some(Dialog::Info);
    screen.save(&out.join("Help-Small.png"));
    screen.app.dialog = None;
    screen.app.switch(true);
    screen.save(&out.join("Small-Selection.png"));
}

#[test]
fn midi_hotkey_and_cached_take() {
    let mut ui = Screen::new();
    let mut song = sample(4);
    for (i, tr) in song.stems.iter_mut().enumerate() {
        tr.detected = Some(Arc::new(midi::Part {
            route: if i == 0 { Route::Drums } else { Route::Notes },
            detail: Detail::Full,
            program: 0,
            engine: "fixture".to_string(),
            notes: vec![],
        }));
    }
    ui.setup(song);
    ui.press(Key::N);
    assert_eq!(ui.app.dialog, Some(Dialog::Midi));
    assert_eq!(
        ui.app.plan.routes,
        [Route::Drums, Route::Bass, Route::Notes, Route::Notes]
    );
    ui.app.plan.routes[3] = Route::Skip;
    ui.app.transcribe();
    let start = Instant::now();
    while ui.app.job.is_some() {
        std::thread::sleep(Duration::from_millis(1));
        ui.paint(vec![]);
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    assert!(ui.app.monitor.midi && ui.app.formats.midi);
    assert!(ui.app.mix.as_ref().unwrap().stems[3].midi.is_none());
    ui.press(Key::A);
    assert!(ui.app.monitor.original);
    ui.press(Key::N);
    assert!(ui.app.monitor.midi && !ui.app.monitor.original);
    ui.press(Key::N);
    assert!(!ui.app.monitor.midi);
    ui.app.open_midi();
    assert_eq!(ui.app.plan.routes[3], Route::Skip);
}

#[test]
fn logo_and_optional_setup() {
    let mut s = Screen::new();
    s.size = vec2(980., 680.);
    s.app.lang = Lang::English;
    s.click(40., 36.);
    assert_eq!(s.app.dialog, Some(Dialog::About));
    let docs = std::env::var_os("STEM_DIALOG_SCREENSHOTS").map(PathBuf::from);
    if let Some(dir) = &docs {
        s.save(&dir.join("About.png"))
    }
    s.app.dialog = None;
    s.app.setup_pending = true;
    s.paint(vec![]);
    assert_eq!(s.app.dialog, Some(Dialog::Models));
    assert!(s.app.download.is_none());
    if let Some(dir) = docs {
        s.save(&dir.join("Setup.png"))
    }
    s.click(10., 10.);
    assert_eq!(s.app.dialog, None);
    assert!(s.app.download.is_none());
}

#[test]
fn bundle_switch_preserves_custom_choices() {
    let mut screen = Screen::new();
    screen.size = vec2(980., 680.);
    screen.setup(sample(4));
    screen.app.dialog = Some(Dialog::Export);
    screen.app.formats.apple = false;
    screen.app.formats.dawproject = false;
    for _ in 0..4 {
        screen.paint(vec![]);
    }
    let select = |screen: &mut Screen, label: &str| {
        let pos = screen
            .paint(vec![])
            .shapes
            .into_iter()
            .find_map(|shape| match shape.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("export mode control");
        screen.click(pos.x, pos.y);
    };
    select(&mut screen, "Universal Studio Bundle");
    assert!(screen.app.formats.bundle);
    assert!(!screen.app.mix.as_ref().unwrap().has_midi());
    select(&mut screen, "Einzelformate");
    assert!(!screen.app.formats.bundle);
    assert!(screen.app.formats.wav && !screen.app.formats.dawproject && !screen.app.formats.apple);
}

#[test]
fn guide_follows_language_and_release() {
    let mut language = Lang::German;
    for file in ["Guide-DE.md", "Guide.md"] {
        assert!(
            language
                .guide_url()
                .ends_with(&format!("/v{}/docs/{file}", env!("CARGO_PKG_VERSION")))
        );
        assert!(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("docs")
                .join(file)
                .is_file()
        );
        language.flip();
    }
}
