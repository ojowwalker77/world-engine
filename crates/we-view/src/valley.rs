//! `ValleyView`: the land, its weather and its plants on a sim thread, recorded day by day so the view can
//! play, pause and scrub through time. Plain Rust only in the thread, as in `snapshot.rs`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use godot::prelude::*;
use we_core::prelude::*;
use we_scene::{Day, History, Scene};
use we_world::land::climate::MONTH_NAMES;
use we_world::land::{Land, LandConfig, LandPlugin, PLAY_CELLS};
use we_world::life::animals::{
    ALL_SPECIES, AnimalBias, AnimalEvent, Animals, AnimalsPlugin, DOINGS, Species, Spot,
};
use we_world::life::plants::{Belt, Layer, Leaves, Plants, PlantsPlugin};
use we_world::weather::{
    Calendar, DAYS_PER_YEAR, Weather, WeatherBias, WeatherEvent, WeatherPlugin,
};

/// Floats per animal in `get_animals`.
const ANIMAL_FLOATS: usize = 14;

enum Control {
    /// Keep working until at least this many days are recorded.
    Upto(u32),
    Stop,
}

/// How far past the furthest day the view has asked about the sim keeps working, in days.
/// Stepping forward through days, a month at a time or to the next weather event then finds
/// the day already recorded, so the view never waits on the sim. A year is about a second of
/// one core on an M2, done in the background.
const LEAD_DAYS: u32 = 360;

/// Days the thread records between handing them out, so the nearest days show up soon.
const BATCH_DAYS: u32 = 8;

struct Shared {
    scene: Option<Arc<Scene>>,
    /// What the land rules made from the inputs, for labelling a view.
    summary: Vec<(String, f64)>,
    rocks: Vec<u8>,
    history: History,
    hash: u64,
}

struct ValleyThread {
    tx: Sender<Control>,
    shared: Arc<Mutex<Shared>>,
    handle: Option<JoinHandle<()>>,
}

impl ValleyThread {
    fn start(seed: u64, land: LandConfig, bias: WeatherBias, herd_bias: AnimalBias) -> Self {
        Self::start_with_lead(seed, land, bias, herd_bias, LEAD_DAYS)
    }

    /// Start the sim thread. It builds the land, then records days on its own until `lead`
    /// days are recorded, and keeps going whenever the view asks for days further on.
    fn start_with_lead(
        seed: u64,
        land: LandConfig,
        bias: WeatherBias,
        herd_bias: AnimalBias,
        lead: u32,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared {
            scene: None,
            summary: Vec::new(),
            rocks: Vec::new(),
            history: History::default(),
            hash: 0,
        }));
        let out = shared.clone();
        let handle = std::thread::Builder::new()
            .name("we-valley".into())
            .spawn(move || run(seed, land, bias, herd_bias, lead, rx, out))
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

fn run(
    seed: u64,
    land: LandConfig,
    bias: WeatherBias,
    herd_bias: AnimalBias,
    lead: u32,
    rx: Receiver<Control>,
    out: Arc<Mutex<Shared>>,
) {
    let mut sim: Sim<NoGame> = SimBuilder::new(seed)
        .add_plugin(LandPlugin { config: land })
        .add_plugin(WeatherPlugin::default())
        .add_plugin(PlantsPlugin::default())
        .add_plugin(AnimalsPlugin)
        .build();
    *sim.world_mut().resource_mut::<WeatherBias>() = bias;
    *sim.world_mut().resource_mut::<AnimalBias>() = herd_bias;
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let scene = Arc::new(Scene::new(sim.world().resource::<Land>()));
    let summary = summarise(sim.world().resource::<Land>());
    let rocks: Vec<u8> = sim
        .world()
        .resource::<Land>()
        .rock
        .iter()
        .map(|r| {
            we_world::land::Rock::ALL
                .iter()
                .position(|x| x == r)
                .unwrap_or(0) as u8
        })
        .collect();
    // Day 0. The thread keeps the full history and copies new days out.
    sim.run(1);
    let mut hist = History::default();
    hist.record(
        sim.world().resource::<Weather>(),
        sim.world().get_resource::<Plants>(),
    );
    hist.record_animals(sim.world().resource::<Animals>());
    if let Ok(mut s) = out.lock() {
        s.scene = Some(scene);
        s.summary = summary;
        s.rocks = rocks;
        s.history = hist.clone();
        s.hash = sim.state_hash();
    }
    // Work toward `target` days in small batches, handing each batch out as it is done, and
    // check for new asks between batches. With nothing left to do, sleep until the next ask.
    let mut target = lead.max(1);
    loop {
        let msg = if (hist.len() as u32) < target {
            match rx.try_recv() {
                Ok(m) => Some(m),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => break,
            }
        };
        match msg {
            Some(Control::Upto(n)) => target = target.max(n),
            Some(Control::Stop) => break,
            None => {}
        }
        let todo = target.saturating_sub(hist.len() as u32).min(BATCH_DAYS);
        if todo == 0 {
            continue;
        }
        // The last day copied out gets its animals' whole day now: copy it again.
        let from = hist.len().saturating_sub(1);
        for _ in 0..todo {
            sim.run(per_day);
            hist.record(
                sim.world().resource::<Weather>(),
                sim.world().get_resource::<Plants>(),
            );
            hist.record_animals(sim.world().resource::<Animals>());
        }
        let hash = sim.state_hash();
        if let Ok(mut s) = out.lock() {
            s.history.days.truncate(from);
            s.history.days.extend_from_slice(&hist.days[from..]);
            s.hash = hash;
        }
    }
}

