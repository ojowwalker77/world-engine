//! A path-traced isometric view, from the iso renderer and TreeGen of Hearth & Levy (MIT,
//! vendored in `vendor/hearth-and-levy`). The renderer is told heights, water, soils, plants,
//! a camera and the sun, and draws them; it keeps adding light to each pixel while the view
//! holds still, so a picture settles into soft shadows and bounce light.
//!
//! TreeGen grows each plant and paints each soil from a short recipe in code: nothing here is
//! read from an image or model file.

pub mod ffi;

use std::ffi::{CStr, CString, c_char, c_void};

pub use ffi::{
    ISO_CHUNK_METRES as CHUNK_METRES, ISO_CHUNK_TEXELS as CHUNK_TEXELS, ISO_HEADINGS as HEADINGS,
    ISO_MAX_FIRES as MAX_FIRES, ISO_MAX_LAMPS as MAX_LAMPS, ISO_MAX_PLANTS as MAX_PLANTS,
    ISO_MESH_PARTS as FIGURE_PARTS, ISO_SOILS as SOILS, ISO_WINDOW_CHUNKS as WINDOW_CHUNKS,
    iso_camera as Camera, iso_crowd_piece as Piece, iso_crowd_vertex as FigureVertex,
    iso_fire as Fire, iso_lantern as Lamp, iso_plant as Plant,
};

/// Small solid figures that stand in the world (animals, people): one mesh of up to
/// `FIGURE_PARTS` rigid parts, and pieces that each set one part down somewhere. They are drawn
/// over the settled land each frame, lit by its sun and sky, and cast shadows onto it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    pub vertices: Vec<FigureVertex>,
    /// Three per triangle; all three corners belong to one part.
    pub indices: Vec<u32>,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: both libraries hand back NUL-terminated strings that outlive the call.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn iso(r: i32, what: &str) -> Result<(), Error> {
    if r == ffi::ISO_OK {
        Ok(())
    } else {
        // SAFETY: plain query of the last error on this thread.
        Err(Error(format!(
            "{what}: {}",
            text(unsafe { ffi::iso_last_error() })
        )))
    }
}

fn tg(r: i32, what: &str) -> Result<(), Error> {
    if r == ffi::TG_OK {
        Ok(())
    } else {
        // SAFETY: plain query of the last error on this thread.
        Err(Error(format!(
            "{what}: {}",
            text(unsafe { ffi::tg_last_error() })
        )))
    }
}

fn cstr(s: &str) -> CString {
    CString::new(s).expect("no NUL inside names")
}

/// A setting of a TreeGen recipe.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Number(f64),
    Text(String),
}

/// A plant grown by TreeGen: its parts (wood, then leaves) and their pictures.
pub struct Grown {
    ptr: *mut ffi::tg_plant,
}

// SAFETY: `tg_plant` owns plain heap vectors with no thread-local state or thread affinity.
unsafe impl Send for Grown {}

/// How many threads TreeGen uses per plant (0 = all cores, 1 = best when growing plants in parallel).
pub fn set_threads_per_plant(count: u32) {
    unsafe { ffi::tg_set_threads_per_plant(count) }
}

impl Drop for Grown {
    fn drop(&mut self) {
        // SAFETY: we own the plant and drop it once.
        unsafe { ffi::tg_plant_destroy(self.ptr) }
    }
}

