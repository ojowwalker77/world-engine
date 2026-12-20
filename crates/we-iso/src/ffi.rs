//! The C interfaces of `iso.h` and `treegen.h`, field for field. Only what this crate uses.
#![allow(non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_void};

pub const ISO_CHUNK_METRES: u32 = 32;
pub const ISO_WINDOW_CHUNKS: u32 = 8;
pub const ISO_CHUNK_TEXELS: u32 = 96;
pub const ISO_SOILS: usize = 8;
pub const ISO_MAX_PLANTS: usize = 4096;
pub const ISO_HEADINGS: u32 = 8;

pub const ISO_OK: i32 = 0;
pub const ISO_ERROR_NOT_READY: i32 = 6;

pub const ISO_ENGINE_VALIDATE: u32 = 1;
pub const ISO_ENGINE_SOFTWARE_RAYS: u32 = 2;
pub const ISO_ENGINE_NO_VSYNC: u32 = 4;

pub const ISO_SPECIES_FOLLOWS_GROUND: u32 = 1;
pub const ISO_SPECIES_LIGHT: u32 = 2;

pub enum iso_engine {}

pub type iso_log_function =
    Option<unsafe extern "C" fn(user: *mut c_void, level: i32, message: *const c_char)>;

#[repr(C)]
pub struct iso_engine_desc {
    pub size: u32,
    pub flags: u32,
    pub window: *mut c_void,
    pub width: u32,
    pub height: u32,
    pub log: iso_log_function,
    pub log_user: *mut c_void,
    pub render_width: u32,
    pub render_height: u32,
}