/// Map-wide figures of what emerged: climate means and the share of each surface rock.
fn summarise(land: &Land) -> Vec<(String, f64)> {
    let c = &land.climate;
    let n = land.rock.len().max(1) as f64;
    let mean = |f: &dyn Fn(usize) -> f64| (0..land.rock.len()).map(f).sum::<f64>() / n;
    let mut out = vec![
        (
            "mean_temp_c".to_string(),
            mean(&|i| c.temp[i] as f64 / 10.0),
        ),
        (
            "coldest_month_c".to_string(),
            mean(&|i| (0..12).map(|m| c.month_temp(i, m)).min().unwrap_or(0) as f64 / 10.0),
        ),
        (
            "warmest_month_c".to_string(),
            mean(&|i| (0..12).map(|m| c.month_temp(i, m)).max().unwrap_or(0) as f64 / 10.0),
        ),
        ("rain_mm".to_string(), mean(&|i| c.rain[i] as f64)),
        (
            "aridity".to_string(),
            mean(&|i| c.aridity(i) as f64 / 1000.0),
        ),
        (
            "frost_months".to_string(),
            mean(&|i| c.frost_months(i) as f64),
        ),
        ("dry_months".to_string(), mean(&|i| c.dry_months(i) as f64)),
        ("relief_m".to_string(), {
            let lo = land.elevation.iter().min().copied().unwrap_or(0);
            let hi = land.elevation.iter().max().copied().unwrap_or(0);
            (hi - lo) as f64 / 100.0
        }),
        (
            "soil_depth_cm".to_string(),
            mean(&|i| land.soil.depth[i] as f64),
        ),
    ];
    for r in we_world::land::Rock::ALL {
        let share = land.rock.iter().filter(|&&x| x == r).count() as f64 / n;
        out.push((format!("rock_{}", r.key()), share));
    }
    out
}

fn animal_text(e: &AnimalEvent, size: u32) -> String {
    let at = |c: u32| format!("({}, {})", c % size, c / size);
    match *e {
        AnimalEvent::Arrived {
            species,
            count,
            cell,
        } => {
            format!("{count} {} came in at {}", plural(species.name()), at(cell))
        }
        AnimalEvent::Left {
            species,
            count,
            cell,
        } => {
            format!(
                "{count} {} went off at {}",
                plural(species.name()),
                at(cell)
            )
        }
        AnimalEvent::Born {
            species,
            count,
            cell,
        } => {
            format!("{count} {} born at {}", plural(species.name()), at(cell))
        }
        AnimalEvent::Died {
            species,
            cause,
            cell,
            ..
        } => {
            format!(
                "a {} died ({}) at {}",
                species.name(),
                cause.text(),
                at(cell)
            )
        }
        AnimalEvent::Hunted {
            hunter,
            prey,
            killed,
            cell,
        } => format!(
            "{} {} a {} at {}",
            plural(hunter.name()),
            if killed { "killed" } else { "missed" },
            prey.name(),
            at(cell)
        ),
    }
}

fn plural(name: &str) -> String {
    match name {
        "buffalo" | "wildebeest" | "impala" => name.into(),
        "wild dog" => "wild dogs".into(),
        other => format!("{other}s"),
    }
}

fn event_text(e: &WeatherEvent, size: u32) -> String {
    let at = |c: u32| format!("({}, {})", c % size, c / size);
    match *e {
        WeatherEvent::LightningStrike { cell } => format!("Lightning struck {}", at(cell)),
        WeatherEvent::FireStarted { cell } => format!("A fire started at {}", at(cell)),
        WeatherEvent::FireArrived { cells } => {
            format!("A grass fire ran in from beyond the edge ({cells} cells caught)")
        }
        WeatherEvent::Flood { cells, rise_cm } => {
            format!("Flood: the stream rose {rise_cm} cm over {cells} cells")
        }
        WeatherEvent::Landslide { from, .. } => format!("Landslide at {}", at(from)),
        WeatherEvent::Quake { magnitude, .. } => {
            format!("Earthquake, magnitude {:.1}", magnitude as f64 / 10.0)
        }
        WeatherEvent::DroughtBegan => "A drought began".into(),
        WeatherEvent::DroughtEnded => "The drought broke".into(),
        WeatherEvent::AshFall { tenths_mm } => {
            format!("Ash fell, {:.1} mm deep", tenths_mm as f64 / 10.0)
        }
        WeatherEvent::FaultSlip {
            offset_cm,
            new_springs,
        } => format!("The fault slipped {offset_cm} cm; {new_springs} new springs"),
        WeatherEvent::DustStorm { cells } => format!("The wind raised dust off {cells} cells"),
    }
}