impl Grown {
    /// Grow one plant of a TreeGen species, with the given recipe settings.
    pub fn plant(species: &str, settings: &[(&str, Setting)]) -> Result<Self, Error> {
        let name = cstr(species);
        let mut recipe = std::ptr::null_mut();
        // SAFETY: valid name; the recipe is destroyed below on every path.
        tg(
            unsafe { ffi::tg_recipe_create(name.as_ptr(), &mut recipe) },
            species,
        )?;
        let result = (|| {
            for (key, value) in settings {
                let k = cstr(key);
                // SAFETY: recipe is live; strings outlive the calls.
                let r = match value {
                    Setting::Number(v) => unsafe {
                        ffi::tg_recipe_set_number(recipe, k.as_ptr(), *v)
                    },
                    Setting::Text(v) => {
                        let v = cstr(v);
                        unsafe { ffi::tg_recipe_set_text(recipe, k.as_ptr(), v.as_ptr()) }
                    }
                };
                tg(r, &format!("{species} {key}"))?;
            }
            let mut plant = std::ptr::null_mut();
            // SAFETY: recipe is live.
            tg(unsafe { ffi::tg_grow(recipe, &mut plant) }, species)?;
            Ok(Self { ptr: plant })
        })();
        // SAFETY: created above, not used after.
        unsafe { ffi::tg_recipe_destroy(recipe) };
        result
    }

    /// A round piece of turf from a ground preset ("meadow", "woodland", ...), `dryness` 0..1.
    pub fn turf(preset: &str, seed: f64, dryness: f64) -> Result<Self, Error> {
        let mut g = ground(preset)?;
        g.quality = ffi::TG_TURF_BALANCED;
        g.metres = 3.0;
        g.seed = seed;
        g.dryness = dryness.clamp(0.0, 1.0);
        let mut plant = std::ptr::null_mut();
        // SAFETY: g is a filled preset.
        tg(unsafe { ffi::tg_grow_turf(&g, 1, &mut plant) }, preset)?;
        Ok(Self { ptr: plant })
    }

    fn parts(&self) -> Result<Vec<ffi::tg_part>, Error> {
        // SAFETY: the plant is live; parts borrow from it.
        let n = unsafe { ffi::tg_plant_part_count(self.ptr) };
        (0..n)
            .map(|i| {
                // SAFETY: zeroed then sized, as TG_INIT does.
                let mut part: ffi::tg_part = unsafe { std::mem::zeroed() };
                part.size = std::mem::size_of::<ffi::tg_part>() as u32;
                tg(
                    unsafe { ffi::tg_plant_part(self.ptr, i, &mut part) },
                    "part",
                )?;
                Ok(part)
            })
            .collect()
    }
}

fn ground(preset: &str) -> Result<ffi::tg_ground, Error> {
    // SAFETY: zeroed then sized, as TG_INIT does.
    let mut g: ffi::tg_ground = unsafe { std::mem::zeroed() };
    g.size = std::mem::size_of::<ffi::tg_ground>() as u32;
    let name = cstr(preset);
    tg(
        unsafe { ffi::tg_ground_preset(name.as_ptr(), &mut g) },
        preset,
    )?;
    Ok(g)
}

/// One soil the ground can be made of: its picture (sRGB, relief in alpha) and its normals.
pub struct Soil {
    pub texels: u32,
    pub albedo: Vec<u8>,
    pub normal: Vec<u8>,
}

impl Soil {
    /// Paint a soil from a ground preset, optionally with another kind of earth
    /// ("loam", "sand", "clay", "gravel", "litter" or "mud").
    pub fn paint(preset: &str, earth: Option<&str>, texels: u32) -> Result<Self, Error> {
        let mut g = ground(preset)?;
        if let Some(e) = earth {
            g.soil = [0; 16];
            for (d, s) in g.soil.iter_mut().zip(e.bytes().take(15)) {
                *d = s as c_char;
            }
        }
        let mut plant = std::ptr::null_mut();
        // SAFETY: g is a filled preset.
        tg(
            unsafe { ffi::tg_paint_soil(&g, texels, &mut plant) },
            preset,
        )?;
        let grown = Grown { ptr: plant };
        let part = grown
            .parts()?
            .into_iter()
            .next()
            .ok_or(Error("soil has no part".into()))?;
        let bytes = (texels * texels * 4) as usize;
        // SAFETY: TreeGen's pictures hold texels * texels RGBA texels while the plant lives.
        let (alb, nor, orm) = unsafe {
            (
                std::slice::from_raw_parts(part.colour.texels, bytes),
                std::slice::from_raw_parts(part.normal.texels, bytes),
                std::slice::from_raw_parts(part.orm.texels, bytes),
            )
        };
        let mut albedo = alb.to_vec();
        // Relief sharpens the border between two soils.
        for i in (3..bytes).step_by(4) {
            albedo[i] = orm[i];
        }
        Ok(Self {
            texels,
            albedo,
            normal: nor.to_vec(),
        })
    }
}