#[repr(C)]
pub struct iso_engine_info {
    pub size: u32,
    pub device: [c_char; 256],
    pub hardware_rays: u32,
    pub threads: u32,
    pub memory: u64,
    pub memory_used: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct iso_image {
    pub texels: *const u8,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
}

#[repr(C)]
pub struct iso_soil {
    pub albedo: iso_image,
    pub normal: iso_image,
}

#[repr(C)]
pub struct iso_world_desc {
    pub size: u32,
    pub soil_count: u32,
    pub soils: *const iso_soil,
    pub absorption: [f32; 3],
    pub tint: [f32; 3],
    pub reflectivity: f32,
    pub ripple: f32,
}

pub type iso_species = u32;

#[repr(C)]
pub struct iso_part {
    pub positions: *const f32,
    pub normals: *const f32,
    pub uvs: *const f32,
    pub colours: *const f32,
    pub vertex_count: u32,
    pub index_count: u32,
    pub indices: *const u32,
    pub albedo: iso_image,
    pub normal: iso_image,
    pub orm: iso_image,
    pub leaf: u32,
}

#[repr(C)]
pub struct iso_species_desc {
    pub size: u32,
    pub flags: u32,
    pub name: *const c_char,
    pub parts: *const iso_part,
    pub part_count: u32,
    pub close_density: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct iso_plant {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub scale: f32,
    pub species: iso_species,
    pub heading: u32,
    pub tint: f32,
}

#[repr(C)]
pub struct iso_chunk {
    pub i: i32,
    pub j: i32,
    pub heights: *const f32,
    pub soil: *const u8,
    pub plants: *const iso_plant,
    pub plant_count: u32,
    pub around: *const iso_plant,
    pub around_count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct iso_camera {
    pub target: [f64; 3],
    pub heading: i32,
    pub view_height: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct iso_lantern {
    pub position: [f32; 3],
    pub radius: f32,
    pub colour: [f32; 3],
}

/// A fire burning on the ground: the renderer draws its flames, smoke and sparks, lights the
/// ground around it and treads the grass down. Strength 0 draws no flame but still clears the
/// grass of its bed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct iso_fire {
    pub position: [f32; 3],
    /// 0 to 1.
    pub strength: f32,
}

pub const ISO_MAX_FIRES: usize = 8;
pub const ISO_MAX_LAMPS: usize = 16;

/// `iso_finish`: how a figure's surface is made, for the hardware-traced crowd.
pub const ISO_HIDE: u32 = 6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct iso_crowd_vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Linear.
    pub albedo: [f32; 3],
    /// Below zero: dyed by the tint of whatever places it.
    pub metalness: f32,
    /// The rigid part this vertex belongs to, below `ISO_MESH_PARTS`.
    pub joint: u32,
    pub roughness: f32,
    pub finish: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct iso_crowd_piece {
    /// Three rows of four: part space to world.
    pub transform: [f32; 12],
    pub tint: [f32; 3],
    pub joint: u32,
}

#[repr(C)]
pub struct iso_crowd {
    pub size: u32,
    pub vertices: *const iso_crowd_vertex,
    pub vertex_count: u32,
    pub indices: *const u32,
    pub index_count: u32,
    /// Articulated figures; unused here.
    pub instances: *const c_void,
    pub count: u32,
    /// 0: drawn by raster, the only way without hardware rays.
    pub path_samples: u32,
    pub pieces: *const iso_crowd_piece,
    pub piece_count: u32,
    pub vertex_stride: u32,
    pub geometry_id: u64,
}

pub const ISO_MESH_PARTS: u32 = 256;

#[repr(C)]
pub struct iso_frame {
    pub size: u32,
    pub camera: iso_camera,
    pub time: f64,
    pub sun_elevation: f32,
    pub sun_azimuth: f32,
    pub lantern: *const iso_lantern,
    pub fires: *const iso_fire,
    pub fire_count: u32,
    pub cut_position: [f32; 3],
    pub cut_radius: f32,
    pub cut_strength: f32,
    pub marker_position: [f32; 2],
    pub marker_radius: f32,
    pub marker_strength: f32,
    pub softness: f32,
    pub debug_view: u32,
    pub crowd: *const iso_crowd,
    pub overlay: *const c_void,
    pub perspective: *const c_void,
    pub lamps: *const iso_lantern,
    pub lamp_count: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct iso_stats {
    pub size: u32,
    pub gpu_milliseconds: f32,
    pub cpu_milliseconds: f32,
    pub samples: u32,
    pub plants: u32,
    pub species: u32,
    pub water_in_view: u32,
    pub picture_bytes: u64,
    pub ray_bytes: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct iso_timing {
    pub name: *const c_char,
    pub milliseconds: f32,
}

unsafe extern "C" {
    pub fn iso_last_error() -> *const c_char;
    pub fn iso_engine_create(desc: *const iso_engine_desc, out: *mut *mut iso_engine) -> i32;
    pub fn iso_engine_destroy(engine: *mut iso_engine);
    pub fn iso_engine_resize(engine: *mut iso_engine, width: u32, height: u32) -> i32;
    pub fn iso_engine_resize_scaled(
        engine: *mut iso_engine,
        width: u32,
        height: u32,
        render_width: u32,
        render_height: u32,
    ) -> i32;
    pub fn iso_engine_get_info(engine: *mut iso_engine, info: *mut iso_engine_info) -> i32;
    pub fn iso_world_create(engine: *mut iso_engine, desc: *const iso_world_desc) -> i32;
    pub fn iso_species_add(
        engine: *mut iso_engine,
        desc: *const iso_species_desc,
        out: *mut iso_species,
    ) -> i32;
    pub fn iso_species_state(engine: *mut iso_engine, species: iso_species) -> i32;
    pub fn iso_window_show(
        engine: *mut iso_engine,
        i: i32,
        j: i32,
        chunks: *const iso_chunk,
        count: u32,
    ) -> i32;
    pub fn iso_render(engine: *mut iso_engine, frame: *const iso_frame, still: *mut u32) -> i32;
    pub fn iso_read_pixels(engine: *mut iso_engine, pixels: *mut u8, bytes: usize) -> i32;
    pub fn iso_camera_snap(
        engine: *mut iso_engine,
        camera: *const iso_camera,
        out: *mut f64,
    ) -> i32;
    pub fn iso_get_stats(engine: *mut iso_engine, stats: *mut iso_stats) -> i32;
    pub fn iso_get_timings(
        engine: *mut iso_engine,
        timings: *mut iso_timing,
        capacity: u32,
        count: *mut u32,
    ) -> i32;
}

// TreeGen

pub const TG_OK: i32 = 0;
pub const TG_TURF_BALANCED: u32 = 1;

pub enum tg_recipe {}
pub enum tg_plant {}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct tg_image {
    pub texels: *const u8,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
}

#[repr(C)]
pub struct tg_part {
    pub size: u32,
    pub is_leaf: u32,
    pub vertex_count: u32,
    pub index_count: u32,
    pub positions: *const f32,
    pub normals: *const f32,
    pub colours: *const f32,
    pub uvs: *const f32,
    pub indices: *const u32,
    pub colour: tg_image,
    pub normal: tg_image,
    pub orm: tg_image,
}

#[repr(C)]
pub struct tg_ground {
    pub size: u32,
    pub quality: u32,
    pub seed: f64,
    pub metres: f64,
    pub density: f64,
    pub height: f64,
    pub width: f64,
    pub bend: f64,
    pub patchiness: f64,
    pub dryness: f64,
    pub variation: f64,
    pub soil: [c_char; 16],
    pub green: [c_char; 8],
    pub tips: [c_char; 8],
}

pub type iso_model = u32;
pub type iso_actor = u32;

pub const ISO_MATERIAL_PLAIN: u32 = 0;
pub const ISO_MATERIAL_SKIN: u32 = 1;
pub const ISO_MATERIAL_CLOTH: u32 = 2;
pub const ISO_MATERIAL_LEATHER: u32 = 3;
pub const ISO_MATERIAL_WOOD: u32 = 4;

#[repr(C)]
pub struct iso_actor_part {
    pub model: iso_model,
    pub mesh: *const c_char,
    pub tint: [f32; 3],
    pub material: u32,
    pub hair: u32,
    pub drape_pin: f32,
    pub drape_edge: f32,
    pub drape_train: u32,
    pub rigid: u32,
}

#[repr(C)]
pub struct iso_layer {
    pub clip: *const c_char,
    pub phase: f32,
    pub weight: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct iso_build {
    pub legs: f32,
    pub torso: f32,
    pub arms: f32,
    pub head: f32,
    pub shoulders: f32,
    pub girth: f32,
    pub limbs: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct iso_stance {
    pub size: u32,
    pub hidden: u32,
    pub grounded: u32,
    pub ground_slope: [f32; 2],
    pub afloat: f32,
    pub bed_offset: f32,
    pub bank_slope: [f32; 2],
}

unsafe extern "C" {
    pub fn iso_model_load(
        engine: *mut iso_engine,
        glb: *const c_void,
        bytes: usize,
        skeleton_of: iso_model,
        out: *mut iso_model,
    ) -> i32;
    pub fn iso_model_release(engine: *mut iso_engine, model: iso_model);
    pub fn iso_actor_create(
        engine: *mut iso_engine,
        skeleton: iso_model,
        out: *mut iso_actor,
    ) -> i32;
    pub fn iso_actor_destroy(engine: *mut iso_engine, actor: iso_actor);
    pub fn iso_actor_dress(
        engine: *mut iso_engine,
        actor: iso_actor,
        parts: *const iso_actor_part,
        count: u32,
    ) -> i32;
    pub fn iso_actor_shape(
        engine: *mut iso_engine,
        actor: iso_actor,
        build: *const iso_build,
    ) -> i32;
    pub fn iso_actor_move(
        engine: *mut iso_engine,
        actor: iso_actor,
        position: *const f64,
        heading: f32,
        layers: *const iso_layer,
        count: u32,
    ) -> i32;
    pub fn iso_actor_stance(
        engine: *mut iso_engine,
        actor: iso_actor,
        stance: *const iso_stance,
    ) -> i32;
}

unsafe extern "C" {
    pub fn tg_last_error() -> *const c_char;
    pub fn tg_set_threads_per_plant(count: u32);
    pub fn tg_species_count() -> u32;
    pub fn tg_species_name(number: u32) -> *const c_char;
    pub fn tg_recipe_create(species: *const c_char, out: *mut *mut tg_recipe) -> i32;
    pub fn tg_recipe_destroy(recipe: *mut tg_recipe);
    pub fn tg_recipe_set_number(recipe: *mut tg_recipe, setting: *const c_char, value: f64) -> i32;
    pub fn tg_recipe_set_text(
        recipe: *mut tg_recipe,
        setting: *const c_char,
        value: *const c_char,
    ) -> i32;
    pub fn tg_grow(recipe: *const tg_recipe, out: *mut *mut tg_plant) -> i32;
    pub fn tg_plant_destroy(plant: *mut tg_plant);
    pub fn tg_plant_part_count(plant: *const tg_plant) -> u32;
    pub fn tg_plant_part(plant: *const tg_plant, number: u32, part: *mut tg_part) -> i32;
    pub fn tg_ground_preset(name: *const c_char, ground: *mut tg_ground) -> i32;
    pub fn tg_grow_turf(ground: *const tg_ground, is_round: u32, out: *mut *mut tg_plant) -> i32;
    pub fn tg_paint_soil(ground: *const tg_ground, texels: u32, out: *mut *mut tg_plant) -> i32;
}