/// The valley, drawn by GDScript from what this node hands out.
#[derive(GodotClass)]
#[class(base = Node)]
pub struct ValleyView {
    #[export]
    seed: i64,
    /// Which land to start from: "patch" (the default stream patch), "rift_shore" / "north_shore" (the
    /// small lake-shore sandboxes) or "rift_floor" (a stretch of
    /// an East African rift floor). The inputs below change it from there.
    #[export]
    land: GString,
    /// Land inputs; below zero keeps the default patch's value.
    #[export]
    relief_m: i64,
    #[export]
    rain_mm: i64,
    #[export]
    latitude: i64,
    #[export]
    coast_km: i64,
    #[export]
    upstream_ha: i64,
    /// How easily running water cuts rock, percent of normal.
    #[export]
    erodibility_pct: i64,
    /// What a game pushes on the odds of an ash fall and a quake, permille (as a card would).
    #[export]
    ash_push: i64,
    #[export]
    quake_push: i64,
    /// What a game pushes on how often herds come, permille.
    #[export]
    herd_push: i64,
    thread: Option<ValleyThread>,
    /// The most days the sim has been asked to record.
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
            land: GString::from("patch"),
            relief_m: -1,
            rain_mm: -1,
            latitude: -1,
            coast_km: -1,
            upstream_ha: -1,
            erodibility_pct: -1,
            ash_push: 0,
            herd_push: 0,
            quake_push: 0,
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

    /// Every animal at an hour of a recorded day, [`ANIMAL_FLOATS`] floats each (see
    /// `get_animals`).
    fn animals_at(&self, day: i64, hour: i64) -> Vec<f32> {
        let ground = &self.ground;
        let hour = hour.clamp(0, 23) as u8;
        self.with_day(day, |s, d| {
            let n = s.size;
            let cm = s.cell_m as f32;
            let cell = |dm: u16| dm as f32 / 10.0 / cm;
            let mut out = Vec::new();
            for now in d.animals.iter().filter(|a| a.hour == hour) {
                let before: Option<&Spot> = if hour == 0 {
                    None
                } else {
                    d.animals
                        .iter()
                        .find(|b| b.id == now.id && b.hour + 1 == hour)
                };
                let (x, z) = (cell(now.x_dm), cell(now.y_dm));
                let (mx, mz) = before.map_or((0.0, 0.0), |b| (x - cell(b.x_dm), z - cell(b.y_dm)));
                let moved = (mx * mx + mz * mz).sqrt();
                let heading = if moved > 0.05 {
                    mx.atan2(mz)
                } else {
                    // Its own way, the same each time.
                    (now.id.wrapping_mul(0x9E37_79B9) >> 16) as f32 / 65535.0
                        * std::f32::consts::TAU
                };
                let i = (z as usize).min(n - 1) * n + (x as usize).min(n - 1);
                let t = now.species.traits();
                let size = now.size as f32 / 255.0;
                out.extend_from_slice(&[
                    x - n as f32 * 0.5,
                    ground.get(i).copied().unwrap_or(0.0),
                    z - n as f32 * 0.5,
                    heading,
                    now.species as usize as f32,
                    now.doing as usize as f32,
                    size,
                    now.condition as f32 / 255.0,
                    now.female as u8 as f32,
                    now.carrying as u8 as f32,
                    now.id as f32,
                    now.group as f32,
                    moved * cm,
                    (t.kg * size as f64) as f32,
                ]);
            }
            out
        })
        .unwrap_or_default()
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
        let shore = self.land == "rift_shore" || self.land == "north_shore";
        let mut land = if self.land == "rift_floor" {
            LandConfig::rift_floor()
        } else if self.land == "north_shore" {
            LandConfig::north_shore()
        } else if shore {
            LandConfig::rift_shore()
        } else {
            LandConfig::patch()
        };
        let set = |v: i64, f: &mut u32| {
            if v >= 0 {
                *f = v as u32;
            }
        };
        set(self.relief_m, &mut land.relief_m);
        set(self.rain_mm, &mut land.rain_mm);
        set(self.coast_km, &mut land.coast_km);
        set(self.upstream_ha, &mut land.upstream_ha);
        if self.latitude >= 0 {
            land.latitude = self.latitude as i32;
        }
        if self.erodibility_pct >= 0 {
            land.erodibility = self.erodibility_pct as f64 / 100.0;
        }
        // The inputs describe half a kilometre of the country; the play map is a larger
        // stretch of it, as steep.
        // The shore sandbox is drawn at its own small size.
        let land = if shore {
            land
        } else {
            land.grown_to(PLAY_CELLS)
        };
        let bias = WeatherBias {
            ash_fall: self.ash_push.clamp(0, i32::MAX as i64) as i32,
            quake: self.quake_push.clamp(0, i32::MAX as i64) as i32,
            ..Default::default()
        };
        let herd_bias = AnimalBias {
            arrivals: self.herd_push.clamp(0, i32::MAX as i64) as i32,
        };
        self.thread = Some(ValleyThread::start(self.seed as u64, land, bias, herd_bias));
    }

