//! `ValleyView`: the land and its weather on a sim thread, recorded day by day so the view can
//! play, pause and scrub through time. Plain Rust only in the thread, as in `snapshot.rs`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use godot::prelude::*;
use we_core::prelude::*;
use we_scene::{Day, History, Scene};
use we_world::land::LandPlugin;
use we_world::land::climate::MONTH_NAMES;
use we_world::weather::{Calendar, DAYS_PER_YEAR, Weather, WeatherEvent, WeatherPlugin};

enum Control {
    Days(u32),
    Stop,
}

struct Shared {
    scene: Option<Arc<Scene>>,
    history: History,
    hash: u64,
}

struct ValleyThread {
    tx: Sender<Control>,
    shared: Arc<Mutex<Shared>>,
    handle: Option<JoinHandle<()>>,
}

impl ValleyThread {
    fn start(seed: u64) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared {
            scene: None,
            history: History::default(),
            hash: 0,
        }));
        let out = shared.clone();
        let handle = std::thread::Builder::new()
            .name("we-valley".into())
            .spawn(move || run(seed, rx, out))
            .expect("could not start sim thread");
        Self {
            tx,
            shared,
            handle: Some(handle),
        }
    }
}

impl Drop for ValleyThread {
    fn drop(&mut self) {
        let _ = self.tx.send(Control::Stop);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run(seed: u64, rx: Receiver<Control>, out: Arc<Mutex<Shared>>) {
    let mut sim: Sim<NoGame> = SimBuilder::new(seed)
        .add_plugin(LandPlugin::default())
        .add_plugin(WeatherPlugin::default())
        .build();
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let scene = Arc::new(Scene::new(sim.world().resource::<we_world::land::Land>()));
    // Day 0. The thread keeps the full history and copies new days out.
    sim.run(1);
    let mut hist = History::default();
    hist.record(sim.world().resource::<Weather>());
    if let Ok(mut s) = out.lock() {
        s.scene = Some(scene);
        s.history = hist.clone();
        s.hash = sim.state_hash();
    }
    while let Ok(msg) = rx.recv() {
        match msg {
            Control::Days(n) => {
                let from = hist.len();
                for _ in 0..n {
                    sim.run(per_day);
                    hist.record(sim.world().resource::<Weather>());
                }
                let hash = sim.state_hash();
                if let Ok(mut s) = out.lock() {
                    s.history.days.extend_from_slice(&hist.days[from..]);
                    s.hash = hash;
                }
            }
            Control::Stop => break,
        }
    }
}

fn event_text(e: &WeatherEvent, size: u32) -> String {
    let at = |c: u32| format!("({}, {})", c % size, c / size);
    match *e {
        WeatherEvent::LightningStrike { cell } => format!("Lightning struck {}", at(cell)),
        WeatherEvent::FireStarted { cell } => format!("A fire started at {}", at(cell)),
        WeatherEvent::Flood { cells, rise_cm } => {
            format!("Flood: the stream rose {rise_cm} cm over {cells} cells")
        }
        WeatherEvent::Landslide { from, .. } => format!("Landslide at {}", at(from)),
        WeatherEvent::Quake { magnitude, .. } => {
            format!("Earthquake, magnitude {:.1}", magnitude as f64 / 10.0)
        }
        WeatherEvent::DroughtBegan => "A drought began".into(),
        WeatherEvent::DroughtEnded => "The drought broke".into(),
    }
}

/// The valley, drawn by GDScript from what this node hands out.
#[derive(GodotClass)]
#[class(base = Node)]
pub struct ValleyView {
    #[export]
    seed: i64,
    thread: Option<ValleyThread>,
    /// Days asked for but not yet recorded.
    asked: u32,
    base: Base<Node>,
}

#[godot_api]
impl INode for ValleyView {
    fn init(base: Base<Node>) -> Self {
        Self {
            seed: 3,
            thread: None,
            asked: 0,
            base,
        }
    }
}

impl ValleyView {
    fn scene(&self) -> Option<Arc<Scene>> {
        let t = self.thread.as_ref()?;
        t.shared.lock().ok()?.scene.clone()
    }

    fn with_day<R>(&self, index: i64, f: impl FnOnce(&Scene, &Day) -> R) -> Option<R> {
        let t = self.thread.as_ref()?;
        let s = t.shared.lock().ok()?;
        let scene = s.scene.clone()?;
        let d = s.history.days.get(usize::try_from(index).ok()?)?;
        Some(f(&scene, d))
    }
}

#[godot_api]
impl ValleyView {
    /// Build the valley from `seed` on a background thread. Poll `is_ready()`.
    #[func]
    fn start_valley(&mut self) {
        self.thread = None;
        self.asked = 0;
        self.thread = Some(ValleyThread::start(self.seed as u64));
    }

    #[func]
    fn is_ready(&self) -> bool {
        self.scene().is_some()
    }

    /// Cells per side.
    #[func]
    fn get_size(&self) -> i64 {
        self.scene().map_or(0, |s| s.size as i64)
    }

    /// Metres per cell side.
    #[func]
    fn get_cell_m(&self) -> i64 {
        self.scene().map_or(0, |s| s.cell_m as i64)
    }

    /// Ground height per cell, metres, row by row from the north-west corner.
    #[func]
    fn get_heights(&self) -> PackedFloat32Array {
        self.scene()
            .map(|s| s.height.iter().copied().collect())
            .unwrap_or_default()
    }

    /// RGB per cell: the ground on top.
    #[func]
    fn get_top_colors(&self) -> PackedByteArray {
        self.scene()
            .map(|s| s.top.iter().flatten().copied().collect())
            .unwrap_or_default()
    }

    /// RGB per cell: the rock on the sides.
    #[func]
    fn get_side_colors(&self) -> PackedByteArray {
        self.scene()
            .map(|s| s.side.iter().flatten().copied().collect())
            .unwrap_or_default()
    }

    /// 1 per cell of bare bedrock (outcrops, ledges), else 0.
    #[func]
    fn get_outcrops(&self) -> PackedByteArray {
        self.scene()
            .map(|s| s.outcrop.iter().map(|&b| b as u8).collect())
            .unwrap_or_default()
    }

    /// Days recorded so far; any index below this can be shown.
    #[func]
    fn get_days_recorded(&self) -> i64 {
        self.thread
            .as_ref()
            .and_then(|t| t.shared.lock().ok().map(|s| s.history.len() as i64))
            .unwrap_or(0)
    }

    /// Ask the sim for more days. Returns at once; it skips the ask while earlier days are
    /// still being worked out, so a slow machine never queues up a backlog.
    #[func]
    fn request_days(&mut self, n: i64) {
        let recorded = self.get_days_recorded() as u32;
        let Some(t) = &self.thread else { return };
        if self.asked > recorded {
            return;
        }
        let n = n.clamp(0, 400) as u32;
        if n > 0 {
            self.asked = recorded + n;
            let _ = t.tx.send(Control::Days(n));
        }
    }

    /// The cell texture for a recorded day: RGBA per cell (cover, water, fire, greenness).
    #[func]
    fn get_frame(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |s, d| PackedByteArray::from(s.frame(d)))
            .unwrap_or_default()
    }

    /// What happened on a recorded day.
    #[func]
    fn get_day(&self, day: i64) -> VarDictionary {
        let mut out = VarDictionary::new();
        self.with_day(day, |s, d| {
            let size = s.size as u32;
            out.set("day", d.day as i64);
            out.set("year", (d.day / DAYS_PER_YEAR) as i64 + 1);
            out.set("month", d.month as i64);
            out.set("month_name", MONTH_NAMES[d.month as usize % 12]);
            out.set("day_of_month", (d.day % 30) as i64 + 1);
            out.set("temperature", d.temperature as f64 / 10.0);
            out.set("rain", d.rain as f64 / 10.0);
            out.set("wind", d.wind as f64 / 10.0);
            out.set("wind_from", d.wind_from as i64);
            out.set("storm", d.storm);
            out.set("drought", d.drought);
            out.set("dry_days", d.dry_days as i64);
            out.set("flood_cm", d.flood_cm as i64);
            out.set("burning", d.burning as i64);
            let mut lightning = PackedInt32Array::new();
            let mut quake = 0.0f64;
            let mut texts = PackedStringArray::new();
            for e in &d.events {
                match *e {
                    WeatherEvent::LightningStrike { cell } => lightning.push(cell as i32),
                    WeatherEvent::Quake { magnitude, .. } => quake = magnitude as f64 / 10.0,
                    _ => {}
                }
                texts.push(&event_text(e, size));
            }
            out.set("lightning", &lightning.to_variant());
            out.set("quake", quake);
            out.set("events", &texts.to_variant());
        });
        out
    }

    /// World hash as hex, for checking two runs match.
    #[func]
    fn get_state_hash(&self) -> GString {
        let h = self
            .thread
            .as_ref()
            .and_then(|t| t.shared.lock().ok().map(|s| s.hash))
            .unwrap_or(0);
        GString::from(&format!("{h:016x}"))
    }
}