/// Clear northern water: red fades within a metre, green reaches deepest.
pub struct Water {
    pub absorption: [f32; 3],
    pub tint: [f32; 3],
    pub reflectivity: f32,
    pub ripple: f32,
}

impl Default for Water {
    fn default() -> Self {
        Self {
            absorption: [1.25, 0.46, 0.5],
            tint: [0.0022, 0.0105, 0.0125],
            reflectivity: 2.2,
            ripple: 0.105,
        }
    }
}

/// One 32 m square of land: heights and water level per texel (96 x 96, texel centres), and the
/// share of each of the eight soils, adding up to 255.
pub struct Chunk {
    pub i: i32,
    pub j: i32,
    /// Ground, then water level, for each texel row by row.
    pub heights: Vec<f32>,
    /// Two maps of four soils each: [map][row][column][soil].
    pub soil: Vec<u8>,
    pub plants: Vec<Plant>,
    /// Plants of the eight chunks around, whose crowns may reach over.
    pub around: Vec<Plant>,
}

/// A picture to draw.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub camera: Camera,
    pub time: f64,
    /// Radians above the horizon.
    pub sun_elevation: f32,
    /// Radians from +z (south) towards +x (east).
    pub sun_azimuth: f32,
    /// A circle on screen in which plants open up above someone's feet, so they are seen
    /// under the crowns.
    pub opening: Option<Opening>,
}

/// Where plants open up: around feet at a point, `radius` metres across the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub feet: [f32; 3],
    pub radius: f32,
}

/// What the renderer reports about the last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub gpu_ms: f32,
    pub cpu_ms: f32,
    pub samples: u32,
    pub plants: u32,
}

/// The renderer. Draws into a window (a CAMetalLayer on macOS) or off screen.
pub struct Engine {
    ptr: *mut ffi::iso_engine,
    pub device: String,
    pub hardware_rays: bool,
    /// Figures drawn with every frame, and the number that tells the renderer when their mesh
    /// changed.
    figures: Option<(Figures, u64)>,
    /// Fires and small lights drawn with every frame.
    fires: Vec<Fire>,
    lamps: Vec<Lamp>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: we own the engine and drop it once.
        unsafe { ffi::iso_engine_destroy(self.ptr) }
    }
}

unsafe extern "C" fn log(_: *mut c_void, level: i32, message: *const c_char) {
    if level > 0 {
        eprintln!("iso: {}", text(message));
    }
}

impl Engine {
    /// Open the renderer. `window` is a CAMetalLayer on macOS, or null to draw off screen.
    /// # Safety
    /// `window`, when not null, must be a live layer that outlives the engine.
    pub unsafe fn new(window: *mut c_void, width: u32, height: u32) -> Result<Self, Error> {
        unsafe { Self::new_scaled(window, width, height, width, height) }
    }