    #[func]
    fn is_ready(&self) -> bool {
        self.scene().is_some()
    }

    /// What the land rules made from the inputs: climate means and surface rock shares.
    #[func]
    fn get_summary(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        if let Some(t) = &self.thread
            && let Ok(s) = t.shared.lock()
        {
            for (k, v) in &s.summary {
                d.set(k.as_str(), *v);
            }
        }
        d
    }

    /// Surface rock per cell, as an index into granite, sandstone, shale, limestone, basalt,
    /// alluvium, evaporite.
    #[func]
    fn get_rocks(&self) -> PackedByteArray {
        let Some(t) = &self.thread else {
            return PackedByteArray::new();
        };
        let Ok(s) = t.shared.lock() else {
            return PackedByteArray::new();
        };
        s.rocks.iter().copied().collect()
    }

    /// Each rock the land knows, by key, with the colour its faces are drawn in. Needs no world:
    /// it is how a rock is drawn, for looking at one rock on its own.
    #[func]
    fn get_rock_colours(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        for r in we_world::land::Rock::ALL {
            let [cr, cg, cb] = we_scene::rock_colour(r);
            d.set(r.key(), Color::from_rgba8(cr, cg, cb, 255));
        }
        d
    }

    /// Each rock by key, with the steepest slope it holds before it slumps (rise over run).
    #[func]
    fn get_rock_talus(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        for r in we_world::land::Rock::ALL {
            d.set(r.key(), r.talus());
        }
        d
    }

    /// Each plant kind and fire, by name: x = share of its cover that lives through a fire,
    /// y = how well it burns when dry (0..1).
    #[func]
    fn get_plant_fire(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        for k in we_world::life::plants::ALL {
            let t = k.traits();
            d.set(t.name, Vector2::new(t.survives_fire as f32, t.burns as f32));
        }
        d
    }

    /// Mean age of a plant kind (by its name: "grass", "oak", "acacia"...) on each cell on a
    /// recorded day, whole years (empty before plants exist).
    #[func]
    fn get_age(&self, day: i64, kind: GString) -> PackedByteArray {
        let Some(k) = plant_kind(&kind.to_string()) else {
            return PackedByteArray::new();
        };
        self.with_day(day, |_, d| {
            d.plants
                .as_ref()
                .map(|p| p.age[k as usize].iter().collect::<PackedByteArray>())
                .unwrap_or_default()
        })
        .unwrap_or_default()
    }

    /// One plant of a kind at an age in years: x = how tall it stands, y = how wide its crown
    /// spreads, metres (the sim's own growth curve).
    #[func]
    fn get_plant_size(&self, kind: GString, age_years: f32) -> Vector2 {
        match plant_kind(&kind.to_string()) {
            Some(k) => {
                let (t, w) = k.size_at(age_years as f64);
                Vector2::new(t as f32, w as f32)
            }
            None => Vector2::ZERO,
        }
    }

    /// Every plant kind the sim knows, by name, with what a renderer needs to draw it. Each
    /// value is a dictionary:
    /// - `index`: its place in kind order (as in the sim);
    /// - `layer`: "ground" (grasses, sedges, reeds, low herbs), "shrub" or "canopy";
    /// - `tall_m`, `wide_m`: a full-grown plant's height and crown width, metres (sizes at any
    ///   age come from `get_plant_size`);
    /// - `half_grown_years`, `lifespan_years`;
    /// - `leaves`: "evergreen", "cold" (drops them in winter) or "drought" (in a long dry
    ///   season); the share on today is in `get_leaves`;
    /// - `cures`: true for grasses that cure gold in the dry (how dry, per cell, is
    ///   `get_day`'s ground green, or `get_frame`);
    /// - `stands_in_cm`: deepest standing water it grows in;
    /// - `wet_feet`, `salt_ok`, `belt` ("any", "tropics", "temperate");
    /// - `survives_fire`, `burns`: as `get_plant_fire`.
    /// Only the sim's own facts: how a kind looks is the renderer's to decide from these.
    #[func]
    fn get_plant_kinds(&self) -> VarDictionary {
        let mut out = VarDictionary::new();
        for (index, k) in we_world::life::plants::ALL.into_iter().enumerate() {
            let t = k.traits();
            let mut d = VarDictionary::new();
            d.set("index", index as i64);
            d.set(
                "layer",
                match t.layer {
                    Layer::Ground => "ground",
                    Layer::Shrub => "shrub",
                    Layer::Canopy => "canopy",
                },
            );
            d.set("tall_m", t.tall_m as f32);
            d.set("wide_m", t.wide_m as f32);
            d.set("half_grown_years", t.half_grown_years as f32);
            d.set("lifespan_years", t.lifespan as f32);
            d.set(
                "leaves",
                match t.leaves {
                    Leaves::Evergreen => "evergreen",
                    Leaves::Cold => "cold",
                    Leaves::Drought => "drought",
                },
            );
            d.set("cures", t.cures);
            d.set("stands_in_cm", t.stands_in_cm as i64);
            d.set("wet_feet", t.wet_feet);
            d.set("salt_ok", t.salt_ok as f32);
            d.set(
                "belt",
                match t.belt {
                    Belt::Any => "any",
                    Belt::Tropics => "tropics",
                    Belt::Temperate => "temperate",
                },
            );
            d.set("survives_fire", t.survives_fire as f32);
            d.set("burns", t.burns as f32);
            out.set(t.name, &d.to_variant());
        }
        out
    }

