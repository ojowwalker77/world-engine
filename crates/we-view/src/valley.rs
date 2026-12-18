//! `ValleyView`: the land, its weather and its plants on a sim thread, recorded day by day so the view can
//! play, pause and scrub through time. Plain Rust only in the thread, as in `snapshot.rs`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use godot::prelude::*;
use we_core::prelude::*;
use we_scene::{Day, History, Scene};
use we_world::land::LandPlugin;
use we_world::land::climate::MONTH_NAMES;
use we_world::life::plants::{Kind, Plants, PlantsPlugin};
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
        .add_plugin(PlantsPlugin::default())
        .build();
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let scene = Arc::new(Scene::new(sim.world().resource::<we_world::land::Land>()));
    // Day 0. The thread keeps the full history and copies new days out.
    sim.run(1);
    let mut hist = History::default();
    hist.record(
        sim.world().resource::<Weather>(),
        sim.world().get_resource::<Plants>(),
    );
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
                    hist.record(
                        sim.world().resource::<Weather>(),
                        sim.world().get_resource::<Plants>(),
                    );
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
    /// Ground height per cell in world units, as the view built it (for standing plants on).
    ground: Vec<f32>,
    base: Base<Node>,
}

#[godot_api]
impl INode for ValleyView {
    fn init(base: Base<Node>) -> Self {
        Self {
            seed: 3,
            thread: None,
            asked: 0,
            ground: Vec::new(),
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

    /// The height of the ground under each cell in world units, as drawn. Plants stand on it.
    #[func]
    fn set_ground(&mut self, heights: PackedFloat32Array) {
        self.ground = heights.to_vec();
    }

    /// Which plants a recorded day shows: days with the same number show the same plants
    /// (0: none).
    #[func]
    fn get_plants_id(&self, day: i64) -> i64 {
        self.with_day(day, |_, d| {
            d.plants
                .as_ref()
                .map_or(0, |p| Arc::as_ptr(p) as usize as i64)
        })
        .unwrap_or(0)
    }

    /// Where to draw `kind` ("shrub", "oak", "willow") on a recorded day, as a MultiMesh buffer
    /// (3D transforms with colours: 16 floats each). One per cell it stands on, scaled by how
    /// much of the cell it covers, nudged and turned a little by the cell so rows do not line
    /// up. Needs `set_ground` first.
    #[func]
    fn get_stands(&self, day: i64, kind: GString) -> PackedFloat32Array {
        let want = match kind.to_string().as_str() {
            "shrub" => Kind::Shrub,
            "oak" => Kind::Oak,
            "willow" => Kind::Willow,
            _ => return PackedFloat32Array::new(),
        };
        let ground = &self.ground;
        self.with_day(day, |s, d| {
            let n = s.size;
            let burn: Vec<u8> = d.burn.iter().collect();
            let mut out = Vec::new();
            for st in s.stands(d).into_iter().filter(|st| st.kind == want) {
                let i = st.cell as usize;
                let Some(&h) = ground.get(i) else { continue };
                // A small hash of the cell for the nudge, turn, size and shade.
                let mut z = (i as u32).wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
                let mut next = || {
                    z ^= z >> 15;
                    z = z.wrapping_mul(0x2c1b_3c6d);
                    z ^= z >> 12;
                    (z & 0xffff) as f32 / 65535.0
                };
                let (dx, dz, turn, vary, shade) = (next(), next(), next(), next(), next());
                let x = (i % n) as f32 - n as f32 * 0.5 + 0.5 + (dx - 0.5) * 0.45;
                let zc = (i / n) as f32 - n as f32 * 0.5 + 0.5 + (dz - 0.5) * 0.45;
                let k = (st.size as f32 / 255.0).sqrt() * (0.85 + 0.3 * vary);
                let (c, sn) = {
                    let a = turn * std::f32::consts::TAU;
                    (a.cos(), a.sin())
                };
                // Basis = rotation about Y times scale; rows with the origin last.
                out.extend_from_slice(&[c * k, 0.0, sn * k, x]);
                out.extend_from_slice(&[0.0, k, 0.0, h]);
                out.extend_from_slice(&[-sn * k, 0.0, c * k, zc]);
                // Colour: a little variety, scorched after a fire.
                let mut col = [0.9 + 0.2 * shade, 0.9 + 0.2 * shade, 0.9 + 0.2 * shade, 1.0];
                let b = burn.get(i).copied().unwrap_or(0);
                if b > 0 {
                    let t = if b == 255 {
                        1.0
                    } else {
                        1.0 - b as f32 / 240.0
                    };
                    // Toward charcoal brown: keep some red, lose most of the green.
                    for (v, keep) in col[..3].iter_mut().zip([0.75, 0.3, 0.45]) {
                        *v *= 1.0 - (1.0 - keep) * t;
                    }
                }
                out.extend_from_slice(&col);
            }
            PackedFloat32Array::from(out.as_slice())
        })
        .unwrap_or_default()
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