    /// Open the renderer at output size `width x height`, tracing internally at
    /// `render_width x render_height` and temporally upscaling when they differ.
    /// # Safety
    /// `window`, when not null, must be a live layer that outlives the engine.
    pub unsafe fn new_scaled(
        window: *mut c_void,
        width: u32,
        height: u32,
        render_width: u32,
        render_height: u32,
    ) -> Result<Self, Error> {
        // TreeGen grows on our threads, one plant each.
        unsafe { ffi::tg_set_threads_per_plant(0) };
        let desc = ffi::iso_engine_desc {
            size: std::mem::size_of::<ffi::iso_engine_desc>() as u32,
            // Rays walk voxels: the same on every graphics card.
            flags: ffi::ISO_ENGINE_SOFTWARE_RAYS,
            window,
            width,
            height,
            log: Some(log),
            log_user: std::ptr::null_mut(),
            render_width,
            render_height,
        };
        let mut ptr = std::ptr::null_mut();
        iso(
            unsafe { ffi::iso_engine_create(&desc, &mut ptr) },
            "opening the renderer",
        )?;
        // SAFETY: zeroed then sized, as ISO_INIT does.
        let mut info: ffi::iso_engine_info = unsafe { std::mem::zeroed() };
        info.size = std::mem::size_of::<ffi::iso_engine_info>() as u32;
        unsafe { ffi::iso_engine_get_info(ptr, &mut info) };
        Ok(Self {
            ptr,
            device: text(info.device.as_ptr()),
            hardware_rays: info.hardware_rays != 0,
            figures: None,
            fires: Vec::new(),
            lamps: Vec::new(),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), Error> {
        iso(
            unsafe { ffi::iso_engine_resize(self.ptr, width, height) },
            "resize",
        )
    }

    pub fn resize_scaled(
        &mut self,
        width: u32,
        height: u32,
        render_width: u32,
        render_height: u32,
    ) -> Result<(), Error> {
        iso(
            unsafe {
                ffi::iso_engine_resize_scaled(self.ptr, width, height, render_width, render_height)
            },
            "resize",
        )
    }

    /// Set up the ground: up to eight soils, and the look of water.
    pub fn world(&mut self, soils: &[Soil], water: &Water) -> Result<(), Error> {
        let img = |t: &Vec<u8>, n: u32| ffi::iso_image {
            texels: t.as_ptr(),
            width: n,
            height: n,
            levels: 0,
        };
        let list: Vec<ffi::iso_soil> = soils
            .iter()
            .map(|s| ffi::iso_soil {
                albedo: img(&s.albedo, s.texels),
                normal: img(&s.normal, s.texels),
            })
            .collect();
        let desc = ffi::iso_world_desc {
            size: std::mem::size_of::<ffi::iso_world_desc>() as u32,
            soil_count: list.len() as u32,
            soils: list.as_ptr(),
            absorption: water.absorption,
            tint: water.tint,
            reflectivity: water.reflectivity,
            ripple: water.ripple,
        };
        // SAFETY: the renderer copies everything during the call.
        iso(unsafe { ffi::iso_world_create(self.ptr, &desc) }, "world")
    }

    /// Hand a grown plant to the renderer as a species. `ground` bends it along the slope and
    /// lets rays pass (turf); `light` only lets rays pass (plants too small to cast a shadow).
    pub fn species(
        &mut self,
        name: &str,
        plant: &Grown,
        ground: bool,
        light: bool,
    ) -> Result<u32, Error> {
        let parts: Vec<ffi::iso_part> = plant
            .parts()?
            .iter()
            .map(|p| {
                let img = |i: ffi::tg_image| ffi::iso_image {
                    texels: i.texels,
                    width: i.width,
                    height: i.height,
                    levels: i.levels,
                };
                ffi::iso_part {
                    positions: p.positions,
                    normals: p.normals,
                    uvs: p.uvs,
                    colours: p.colours,
                    vertex_count: p.vertex_count,
                    index_count: p.index_count,
                    indices: p.indices,
                    albedo: img(p.colour),
                    normal: img(p.normal),
                    orm: img(p.orm),
                    leaf: p.is_leaf,
                }
            })
            .collect();
        let n = cstr(name);
        let mut flags = 0;
        if ground {
            flags |= ffi::ISO_SPECIES_FOLLOWS_GROUND | ffi::ISO_SPECIES_LIGHT;
        }
        if light {
            flags |= ffi::ISO_SPECIES_LIGHT;
        }
        let desc = ffi::iso_species_desc {
            size: std::mem::size_of::<ffi::iso_species_desc>() as u32,
            flags,
            name: n.as_ptr(),
            parts: parts.as_ptr(),
            part_count: parts.len() as u32,
            // Usual 96 texels/m cards stay sharp at every zoom level; skipping the second 340 texels/m
            // closeup bake cuts startup time and card VRAM sharply without changing how the view looks.
            close_density: 0.0,
        };
        let mut out = 0;
        // SAFETY: "The call itself only copies": the plant may go once this returns.
        iso(
            unsafe { ffi::iso_species_add(self.ptr, &desc, &mut out) },
            name,
        )?;
        Ok(out)
    }

    /// Whether a species has been prepared and can be planted.
    pub fn species_ready(&mut self, species: u32) -> Result<bool, Error> {
        match unsafe { ffi::iso_species_state(self.ptr, species) } {
            ffi::ISO_ERROR_NOT_READY => Ok(false),
            r => iso(r, "species").map(|_| true),
        }
    }

    /// Show these chunks, with the window's first chunk at (i, j).
    pub fn show(&mut self, i: i32, j: i32, chunks: &[Chunk]) -> Result<(), Error> {
        let list: Vec<ffi::iso_chunk> = chunks
            .iter()
            .map(|c| ffi::iso_chunk {
                i: c.i,
                j: c.j,
                heights: c.heights.as_ptr(),
                soil: c.soil.as_ptr(),
                plants: c.plants.as_ptr(),
                plant_count: c.plants.len() as u32,
                around: c.around.as_ptr(),
                around_count: c.around.len() as u32,
            })
            .collect();
        // SAFETY: the renderer copies the chunks during the call.
        iso(
            unsafe { ffi::iso_window_show(self.ptr, i, j, list.as_ptr(), list.len() as u32) },
            "chunks",
        )
    }

    /// The nearest camera target from which the picture is as sharp as it can be.
    pub fn snap(&mut self, camera: &Camera) -> Camera {
        let mut out = [0.0; 3];
        let mut c = *camera;
        if unsafe { ffi::iso_camera_snap(self.ptr, camera, out.as_mut_ptr()) } == ffi::ISO_OK {
            c.target = out;
        }
        c
    }

    /// Draw one frame. True once the picture no longer gets any better.
    pub fn render(&mut self, frame: &Frame) -> Result<bool, Error> {
        // SAFETY: zeroed is the documented "unused" state of every optional field.
        let mut f: ffi::iso_frame = unsafe { std::mem::zeroed() };
        f.size = std::mem::size_of::<ffi::iso_frame>() as u32;
        f.camera = frame.camera;
        f.time = frame.time;
        f.sun_elevation = frame.sun_elevation;
        f.sun_azimuth = frame.sun_azimuth;
        if let Some(o) = frame.opening {
            f.cut_position = o.feet;
            f.cut_radius = o.radius;
            f.cut_strength = 1.0;
        }
        // Lives until `iso_render` returns, which copies what it needs.
        let crowd = self
            .figures
            .as_ref()
            .filter(|(fig, _)| !fig.pieces.is_empty())
            .map(|(fig, id)| ffi::iso_crowd {
                size: std::mem::size_of::<ffi::iso_crowd>() as u32,
                vertices: fig.vertices.as_ptr(),
                vertex_count: fig.vertices.len() as u32,
                indices: fig.indices.as_ptr(),
                index_count: fig.indices.len() as u32,
                instances: std::ptr::null(),
                count: 0,
                path_samples: 0,
                pieces: fig.pieces.as_ptr(),
                piece_count: fig.pieces.len() as u32,
                vertex_stride: std::mem::size_of::<FigureVertex>() as u32,
                geometry_id: *id,
            });
        if let Some(c) = &crowd {
            f.crowd = c;
        }
        if !self.fires.is_empty() {
            f.fires = self.fires.as_ptr();
            f.fire_count = self.fires.len() as u32;
        }
        if !self.lamps.is_empty() {
            f.lamps = self.lamps.as_ptr();
            f.lamp_count = self.lamps.len() as u32;
        }
        let mut still = 0;
        iso(
            unsafe { ffi::iso_render(self.ptr, &f, &mut still) },
            "render",
        )?;
        Ok(still != 0)
    }

    /// Draw these figures with every frame from now on (none to clear them). A mesh with no
    /// triangles is dropped, since the renderer wants at least one; with no pieces nothing is
    /// drawn until `move_figures` sets some down.
    pub fn set_figures(&mut self, figures: Option<Figures>) -> Result<(), Error> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let figures = figures.filter(|f| !f.indices.is_empty());
        if let Some(f) = &figures {
            let parts = FIGURE_PARTS;
            let bad = f.indices.len() % 3 != 0
                || f.indices.iter().any(|&i| i as usize >= f.vertices.len())
                || f.vertices.iter().any(|v| v.joint >= parts)
                || f.pieces.iter().any(|p| p.joint >= parts)
                || f.indices.chunks(3).any(|t| {
                    let j = f.vertices[t[0] as usize].joint;
                    t.iter().any(|&i| f.vertices[i as usize].joint != j)
                });
            if bad {
                return Err(Error("figures: bad mesh".into()));
            }
        }
        // Figures that only moved keep their mesh's number, so the mesh is not sent again.
        let same = |f: &Figures| {
            self.figures
                .as_ref()
                .filter(|(old, _)| old.vertices == f.vertices && old.indices == f.indices)
                .map(|(_, id)| *id)
        };
        self.figures = figures.map(|f| {
            let id =
                same(&f).unwrap_or_else(|| NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            (f, id)
        });
        Ok(())
    }

    /// Draw these fires and lights with every frame from now on. The renderer takes at most
    /// `MAX_FIRES` fires and `MAX_LAMPS` lights; the rest are dropped. Fires light the ground;
    /// lights also light the figures standing near them.
    pub fn set_lights(&mut self, mut fires: Vec<Fire>, mut lamps: Vec<Lamp>) {
        fires.truncate(MAX_FIRES);
        lamps.truncate(MAX_LAMPS);
        self.fires = fires;
        self.lamps = lamps;
    }

    /// Set the figures' pieces down anew, keeping their mesh, so the renderer need not take
    /// the mesh in again. Pieces must name parts of the mesh set with `set_figures`.
    pub fn move_figures(&mut self, pieces: Vec<Piece>) -> Result<(), Error> {
        let Some((f, _)) = &mut self.figures else {
            return Ok(());
        };
        if pieces.iter().any(|p| p.joint >= FIGURE_PARTS) {
            return Err(Error("figures: bad piece".into()));
        }
        f.pieces = pieces;
        Ok(())
    }

    /// The last picture as RGBA rows.
    pub fn pixels(&mut self, width: u32, height: u32) -> Result<Vec<u8>, Error> {
        let mut px = vec![0u8; (width * height * 4) as usize];
        iso(
            unsafe { ffi::iso_read_pixels(self.ptr, px.as_mut_ptr(), px.len()) },
            "read pixels",
        )?;
        Ok(px)
    }

    pub fn stats(&mut self) -> Stats {
        let mut s = ffi::iso_stats {
            size: std::mem::size_of::<ffi::iso_stats>() as u32,
            ..Default::default()
        };
        unsafe { ffi::iso_get_stats(self.ptr, &mut s) };
        Stats {
            gpu_ms: s.gpu_milliseconds,
            cpu_ms: s.cpu_milliseconds,
            samples: s.samples,
            plants: s.plants,
        }
    }

    /// How long each step of the last measured frame took on the graphics card.
    pub fn timings(&mut self) -> Vec<(String, f32)> {
        let mut buf = [ffi::iso_timing {
            name: std::ptr::null(),
            milliseconds: 0.0,
        }; 64];
        let mut count = 0u32;
        if unsafe { ffi::iso_get_timings(self.ptr, buf.as_mut_ptr(), buf.len() as u32, &mut count) }
            != ffi::ISO_OK
        {
            return Vec::new();
        }
        buf.iter()
            .take((count as usize).min(buf.len()))
            .map(|t| (text(t.name), t.milliseconds))
            .collect()
    }
}

/// Every TreeGen species name.
pub fn species_names() -> Vec<String> {
    let n = unsafe { ffi::tg_species_count() };
    (0..n)
        .map(|i| text(unsafe { ffi::tg_species_name(i) }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treegen_knows_the_northern_plants() {
        let names = species_names();
        for want in [
            "Silver Birch",
            "Scots Pine",
            "Norway Spruce",
            "Common Heather",
            "Bilberry",
        ] {
            assert!(names.iter().any(|n| n == want), "{want}");
        }
    }

    #[test]
    fn a_birch_grows_wood_then_leaves() {
        let b = Grown::plant(
            "Silver Birch",
            &[
                ("height", Setting::Number(8.0)),
                ("resolution", Setting::Number(128.0)),
            ],
        )
        .unwrap();
        let parts = b.parts().unwrap();
        assert!(parts.len() >= 2);
        assert_eq!(parts[0].is_leaf, 0);
        assert!(parts.iter().any(|p| p.is_leaf == 1));
        // Same recipe, same plant.
        let again = Grown::plant(
            "Silver Birch",
            &[
                ("height", Setting::Number(8.0)),
                ("resolution", Setting::Number(128.0)),
            ],
        )
        .unwrap();
        assert_eq!(
            parts[0].vertex_count,
            again.parts().unwrap()[0].vertex_count
        );
    }

    #[test]
    fn unknown_species_is_an_error() {
        assert!(Grown::plant("Dragon Tree of Nowhere", &[]).is_err());
    }

    #[test]
    fn soils_are_painted_in_code() {
        let s = Soil::paint("woodland", None, 64).unwrap();
        assert_eq!(s.albedo.len(), 64 * 64 * 4);
        assert!(s.albedo.chunks(4).any(|t| t[0] != s.albedo[0]));
    }
}

#[cfg(test)]
mod figure_tests {
    /// The crowd shader keeps its own copy of the renderer's guard band. When the band changes
    /// and the copy does not, figures leave their shadows and small ones sink into the ground.
    #[test]
    fn crowd_margin_follows_the_guard_band() {
        let root = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../vendor/hearth-and-levy/engine"
        );
        let read = |p: &str| std::fs::read_to_string(format!("{root}/{p}")).unwrap();
        let number = |text: &str, key: &str| -> f32 {
            let line = text
                .lines()
                .find(|l| l.contains(key))
                .unwrap_or_else(|| panic!("{key}"));
            let after = line.split('=').nth(1).unwrap();
            after
                .trim_start()
                .split(|c: char| !(c.is_ascii_digit() || c == '.'))
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let cpp = read("src/render/renderer.cpp");
        let guard = number(&cpp, "constexpr uint32_t guard =");
        let edge = number(&cpp, "constexpr uint32_t edge =");
        let margin = number(&read("shaders/crowd.slang"), "static const float margin =");
        assert_eq!(margin, guard - edge, "crowd.slang margin");
        // The compiled shaders carry the same number (as 2 x margin where it projects).
        let has = |file: &str, v: f32| {
            let b = std::fs::read(format!("{root}/spirv/{file}")).unwrap();
            b.windows(4).any(|w| w == v.to_le_bytes())
        };
        assert!(has("crowdColour.spv", margin) && has("crowdResolve.spv", margin));
        assert!(has("crowdVertex.spv", 2.0 * margin) && has("footVertex.spv", 2.0 * margin));
    }
}

/// One part an actor wears: a mesh of a loaded model, its dye and what it is made of.
pub struct Wear<'a> {
    pub model: u32,
    pub mesh: &'a str,
    pub tint: [f32; 3],
    pub material: u32,
    /// Heights above the soles between which the part swings (pin above edge), or none.
    pub drape: Option<(f32, f32)>,
    /// Trails behind, like a cloak.
    pub train: bool,
}

impl Engine {
    /// Loads a skinned model from .glb bytes (built in code). With `skeleton_of`, its meshes are
    /// bound to that model's joints.
    pub fn load_model(&mut self, glb: &[u8], skeleton_of: u32) -> Result<u32, Error> {
        let mut out = 0;
        // SAFETY: the bytes outlive the call; the engine copies what it keeps.
        iso(
            unsafe {
                ffi::iso_model_load(
                    self.ptr,
                    glb.as_ptr().cast(),
                    glb.len(),
                    skeleton_of,
                    &mut out,
                )
            },
            "load model",
        )?;
        Ok(out)
    }

    /// Someone with the skeleton of `model`, wearing `parts`, shaped by `build`.
    pub fn new_actor(
        &mut self,
        model: u32,
        parts: &[Wear],
        build: ffi::iso_build,
    ) -> Result<u32, Error> {
        let mut actor = 0;
        // SAFETY: plain calls on a live engine; the names live until the calls return.
        iso(
            unsafe { ffi::iso_actor_create(self.ptr, model, &mut actor) },
            "actor",
        )?;
        let names: Vec<CString> = parts
            .iter()
            .map(|p| CString::new(p.mesh).unwrap())
            .collect();
        let raw: Vec<ffi::iso_actor_part> = parts
            .iter()
            .zip(&names)
            .map(|(p, n)| ffi::iso_actor_part {
                model: p.model,
                mesh: n.as_ptr(),
                tint: p.tint,
                material: p.material,
                hair: 0,
                drape_pin: p.drape.map_or(0.0, |d| d.0),
                drape_edge: p.drape.map_or(0.0, |d| d.1),
                drape_train: p.train as u32,
                rigid: 0,
            })
            .collect();
        iso(
            unsafe { ffi::iso_actor_dress(self.ptr, actor, raw.as_ptr(), raw.len() as u32) },
            "dress",
        )?;
        iso(
            unsafe { ffi::iso_actor_shape(self.ptr, actor, &build) },
            "shape",
        )?;
        Ok(actor)
    }

    /// Puts an actor somewhere, facing `heading` (0 faces +z), posed by clips mixed in order.
    pub fn move_actor(
        &mut self,
        actor: u32,
        at: [f64; 3],
        heading: f32,
        layers: &[(&str, f32, f32)],
    ) -> Result<(), Error> {
        let names: Vec<CString> = layers.iter().map(|l| CString::new(l.0).unwrap()).collect();
        let raw: Vec<ffi::iso_layer> = layers
            .iter()
            .zip(&names)
            .map(|(l, n)| ffi::iso_layer {
                clip: n.as_ptr(),
                phase: l.1,
                weight: l.2,
            })
            .collect();
        // SAFETY: plain call on a live engine.
        iso(
            unsafe {
                ffi::iso_actor_move(
                    self.ptr,
                    actor,
                    at.as_ptr(),
                    heading,
                    raw.as_ptr(),
                    raw.len() as u32,
                )
            },
            "move actor",
        )
    }

    /// How an actor touches the ground beyond standing on it.
    pub fn actor_stance(&mut self, actor: u32, mut stance: ffi::iso_stance) -> Result<(), Error> {
        stance.size = std::mem::size_of::<ffi::iso_stance>() as u32;
        // SAFETY: plain call on a live engine.
        iso(
            unsafe { ffi::iso_actor_stance(self.ptr, actor, &stance) },
            "stance",
        )
    }
}