    /// Cover of one plant kind (by name) on each cell on a recorded day, 0..=255 (empty before
    /// plants exist, or for a name the sim does not know). With `get_age` and `get_plant_size`
    /// this is everything about where each kind stands and how big.
    #[func]
    fn get_cover(&self, day: i64, kind: GString) -> PackedByteArray {
        let Some(k) = plant_kind(&kind.to_string()) else {
            return PackedByteArray::new();
        };
        self.with_day(day, |_, d| {
            d.plants
                .as_ref()
                .map(|p| p.cover[k as usize].iter().collect::<PackedByteArray>())
                .unwrap_or_default()
        })
        .unwrap_or_default()
    }

    /// Reed cover on each cell on a recorded day, 0..=255 (empty before plants exist).
    #[func]
    fn get_reed(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |_, d| {
            d.plants
                .as_ref()
                .map(|p| p.reed.iter().collect::<PackedByteArray>())
                .unwrap_or_default()
        })
        .unwrap_or_default()
    }

    /// The wind near the ground on each cell on a recorded day, m/s: the valley's wind, slower
    /// in the lee of higher ground, faster on crests. It blows from the day's `wind_from`.
    #[func]
    fn get_wind(&self, day: i64) -> PackedFloat32Array {
        self.with_day(day, |s, d| {
            (0..s.size * s.size)
                .map(|i| s.wind.at(i, d.wind, d.wind_from) as f32 / 10.0)
                .collect::<PackedFloat32Array>()
        })
        .unwrap_or_default()
    }

    /// Snow lying on each cell on a recorded day, mm of water (capped at 255).
    #[func]
    fn get_snow(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |_, d| d.snow.iter().collect::<PackedByteArray>())
            .unwrap_or_default()
    }

    /// Each plant kind's leaves on a recorded day, by name: x = share on (0..1), y = 1 while
    /// they are turning and falling (autumn).
    #[func]
    fn get_leaves(&self, day: i64) -> VarDictionary {
        let mut out = VarDictionary::new();
        self.with_day(day, |_, d| {
            if let Some(p) = d.plants.as_ref() {
                for k in we_world::life::plants::ALL {
                    let i = k as usize;
                    out.set(
                        k.traits().name,
                        Vector2::new(p.leafing[i] as f32 / 255.0, p.turning[i] as u8 as f32),
                    );
                }
            }
        });
        out
    }

    /// Ice on water per cell on a recorded day, cm.
    #[func]
    fn get_ice(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |_, d| d.ice.iter().collect::<PackedByteArray>())
            .unwrap_or_default()
    }

    /// Dust the wind lifts off each cell on a recorded day, 0..=255. The sim works it out
    /// (dry, bare, fine ground and wind past the starting speed); the view only draws it.
    #[func]
    fn get_dust(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |_, d| d.dust.iter().collect::<PackedByteArray>())
            .unwrap_or_default()
    }

    /// Dust hanging in the valley's air on a recorded day, 0..1.
    #[func]
    fn get_haze(&self, day: i64) -> f32 {
        self.with_day(day, |_, d| d.haze as f32 / 1000.0)
            .unwrap_or_default()
    }

    /// Flood water standing on each cell on a recorded day, cm (capped at 255).
    #[func]
    fn get_flood(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |_, d| d.flood.iter().collect::<PackedByteArray>())
            .unwrap_or_default()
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

    /// Kind of soil per cell: 0 thin, 1 loam, 2 peat, 3 red earth, 4 black clay, 5 river silt,
    /// 6 salt crust, 7 soda crust, 8 calcrete.
    #[func]
    fn get_soil_kinds(&self) -> PackedByteArray {
        self.scene()
            .map(|s| s.soil.iter().copied().collect())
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

    /// 1 per cell where the sim has a spring, else 0.
    #[func]
    fn get_springs(&self) -> PackedByteArray {
        self.scene()
            .map(|s| s.spring.iter().map(|&b| b as u8).collect())
            .unwrap_or_default()
    }

    /// 1 per cell on a fault line, else 0.
    #[func]
    fn get_faults(&self) -> PackedByteArray {
        self.scene()
            .map(|s| s.fault.iter().map(|&b| b as u8).collect())
            .unwrap_or_default()
    }

    /// The rock beds under each cell, top down, as 8 pairs per cell: the bed's base (metres,
    /// as `get_heights`) and its rock (the index `get_rocks` uses). Unused pairs hold the
    /// basement from far below.
    #[func]
    fn get_beds(&self) -> PackedFloat32Array {
        let Some(s) = self.scene() else {
            return PackedFloat32Array::new();
        };
        let idx = |r: we_world::land::Rock| {
            we_world::land::Rock::ALL
                .iter()
                .position(|x| *x == r)
                .unwrap_or(0) as f32
        };
        let mut out = Vec::with_capacity(s.beds.len() * 16);
        for b in &s.beds {
            for k in 0..8 {
                match b.get(k) {
                    Some(&(base, r)) => out.extend([base, idx(r)]),
                    None => out.extend([-1.0e6, idx(s.basement)]),
                }
            }
        }
        PackedFloat32Array::from(out)
    }

    /// Volcanic ash lying on each cell on a recorded day, mm (capped at 255).
    #[func]
    fn get_ash(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |_, d| d.ash.iter().collect())
            .unwrap_or_default()
    }

    /// The first recorded day from `from` on with an event of this key (e.g. "ash_fall"), or -1.
    #[func]
    fn find_event(&self, key: GString, from: i64) -> i64 {
        let key = key.to_string();
        self.thread
            .as_ref()
            .and_then(|t| {
                let s = t.shared.lock().ok()?;
                let start = usize::try_from(from).ok()?;
                s.history
                    .days
                    .iter()
                    .enumerate()
                    .skip(start)
                    .find(|(_, d)| {
                        d.events.iter().any(|e| e.key() == key)
                            || d.animal_events.iter().any(|e| e.key() == key)
                    })
                    .map(|(i, _)| i as i64)
            })
            .unwrap_or(-1)
    }

    /// Days recorded so far; any index below this can be shown.
    #[func]
    fn get_days_recorded(&self) -> i64 {
        self.thread
            .as_ref()
            .and_then(|t| t.shared.lock().ok().map(|s| s.history.len() as i64))
            .unwrap_or(0)
    }

    /// Ask the sim for `n` more days past those recorded. Returns at once; the sim thread works
    /// them out (and its usual lead past them) in the background.
    #[func]
    fn request_days(&mut self, n: i64) {
        let recorded = self.get_days_recorded();
        if n > 0 {
            self.want_day(recorded + n.min(400) - 1);
        }
    }

    /// Say the view is about to show `day`. Returns at once. The sim keeps recording until it
    /// is a lead (a year) past the furthest day asked about, so the days around it are ready
    /// before they are shown.
    #[func]
    fn want_day(&mut self, day: i64) {
        let Some(t) = &self.thread else { return };
        let upto = u32::try_from(day.max(0))
            .unwrap_or(u32::MAX - LEAD_DAYS)
            .saturating_add(1 + LEAD_DAYS);
        if upto > self.asked {
            self.asked = upto;
            let _ = t.tx.send(Control::Upto(upto));
        }
    }

    /// Whether `day` is recorded and can be shown now.
    #[func]
    fn has_day(&self, day: i64) -> bool {
        day >= 0 && day < self.get_days_recorded()
    }

    /// The first recorded day after `from` on which the weather did something (any event), or -1
    /// if none of the days recorded so far has one. Returns at once; ask again once more days are
    /// recorded (it also asks the sim to keep going past `from`).
    #[func]
    fn next_event_day(&mut self, from: i64) -> i64 {
        self.want_day(from + 1);
        let (found, recorded) = {
            let Some(t) = &self.thread else { return -1 };
            let Ok(s) = t.shared.lock() else { return -1 };
            let start = usize::try_from(from.max(-1) + 1).unwrap_or(0);
            let found = s
                .history
                .days
                .iter()
                .enumerate()
                .skip(start)
                .find(|(_, d)| !d.events.is_empty())
                .map_or(-1, |(i, _)| i as i64);
            (found, s.history.len() as i64)
        };
        if found < 0 {
            // Nothing yet: keep the sim going past what it has, so a later ask finds one.
            self.want_day(recorded);
        }
        found
    }

    /// The cell texture for a recorded day: RGBA per cell (cover, water, fire, greenness).
    #[func]
    fn get_frame(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |s, d| PackedByteArray::from(s.frame(d)))
            .unwrap_or_default()
    }

    /// Current relative to peak flow, one byte per cell for the recorded month.
    #[func]
    fn get_current(&self, day: i64) -> PackedByteArray {
        self.with_day(day, |s, d| {
            s.current.iter().map(|c| c[d.month as usize]).collect()
        })
        .unwrap_or_default()
    }

    /// How high water stands over each cell's ground on a recorded day, metres (the land's
    /// level for that month).
    #[func]
    fn get_water_level(&self, day: i64) -> PackedFloat32Array {
        self.with_day(day, |s, d| {
            s.level
                .iter()
                .map(|l| l[d.month as usize] as f32 / 100.0)
                .collect()
        })
        .unwrap_or_default()
    }

    /// Salt in the water over each cell on a recorded day, g/L (the land's salinity for that
    /// month), negative where the salt is soda.
    #[func]
    fn get_salinity(&self, day: i64) -> PackedFloat32Array {
        self.with_day(day, |s, d| {
            s.salinity
                .iter()
                .zip(s.soda.iter())
                .map(|(l, &soda)| {
                    let g = l[d.month as usize] as f32 / 10.0;
                    if soda { -g } else { g }
                })
                .collect()
        })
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
            out.set(
                "year_phase",
                (d.day % DAYS_PER_YEAR) as f64 / DAYS_PER_YEAR as f64,
            );
            out.set("latitude", s.latitude as i64);
            out.set("daylight_minutes", s.daylight[d.month as usize] as i64);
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
            out.set("ash_sky", d.ash_sky as f64 / 1000.0);
            out.set("cloud", d.cloud as f64 / 1000.0);
            out.set("cloud_base_m", d.cloud_base as i64);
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
            for e in &d.animal_events {
                // Hunts are many and small; the kills show as deaths.
                if !matches!(e, AnimalEvent::Hunted { .. }) {
                    texts.push(&animal_text(e, size));
                }
            }
            out.set(
                "animals",
                d.animals.iter().filter(|h| h.hour == 0).count() as i64,
            );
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

    /// Where to draw a bush or tree kind (any name from `get_plant_kinds` whose layer is "shrub"
    /// or "canopy") on a recorded day, as a MultiMesh buffer
    /// (3D transforms with colours: 16 floats each). One per cell it stands on, scaled by how
    /// much of the cell it covers, nudged and turned a little by the cell so rows do not line
    /// up. Needs `set_ground` first.
    #[func]
    fn get_stands(&self, day: i64, kind: GString) -> PackedFloat32Array {
        let want = match plant_kind(&kind.to_string()) {
            Some(k) if k.traits().layer != Layer::Ground => k,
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

    /// The animals on the land at an hour of a recorded day, 8 floats each, the short form the
    /// corner draws: x, ground height and z in cells (as `get_stands`), heading (radians, 0
    /// facing +z), species index (in `herd_species()` order), what it is doing (0 resting, 1
    /// feeding, 2 walking, 3 drinking), a 0..1 number of its own, and its group's id. See
    /// `get_animals` for everything. Needs `set_ground` first.
    #[func]
    fn get_herds(&self, day: i64, hour: i64) -> PackedFloat32Array {
        let all = self.animals_at(day, hour);
        let mut out = Vec::with_capacity(all.len() / ANIMAL_FLOATS * 8);
        for a in all.chunks(ANIMAL_FLOATS) {
            let doing = match a[5] as usize {
                0 => 0.0,
                1 | 9 => 1.0,
                3 => 3.0,
                _ => 2.0,
            };
            let own = (a[10] as u32).wrapping_mul(0x9E37_79B9) >> 16;
            out.extend_from_slice(&[
                a[0],
                a[1],
                a[2],
                a[3],
                a[4],
                doing,
                own as f32 / 65535.0,
                a[11],
            ]);
        }
        PackedFloat32Array::from(out.as_slice())
    }

    /// Every animal on the land at an hour of a recorded day, `ANIMAL_FLOATS` (14) floats each:
    ///
    /// 0. x, in cells from the map's middle (as `get_stands`)
    /// 1. ground height under it, world units (needs `set_ground`)
    /// 2. z, in cells from the map's middle
    /// 3. heading, radians, 0 facing +z: from where it stood the hour before (its own way if it
    ///    did not move)
    /// 4. species index, in `animal_species()` order
    /// 5. what its group is doing, index into `animal_doings()`: resting, feeding, walking,
    ///    drinking, fleeing, leaving, hunting, stalking, chasing, eating, flying
    /// 6. size: how far to grown weight, 0..1 (draw a newborn small)
    /// 7. body condition, 0..1 (1 fat, near 0 starving: ribs show)
    /// 8. 1 if female
    /// 9. 1 if carrying young
    /// 10. its id (stable while it lives)
    /// 11. its group's id
    /// 12. metres it moved since the hour before (0 for one that just came)
    /// 13. weight, kg
    #[func]
    fn get_animals(&self, day: i64, hour: i64) -> PackedFloat32Array {
        PackedFloat32Array::from(self.animals_at(day, hour).as_slice())
    }

    /// The carcasses at an hour of a recorded day, 7 floats each: x, ground height, z (as
    /// `get_animals`), species index of what it was, meat left (0..1 of what it had), 1 if a
    /// leopard has hauled it up a tree, its id.
    #[func]
    fn get_carcasses(&self, day: i64, hour: i64) -> PackedFloat32Array {
        let ground = &self.ground;
        let hour = hour.clamp(0, 23) as u8;
        self.with_day(day, |s, d| {
            let n = s.size;
            let mut out = Vec::new();
            for c in d.carcasses.iter().filter(|c| c.hour == hour) {
                let cm = s.cell_m as f32;
                let (x, z) = (c.x_dm as f32 / 10.0 / cm, c.y_dm as f32 / 10.0 / cm);
                let i = (z as usize).min(n - 1) * n + (x as usize).min(n - 1);
                out.extend_from_slice(&[
                    x - n as f32 * 0.5,
                    ground.get(i).copied().unwrap_or(0.0),
                    z - n as f32 * 0.5,
                    c.species as usize as f32,
                    c.meat as f32 / 255.0,
                    c.cached as u8 as f32,
                    c.id as f32,
                ]);
            }
            PackedFloat32Array::from(out.as_slice())
        })
        .unwrap_or_default()
    }

    /// Names of the animal species, in the order `get_herds` and `get_animals` number them.
    #[func]
    fn herd_species(&self) -> PackedStringArray {
        self.animal_species()
    }

    /// Names of the animal species, in the order `get_animals` numbers them.
    #[func]
    fn animal_species(&self) -> PackedStringArray {
        ALL_SPECIES
            .iter()
            .map(|s| GString::from(s.name()))
            .collect()
    }

    /// Names of what an animal can be doing, in the order `get_animals` numbers them.
    #[func]
    fn animal_doings(&self) -> PackedStringArray {
        DOINGS.iter().map(|s| GString::from(*s)).collect()
    }

    /// What a species is like, for drawing it: name, brain (the group it shares a way of
    /// deciding with), grown weight kg, shoulder height m, top speed km/h, whether it flies,
    /// whether it hunts.
    #[func]
    fn animal_traits(&self, species: GString) -> VarDictionary {
        let mut out = VarDictionary::new();
        if let Some(s) = Species::from_name(&species.to_string()) {
            let t = s.traits();
            out.set("name", t.name);
            out.set("brain", t.brain.name());
            out.set("kg", t.kg);
            out.set("birth_kg", t.birth_kg);
            out.set("shoulder_m", t.shoulder_m);
            out.set("run_kmh", t.run_kmh);
            out.set("flies", s.flies());
            out.set("hunts", s.is_hunter());
        }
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

fn plant_kind(name: &str) -> Option<we_world::life::plants::Kind> {
    we_world::life::plants::ALL
        .into_iter()
        .find(|k| k.traits().name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_for(t: &ValleyThread, days: usize) -> u64 {
        let t0 = Instant::now();
        loop {
            if let Ok(s) = t.shared.lock()
                && s.history.len() >= days
            {
                return s.hash;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(300),
                "sim never got to day {days}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn recorded(t: &ValleyThread) -> usize {
        t.shared.lock().unwrap().history.len()
    }

    #[test]
    fn works_ahead_on_its_own_then_waits() {
        let t = ValleyThread::start_with_lead(
            3,
            LandConfig::patch(),
            WeatherBias::default(),
            AnimalBias::default(),
            12,
        );
        wait_for(&t, 12);
        std::thread::sleep(Duration::from_millis(200));
        // It stops at its lead and does not run on forever.
        assert_eq!(recorded(&t), 12);
        // Asking for more days carries it on.
        let _ = t.tx.send(Control::Upto(20));
        wait_for(&t, 20);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(recorded(&t), 20);
    }

    #[test]
    fn same_days_however_they_are_asked_for() {
        let a = ValleyThread::start_with_lead(
            5,
            LandConfig::patch(),
            WeatherBias::default(),
            AnimalBias::default(),
            6,
        );
        wait_for(&a, 6);
        let _ = a.tx.send(Control::Upto(19));
        let ha = wait_for(&a, 19);
        let b = ValleyThread::start_with_lead(
            5,
            LandConfig::patch(),
            WeatherBias::default(),
            AnimalBias::default(),
            19,
        );
        let hb = wait_for(&b, 19);
        assert_eq!(ha, hb);
        let (da, db) = (a.shared.lock().unwrap(), b.shared.lock().unwrap());
        assert_eq!(da.history.len(), db.history.len());
        for (x, y) in da.history.days.iter().zip(&db.history.days) {
            assert_eq!(x.day, y.day);
            assert_eq!(x.temperature, y.temperature);
            assert_eq!(x.rain, y.rain);
            assert_eq!(x.events.len(), y.events.len());
        }
    }
}
