//! Plants: a few kinds that sprout, grow, spread, crowd and shade each other, dry out, burn and
//! die, each on what the land gives it.
//!
//! Every cell holds how much of it each kind covers. Nothing is placed by hand: a kind grows
//! where its needs are met, from seed blown or dropped from its neighbours (plus a thin rain of
//! seed from beyond the map), and stops where they are not. What it needs comes from the layers
//! below:
//!
//! - water: a root-zone bucket per cell, filled by the day's rain, drawn down by the plants on it
//!   and the sun, topped up from below where the water table is shallow. Deep roots reach the
//!   water table itself.
//! - warmth: the day's temperature; nothing grows in the cold, heat stalls growth.
//! - soil: depth to rock, fertility and salt; waterlogged and flooded ground drowns most kinds.
//! - light: three layers, canopy over shrubs over the ground; each layer shades the ones below,
//!   and the kinds in one layer share its room.
//!
//! The kinds are a small table of traits ([`TRAITS`]); adding one is adding a row. Fire (from the
//! weather) burns them back by kind, storms throw trees, and their leaves and dry grass are the
//! [`Fuel`] the next fire burns. A new world starts bare and is grown for
//! [`PlantsConfig::spin_up_years`] on the climate's average year before the first day, so it
//! opens on plants that belong there.
//!
//! Same determinism rule as the land: `+ - * / sqrt`, one seeded stream, fixed order, integers
//! stored.

use crate::ash::Ash;
use crate::land::Land;
use crate::land::soil::{Drainage, SoilKind};
use crate::land::water::kind as water;
use crate::weather::{Calendar, DAYS_PER_MONTH, DAYS_PER_YEAR, Fuel, SpinUpWeather, Weather};
use rayon::prelude::*;
use we_core::prelude::*;

/// Full cover of a cell by one layer.
pub const FULL: u16 = 10_000;
/// Share of a closed canopy's floor that the saplings of a tree bearing deep shade can hold,
/// waiting to grow up: a spruce wood's floor carries thousands of small spruce per hectare
/// (Kuuluvainen 1994, Annales Zoologici Fennici 31: gap dynamics in boreal forests).
/// Mean yearly warmth below which wet ground turns to bog and bare rock stays treeless,
/// tenths of °C.
const COLD_TENTHS_C: i16 = 80;
/// In cold country, a water table nearer than this (cm) makes a bog where trees drown.
const BOG_TABLE_CM: u16 = 50;
/// In cold country, a plant of open water (one that stands in this much, cm, or more) keeps
/// to the water and its edge: on ground above the water it grows at [`REED_ON_LAND`] of its
/// pace, so sedges, not reed beds, cover the wet meadows and bogs.
const OPEN_WATER_PLANT_CM: u16 = 50;
const REED_ON_LAND: f64 = 0.2;
/// In cold country, waves and spring shore ice rework lake sand every year: plants cover at
/// most this share of a beach, and trees hardly any.
const BEACH_COVER_CAP: f32 = 0.3;
const BEACH_CANOPY_CAP: f32 = 0.05;
/// In cold country, soil thinner than this (cm) over rock holds no trees.
const BARE_ROCK_CM: u16 = 4;
/// Radius, in cells, of a clearing a gale throws in cold country.
const GALE_PATCH: usize = 3;
/// In cold country's spin-up, the chance (in 100) that a winter month brings a gale.
const SPIN_UP_GALE_ODDS: u32 = 40;
/// How hard a spin-up gale blows, m/s.
const SPIN_UP_GALE_MS: u32 = 22;
/// In cold country, the canopy closes fully only on soil this deep (cm) ...
const CLOSED_WOOD_SOIL_CM: f64 = 130.0;
/// ... and stays an open wood of [`OPEN_WOOD_CAP`] on soil this thin.
const OPEN_WOOD_SOIL_CM: f64 = 30.0;
/// The most an open wood's canopy closes on thin, dry ground.
const OPEN_WOOD_CAP: f64 = 0.25;
/// A water table within this (cm) keeps the ground moist enough for a closed wood ...
const CLOSED_WOOD_TABLE_CM: f64 = 150.0;
/// ... and one deeper than this leaves it dry: half the extra canopy.
const OPEN_WOOD_TABLE_CM: f64 = 400.0;
const UNDERSTOREY: f64 = 0.25;
/// Cured grass that carries a fire as well as any, kg of dry matter per m² (a knee-high sward).
const FINE_FUEL_KG_M2: f64 = 0.3;
/// Fertility points (0..=255 scale) a gram of nitrogen per m² given back to the soil adds: a
/// dung patch of a few g/m² (Augustine 2003) makes a cell as rich as good loam.
const POINTS_PER_G_N: f64 = 8.0;
/// Most fertility points nutrients given back can add.
const RICH_POINTS_MOST: f64 = 150.0;
/// How much more leaf, and more protein in it, a kind that wants rich soil (hungry 1) carries on
/// the richest ground nutrients given back can make.
const RICH_MORE_LEAF: f64 = 0.5;
const RICH_MORE_PROTEIN: f64 = 0.4;
/// Share of the nutrients given back that plants take up or rain washes out in a year.
const RICH_LOST_PER_YEAR: f64 = 0.4;
/// Nitrogen in plant dry matter, and the share of a burnt plant's nutrients its ash keeps
/// (fire sends most of the nitrogen up as smoke; the phosphorus and the bases stay).
pub const PLANT_N: f64 = 0.012;
const ASH_KEEPS: f64 = 0.2;
/// Nitrogen in dead wood, share of its dry mass (wood is poor: 0.3-0.5%).
pub const WOOD_N: f64 = 0.004;
/// Share of the dead wood lying in the open that rots a year where no termites reach it, on
/// ground that stays half wet. In an African savanna wood lost 12.6% a year away from termite
/// mounds (Lake Mburo, Uganda, 2019), and termites did two thirds of the work on dry wood
/// (Bunney et al. 2024): about 4% a year is the fungi and bacteria alone.
pub const WOOD_ROTS_PER_YEAR: f64 = 0.042;
/// Share of the dead wood lying on a cell that a fire burns.
const FIRE_TAKES_WOOD: f64 = 0.5;
/// Kinds whose seed comes in fruit that the land's walking animals eat, and the share of the
/// kind's seed that is set in such fruit: umbrella thorn pods eaten by elephants, giraffe and
/// antelope; desert dates and doum nuts by elephants and baboons; figs and raisin-bush berries
/// by baboons. The fruit hangs on the plant until something eats it or it falls. Fruit that
/// falls is the seed the kind spreads around itself anyway (its seed reach, which also stands
/// for birds and bats, not followed one by one); fruit an animal eats goes wherever its dung
/// falls, far past that reach.
pub const CARRIED: [(Kind, f64); 5] = [
    (Kind::Acacia, 0.5),
    (Kind::DesertDate, 0.8),
    (Kind::DoumPalm, 0.7),
    (Kind::SycamoreFig, 0.3),
    (Kind::RaisinBush, 0.4),
];
/// Times a year each bit of ground is stepped on at which trampling takes half its most from
/// the low plants. Trampling trials on grassland (Cole and Bayfield 1993) find tough grasses
/// stand some hundreds of passes a year before half their cover goes. Where herds crowd to
/// drink, the ground goes bare: the trampled ring around water that range ecologists call the
/// piosphere (Lange 1969).
const TRODDEN_HALF: f64 = 300.0;
/// Most of the ground layer and young bushes trampling takes in a year, share of their cover.
const TRAMPLE_MOST: f64 = 3.0;
/// Share of the steps remembered that is forgotten in a year: the ground keeps the last three
/// months or so of hooves, and mends.
pub const TRODDEN_FADES_PER_YEAR: f64 = 4.0;

/// Where a kind sits in [`CARRIED`], if animals carry its seed.
pub fn carried_slot(k: Kind) -> Option<usize> {
    CARRIED.iter().position(|&(c, _)| c == k)
}

/// How much readier an animal is to take fruit than leaves: it picks the fruit out.
const FRUIT_FIRST: f64 = 20.0;
/// Share of the fruit hanging that falls under its plant in a year if nothing eats it.
const FRUIT_FALLS_PER_YEAR: f64 = 2.0;
/// Share of the seed lying in dung that dies or is eaten in a year (rodents, beetles, rot).
const SEED_LOST_PER_YEAR: f64 = 1.0;

/// Share of a plant's wood that falls as it dies back from its tips.
const TWIGS: f64 = 0.2;
/// Dead wood that adds to a fire's fuel as much as it can, kg per m², and how much that is
/// against a full sward: logs burn hot and long but carry a fire front poorly.
const WOOD_FUEL_KG_M2: f64 = 2.0;
const WOOD_FUEL: f64 = 0.15;
/// Water in the root zone (share of what it holds) at which any plant grows at its full pace.
const WATER_FOR_FULL_GROWTH: f64 = 0.4;
/// Grass leaf grown in a year of water all through, as a share of the sward's full standing
/// weight (each ground kind's `kg_m2` over its cover). The sward's tufts and roots live on from
/// year to year; the leaf on them is grown anew each wet season, in proportion to the water it
/// gets, so a dry year stands thin (Le Houérou, Bingham and Skerbek 1988: grass made in a year
/// swings about 1.5 times as much as its rain).
const LEAF_GROWTH: f64 = 8.0;
/// Leaf grown from each mm of water the soil takes in on rain-fed ground, as a share of the
/// sward's full standing weight.
const LEAF_PER_MM: f64 = 0.0035;
/// Water taken in each year that never reaches the grass: what the bare top of the soil
/// gives straight back to the air (rain-use studies find grass growth starting only some way
/// above nought rain; Le Houérou 1984).
const LEAF_MM_LOST: f64 = 160.0;
/// Most leaf a sward carries, as a share of its full weight: a very wet year piles up more than
/// an ordinary one, up to this.
const LEAF_MOST: f64 = 2.0;
/// Share of the standing leaf lost in a year while the grass stands cured: dry leaf breaks,
/// termites take it, it weathers down (Deshmukh 1985: dead standing grass loses most of its
/// weight within a dry season).
const LEAF_LOST_CURED: f64 = 3.0;
/// How well the warmest- or coolest-fitting ground on a land must suit a kind's warmth for the
/// kind to count as growing wild there: at its far fading edge it lives, but too slowly to
/// hold ground against kinds at home.
const WILD_WARM_FIT: f64 = 0.25;
/// Water a succulent's (CAM) green leaf draws against an ordinary leaf's: see
/// [`Kind::draws_water`].
const SUCCULENT_DRAW: f64 = 0.2;
/// ... and while green: old leaf dies back even in the rains.
const LEAF_LOST_GREEN: f64 = 0.3;
/// Share of the bitten-off leaf in reach that grows back in a year of full green leaf: shoots
/// browsed in summer come again in some weeks; twigs eaten in winter stay eaten until spring.
const BROWSE_REGROWS: f64 = 10.0;
/// Share of bush and tree seedlings a full, dry sward keeps from taking.
const GRASS_HOLDS_SEEDLINGS: f64 = 0.9;
/// Plants grow every this many days (the water bucket fills and empties every day).
pub const STEP_DAYS: u32 = 6;
/// Seed falling on every cell from beyond the map, as a share of a fully seeded cell.
const SEED_RAIN: f64 = 0.0005;
/// Cells worked on together, one band per job when the day is shared out over the cores. Fixed,
/// not set by the core count, so every machine cuts the map the same way.
const BAND: usize = 4096;

/// One band of the per-cell fields, borrowed to grow on its own.
struct Band<'a> {
    start: usize,
    water_sum: &'a mut [u32],
    taken_in: &'a mut [u32],
    cover: Vec<&'a mut [u16]>,
    age: Vec<&'a mut [u32]>,
    dry: &'a mut [u8],
    stand: &'a mut [f32],
    leaf: &'a mut [u16],
    wood: &'a mut [f32],
}

impl Band<'_> {
    /// Cover of a whole layer on a cell (it may run past [`FULL`] in the middle of a growth
    /// step).
    fn layer(&self, l: Layer, j: usize) -> u32 {
        l.kinds()
            .iter()
            .map(|&k| self.cover[k as usize][j] as u32)
            .sum()
    }
}

/// The kinds of plant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Grasses and herbs of cooler lands: quick, need light, go gold in a dry summer and green
    /// again with rain, burn readily and come back from the roots.
    Grass,
    /// Common reed (Phragmites), found the world over: only where the ground stays wet, in water
    /// up to a metre; spreads by runners.
    Reed,
    /// Scrub of cooler lands: tough, thrives on thin dry soil, burns hot, resprouts.
    Shrub,
    /// A slow, deep-rooted, drought-hardy tree whose seedlings take shade; thick bark.
    Oak,
    /// A fast, short-lived tree of wet ground; seed carried far on the wind.
    Willow,
    /// The umbrella thorn (Acacia tortilis) of dry tropical grassland: a flat crown on a short
    /// trunk, roots down to deep water, a thin-barked sapling that fire kills and a tree that
    /// lives through it once grown. Leaves and pods are rich, behind hooked thorns.
    Acacia,
    /// The fever tree (Acacia xanthophloea): tall, yellow-barked, only where the water table
    /// is shallow, by lakes, springs and flood flats; it takes some salt.
    FeverTree,
    /// Red oat grass (Themeda triandra), the tussock of East Africa's open grassland: knee high,
    /// red-gold when dry, made by fire (it sprouts back first and sweetest after a burn), and
    /// the best grazing of the dry plains, so heavy grazing thins it out.
    RedOatGrass,
    /// Star grass (Cynodon), the low runner grass of rich, trampled ground: it creeps over
    /// bare earth, keeps its growing points under the bite, and gains wherever grazing holds the
    /// tall grass down.
    StarGrass,
    /// Guinea grass (Megathyrsus maximus): a tall, leafy bunch grass of rich, moist soil that
    /// grows on in the half shade under trees and along watercourses.
    GuineaGrass,
    /// Wire grass (Aristida): a thin, wiry, short-lived grass with long-awned seed that takes over
    /// poor, dry and overgrazed ground; nothing wants to eat it.
    WireGrass,
    /// Salt grass (Sporobolus spicatus): a low, spiky runner grass of salty and soda flats by
    /// the lakes, where hardly anything else can grow.
    SaltGrass,
    /// Lakeshore sedge (Cyperus laevigatus): a short rush of wet, salty and soda shores, in a few
    /// centimetres of water; it stays green when the grass has dried.
    Sedge,
    /// Papyrus (Cyperus papyrus): four-metre stems in standing fresh water up to waist deep and
    /// more; salt kills it. It spreads on its roots into thick swamp.
    Papyrus,
    /// Sodom apple (Solanum incanum): a prickly, poisonous little bush with yellow fruit that
    /// birds spread onto bare, trampled and overgrazed ground; no animal grazes it.
    SodomApple,
    /// Leleshwa (Tarchonanthus camphoratus): a grey, camphor-scented bush of the cooler, higher
    /// rift floor; bitter, so nothing browses it, and it thickens where grazing and fire leave
    /// the grass weak. Its fluffy seed blows far.
    Leleshwa,
    /// Croton bush (Croton dichogamus): an evergreen thicket shrub of thin soil over lava and
    /// rock; its leaves are bitter and few animals touch them.
    Croton,
    /// Toothbrush bush (Salvadora persica): a sprawling, salty-leaved evergreen of hot alluvial
    /// and saline flats, roots down to groundwater; goats and camels browse it, birds eat its
    /// berries and carry the seed.
    ToothbrushBush,
    /// Raisin bush (Grewia bicolor): a dry-country shrub whose small sweet berries feed birds,
    /// monkeys and people, and whose leaves are good browse; it drops them in a long drought.
    RaisinBush,
    /// Aloe (Aloe secundiflora): a rosette of thick, toothed, water-storing leaves on rocky and
    /// thin ground; it rides out droughts no grass can, and is bitter to every grazer.
    Aloe,
    /// Bowstring hemp (Sansevieria robusta): stiff, sword-like succulent leaves in clumps under
    /// bushes and trees on dry ground, spreading by roots; its fibre was the old string and
    /// rope.
    Sansevieria,
    /// Whistling thorn (Acacia drepanolobium): a low thorn tree of black cracking clay and almost
    /// nowhere else. Ants live in its swollen thorns and swarm what browses it; the wind whistles
    /// through their holes.
    WhistlingThorn,
    /// Myrrh tree (Commiphora africana): a squat, spiny, peeling-barked tree of dry rocky ground,
    /// leafless through the dry season; it bleeds scented resin.
    Commiphora,
    /// Candelabra tree (Euphorbia candelabrum): a great succulent of the rift's lava and rocky
    /// slopes, arms raised like a candlestick; its white latex burns the skin, so nothing eats
    /// it, but fire does, so it keeps to stony ground where grass fires can't reach. A plant of
    /// the rift's middle heights, not its hot floor.
    Candelabra,
    /// Doum palm (Hyphaene compressa): a forked fan palm of hot, dry lowlands (below about
    /// 1,000 m) that needs a high water table, along rivers and lakes; elephants and baboons
    /// eat its hard fruit and carry the seed.
    DoumPalm,
    /// Sycamore fig (Ficus sycomorus): a huge, spreading tree of riverbanks and springs, roots
    /// to groundwater; it fruits all year, feeding birds, bats, monkeys and browsers, which
    /// carry its seed far.
    SycamoreFig,
    /// Desert date (Balanites aegyptiaca): a hardy, green-thorned tree of dry plains and flood
    /// flats that takes salt and clay; goats and elephants eat its leaves and dates and spread
    /// the stones.
    DesertDate,
    /// Scots pine (Pinus sylvestris): the pine of the north, on thin, poor, dry ground and bare
    /// rock knolls where little else holds on; needs light, roots deep, and its thick lower
    /// bark lets old trees live through ground fires.
    ScotsPine,
    /// Norway spruce (Picea abies): the dark wood of moist, richer ground; grows up in the
    /// shade of other trees, roots shallow, and burns as a whole tree when fire reaches it.
    NorwaySpruce,
    /// Birch (Betula pubescens and pendula): the first tree back after fire or felling; light
    /// seed blows far, grows fast, drops its leaves in autumn, lives about a century.
    Birch,
    /// Heather (Calluna vulgaris): a low evergreen dwarf shrub of open, acid, poor ground; burns
    /// readily and comes back from seed.
    Heather,
    /// Bilberry (Vaccinium myrtillus): a knee-high dwarf shrub of the forest floor under pine
    /// and spruce; drops its leaves in winter, spreads by runners, berries in late summer.
    Bilberry,
    /// Feather mosses (Hylocomium, Pleurozium): a carpet on the floor of northern woods and over
    /// thin soil, growing whenever it is wet and cool, drying out and waiting when it is not.
    Moss,
    /// Bog sedges and cotton grass (Carex, Eriophorum): knee-high tufts on cold, waterlogged
    /// ground, green in summer and tawny after the first frost, cotton grass white with seed
    /// heads in early summer. The grass of fens and wet meadows in the north.
    BogSedge,
    /// Peat moss (Sphagnum): a spongy, rust-red and ochre carpet that holds many times its
    /// weight in water, keeps the ground sour and cold, and so builds the bog it lives on.
    PeatMoss,
}

pub const KINDS: usize = 35;
pub const ALL: [Kind; KINDS] = [
    Kind::Grass,
    Kind::Reed,
    Kind::Shrub,
    Kind::Oak,
    Kind::Willow,
    Kind::Acacia,
    Kind::FeverTree,
    Kind::RedOatGrass,
    Kind::StarGrass,
    Kind::GuineaGrass,
    Kind::WireGrass,
    Kind::SaltGrass,
    Kind::Sedge,
    Kind::Papyrus,
    Kind::SodomApple,
    Kind::Leleshwa,
    Kind::Croton,
    Kind::ToothbrushBush,
    Kind::RaisinBush,
    Kind::Aloe,
    Kind::Sansevieria,
    Kind::WhistlingThorn,
    Kind::Commiphora,
    Kind::Candelabra,
    Kind::DoumPalm,
    Kind::SycamoreFig,
    Kind::DesertDate,
    Kind::ScotsPine,
    Kind::NorwaySpruce,
    Kind::Birch,
    Kind::Heather,
    Kind::Bilberry,
    Kind::Moss,
    Kind::BogSedge,
    Kind::PeatMoss,
];
/// Where on Earth a kind lives wild, by latitude. Seed from beyond the map only brings the
/// kinds of the belt the land lies in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belt {
    /// Everywhere warm enough for it.
    Any,
    /// Between the tropics (within 23.5° of the equator).
    Tropics,
    /// Outside them.
    Temperate,
}

impl Belt {
    /// Whether a kind of this belt grows wild at a latitude, degrees.
    pub fn holds(self, latitude: i32) -> bool {
        let tropical = latitude.unsigned_abs() as f64 <= 23.5;
        match self {
            Belt::Any => true,
            Belt::Tropics => tropical,
            Belt::Temperate => !tropical,
        }
    }
}

/// Which storey a kind fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Ground,
    Shrub,
    Canopy,
}

impl Layer {
    /// The kinds in this layer, tallest first (kind order among equals).
    pub fn kinds(self) -> &'static [Kind] {
        static BY_LAYER: std::sync::OnceLock<[Vec<Kind>; 3]> = std::sync::OnceLock::new();
        let all = BY_LAYER.get_or_init(|| {
            [Layer::Ground, Layer::Shrub, Layer::Canopy].map(|l| {
                let mut v: Vec<Kind> = ALL
                    .iter()
                    .copied()
                    .filter(|k| k.traits().layer == l)
                    .collect();
                v.sort_by(|a, b| b.traits().tall_m.total_cmp(&a.traits().tall_m));
                v
            })
        });
        &all[self as usize]
    }

    /// Ash this deep buries the layer outright, mm: grass and reeds under a few centimetres,
    /// scrub under tens; trees stand above any fall.
    pub fn buried_by_mm(self) -> f64 {
        match self {
            Layer::Ground => 50.0,
            Layer::Shrub => 400.0,
            Layer::Canopy => f64::INFINITY,
        }
    }

    /// Wood a full cover of the layer stands in its stems and branches, kg of dry matter per m²
    /// of ground: dry savanna woodland holds some 20-80 t/ha under a closed crown, a thicket of
    /// bushes a fraction of that; grasses and herbs none.
    pub fn wood_kg_m2(self) -> f64 {
        match self {
            Layer::Ground => 0.0,
            Layer::Shrub => 2.0,
            Layer::Canopy => 8.0,
        }
    }
}

/// What a kind needs and how it lives.
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    pub name: &'static str,
    pub layer: Layer,
    /// How fast it fills free room in a year when nothing holds it back (relative growth).
    pub growth: f64,
    /// How far its seed or runners reach, cells.
    pub reach: usize,
    /// New cover a year from full seed on open, ideal ground, as a share of the cell.
    pub sprout: f64,
    /// How deep its roots go, cm: below the water table they drink as they please.
    pub roots_cm: f64,
    /// Water (0..1 of the root zone's capacity) at which it stops growing...
    pub wilts_at: f64,
    /// ...and at which it grows at full speed.
    pub thrives_at: f64,
    /// Lives on waterlogged ground.
    pub wet_feet: bool,
    /// Only grows where the water table is within this many cm (0: no need).
    pub needs_table_cm: u16,
    /// Light (0..1) it needs to grow at full speed and for its seedlings to take.
    pub light: f64,
    /// Soil (cm) it needs to grow at full speed.
    pub soil_cm: f64,
    /// How long one plant lives, years.
    pub lifespan: f64,
    /// How fast it dies when it cannot live where it is, per year at worst.
    pub die_back: f64,
    /// Share of its cover that survives a fire (bark, roots, runners).
    pub survives_fire: f64,
    /// How well it burns, 0..1, when dry.
    pub burns: f64,
    /// When it drops its leaves, if ever.
    pub leaves: Leaves,
    /// How tall a full-grown plant stands, metres (for grass and reeds: one season's shoots).
    pub tall_m: f64,
    /// How wide a full-grown plant's crown spreads, metres.
    pub wide_m: f64,
    /// Years a plant takes to reach half its full size.
    pub half_grown_years: f64,
    /// Where it lives wild.
    pub belt: Belt,
    /// Share of the harm salt does to others that it shrugs off, 0..1.
    pub salt_ok: f64,
    /// How much it needs a rich soil, 0..1: on the poorest soil it grows at `1 - hungry` of
    /// its pace on the richest. Wire grass, aloes and the thorn trees that feed their own roots
    /// get by on poor ground; star grass and figs do not.
    pub hungry: f64,
    /// Years a tree takes to grow out of a grass fire's reach: younger, fire kills it back
    /// (0: its age makes no difference).
    pub fire_escape_years: f64,
    /// Mean yearly air temperature it does best in, °C, low and high; it fades out over 4 °C
    /// beyond either end. This is what keeps lowland palms off cool ground and highland bushes
    /// off hot.
    pub warm_c: (f64, f64),
    /// How well it lives on black cracking clay, and on any other soil, 0..1. The clay swells
    /// shut in the rains and splits open in the dry, tearing most tree roots.
    pub clay_fit: (f64, f64),
    /// Deepest standing water it lives in, cm (0: no more than a puddle).
    pub stands_in_cm: u16,
    /// Cures gold in a drought (a grass): it waits out a dry spell as roots and seed instead of
    /// dying back, and its dry stems are the fire's fuel.
    pub cures: bool,
    /// Dry matter a full cover of it stands, kg per m² (for a tree, the leaves and shoots a
    /// browser could reach if the crowns were all low).
    pub kg_m2: f64,
    /// What it is to an animal that eats it.
    pub forage: Forage,
}

/// When a kind drops its leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    /// Never all at once.
    Evergreen,
    /// In the cold, leafing out again in the warmth.
    Cold,
    /// In a long dry season, leafing out again with the rains.
    Drought,
}

/// A kind as food.
#[derive(Clone, Copy, Debug)]
pub struct Forage {
    /// How readily animals eat it, 0..1: thorns, ants, bitter or poisonous sap and hard,
    /// wiry stems hold them off. Animals take each kind in proportion to this.
    pub taste: f64,
    /// Crude protein, % of dry matter, green and dry (grass gone gold, or a tree in its dry
    /// season).
    pub protein: (f64, f64),
    /// Share of it an animal can digest, %, green and dry.
    pub digest: (f64, f64),
    /// Share of what is bitten off that it keeps, 0..1: runner grasses keep their growing
    /// points under the bite, tall tussocks and shoots lose theirs.
    pub bite_ok: f64,
}

/// The kinds, in [`Kind`] order.
pub const TRAITS: [Traits; KINDS] = [
    Traits {
        name: "grass",
        layer: Layer::Ground,
        growth: 3.0,
        reach: 3,
        sprout: 2.0,
        roots_cm: 40.0,
        wilts_at: 0.12,
        thrives_at: 0.45,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.55,
        soil_cm: 4.0,
        lifespan: 8.0,
        die_back: 0.6,
        survives_fire: 0.6,
        burns: 1.0,
        leaves: Leaves::Evergreen,
        tall_m: 0.6,
        wide_m: 0.3,
        half_grown_years: 0.5,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.7,
        fire_escape_years: 0.0,
        warm_c: (4.0, 22.0),
        clay_fit: (1.0, 1.0),
        stands_in_cm: 0,
        cures: true,
        kg_m2: 0.3,
        forage: Forage {
            taste: 0.8,
            protein: (14.0, 5.0),
            digest: (65.0, 45.0),
            bite_ok: 0.4,
        },
    },
    Traits {
        name: "reed",
        layer: Layer::Ground,
        growth: 2.5,
        reach: 2,
        sprout: 1.0,
        roots_cm: 60.0,
        wilts_at: 0.55,
        thrives_at: 0.9,
        wet_feet: true,
        needs_table_cm: 40,
        light: 0.6,
        soil_cm: 5.0,
        lifespan: 10.0,
        die_back: 2.0,
        survives_fire: 0.5,
        burns: 0.6,
        leaves: Leaves::Evergreen,
        tall_m: 1.8,
        wide_m: 0.6,
        half_grown_years: 1.0,
        belt: Belt::Any,
        salt_ok: 0.3,
        hungry: 0.6,
        fire_escape_years: 0.0,
        warm_c: (5.0, 32.0),
        clay_fit: (1.0, 1.0),
        stands_in_cm: 100,
        cures: false,
        kg_m2: 2.0,
        forage: Forage {
            taste: 0.3,
            protein: (10.0, 6.0),
            digest: (50.0, 40.0),
            bite_ok: 0.6,
        },
    },
    Traits {
        name: "shrub",
        layer: Layer::Shrub,
        growth: 1.0,
        reach: 2,
        sprout: 1.0,
        roots_cm: 120.0,
        wilts_at: 0.06,
        thrives_at: 0.32,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.4,
        soil_cm: 10.0,
        lifespan: 30.0,
        die_back: 0.8,
        survives_fire: 0.35,
        burns: 1.0,
        leaves: Leaves::Evergreen,
        tall_m: 2.0,
        wide_m: 3.0,
        half_grown_years: 5.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.7,
        fire_escape_years: 0.0,
        warm_c: (4.0, 24.0),
        clay_fit: (0.6, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.1,
        forage: Forage {
            taste: 0.5,
            protein: (12.0, 9.0),
            digest: (55.0, 45.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "oak",
        layer: Layer::Canopy,
        growth: 0.25,
        reach: 4,
        sprout: 1.0,
        roots_cm: 300.0,
        wilts_at: 0.06,
        thrives_at: 0.3,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.15,
        soil_cm: 30.0,
        lifespan: 200.0,
        die_back: 0.5,
        survives_fire: 0.6,
        burns: 0.35,
        leaves: Leaves::Cold,
        tall_m: 18.0,
        wide_m: 16.0,
        half_grown_years: 30.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.7,
        fire_escape_years: 0.0,
        warm_c: (4.0, 20.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.1,
        forage: Forage {
            taste: 0.4,
            protein: (12.0, 9.0),
            digest: (50.0, 40.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "willow",
        layer: Layer::Canopy,
        growth: 0.5,
        reach: 8,
        sprout: 0.6,
        roots_cm: 250.0,
        wilts_at: 0.5,
        thrives_at: 0.8,
        wet_feet: true,
        needs_table_cm: 100,
        light: 0.6,
        soil_cm: 15.0,
        lifespan: 60.0,
        die_back: 2.0,
        survives_fire: 0.15,
        burns: 0.3,
        leaves: Leaves::Cold,
        tall_m: 12.0,
        wide_m: 9.0,
        half_grown_years: 8.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.7,
        fire_escape_years: 0.0,
        warm_c: (4.0, 22.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.7,
            protein: (16.0, 12.0),
            digest: (60.0, 50.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "acacia",
        layer: Layer::Canopy,
        growth: 0.35,
        reach: 5,
        sprout: 1.0,
        roots_cm: 600.0,
        wilts_at: 0.03,
        thrives_at: 0.22,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.5,
        soil_cm: 20.0,
        lifespan: 150.0,
        die_back: 0.4,
        survives_fire: 0.8,
        burns: 0.25,
        leaves: Leaves::Evergreen,
        tall_m: 8.0,
        wide_m: 10.0,
        half_grown_years: 15.0,
        belt: Belt::Tropics,
        salt_ok: 0.4,
        hungry: 0.3,
        fire_escape_years: 8.0,
        warm_c: (18.0, 32.0),
        clay_fit: (0.4, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.6,
            protein: (18.0, 15.0),
            digest: (60.0, 52.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "fever_tree",
        layer: Layer::Canopy,
        growth: 0.6,
        reach: 4,
        sprout: 0.8,
        roots_cm: 400.0,
        wilts_at: 0.3,
        thrives_at: 0.65,
        wet_feet: true,
        needs_table_cm: 250,
        light: 0.55,
        soil_cm: 30.0,
        lifespan: 80.0,
        die_back: 1.0,
        survives_fire: 0.5,
        burns: 0.25,
        leaves: Leaves::Evergreen,
        tall_m: 18.0,
        wide_m: 10.0,
        half_grown_years: 10.0,
        belt: Belt::Tropics,
        salt_ok: 0.5,
        hungry: 0.4,
        fire_escape_years: 4.0,
        warm_c: (14.0, 30.0),
        clay_fit: (0.6, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.45,
            protein: (15.0, 13.0),
            digest: (58.0, 50.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "red_oat_grass",
        layer: Layer::Ground,
        growth: 2.6,
        reach: 2,
        sprout: 1.2,
        roots_cm: 100.0,
        wilts_at: 0.12,
        thrives_at: 0.45,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.6,
        soil_cm: 15.0,
        lifespan: 15.0,
        die_back: 0.6,
        survives_fire: 0.85,
        burns: 1.0,
        leaves: Leaves::Evergreen,
        tall_m: 0.9,
        wide_m: 0.3,
        half_grown_years: 0.15,
        belt: Belt::Tropics,
        salt_ok: 0.0,
        hungry: 0.6,
        fire_escape_years: 0.0,
        warm_c: (13.0, 30.0),
        clay_fit: (1.0, 1.0),
        stands_in_cm: 0,
        cures: true,
        kg_m2: 0.4,
        forage: Forage {
            taste: 0.8,
            protein: (9.0, 3.0),
            digest: (60.0, 42.0),
            bite_ok: 0.3,
        },
    },
    Traits {
        name: "star_grass",
        layer: Layer::Ground,
        growth: 3.5,
        reach: 2,
        sprout: 1.5,
        roots_cm: 60.0,
        wilts_at: 0.1,
        thrives_at: 0.4,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.7,
        soil_cm: 5.0,
        lifespan: 10.0,
        die_back: 0.6,
        survives_fire: 0.75,
        burns: 0.7,
        leaves: Leaves::Evergreen,
        tall_m: 0.35,
        wide_m: 0.3,
        half_grown_years: 0.1,
        belt: Belt::Tropics,
        salt_ok: 0.3,
        hungry: 0.9,
        fire_escape_years: 0.0,
        warm_c: (15.0, 32.0),
        clay_fit: (0.9, 1.0),
        stands_in_cm: 0,
        cures: true,
        kg_m2: 0.25,
        forage: Forage {
            taste: 0.85,
            protein: (12.0, 5.0),
            digest: (62.0, 45.0),
            bite_ok: 0.85,
        },
    },
    Traits {
        name: "guinea_grass",
        layer: Layer::Ground,
        growth: 3.0,
        reach: 3,
        sprout: 1.0,
        roots_cm: 80.0,
        wilts_at: 0.1,
        thrives_at: 0.45,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.3,
        soil_cm: 30.0,
        lifespan: 10.0,
        die_back: 0.8,
        survives_fire: 0.7,
        burns: 0.9,
        leaves: Leaves::Evergreen,
        tall_m: 1.5,
        wide_m: 0.5,
        half_grown_years: 0.2,
        belt: Belt::Tropics,
        salt_ok: 0.0,
        hungry: 0.7,
        fire_escape_years: 0.0,
        warm_c: (18.0, 33.0),
        clay_fit: (0.7, 1.0),
        stands_in_cm: 0,
        cures: true,
        kg_m2: 0.8,
        forage: Forage {
            taste: 0.75,
            protein: (10.0, 4.0),
            digest: (60.0, 45.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "wire_grass",
        layer: Layer::Ground,
        growth: 2.2,
        reach: 4,
        sprout: 3.0,
        roots_cm: 40.0,
        wilts_at: 0.05,
        thrives_at: 0.22,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.7,
        soil_cm: 2.0,
        lifespan: 4.0,
        die_back: 0.6,
        survives_fire: 0.4,
        burns: 0.9,
        leaves: Leaves::Evergreen,
        tall_m: 0.4,
        wide_m: 0.2,
        half_grown_years: 0.1,
        belt: Belt::Tropics,
        salt_ok: 0.1,
        hungry: 0.1,
        fire_escape_years: 0.0,
        warm_c: (17.0, 35.0),
        clay_fit: (0.7, 1.0),
        stands_in_cm: 0,
        cures: true,
        kg_m2: 0.15,
        forage: Forage {
            taste: 0.15,
            protein: (6.0, 2.5),
            digest: (45.0, 35.0),
            bite_ok: 0.9,
        },
    },
    Traits {
        name: "salt_grass",
        layer: Layer::Ground,
        growth: 2.0,
        reach: 2,
        sprout: 1.0,
        roots_cm: 60.0,
        wilts_at: 0.1,
        thrives_at: 0.4,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.7,
        soil_cm: 10.0,
        lifespan: 10.0,
        die_back: 0.6,
        survives_fire: 0.7,
        burns: 0.5,
        leaves: Leaves::Evergreen,
        tall_m: 0.3,
        wide_m: 0.3,
        half_grown_years: 0.15,
        belt: Belt::Tropics,
        salt_ok: 0.95,
        hungry: 0.2,
        fire_escape_years: 0.0,
        warm_c: (15.0, 34.0),
        clay_fit: (0.8, 1.0),
        stands_in_cm: 0,
        cures: true,
        kg_m2: 0.2,
        forage: Forage {
            taste: 0.4,
            protein: (7.0, 4.0),
            digest: (50.0, 40.0),
            bite_ok: 0.8,
        },
    },
    Traits {
        name: "sedge",
        layer: Layer::Ground,
        growth: 2.5,
        reach: 2,
        sprout: 0.8,
        roots_cm: 50.0,
        wilts_at: 0.5,
        thrives_at: 0.85,
        wet_feet: true,
        needs_table_cm: 60,
        light: 0.6,
        soil_cm: 3.0,
        lifespan: 10.0,
        die_back: 2.0,
        survives_fire: 0.6,
        burns: 0.3,
        leaves: Leaves::Evergreen,
        tall_m: 0.4,
        wide_m: 0.2,
        half_grown_years: 0.5,
        belt: Belt::Tropics,
        salt_ok: 0.85,
        hungry: 0.4,
        fire_escape_years: 0.0,
        warm_c: (15.0, 33.0),
        clay_fit: (1.0, 1.0),
        stands_in_cm: 20,
        cures: false,
        kg_m2: 0.4,
        forage: Forage {
            taste: 0.5,
            protein: (9.0, 7.0),
            digest: (52.0, 45.0),
            bite_ok: 0.7,
        },
    },
    Traits {
        name: "papyrus",
        layer: Layer::Ground,
        growth: 2.0,
        reach: 2,
        sprout: 0.5,
        roots_cm: 100.0,
        wilts_at: 0.85,
        thrives_at: 0.98,
        wet_feet: true,
        needs_table_cm: 10,
        light: 0.5,
        soil_cm: 5.0,
        lifespan: 20.0,
        die_back: 2.0,
        survives_fire: 0.7,
        burns: 0.5,
        leaves: Leaves::Evergreen,
        tall_m: 4.0,
        wide_m: 1.0,
        half_grown_years: 1.0,
        belt: Belt::Tropics,
        salt_ok: 0.0,
        hungry: 0.6,
        fire_escape_years: 0.0,
        warm_c: (15.0, 30.0),
        clay_fit: (1.0, 1.0),
        stands_in_cm: 250,
        cures: false,
        kg_m2: 3.0,
        forage: Forage {
            taste: 0.2,
            protein: (6.0, 5.0),
            digest: (40.0, 38.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "sodom_apple",
        layer: Layer::Ground,
        growth: 1.8,
        reach: 5,
        sprout: 2.0,
        roots_cm: 80.0,
        wilts_at: 0.08,
        thrives_at: 0.35,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.6,
        soil_cm: 5.0,
        lifespan: 5.0,
        die_back: 0.3,
        survives_fire: 0.4,
        burns: 0.5,
        leaves: Leaves::Evergreen,
        tall_m: 1.0,
        wide_m: 1.0,
        half_grown_years: 1.0,
        belt: Belt::Tropics,
        salt_ok: 0.2,
        hungry: 0.5,
        fire_escape_years: 0.0,
        warm_c: (15.0, 32.0),
        clay_fit: (0.6, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.1,
        forage: Forage {
            taste: 0.0,
            protein: (0.0, 0.0),
            digest: (0.0, 0.0),
            bite_ok: 1.0,
        },
    },
    Traits {
        name: "leleshwa",
        layer: Layer::Shrub,
        growth: 0.8,
        reach: 4,
        sprout: 1.0,
        roots_cm: 300.0,
        wilts_at: 0.05,
        thrives_at: 0.3,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.45,
        soil_cm: 8.0,
        lifespan: 60.0,
        die_back: 0.6,
        survives_fire: 0.6,
        burns: 0.8,
        leaves: Leaves::Evergreen,
        tall_m: 3.5,
        wide_m: 3.0,
        half_grown_years: 6.0,
        belt: Belt::Tropics,
        salt_ok: 0.2,
        hungry: 0.3,
        fire_escape_years: 0.0,
        warm_c: (12.0, 23.0),
        clay_fit: (0.4, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.1,
            protein: (12.0, 11.0),
            digest: (40.0, 38.0),
            bite_ok: 0.9,
        },
    },
    Traits {
        name: "croton",
        layer: Layer::Shrub,
        growth: 0.9,
        reach: 3,
        sprout: 1.0,
        roots_cm: 200.0,
        wilts_at: 0.05,
        thrives_at: 0.28,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.4,
        soil_cm: 5.0,
        lifespan: 50.0,
        die_back: 0.6,
        survives_fire: 0.5,
        burns: 0.7,
        leaves: Leaves::Evergreen,
        tall_m: 3.0,
        wide_m: 3.0,
        half_grown_years: 5.0,
        belt: Belt::Tropics,
        salt_ok: 0.1,
        hungry: 0.3,
        fire_escape_years: 0.0,
        warm_c: (15.0, 29.0),
        clay_fit: (0.3, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.1,
            protein: (14.0, 12.0),
            digest: (45.0, 42.0),
            bite_ok: 0.9,
        },
    },
    Traits {
        name: "toothbrush_bush",
        layer: Layer::Shrub,
        growth: 0.6,
        reach: 6,
        sprout: 0.8,
        roots_cm: 500.0,
        wilts_at: 0.04,
        thrives_at: 0.25,
        wet_feet: false,
        needs_table_cm: 600,
        light: 0.6,
        soil_cm: 20.0,
        lifespan: 80.0,
        die_back: 0.4,
        survives_fire: 0.5,
        burns: 0.4,
        leaves: Leaves::Evergreen,
        tall_m: 4.0,
        wide_m: 5.0,
        half_grown_years: 6.0,
        belt: Belt::Tropics,
        salt_ok: 0.9,
        hungry: 0.5,
        fire_escape_years: 0.0,
        warm_c: (19.0, 35.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.15,
        forage: Forage {
            taste: 0.6,
            protein: (16.0, 14.0),
            digest: (60.0, 55.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "raisin_bush",
        layer: Layer::Shrub,
        growth: 1.0,
        reach: 6,
        sprout: 1.0,
        roots_cm: 250.0,
        wilts_at: 0.05,
        thrives_at: 0.3,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.45,
        soil_cm: 10.0,
        lifespan: 50.0,
        die_back: 0.55,
        survives_fire: 0.55,
        burns: 0.8,
        leaves: Leaves::Drought,
        tall_m: 3.0,
        wide_m: 3.0,
        half_grown_years: 5.0,
        belt: Belt::Tropics,
        salt_ok: 0.2,
        hungry: 0.4,
        fire_escape_years: 0.0,
        warm_c: (16.0, 32.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.75,
            protein: (15.0, 11.0),
            digest: (55.0, 45.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "aloe",
        layer: Layer::Ground,
        growth: 0.5,
        reach: 2,
        sprout: 0.6,
        roots_cm: 30.0,
        wilts_at: 0.01,
        thrives_at: 0.12,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.6,
        soil_cm: 2.0,
        lifespan: 30.0,
        die_back: 0.05,
        survives_fire: 0.3,
        burns: 0.05,
        leaves: Leaves::Evergreen,
        tall_m: 0.6,
        wide_m: 0.7,
        half_grown_years: 3.0,
        belt: Belt::Tropics,
        salt_ok: 0.3,
        hungry: 0.1,
        fire_escape_years: 0.0,
        warm_c: (15.0, 33.0),
        clay_fit: (0.3, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.2,
        forage: Forage {
            taste: 0.05,
            protein: (4.0, 4.0),
            digest: (50.0, 50.0),
            bite_ok: 1.0,
        },
    },
    Traits {
        name: "sansevieria",
        layer: Layer::Ground,
        growth: 0.4,
        reach: 1,
        sprout: 0.3,
        roots_cm: 30.0,
        wilts_at: 0.01,
        thrives_at: 0.1,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.25,
        soil_cm: 3.0,
        lifespan: 40.0,
        die_back: 0.1,
        survives_fire: 0.6,
        burns: 0.05,
        leaves: Leaves::Evergreen,
        tall_m: 1.0,
        wide_m: 0.6,
        half_grown_years: 3.0,
        belt: Belt::Tropics,
        salt_ok: 0.2,
        hungry: 0.2,
        fire_escape_years: 0.0,
        warm_c: (17.0, 35.0),
        clay_fit: (0.3, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.3,
        forage: Forage {
            taste: 0.1,
            protein: (5.0, 5.0),
            digest: (45.0, 45.0),
            bite_ok: 0.9,
        },
    },
    Traits {
        name: "whistling_thorn",
        layer: Layer::Canopy,
        growth: 0.5,
        reach: 3,
        sprout: 1.2,
        roots_cm: 300.0,
        wilts_at: 0.1,
        thrives_at: 0.4,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.6,
        soil_cm: 40.0,
        lifespan: 80.0,
        die_back: 0.6,
        survives_fire: 0.75,
        burns: 0.3,
        leaves: Leaves::Evergreen,
        tall_m: 5.0,
        wide_m: 3.0,
        half_grown_years: 8.0,
        belt: Belt::Tropics,
        salt_ok: 0.4,
        hungry: 0.3,
        fire_escape_years: 4.0,
        warm_c: (14.0, 30.0),
        clay_fit: (1.0, 0.08),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.35,
            protein: (18.0, 15.0),
            digest: (60.0, 55.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "commiphora",
        layer: Layer::Canopy,
        growth: 0.4,
        reach: 5,
        sprout: 1.0,
        roots_cm: 200.0,
        wilts_at: 0.03,
        thrives_at: 0.18,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.55,
        soil_cm: 5.0,
        lifespan: 80.0,
        die_back: 0.3,
        survives_fire: 0.55,
        burns: 0.2,
        leaves: Leaves::Drought,
        tall_m: 5.0,
        wide_m: 4.0,
        half_grown_years: 10.0,
        belt: Belt::Tropics,
        salt_ok: 0.3,
        hungry: 0.2,
        fire_escape_years: 6.0,
        warm_c: (19.0, 34.0),
        clay_fit: (0.4, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.1,
        forage: Forage {
            taste: 0.5,
            protein: (14.0, 10.0),
            digest: (55.0, 45.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "candelabra",
        layer: Layer::Canopy,
        growth: 0.3,
        reach: 6,
        sprout: 1.2,
        roots_cm: 150.0,
        wilts_at: 0.02,
        thrives_at: 0.12,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.6,
        soil_cm: 3.0,
        lifespan: 200.0,
        die_back: 0.2,
        survives_fire: 0.25,
        burns: 0.1,
        leaves: Leaves::Evergreen,
        tall_m: 12.0,
        wide_m: 6.0,
        half_grown_years: 25.0,
        belt: Belt::Tropics,
        salt_ok: 0.2,
        hungry: 0.1,
        fire_escape_years: 15.0,
        // Kenya: 1,100 to 2,200 m (World Agroforestry, Useful Trees of Kenya), so years of 12
        // to about 25 °C; the hot rift floor below is past its warm end.
        warm_c: (12.0, 25.0),
        clay_fit: (0.2, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.1,
        forage: Forage {
            taste: 0.0,
            protein: (0.0, 0.0),
            digest: (0.0, 0.0),
            bite_ok: 1.0,
        },
    },
    Traits {
        name: "doum_palm",
        layer: Layer::Canopy,
        growth: 0.35,
        reach: 8,
        sprout: 0.6,
        roots_cm: 800.0,
        wilts_at: 0.15,
        thrives_at: 0.5,
        wet_feet: false,
        needs_table_cm: 500,
        light: 0.6,
        soil_cm: 30.0,
        lifespan: 150.0,
        die_back: 0.4,
        survives_fire: 0.75,
        burns: 0.4,
        leaves: Leaves::Evergreen,
        tall_m: 15.0,
        wide_m: 6.0,
        half_grown_years: 20.0,
        belt: Belt::Tropics,
        salt_ok: 0.7,
        hungry: 0.5,
        fire_escape_years: 6.0,
        warm_c: (24.0, 35.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.1,
        forage: Forage {
            taste: 0.2,
            protein: (5.0, 5.0),
            digest: (35.0, 35.0),
            bite_ok: 0.6,
        },
    },
    Traits {
        name: "sycamore_fig",
        layer: Layer::Canopy,
        growth: 0.5,
        reach: 12,
        sprout: 1.2,
        roots_cm: 800.0,
        wilts_at: 0.2,
        thrives_at: 0.6,
        wet_feet: false,
        needs_table_cm: 400,
        light: 0.4,
        soil_cm: 40.0,
        lifespan: 250.0,
        die_back: 0.6,
        survives_fire: 0.5,
        burns: 0.2,
        leaves: Leaves::Evergreen,
        tall_m: 20.0,
        wide_m: 20.0,
        half_grown_years: 25.0,
        belt: Belt::Tropics,
        salt_ok: 0.1,
        hungry: 0.8,
        fire_escape_years: 8.0,
        warm_c: (17.0, 32.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.15,
        forage: Forage {
            taste: 0.5,
            protein: (13.0, 12.0),
            digest: (60.0, 58.0),
            bite_ok: 0.5,
        },
    },
    Traits {
        name: "desert_date",
        layer: Layer::Canopy,
        growth: 0.3,
        reach: 8,
        sprout: 0.8,
        roots_cm: 700.0,
        wilts_at: 0.03,
        thrives_at: 0.2,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.55,
        soil_cm: 25.0,
        lifespan: 150.0,
        die_back: 0.3,
        survives_fire: 0.7,
        burns: 0.25,
        leaves: Leaves::Evergreen,
        tall_m: 8.0,
        wide_m: 6.0,
        half_grown_years: 15.0,
        belt: Belt::Tropics,
        salt_ok: 0.6,
        hungry: 0.4,
        fire_escape_years: 7.0,
        warm_c: (19.0, 35.0),
        clay_fit: (0.8, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.55,
            protein: (15.0, 13.0),
            digest: (60.0, 55.0),
            bite_ok: 0.5,
        },
    },
    // Scots pine: 15-25 m in Norway, lives 300-700 years, taproot to 3 m and more, the most
    // light-hungry of the northern trees, content on poor sand and rock (Mátyás et al. 2004,
    // EUFORGEN technical guidelines; Houston Durrant et al. 2016, European Atlas of Forest
    // Tree Species). Thick bark: old pines outlive the ground fires that kill spruce.
    // Its roots find their way into cracks in bare rock, so it holds the knolls.
    Traits {
        name: "scots_pine",
        layer: Layer::Canopy,
        growth: 0.4,
        reach: 10,
        sprout: 1.0,
        roots_cm: 300.0,
        wilts_at: 0.04,
        thrives_at: 0.25,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.5,
        soil_cm: 2.0,
        lifespan: 400.0,
        die_back: 0.3,
        survives_fire: 0.6,
        burns: 0.6,
        leaves: Leaves::Evergreen,
        tall_m: 20.0,
        wide_m: 7.0,
        half_grown_years: 35.0,
        belt: Belt::Temperate,
        salt_ok: 0.1,
        hungry: 0.2,
        fire_escape_years: 15.0,
        warm_c: (-4.0, 14.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.15,
        forage: Forage {
            taste: 0.2,
            protein: (8.0, 6.0),
            digest: (40.0, 35.0),
            bite_ok: 0.3,
        },
    },
    // Norway spruce: 20-35 m, shade tolerant, a shallow plate of roots (most within 50-100
    // cm), wants moist ground and fairly deep soil, but grows on the poor, acid soils of the
    // north better than the broadleaves do; thin bark: fire kills it outright (Caudullo et
    // al. 2016, European Atlas of Forest Tree Species; Skrøppa 2003, EUFORGEN).
    Traits {
        name: "norway_spruce",
        layer: Layer::Canopy,
        growth: 0.3,
        reach: 8,
        sprout: 1.2,
        roots_cm: 100.0,
        wilts_at: 0.1,
        thrives_at: 0.38,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.1,
        soil_cm: 25.0,
        lifespan: 250.0,
        die_back: 0.6,
        survives_fire: 0.05,
        burns: 0.7,
        leaves: Leaves::Evergreen,
        tall_m: 25.0,
        wide_m: 6.0,
        half_grown_years: 40.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.35,
        fire_escape_years: 0.0,
        warm_c: (-4.0, 11.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.15,
        forage: Forage {
            taste: 0.1,
            protein: (7.0, 6.0),
            digest: (35.0, 30.0),
            bite_ok: 0.3,
        },
    },
    // Birch: 15-20 m, a pioneer whose tiny winged seed travels hundreds of metres, grows fast
    // in full light, lives 80-100 years; downy birch sprouts again from the stump after fire
    // (Beck et al. 2016, European Atlas of Forest Tree Species). Moose and deer browse it.
    // It wants fresh, fairly deep soil; on thin dry ground it gives way to pine.
    Traits {
        name: "birch",
        layer: Layer::Canopy,
        growth: 0.8,
        reach: 20,
        sprout: 2.0,
        roots_cm: 150.0,
        wilts_at: 0.08,
        thrives_at: 0.4,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.6,
        soil_cm: 18.0,
        lifespan: 70.0,
        die_back: 0.6,
        survives_fire: 0.35,
        burns: 0.4,
        leaves: Leaves::Cold,
        tall_m: 17.0,
        wide_m: 7.0,
        half_grown_years: 10.0,
        belt: Belt::Temperate,
        salt_ok: 0.1,
        hungry: 0.45,
        fire_escape_years: 5.0,
        warm_c: (-4.0, 12.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.12,
        forage: Forage {
            taste: 0.6,
            protein: (16.0, 8.0),
            digest: (55.0, 40.0),
            bite_ok: 0.5,
        },
    },
    // Heather: 20-60 cm, needs open light, thrives on acid, poor soil, burns hot and comes
    // back from seed and stem bases; a heath stands 1-2 kg of dry matter per m² (Gimingham
    // 1960, Biological Flora: Calluna vulgaris, J. Ecology 48).
    Traits {
        name: "heather",
        layer: Layer::Shrub,
        growth: 1.0,
        reach: 3,
        sprout: 1.0,
        roots_cm: 40.0,
        wilts_at: 0.08,
        thrives_at: 0.3,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.7,
        soil_cm: 5.0,
        lifespan: 30.0,
        die_back: 0.6,
        survives_fire: 0.2,
        burns: 1.0,
        leaves: Leaves::Evergreen,
        tall_m: 0.5,
        wide_m: 0.6,
        half_grown_years: 3.0,
        belt: Belt::Temperate,
        salt_ok: 0.2,
        hungry: 0.1,
        fire_escape_years: 0.0,
        warm_c: (-2.0, 14.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 1.5,
        forage: Forage {
            taste: 0.4,
            protein: (7.0, 6.0),
            digest: (40.0, 35.0),
            bite_ok: 0.5,
        },
    },
    // Bilberry: 20-50 cm, the commonest dwarf shrub under northern pine and spruce, shade
    // tolerant, spreads by rhizomes that live through light fires (Ritchie 1956, Biological
    // Flora: Vaccinium myrtillus, J. Ecology 44).
    Traits {
        name: "bilberry",
        layer: Layer::Ground,
        growth: 0.8,
        reach: 2,
        sprout: 0.5,
        roots_cm: 30.0,
        wilts_at: 0.15,
        thrives_at: 0.45,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.2,
        soil_cm: 8.0,
        lifespan: 30.0,
        die_back: 0.6,
        survives_fire: 0.5,
        burns: 0.6,
        leaves: Leaves::Cold,
        tall_m: 0.35,
        wide_m: 0.4,
        half_grown_years: 3.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.3,
        fire_escape_years: 0.0,
        warm_c: (-4.0, 12.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 0,
        cures: false,
        kg_m2: 0.5,
        forage: Forage {
            taste: 0.6,
            protein: (12.0, 8.0),
            digest: (55.0, 45.0),
            bite_ok: 0.6,
        },
    },
    // Feather mosses: a 5-10 cm carpet of 0.2-0.5 kg dry matter per m² on the floor of
    // boreal woods; no roots, grows when wet and cool, tolerates deep shade, burns easily when
    // dry (Turetsky et al. 2012, on the role of mosses in boreal and arctic ecosystems, New
    // Phytologist).
    Traits {
        name: "moss",
        layer: Layer::Ground,
        growth: 0.6,
        reach: 3,
        sprout: 0.6,
        roots_cm: 5.0,
        wilts_at: 0.2,
        thrives_at: 0.6,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.05,
        soil_cm: 1.0,
        lifespan: 20.0,
        die_back: 0.4,
        survives_fire: 0.1,
        burns: 0.8,
        leaves: Leaves::Evergreen,
        tall_m: 0.08,
        wide_m: 0.3,
        half_grown_years: 2.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.0,
        fire_escape_years: 0.0,
        warm_c: (-6.0, 12.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 5,
        cures: false,
        kg_m2: 0.35,
        forage: Forage {
            taste: 0.05,
            protein: (6.0, 5.0),
            digest: (20.0, 20.0),
            bite_ok: 0.8,
        },
    },
    // Bog sedges and cotton grass: 0.2-0.6 m tufts, roots in water-logged peat, a few
    // centimetres of standing water at most; moose and deer graze the spring shoots.
    Traits {
        name: "bog sedge",
        layer: Layer::Ground,
        growth: 1.5,
        reach: 2,
        sprout: 1.0,
        roots_cm: 40.0,
        wilts_at: 0.35,
        thrives_at: 0.7,
        wet_feet: true,
        needs_table_cm: 60,
        light: 0.6,
        soil_cm: 5.0,
        lifespan: 15.0,
        die_back: 1.0,
        survives_fire: 0.7,
        burns: 0.4,
        leaves: Leaves::Cold,
        tall_m: 0.5,
        wide_m: 0.3,
        half_grown_years: 1.0,
        belt: Belt::Temperate,
        salt_ok: 0.1,
        hungry: 0.1,
        fire_escape_years: 0.0,
        warm_c: (-6.0, 12.0),
        clay_fit: (1.0, 1.0),
        stands_in_cm: 15,
        cures: false,
        kg_m2: 0.4,
        forage: Forage {
            taste: 0.4,
            protein: (11.0, 5.0),
            digest: (55.0, 40.0),
            bite_ok: 0.6,
        },
    },
    // Peat moss: a wet carpet a few centimetres tall, needing the water table at the surface;
    // it takes half shade, but not a closed wood, and hardly burns while wet.
    Traits {
        name: "peat moss",
        layer: Layer::Ground,
        growth: 1.5,
        reach: 3,
        sprout: 0.6,
        roots_cm: 5.0,
        wilts_at: 0.6,
        thrives_at: 0.9,
        wet_feet: true,
        needs_table_cm: 30,
        light: 0.1,
        soil_cm: 1.0,
        lifespan: 30.0,
        die_back: 0.6,
        survives_fire: 0.3,
        burns: 0.2,
        leaves: Leaves::Evergreen,
        tall_m: 0.1,
        wide_m: 0.3,
        half_grown_years: 2.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        hungry: 0.0,
        fire_escape_years: 0.0,
        warm_c: (-6.0, 12.0),
        clay_fit: (0.5, 1.0),
        stands_in_cm: 5,
        cures: false,
        kg_m2: 0.4,
        forage: Forage {
            taste: 0.02,
            protein: (5.0, 4.0),
            digest: (15.0, 15.0),
            bite_ok: 0.8,
        },
    },
];

impl Kind {
    /// How much water a kind's green leaf draws from the root zone against an ordinary leaf.
    /// Succulents open their pores only at night (CAM) and lose a fraction of the water an
    /// ordinary leaf does for the same growth: about a fifth to a tenth (Nobel 1991, New
    /// Phytologist 119: 183-205; Borland et al. 2009, J. Experimental Botany 60: 2879-2896).
    /// Without this a candelabra wood dries the soil like a broadleaf wood would, starves the
    /// grass under it and so keeps fire out of its own stand.
    pub const fn draws_water(self) -> f64 {
        match self {
            Kind::Candelabra | Kind::Aloe | Kind::Sansevieria => SUCCULENT_DRAW,
            _ => 1.0,
        }
    }

    pub fn traits(self) -> &'static Traits {
        &TRAITS[self as usize]
    }

    /// Whether this kind grows wild on `land`: the land lies in its latitude belt, and some of
    /// the map is warm or cool enough for it.
    pub fn grows_wild_on(self, land: &Land) -> bool {
        let t = self.traits();
        t.belt.holds(land.config.latitude)
            && land
                .climate
                .temp
                .iter()
                .any(|&c| warm_fit(t, c as f64 / 10.0) >= WILD_WARM_FIT)
    }

    /// Height and crown width of one plant of this kind at an age, metres. It grows fast while
    /// young and slows as it nears its full size (half of it after `half_grown_years`); a
    /// seedling starts at a twentieth of it.
    pub fn size_at(self, age_years: f64) -> (f64, f64) {
        let t = self.traits();
        let a = age_years.max(0.0) + t.half_grown_years / 19.0;
        let share = a / (a + t.half_grown_years);
        (t.tall_m * share, t.wide_m * share)
    }

    /// Wood a full cover of this kind's plants holds at a mean age, kg of dry matter per m²:
    /// its layer's wood when grown, less as the square of its height while it is young (a
    /// sapling is twigs).
    pub fn wood_kg_m2(self, age_years: f64) -> f64 {
        let t = self.traits();
        let share = self.size_at(age_years).0 / t.tall_m;
        t.layer.wood_kg_m2() * share * share
    }
}

/// The plants on the land, per cell.
#[derive(Resource, Clone, Debug)]
pub struct Plants {
    /// Cover of each kind, in [`Kind`] order, 0..=[`FULL`]. Kinds in one [`Layer`] never add
    /// up to more than `FULL`.
    pub cover: [Vec<u16>; KINDS],
    /// Water in the root zone, tenths of mm.
    pub water: Vec<u16>,
    /// What the root zone can hold, tenths of mm.
    pub holds: Vec<u16>,
    /// Share of the grass standing dry and gold, 0..=255.
    pub dry: Vec<u8>,
    /// Days lived since the world started.
    pub days: u32,
    /// Grass leaf standing on each cell, as a share of its sward's full weight (see
    /// [`LEAF_GROWTH`]): grown with the season's water, cropped by grazers, burnt by fire,
    /// weathering away while cured.
    pub stand: Vec<f32>,
    /// Share of the bush and tree leaf within an animal's reach on each cell that browsers have
    /// bitten off, 0..1. It grows back while the leaf is green ([`BROWSE_REGROWS`]).
    pub browsed: Vec<f32>,
    /// Green leaf over each cell, all layers, weighted by how much water each kind draws
    /// ([`Kind::draws_water`]), 0..=1000 (what draws water up), as of the last
    /// growth step.
    leaf: Vec<u16>,
    /// Sum of each cell's water share (permille) since the last growth step.
    water_sum: Vec<u32>,
    /// Water the soil took in on each cell since the last growth step, tenths of mm: what the
    /// grass can transpire and grow its leaf from.
    taken_in: Vec<u32>,
    /// Mean age of each kind's plants on each cell, days, in [`Kind`] order: they age every
    /// day, seedlings come in at nought, and a fire that burns a kind back to its roots starts
    /// the shoots over.
    pub age: [Vec<u32>; KINDS],
    /// Share of each kind's leaves on, 0..=255: deciduous kinds drop them in the cold.
    pub leafing: [u8; KINDS],
    /// Whether each kind's leaves are turning and falling now (autumn).
    pub turning: [bool; KINDS],
    /// Nutrients given back to the soil and not yet taken up or washed out, g of nitrogen per
    /// m²: dung and urine, rotted carcasses, the ash of burnt plants. They feed the soil on top
    /// of what its rock and humus give.
    pub rich: Vec<f32>,
    /// Share of what is given back that reaches the soil (a game may push it; 1 is the world's
    /// own).
    pub returns: f32,
    /// Dead wood lying on each cell, kg of dry matter per m²: trees and bushes that died of age,
    /// drought or crowding, crowns a fire killed, trunks a gale threw. It rots, termites eat
    /// it, fires burn it, and what it holds goes back to the soil.
    pub wood: Vec<f32>,
    /// Share of a dead tree or bush that is left lying (a game may push it; 1 is the world's
    /// own, 0 a world where the dead vanish).
    pub wood_falls: f32,
    /// Seed of each [`CARRIED`] kind lying in dung, per cell, as a share of a fully seeded cell:
    /// what animals ate as fruit and passed somewhere else.
    pub dropped: Vec<Vec<f32>>,
    /// Fruit of each [`CARRIED`] kind hanging on its plants, per cell, as the share of a fully
    /// seeded cell its seed would make.
    pub fruit: Vec<Vec<f32>>,
    /// Share of the seed animals swallow that comes out alive (a game may push it; 1 is the
    /// world's own, 0 a world where every seed eaten is lost).
    pub seed_lives: f32,
    /// Steps on each bit of ground on each cell, over about the last three months (times
    /// [`TRODDEN_FADES_PER_YEAR`], how many a year).
    pub trodden: Vec<f32>,
}

impl Plants {
    pub fn get(&self, k: Kind, i: usize) -> u16 {
        self.cover[k as usize][i]
    }

    /// Cover of a whole layer on a cell, 0..=[`FULL`].
    pub fn layer(&self, l: Layer, i: usize) -> u16 {
        l.kinds()
            .iter()
            .map(|&k| self.get(k, i) as u32)
            .sum::<u32>()
            .min(FULL as u32) as u16
    }

    /// Grass and herbs standing on a cell, kg of dry matter per m²: every ground kind's cover
    /// times its full weight, times the leaf the season has grown ([`Plants::stand`]).
    pub fn grass_kg_m2(&self, i: usize) -> f64 {
        Layer::Ground
            .kinds()
            .iter()
            .map(|&k| self.get(k, i) as f64 / FULL as f64 * k.traits().kg_m2)
            .sum::<f64>()
            * self.stand[i] as f64
    }

    /// Water in the root zone as a share of what it holds, 0..=1.
    pub fn wetness(&self, i: usize) -> f64 {
        self.water[i] as f64 / self.holds[i].max(1) as f64
    }

    /// Mean age of a kind's plants on a cell, years.
    pub fn age_years(&self, k: Kind, i: usize) -> f64 {
        self.age[k as usize][i] as f64 / DAYS_PER_YEAR as f64
    }

    /// Cells where a kind covers at least `min`.
    pub fn count(&self, k: Kind, min: u16) -> usize {
        self.cover[k as usize].iter().filter(|&&c| c >= min).count()
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for c in &self.cover {
            for v in c {
                h.write(&v.to_le_bytes());
            }
        }
        for v in &self.water {
            h.write(&v.to_le_bytes());
        }
        for v in &self.water_sum {
            h.u32(*v);
        }
        for v in &self.taken_in {
            h.u32(*v);
        }
        h.write(&self.dry);
        for v in &self.stand {
            h.u32(v.to_bits());
        }
        for v in &self.browsed {
            h.u32(v.to_bits());
        }
        for v in &self.leaf {
            h.write(&v.to_le_bytes());
        }
        for a in &self.age {
            for v in a {
                h.u32(*v);
            }
        }
        h.write(&self.leafing);
        for t in self.turning {
            h.u8(t as u8);
        }
        for v in &self.rich {
            h.u32(v.to_bits());
        }
        for v in &self.wood {
            h.u32(v.to_bits());
        }
        for v in self.dropped.iter().chain(&self.fruit).flatten() {
            h.u32(v.to_bits());
        }
        for v in &self.trodden {
            h.u32(v.to_bits());
        }
        h.u32(self.days);
    }

    /// Give `g_m2` grams of nitrogen per m² back to the soil of cell `i` (dung, a rotted
    /// carcass, ash).
    pub fn enrich(&mut self, i: usize, g_m2: f64) {
        if let Some(r) = self.rich.get_mut(i) {
            *r += (g_m2 * self.returns as f64) as f32;
        }
    }

    /// What the nutrients given back add to cell `i`'s soil, fertility points (0..=255 scale).
    pub fn rich_points(&self, i: usize) -> f64 {
        (self.rich[i] as f64 * POINTS_PER_G_N).min(RICH_POINTS_MOST)
    }

    /// Take up to `share` of the dead wood lying on cell `i` (eaten, burnt, carried off) and
    /// return how much went, kg per m². `back` is the share of its nitrogen given to the soil.
    pub fn take_wood(&mut self, i: usize, share: f64, back: f64) -> f64 {
        let w = &mut self.wood[i];
        let kg = *w as f64 * share.clamp(0.0, 1.0);
        *w = (*w as f64 - kg).max(0.0) as f32;
        self.enrich(i, kg * 1000.0 * WOOD_N * back);
        kg
    }

    /// Hooves pressed `m2` of ground on cell `i`, of `cell_m2`.
    pub fn tread(&mut self, i: usize, m2: f64, cell_m2: f64) {
        self.trodden[i] += (m2 / cell_m2) as f32;
    }

    /// Lay `cover` (in [`FULL`] units) of a kind's plants on cell `i` down dead, at their
    /// age there.
    fn fell(&mut self, i: usize, k: Kind, cover: f64) {
        let kg = k.wood_kg_m2(self.age_years(k, i));
        self.wood[i] += (cover / FULL as f64 * kg * self.wood_falls as f64) as f32;
    }
}

/// What the land offers each cell, worked out once.
#[derive(Resource, Clone, Debug)]
pub(crate) struct Site {
    /// Each cell's rain against the map's mean.
    rain_share: Vec<f64>,
    /// Potential evaporation in a year, tenths of mm.
    pet: Vec<f64>,
    /// Share of the year's evaporation in each month (from the warmth).
    pet_month: [f64; 12],
    /// Mean temperature of each month over the map, tenths of °C (for the spin-up).
    temp_month: [f64; 12],
    /// Depth to the water table, cm.
    table: Vec<u16>,
    /// Ground always wet at the surface: stream, pond, marsh, spring.
    soaked: Vec<bool>,
    /// Per kind and cell, how well it can live there leaving out water, light and warmth
    /// (soil, salt, drowning), 0..1.
    ground: [Vec<f32>; KINDS],
    /// Per kind and cell, the water its roots get from the water table, 0..1.
    reach: [Vec<f32>; KINDS],
    /// What the soil could feed plants, 0..=255.
    fertility: Vec<u8>,
    /// The land's [`Land::reshaped`] count this was worked out for.
    shape: u32,
    /// How each cell's soil takes in and lets go of water.
    drainage: Vec<Drainage>,
    /// The soil splits open as it dries (black clay), so the first rain pours in.
    cracks: Vec<bool>,
    /// Kinds that grow wild in the land's belt: only their seed blows in from beyond the map.
    wild: [bool; KINDS],
    /// Cold country (a yearly mean under [`COLD_TENTHS_C`]): winter gales throw its trees in
    /// patches, and its gales come in the spin-up too.
    cold: bool,
    /// How far each cell's canopy can close (0..1). In cold country thin soil over the rock
    /// and dry ground carry only an open wood; deep, moist soil carries a closed one.
    canopy_cap: Vec<f32>,
    /// The most the ground and shrub layers cover on each cell, 0..1 (1 but on cold beaches).
    low_cap: Vec<f32>,
}

/// Water that gets into the soil out of `arrives`, given how full the root zone is (0..1).
fn soil_intake(soil: Drainage, cracks: bool, full: f64, arrives: f64) -> f64 {
    let mut got = Stat::new(arrives).with("soil", Op::Times(soil.intake));
    if cracks && full < 0.5 {
        // Open cracks swallow the first rain whole, until the clay swells shut.
        got.push("cracks", Op::Set(arrives));
    }
    got.value()
}

fn site(land: &Land) -> Site {
    let n = land.size() * land.size();
    let c = &land.climate;
    let cells: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
    let k = cells.len().max(1) as f64;
    let temp_month: [f64; 12] = std::array::from_fn(|m| {
        cells
            .iter()
            .map(|&i| c.month_temp(i, m) as f64)
            .sum::<f64>()
            / k
    });
    // Evaporation follows the warmth (Thornthwaite's idea, without the powers).
    let warm: Vec<f64> = temp_month.iter().map(|t| (t / 10.0).max(0.5)).collect();
    let total: f64 = warm.iter().sum();
    let mut pet_month = [0.0; 12];
    for m in 0..12 {
        pet_month[m] = warm[m] / total;
    }
    let mean_rain = cells.iter().map(|&i| c.rain[i] as f64).sum::<f64>() / k;
    let w = &land.water;
    let s = &land.soil;
    Site {
        rain_share: (0..n)
            .map(|i| c.rain[i] as f64 / mean_rain.max(1.0))
            .collect(),
        pet: (0..n).map(|i| c.pet[i] as f64 * 10.0).collect(),
        pet_month,
        temp_month,
        table: w.table.clone(),
        soaked: (0..n).map(|i| crate::cell::soaked(land, i)).collect(),
        ground: std::array::from_fn(|k| {
            let t = &TRAITS[k];
            (0..n)
                .map(|i| {
                    if t.needs_table_cm > 0 && w.table[i] > t.needs_table_cm {
                        return 0.0;
                    }
                    if w.depth[i] > t.stands_in_cm.max(5) {
                        return 0.0;
                    }
                    let soaked = w.is(i, water::STREAM | water::POND | water::MARSH)
                        && !w.is(i, water::SEASONAL);
                    // In cold, wet country, ground that stays waterlogged grows peat: the moss
                    // keeps it cold, sour and airless, and trees drown in it, so bogs stay open.
                    let cold = land.climate.temp[i] < COLD_TENTHS_C;
                    let drowned = if cold && t.stands_in_cm >= OPEN_WATER_PLANT_CM && w.depth[i] < 5
                    {
                        REED_ON_LAND
                    } else if cold && t.layer != Layer::Ground && s.kind[i] == SoilKind::Peat {
                        // Sour, airless peat starves even the trees that like wet feet.
                        0.02
                    } else if t.wet_feet {
                        1.0
                    } else if cold && t.layer != Layer::Ground && w.table[i] < BOG_TABLE_CM {
                        0.02
                    } else if soaked || w.table[i] < 20 {
                        0.15
                    } else {
                        1.0
                    };
                    // In the north the ice scraped knolls to bare rock, where a tree finds no
                    // footing: they stay open heath and lichen.
                    if cold && t.layer == Layer::Canopy && s.depth[i] < BARE_ROCK_CM {
                        return 0.0;
                    }
                    let soil = (s.depth[i] as f64 / t.soil_cm).min(1.0);
                    let rich =
                        fed(t.hungry, s.fertility[i] as f64) * salted(t.salt_ok, s.salt[i] as f64);
                    let clay = if s.kind[i] == SoilKind::BlackClay {
                        t.clay_fit.0
                    } else {
                        t.clay_fit.1
                    };
                    let warm = warm_fit(t, land.climate.temp[i] as f64 / 10.0);
                    (drowned * soil * rich * clay * warm) as f32
                })
                .collect()
        }),
        fertility: s.fertility.clone(),
        shape: land.reshaped,
        drainage: (0..n).map(|i| s.kind[i].drainage()).collect(),
        cracks: (0..n).map(|i| s.kind[i] == SoilKind::BlackClay).collect(),
        wild: std::array::from_fn(|k| TRAITS[k].belt.holds(land.config.latitude)),
        cold: {
            let t = &land.climate.temp;
            t.iter().map(|&v| v as f64).sum::<f64>() / (t.len().max(1) as f64)
                < COLD_TENTHS_C as f64
        },
        canopy_cap: (0..n)
            .map(|i| {
                if land.climate.temp[i] >= COLD_TENTHS_C {
                    return 1.0;
                }
                if s.kind[i] == SoilKind::Sand {
                    return BEACH_CANOPY_CAP;
                }
                let deep = smooth(OPEN_WOOD_SOIL_CM, CLOSED_WOOD_SOIL_CM, s.depth[i] as f64);
                let moist = smooth(CLOSED_WOOD_TABLE_CM, OPEN_WOOD_TABLE_CM, w.table[i] as f64);
                (OPEN_WOOD_CAP + (1.0 - OPEN_WOOD_CAP) * deep * (1.0 - 0.5 * moist)) as f32
            })
            .collect(),
        low_cap: (0..n)
            .map(|i| {
                if land.climate.temp[i] < COLD_TENTHS_C && s.kind[i] == SoilKind::Sand {
                    BEACH_COVER_CAP
                } else {
                    1.0
                }
            })
            .collect(),
        reach: std::array::from_fn(|k| {
            let t = &TRAITS[k];
            (0..n)
                .map(|i| {
                    // Roots below the water table drink as they please.
                    let table = w.table[i] as f64;
                    if table < t.roots_cm {
                        (1.0 - table / t.roots_cm) as f32
                    } else {
                        0.0
                    }
                })
                .collect()
        }),
    }
}

/// What the plants see of one day (or of a few days at once, in the spin-up).
#[derive(Clone, Copy, Debug)]
struct Day {
    /// How many days this stands for.
    days: u32,
    /// Grow after the days lived reach a multiple of this.
    grow_every: u32,
    month: usize,
    /// Tenths of °C.
    temperature: f64,
    /// Tenths of mm over the map in all of `days` (each cell gets its share).
    rain: f64,
    /// Storm wind, tenths of m/s (0: no storm).
    gale: u32,
}

/// How well a kind that needs feeding this much ([`Traits::hungry`]) grows on soil of fertility
/// `fertility` (0..=255), 0..1.
fn fed(hungry: f64, fertility: f64) -> f64 {
    1.0 - hungry + hungry * fertility.clamp(0.0, 255.0) / 255.0
}

/// How much better a kind grows on soil of fertility `fertility` once weathered ash adds
/// `points` to it: the same rule the site uses for fertility ([`fed`]), before and after.
fn richer(hungry: f64, fertility: u8, points: f64) -> f64 {
    let f = fertility as f64;
    fed(hungry, f + points) / fed(hungry, f)
}

/// How well a kind that shrugs off `salt_ok` of the harm salt does lives on soil this salty
/// (0..=255), 0..1. Past about two thirds of full salt, nothing that minds it lives at all.
fn salted(salt_ok: f64, salt: f64) -> f64 {
    (1.0 - 1.6 * salt / 255.0 * (1.0 - salt_ok)).max(0.0)
}

/// How well a kind lives where the year's mean temperature is `c` °C, 0..1: fully within its
/// [`Traits::warm_c`], fading out over 4 °C past either end.
fn warm_fit(t: &Traits, c: f64) -> f64 {
    let (lo, hi) = t.warm_c;
    smooth(lo - 4.0, lo, c) * (1.0 - smooth(hi, hi + 4.0, c))
}

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Growth allowed by the warmth, 0..1: nothing below 5 °C, full from 17 °C, stalling past 34.
fn warmth(t: f64) -> f64 {
    let c = t / 10.0;
    ((c - 5.0) / 12.0).clamp(0.0, 1.0) * ((42.0 - c) / 8.0).clamp(0.0, 1.0)
}

/// How well kind `k` can live on cell `i` with the root zone this wet (0..1), leaving out light
/// and warmth.
fn habitat(k: usize, s: &Site, i: usize, wetness: f64) -> f64 {
    let ground = s.ground[k][i] as f64;
    if ground == 0.0 {
        return 0.0;
    }
    let t = &TRAITS[k];
    ground * smooth(t.wilts_at, t.thrives_at, wetness.max(s.reach[k][i] as f64))
}

/// Mean of `v` over the square of side `2r + 1` around each cell (cells off the map left out),
/// from a summed-area table.
fn blur(v: &[u16], n: usize, r: usize) -> Vec<f64> {
    let m = n + 1;
    let mut sat = vec![0u32; m * m];
    for y in 0..n {
        let mut row = 0u32;
        for x in 0..n {
            row += v[y * n + x] as u32;
            sat[(y + 1) * m + x + 1] = sat[y * m + x + 1] + row;
        }
    }
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(n));
        for x in 0..n {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(n));
            let sum = sat[y1 * m + x1] + sat[y0 * m + x0] - sat[y0 * m + x1] - sat[y1 * m + x0];
            out.push(sum as f64 / ((y1 - y0) * (x1 - x0)) as f64);
        }
    }
    out
}

/// Adds `x` (which may be fractional) to `c`, rounding up or down at random in proportion, so
/// slow growth still adds up.
fn add(c: u16, x: f64, rng: &mut Rng) -> u16 {
    let fl = x.floor();
    let step = fl as i32 + ((rng.unit_f32() as f64) < x - fl) as i32;
    (c as i32 + step).clamp(0, FULL as i32) as u16
}

impl Plants {
    fn new(n: usize, land: &Land) -> Self {
        let s = &land.soil;
        // Clay and silt hold water; sand lets it through. Roots work the top metre and a half.
        let holds = (0..n)
            .map(|i| {
                let depth = (s.depth[i] as f64).min(s.kind[i].drainage().roots_cm);
                let per_cm = 0.6 + 0.012 * s.clay[i] as f64 + 0.010 * s.silt(i) as f64;
                // Tenths of mm: mm of water per cm of soil, times ten.
                (depth * per_cm * 10.0).max(30.0) as u16
            })
            .collect::<Vec<_>>();
        Self {
            cover: std::array::from_fn(|_| vec![0; n]),
            water: holds.iter().map(|h| h / 2).collect(),
            holds,
            dry: vec![0; n],
            days: 0,
            stand: vec![0.5; n],
            browsed: vec![0.0; n],
            leaf: vec![0; n],
            age: std::array::from_fn(|_| vec![0; n]),
            leafing: [255; KINDS],
            turning: [false; KINDS],
            water_sum: vec![0; n],
            taken_in: vec![0; n],
            rich: vec![0.0; n],
            returns: 1.0,
            wood: vec![0.0; n],
            wood_falls: 1.0,
            dropped: vec![vec![0.0; n]; CARRIED.len()],
            fruit: vec![vec![0.0; n]; CARRIED.len()],
            seed_lives: 1.0,
            trodden: vec![0.0; n],
        }
    }

    /// One day: rain into the bucket, plants and sun draw it down, groundwater tops it up; fire
    /// and storms take their share. Every [`STEP_DAYS`], the plants grow.
    /// Returns whether anything grew or burned.
    /// `water_in`: the water reaching each cell today, tenths of mm (rain as rain plus
    /// snowmelt); without it, the day's rain falls on each cell by its share.
    fn live_day(
        &mut self,
        s: &Site,
        day: Day,
        burnt: Option<&[u8]>,
        water_in: Option<&[u16]>,
        ash: Option<&Ash>,
        rng: &mut Rng,
    ) -> bool {
        // Leaves: cold-deciduous kinds lose them over about three weeks once days stay under
        // 5 °C and leaf out again once they pass 10 °C; drought-deciduous kinds once most of the
        // grass on the land has cured gold, and again once it greens.
        let dry = self.dry.iter().map(|&d| d as u32).sum::<u32>() / self.dry.len().max(1) as u32;
        for k in ALL {
            let (drop, regrow) = match k.traits().leaves {
                Leaves::Evergreen => continue,
                Leaves::Cold => (day.temperature <= 50.0, day.temperature >= 100.0),
                Leaves::Drought => (dry >= 170, dry <= 90),
            };
            let i = k as usize;
            let step = (12 * day.days).min(255) as u8;
            if drop {
                self.turning[i] = self.leafing[i] > 0;
                self.leafing[i] = self.leafing[i].saturating_sub(step);
            } else if regrow {
                self.turning[i] = false;
                self.leafing[i] = self.leafing[i].saturating_add(step);
            }
        }
        let pet_day = s.pet_month[day.month] * day.days as f64 / DAYS_PER_MONTH as f64;
        // Each cell's bucket fills and drains on its own, so the bands go side by side.
        self.water
            .par_chunks_mut(BAND)
            .zip(self.water_sum.par_chunks_mut(BAND))
            .zip(self.taken_in.par_chunks_mut(BAND))
            .zip(self.holds.par_chunks(BAND))
            .zip(self.leaf.par_chunks(BAND))
            .enumerate()
            .for_each(
                |(band, ((((water, water_sum), taken_in), holds_cm), leaf))| {
                    for j in 0..water.len() {
                        let i = band * BAND + j;
                        let holds = holds_cm[j] as f64;
                        if s.soaked[i] {
                            water[j] = holds_cm[j];
                            water_sum[j] += 1000 * day.days;
                            continue;
                        }
                        let arrives = match water_in {
                            Some(v) => v[i] as f64,
                            None => day.rain * s.rain_share[i],
                        };
                        // The soil decides how much of it gets in; the rest runs off.
                        let soil = s.drainage[i];
                        let got = soil_intake(
                            soil,
                            s.cracks[i],
                            water[j] as f64 / holds.max(1.0),
                            arrives,
                        )
                        .min((holds - water[j] as f64).max(0.0));
                        taken_in[j] += got.round() as u32;
                        let mut w = water[j] as f64 + got;
                        let pet = s.pet[i] * pet_day;
                        // Leaves pull water up; bare ground only loses the top.
                        let green = leaf[j] as f64 / 1000.0;
                        let draw = pet * (0.25 + 0.75 * green) * (w / (0.5 * holds)).min(1.0);
                        w -= draw;
                        // A shallow water table wicks up.
                        let table = s.table[i] as f64;
                        if table < 150.0 {
                            w += pet * (150.0 - table) / 150.0 * 0.8;
                        }
                        // What the soil cannot hold against gravity drains away, fast or slow by kind.
                        let keep = holds * soil.hold_share;
                        if w > keep {
                            w -= (w - keep) * soil.drain;
                        }
                        let w = w.clamp(0.0, holds);
                        water[j] = w as u16;
                        water_sum[j] += (w * 1000.0 / holds.max(1.0)) as u32 * day.days;
                    }
                },
            );

        // What was given back is taken up by roots or washed out.
        let keep = (1.0 - RICH_LOST_PER_YEAR * day.days as f64 / DAYS_PER_YEAR as f64) as f32;
        for r in self.rich.iter_mut() {
            *r *= keep;
        }
        // Seed in dung is found by rodents and beetles, or rots.
        let keep = (1.0 - SEED_LOST_PER_YEAR * day.days as f64 / DAYS_PER_YEAR as f64) as f32;
        for v in self.dropped.iter_mut().flatten() {
            *v *= keep;
        }
        // Fruit sets as the plants bear, and what nothing eats falls (its seed is in the kind's
        // own spread).
        let year = day.days as f64 / DAYS_PER_YEAR as f64;
        let mends = (1.0 - TRODDEN_FADES_PER_YEAR * year) as f32;
        for v in self.trodden.iter_mut() {
            *v *= mends;
        }
        let falls = (FRUIT_FALLS_PER_YEAR * year) as f32;
        for (c, &(k, share)) in CARRIED.iter().enumerate() {
            let set = (share * year / FULL as f64) as f32;
            for i in 0..self.fruit[c].len() {
                let f = &mut self.fruit[c][i];
                *f += self.cover[k as usize][i] as f32 * set;
                *f -= *f * falls;
            }
        }
        // Dead wood rots, faster on wet ground; what it held goes to the soil.
        for i in 0..self.wood.len() {
            if self.wood[i] > 0.0 {
                let wet = (0.5 + self.wetness(i)).min(1.5);
                self.take_wood(i, WOOD_ROTS_PER_YEAR * wet * year, 1.0);
            }
        }
        let mut changed = false;
        if let Some(burn) = burnt {
            changed |= self.burn(burn);
        }
        if day.gale > 0 {
            self.storm(day.gale, if s.cold { GALE_PATCH } else { 0 }, rng);
        }

        self.days += day.days;
        if self.days.is_multiple_of(day.grow_every) {
            self.grow(s, day, ash, rng);
            changed = true;
        }
        changed
    }

    /// Cells burnt today lose what does not survive fire.
    fn burn(&mut self, burn: &[u8]) -> bool {
        let mut any = false;
        for (i, &b) in burn.iter().enumerate() {
            if b != 1 && b != 255 {
                continue;
            }
            any = true;
            // The dead wood lying there burns in part; the stems this fire kills stand for the
            // next one.
            self.take_wood(i, FIRE_TAKES_WOOD, ASH_KEEPS);
            for k in ALL {
                let t = k.traits();
                // Saplings still in the grass's reach die back; grown trees live through it.
                let grown = if t.fire_escape_years > 0.0 {
                    smooth(0.0, t.fire_escape_years, self.age_years(k, i))
                } else {
                    1.0
                };
                let c = &mut self.cover[k as usize][i];
                let before = *c as f64;
                *c = (before * t.survives_fire * grown) as u16;
                let killed = before - *c as f64;
                // What burnt leaves its ash; the killed stems stand dead.
                let burnt_kg = killed / FULL as f64 * t.kg_m2 * t.burns;
                self.rich[i] +=
                    (burnt_kg * 1000.0 * PLANT_N * ASH_KEEPS * self.returns as f64) as f32;
                self.fell(i, k, killed);
                // Trees live through it in their bark; the rest come back from the roots.
                if k.traits().layer != Layer::Canopy {
                    self.age[k as usize][i] = 0;
                }
            }
            self.dry[i] = 0;
            // The standing grass goes up with it; the tufts sprout fresh leaf from the roots.
            self.stand[i] = 0.0;
        }
        any
    }

    /// A gale throws some of the big trees, opening gaps. In cold country (`patch` > 0) the
    /// shallow roots on thin, wet ground let a falling tree take its neighbours down, so the
    /// gale opens clearings `patch` cells round instead of single gaps, as often by area.
    fn storm(&mut self, gale: u32, patch: usize, rng: &mut Rng) {
        let n = self.water.len();
        let side = (n as f64).sqrt() as usize;
        // At 10 m/s, one tall stand in 400 goes down.
        let across = (2 * patch + 1) as u32;
        let odds = gale * gale;
        let mut hit = Vec::new();
        for i in 0..n {
            if self.layer(Layer::Canopy, i) < FULL / 2 {
                continue;
            }
            if rng.below(40_000 * across * across) < odds {
                hit.push(i);
            }
        }
        for c in hit {
            let (cx, cy) = (c % side, c / side);
            for y in cy.saturating_sub(patch)..=(cy + patch).min(side - 1) {
                for x in cx.saturating_sub(patch)..=(cx + patch).min(side - 1) {
                    let (dx, dy) = (x.abs_diff(cx), y.abs_diff(cy));
                    if dx * dx + dy * dy > patch * patch + patch {
                        continue;
                    }
                    self.throw(y * side + x);
                }
            }
        }
    }

    /// The gale throws most of the canopy standing on cell `i`.
    fn throw(&mut self, i: usize) {
        for k in ALL.iter().filter(|k| k.traits().layer == Layer::Canopy) {
            let k = *k;
            let before = self.cover[k as usize][i];
            let c = &mut self.cover[k as usize][i];
            *c = (*c as u32 * 3 / 10) as u16;
            let thrown = (before - *c) as f64;
            self.fell(i, k, thrown);
            // The tall old ones go down; the younger stand.
            let a = &mut self.age[k as usize][i];
            *a = *a * 6 / 10;
        }
    }

    /// Growth, spread, crowding and death since the last growth step.
    ///
    /// Cells grow in fixed bands, each with its own dice seeded from the plants' stream, so the
    /// bands can grow side by side on every core and still come out the same on any machine.
    fn grow(&mut self, s: &Site, day: Day, ash: Option<&Ash>, rng: &mut Rng) {
        let n = self.water.len();
        let side = (n as f64).sqrt() as usize;
        let span = day.grow_every as f64;
        let dt = span / DAYS_PER_YEAR as f64;
        let warm = warmth(day.temperature);
        let seed: Vec<Vec<f64>> = ALL
            .par_iter()
            .map(|&k| blur(&self.cover[k as usize], side, k.traits().reach))
            .collect();
        let full = FULL as f64;
        let leafing = self.leafing;
        let back: Vec<f64> = (0..n).map(|i| self.rich_points(i)).collect();
        let falls = self.wood_falls as f64;
        let hooves = std::mem::take(&mut self.trodden);
        let trodden = &hooves;
        let in_dung = std::mem::take(&mut self.dropped);
        let dropped = &in_dung;
        let base = rng.next_u64();
        let cov = |b: &Band, k: Kind, j: usize| b.cover[k as usize][j] as f64 / full;
        self.bands().into_par_iter().for_each(|mut b| {
            let mut rng =
                Rng::from_seed(base ^ (b.start as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            for j in 0..b.dry.len() {
                let i = b.start + j;
                let wetness = b.water_sum[j] as f64 / (1000.0 * span);
                b.water_sum[j] = 0;
                let canopy = b.layer(Layer::Canopy, j) as f64 / full;
                let shrub = b.layer(Layer::Shrub, j) as f64 / full;
                let ground = b.layer(Layer::Ground, j) as f64 / full;
                let (ash_mm, ash_rich) =
                    ash.map_or((0.0, 0.0), |a| (a.lying_mm(i), a.rich_points(i)));
                // Cover of the kinds in the same layer standing taller than each kind.
                let mut over = [0.0f64; KINDS];
                for l in [Layer::Ground, Layer::Shrub, Layer::Canopy] {
                    let (mut acc, mut tie, mut h) = (0.0, 0.0, f64::INFINITY);
                    for k in l.kinds() {
                        let tall = k.traits().tall_m;
                        if tall < h {
                            acc += tie;
                            tie = 0.0;
                            h = tall;
                        }
                        over[*k as usize] = acc;
                        tie += cov(&b, *k, j);
                    }
                }
                for k in ALL {
                    let t = k.traits();
                    // A kind that is not here and cannot live here has nothing to do.
                    if s.ground[k as usize][i] == 0.0 && b.cover[k as usize][j] == 0 {
                        b.age[k as usize][j] = 0;
                        continue;
                    }
                    let (light, room) = match t.layer {
                        Layer::Canopy => (1.0, s.canopy_cap[i] as f64 - canopy),
                        Layer::Shrub => (1.0 - 0.75 * canopy, s.low_cap[i] as f64 - shrub),
                        Layer::Ground => (
                            (1.0 - 0.75 * canopy) * (1.0 - 0.6 * shrub),
                            s.low_cap[i] as f64 - ground,
                        ),
                    };
                    let light = light * (1.0 - 0.5 * over[k as usize].min(1.0));
                    let lit = (light / t.light).min(1.0);
                    let home = habitat(k as usize, s, i, wetness);
                    // Fresh ash smothers what is short enough to be buried; once it weathers, it
                    // feeds the soil.
                    let buried = (ash_mm / t.layer.buried_by_mm()).clamp(0.0, 1.0);
                    let vigor = if buried > 0.0 || ash_rich > 0.0 || back[i] > 0.0 {
                        let mut vigor = Stat::new(home * lit * warm);
                        if buried > 0.0 {
                            vigor.push("buried by ash", Op::Times(1.0 - buried));
                        }
                        if ash_rich > 0.0 {
                            vigor.push(
                                "weathered ash",
                                Op::Times(richer(t.hungry, s.fertility[i], ash_rich)),
                            );
                        }
                        if back[i] > 0.0 {
                            // Dung, carcasses and the ash of fires, on top of the soil's own.
                            let soil = (s.fertility[i] as f64 + ash_rich).min(255.0) as u8;
                            vigor.push("given back", Op::Times(richer(t.hungry, soil, back[i])));
                        }
                        vigor.value()
                    } else {
                        home * lit * warm
                    };
                    let c = b.cover[k as usize][j] as f64;
                    if c == 0.0 && vigor == 0.0 {
                        // None here, and none can take: nothing to do.
                        b.age[k as usize][j] = 0;
                        continue;
                    }
                    // Growth is paid for in water: a plant that bears drought lives through it
                    // but grows only as fast as the water it gets (water-use efficiency), so a
                    // dry spell slows every kind alike and the fast growers win the rains.
                    let paid = smooth(
                        0.0,
                        WATER_FOR_FULL_GROWTH,
                        wetness.max(s.reach[k as usize][i] as f64),
                    );
                    // A canopy grown past what its ground carries thins back.
                    let room = if t.layer == Layer::Canopy {
                        room.max(-0.5)
                    } else {
                        room.max(0.0)
                    };
                    let grow = t.growth * vigor * paid * c * room;
                    // Dying: old age, plus fast when the place cannot keep it (dry spells only
                    // stall the grasses that cure, which wait as seed and roots for rain).
                    let failing = if t.cures {
                        0.0
                    } else {
                        t.die_back * (1.0 - smooth(0.0, 0.25, home * lit))
                    };
                    // Hooves break what grows low: hard by water where herds crowd to drink,
                    // hardly at all out on the range. What keeps its growing points under the
                    // bite stands treading best.
                    let trampled = match t.layer {
                        Layer::Canopy => 0.0,
                        l => {
                            let load = trodden[i] as f64 * TRODDEN_FADES_PER_YEAR;
                            let low = if l == Layer::Ground { 1.0 } else { 0.5 };
                            TRAMPLE_MOST * low * load / (load + TRODDEN_HALF)
                                * (1.0 - 0.5 * t.forage.bite_ok)
                        }
                    };
                    let die = c * (1.0 / t.lifespan + failing + 3.0 * buried + trampled);
                    // The dead stems and trunks lie where they fell. A plant failing where it
                    // stands dies back from its tips first: only its twigs fall at once.
                    let age = b.age[k as usize][j] as f64 / DAYS_PER_YEAR as f64;
                    let whole =
                        c * (1.0 / t.lifespan + 3.0 * buried + trampled) + TWIGS * c * failing;
                    b.wood[j] += (whole * dt / full * k.wood_kg_m2(age) * falls) as f32;
                    let mut dc = (grow - die) * dt;
                    // New plants from seed.
                    let rain = if s.wild[k as usize] { SEED_RAIN } else { 0.0 };
                    // And seed animals carried here in their dung.
                    let in_dung = carried_slot(k).map_or(0.0, |c| dropped[c][i] as f64);
                    let seeded = (seed[k as usize][i] / full + rain + in_dung).min(1.0);
                    // Grass roots drink the topsoil first: a seedling bush or tree in a thick sward
                    // goes short of water unless the ground stays wet (Riginos 2009; Walter's
                    // two layers).
                    let sward = if t.layer == Layer::Ground {
                        1.0
                    } else {
                        1.0 - GRASS_HOLDS_SEEDLINGS * ground * (1.0 - wetness.min(1.0))
                    };
                    // Saplings of a tree that bears shade take root under the canopy too, in
                    // the light that comes through it, and wait there to grow up into the gap
                    // when an old tree falls: the wood's next generation (advance
                    // regeneration). Spruce and beech carpet the floor of their own woods;
                    // birch, pine and the thorn trees need the open.
                    let seat = if t.layer == Layer::Canopy {
                        let under = ((1.0 - 0.75 * canopy) / t.light).min(1.0);
                        room.max(0.0) + canopy * UNDERSTOREY * under * under
                    } else {
                        room.max(0.0)
                    };
                    let sprout = t.sprout * seeded * vigor * paid * sward * seat * full * dt;
                    let mut c = b.cover[k as usize][j];
                    let young = if t.layer == Layer::Canopy {
                        // Trees come one sapling at a time, so woods start patchy.
                        let sapling = full * 0.08;
                        if (rng.unit_f32() as f64) < sprout / sapling {
                            sapling.min(seat * full)
                        } else {
                            0.0
                        }
                    } else {
                        sprout
                    };
                    dc += young;
                    // Never past the room the layer leaves (and the saplings' seat under it).
                    dc = dc.min(seat * full);
                    c = add(c, dc, &mut rng);
                    b.cover[k as usize][j] = c;
                    // The plants there grew older; the new ones came in at nought, pulling the
                    // mean down by their share.
                    let a = &mut b.age[k as usize][j];
                    *a = if c == 0 {
                        0
                    } else {
                        let old = (c as f64 - young).max(0.0) / c as f64;
                        ((*a + day.grow_every) as f64 * old) as u32
                    };
                }
                // Keep each layer within the cell.
                for l in [Layer::Ground, Layer::Shrub, Layer::Canopy] {
                    let total = b.layer(l, j);
                    if total > FULL as u32 {
                        for k in l.kinds() {
                            let c = &mut b.cover[*k as usize][j];
                            *c = (*c as u32 * FULL as u32 / total) as u16;
                        }
                    }
                }
                // Grass dries to gold when the water fails and greens when it comes back.
                let thirst =
                    1.0 - smooth(0.1, 0.35, wetness.max(if s.soaked[i] { 1.0 } else { 0.0 }));
                let target = thirst.max(if warm == 0.0 { 0.3 } else { 0.0 }) * 255.0;
                let d = b.dry[j] as f64;
                b.dry[j] = (d + (target - d) * 0.35) as u8;
                // The sward's leaf: grown with the water, at the pace the grass's warmth and
                // soil allow; lost faster once it has cured.
                // Leaf is made from the water the soil took in since the last step: every mm
                // a wet year adds grows more, with no ceiling until the sward is full, and the
                // first mm of each year go back to the air from the bare top, so a dry year's
                // thin rains grow almost nothing.
                let grown = if s.soaked[i] {
                    LEAF_GROWTH * warm * dt
                } else {
                    let mm = b.taken_in[j] as f64 / 10.0;
                    LEAF_PER_MM * (mm - LEAF_MM_LOST * dt).max(0.0) * warm
                };
                b.taken_in[j] = 0;
                let cured = b.dry[j] as f64 / 255.0;
                let st = b.stand[j] as f64;
                let lost = LEAF_LOST_GREEN + (LEAF_LOST_CURED - LEAF_LOST_GREEN) * cured;
                let st = st + grown - lost * st * dt;
                b.stand[j] = st.clamp(0.0, LEAF_MOST) as f32;
                let green: f64 = ALL
                    .iter()
                    .map(|&k| {
                        let on = if k.traits().cures {
                            1.0 - b.dry[j] as f64 / 255.0
                        } else {
                            leafing[k as usize] as f64 / 255.0
                        };
                        cov(&b, k, j) * on * k.draws_water()
                    })
                    .sum();
                b.leaf[j] = (green.min(1.0) * 1000.0) as u16;
            }
        });
        // Browsed shoots come again while the leaf is green.
        for (b, &l) in self.browsed.iter_mut().zip(&self.leaf) {
            let back = (BROWSE_REGROWS * l as f64 / 1000.0 * dt).min(1.0);
            *b -= (*b as f64 * back) as f32;
        }
        self.dropped = in_dung;
        self.trodden = hooves;
    }

    /// The per-cell fields cut into [`BAND`]-cell bands, to work on side by side.
    fn bands(&mut self) -> Vec<Band<'_>> {
        let mut cover: Vec<_> = self.cover.iter_mut().map(|c| c.chunks_mut(BAND)).collect();
        let mut age: Vec<_> = self.age.iter_mut().map(|c| c.chunks_mut(BAND)).collect();
        self.water_sum
            .chunks_mut(BAND)
            .zip(self.taken_in.chunks_mut(BAND))
            .zip(self.dry.chunks_mut(BAND))
            .zip(self.stand.chunks_mut(BAND))
            .zip(self.leaf.chunks_mut(BAND))
            .zip(self.wood.chunks_mut(BAND))
            .enumerate()
            .map(
                |(k, (((((water_sum, taken_in), dry), stand), leaf), wood))| Band {
                    start: k * BAND,
                    water_sum,
                    taken_in,
                    cover: cover.iter_mut().map(|c| c.next().unwrap()).collect(),
                    age: age.iter_mut().map(|c| c.next().unwrap()).collect(),
                    dry,
                    stand,
                    leaf,
                    wood,
                },
            )
            .collect()
    }

    /// Grow `years` of the climate's average year, in three-day steps, growing once a month:
    /// the month's warmth, and its rain coming in spells as the weather's does
    /// ([`SpinUpWeather`]). At each month's end `month_end` gets the plants and the month
    /// (0 = January), then the month's fires burn, by the same rules as in play.
    fn spin_up(
        &mut self,
        world: &World,
        s: &Site,
        years: u32,
        rng: &mut Rng,
        mut month_end: impl FnMut(&mut Plants, usize),
    ) {
        let mut weather = SpinUpWeather::new(world);
        let span = 3;
        for d in (0..years * DAYS_PER_YEAR).step_by(span as usize) {
            let month = ((d / DAYS_PER_MONTH) % 12) as usize;
            let in_month = (d % DAYS_PER_MONTH) as usize;
            if in_month == 0 {
                weather.month(month, rng);
            }
            // Cold country has its winter gales in the spin-up too, so its wood starts with the
            // clearings they leave.
            let gale = if s.cold
                && in_month == 0
                && !(3..9).contains(&month)
                && rng.below(100) < SPIN_UP_GALE_ODDS
            {
                SPIN_UP_GALE_MS
            } else {
                0
            };
            let day = Day {
                days: span,
                grow_every: DAYS_PER_MONTH,
                month,
                temperature: s.temp_month[month],
                rain: weather.rain(in_month, span as usize),
                gale,
            };
            self.live_day(s, day, None, None, None, rng);
            if (d + span).is_multiple_of(DAYS_PER_MONTH) {
                month_end(self, month);
                let fuel: Vec<u8> = (0..self.water.len()).map(|i| self.fuel(i)).collect();
                if let Some(burnt) = weather.fire(&fuel, rng) {
                    self.burn(&burnt);
                }
            }
        }
    }

    /// What there is to burn on each cell, 0..=255.
    pub fn fuel(&self, i: usize) -> u8 {
        let full = FULL as f64;
        let dry = self.dry[i] as f64 / 255.0;
        let damp = 1.0 - 0.6 * (self.wetness(i) - 0.3).max(0.0) / 0.7;
        let mut f = 0.0;
        for k in ALL {
            let c = self.get(k, i) as f64 / full;
            let t = k.traits();
            f += c
                * t.burns
                * if t.cures {
                    // Fine fuel: a cured grass burns by how much of it stands, against a knee-high
                    // sward of 0.3 kg/m².
                    (0.25 + 0.75 * dry)
                        * (t.kg_m2 * self.stand[i] as f64 / FINE_FUEL_KG_M2).min(1.5)
                } else {
                    damp
                };
        }
        // Dead wood lying about makes a fire burn hotter where it gets in.
        f += WOOD_FUEL * damp * (self.wood[i] as f64 / WOOD_FUEL_KG_M2).min(1.0);
        (f * 255.0).clamp(0.0, 255.0) as u8
    }
}

/// How an animal feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouth {
    /// Crops the ground layer: grasses, sedges, herbs.
    Graze,
    /// Strips leaves and shoots from bushes and from tree crowns low enough to reach.
    Browse,
}

/// Food on a cell for one way of feeding.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Food {
    /// Dry matter an animal would eat, kg per m²: each kind's standing crop weighted by its
    /// taste (what it would rather leave is not counted).
    pub kg_m2: f64,
    /// Crude protein of that food, % of dry matter.
    pub protein: f64,
    /// Share of it an animal can digest, %.
    pub digest: f64,
}

impl Plants {
    /// How green a kind is on a cell now, 0..1: curing grasses by how dry the cell's grass
    /// stands, the rest by their leaves.
    pub fn green(&self, k: Kind, i: usize) -> f64 {
        if k.traits().cures {
            1.0 - self.dry[i] as f64 / 255.0
        } else {
            self.leafing[k as usize] as f64 / 255.0
        }
    }

    /// Share of a kind's leaves on a cell within `reach_m` of the ground: all of a ground or
    /// bush layer's, and of a tree's, the part of its crown below the reach.
    pub fn within_reach(&self, k: Kind, i: usize, reach_m: f64) -> f64 {
        if k.traits().layer != Layer::Canopy {
            return 1.0;
        }
        let (tall, _) = k.size_at(self.age_years(k, i));
        (reach_m / tall.max(0.1)).min(1.0)
    }

    /// What one kind offers an animal on a cell: kg/m² it would eat, and that food's protein
    /// and digestibility. The one place a plant's worth as food is worked out.
    fn kind_food(&self, k: Kind, i: usize, mouth: Mouth, reach_m: f64) -> (f64, f64, f64) {
        let t = k.traits();
        let fits = match mouth {
            Mouth::Graze => t.layer == Layer::Ground,
            Mouth::Browse => t.layer != Layer::Ground,
        };
        if !fits {
            return (0.0, 0.0, 0.0);
        }
        let green = self.green(k, i);
        // Leafless trees and bushes have only twigs left; cured grass still stands.
        let on = if t.cures { 1.0 } else { 0.15 + 0.85 * green };
        // On ground made rich by dung and carcasses the hungry kinds grow lush and rich in
        // protein: the grazing lawns herds come back to (McNaughton 1984; Augustine 2003).
        let lush = t.hungry * self.rich_points(i) / RICH_POINTS_MOST;
        // Grasses and herbs carry the leaf the season grew; bushes and trees their crowns.
        let stand = if t.layer == Layer::Ground {
            self.stand[i] as f64
        } else {
            1.0 - self.browsed[i] as f64
        };
        let kg = self.get(k, i) as f64 / FULL as f64
            * t.kg_m2
            * stand
            * (1.0 + RICH_MORE_LEAF * lush)
            * t.forage.taste
            * on
            * self.within_reach(k, i, reach_m);
        let f = &t.forage;
        let protein =
            (f.protein.1 + (f.protein.0 - f.protein.1) * green) * (1.0 + RICH_MORE_PROTEIN * lush);
        let digest = f.digest.1 + (f.digest.0 - f.digest.1) * green;
        (kg, protein, digest)
    }

    /// The food on cell `i` for an animal that feeds by `mouth` and reaches `reach_m` up.
    pub fn food(&self, i: usize, mouth: Mouth, reach_m: f64) -> Food {
        let mut out = Food::default();
        for k in ALL {
            let (kg, protein, digest) = self.kind_food(k, i, mouth, reach_m);
            out.kg_m2 += kg;
            out.protein += kg * protein;
            out.digest += kg * digest;
        }
        if out.kg_m2 > 0.0 {
            out.protein /= out.kg_m2;
            out.digest /= out.kg_m2;
        }
        out
    }

    /// An animal eats `share` (0..1) of the [`Plants::food`] on cell `i`: each kind gives in
    /// proportion to what it offered, and loses the cover it does not keep under the bite
    /// ([`Forage::bite_ok`]). Grazing so falls hardest on the sweet tall grasses and leaves
    /// room to the runner grasses and to what nothing eats.
    ///
    /// Returns the seed of each [`CARRIED`] kind the animal swallowed with the fruit, as a share
    /// of a fully seeded cell.
    pub fn eat(
        &mut self,
        i: usize,
        mouth: Mouth,
        reach_m: f64,
        share: f64,
    ) -> [f32; CARRIED.len()] {
        let share = share.clamp(0.0, 1.0);
        if mouth == Mouth::Graze {
            // The leaf cropped off the sward: what the grazer ate of all that stands.
            let standing: f64 = ALL
                .iter()
                .filter(|k| k.traits().layer == Layer::Ground)
                .map(|&k| self.get(k, i) as f64 / FULL as f64 * k.traits().kg_m2)
                .sum::<f64>()
                * self.stand[i] as f64;
            if standing > 0.0 {
                let eaten = share * self.food(i, mouth, reach_m).kg_m2;
                self.stand[i] *= (1.0 - eaten / standing).clamp(0.0, 1.0) as f32;
            }
        }
        if mouth == Mouth::Browse {
            // The leaf bitten off the bushes and the low branches.
            let b = &mut self.browsed[i];
            *b += (share * (1.0 - *b as f64)) as f32;
        }
        let mut fruit = [0.0f32; CARRIED.len()];
        for k in ALL {
            let (kg, _, _) = self.kind_food(k, i, mouth, reach_m);
            if kg == 0.0 {
                continue;
            }
            let t = k.traits();
            // The share of this kind's cover that was within reach and to its taste.
            let open = t.forage.taste * self.within_reach(k, i, reach_m);
            if let Some(c) = carried_slot(k) {
                let hanging = &mut self.fruit[c][i];
                let took = *hanging * ((share * FRUIT_FIRST).min(1.0) * open) as f32;
                *hanging -= took;
                fruit[c] += took;
            }
            let c = &mut self.cover[k as usize][i];
            let broken = (*c as f64 * share * open * (1.0 - t.forage.bite_ok)).round();
            *c -= broken as u16;
            // What is broken lies as dead wood: a whole tree where the animal reaches its crown
            // (an elephant pushing it over), only the low branches where it does not.
            if broken > 0.0 && t.layer != Layer::Ground {
                let grown = k.size_at(self.age_years(k, i)).0 / t.tall_m;
                let reached = grown.min(reach_m / t.tall_m);
                let kg = t.layer.wood_kg_m2() * reached * reached;
                self.wood[i] += (broken / FULL as f64 * kg * self.wood_falls as f64) as f32;
            }
        }
        fruit
    }

    /// Height of the ground layer on a cell, metres: the cover-weighted height of its grasses,
    /// sedges and herbs (what an animal can lie hidden in).
    pub fn ground_m(&self, i: usize) -> f64 {
        let mut c = 0.0;
        let mut h = 0.0;
        for k in ALL.iter().filter(|k| k.traits().layer == Layer::Ground) {
            let v = self.get(*k, i) as f64;
            c += v;
            h += v * k.size_at(self.age_years(*k, i)).0;
        }
        if c > 0.0 {
            h / c * (c / FULL as f64).min(1.0)
        } else {
            0.0
        }
    }
}

/// Plant settings.
#[derive(Clone, Debug)]
pub struct PlantsConfig {
    /// Years grown on the climate's average year before the world starts, from bare ground.
    pub spin_up_years: u32,
}

impl Default for PlantsConfig {
    fn default() -> Self {
        Self { spin_up_years: 60 }
    }
}

/// Grows [`Plants`] on the [`Land`] under the [`Weather`].
#[derive(Clone, Debug, Default)]
pub struct PlantsPlugin {
    pub config: PlantsConfig,
}

impl PlantsPlugin {
    pub const NAME: &'static str = "we.plants";
}

/// Marker for the plants' random stream.
pub struct PlantsStream;

/// Grow the plants `years` more on the average year, as in the spin-up, with `month_end` eating
/// from them at each month's end (what the animals of the country around take), so the world
/// opens already settled under the animals that will live on it. Needs [`PlantsPlugin`] built.
pub fn settle(
    world: &mut World,
    years: u32,
    rng: &mut Rng,
    month_end: impl FnMut(&mut Plants, usize),
) {
    world.resource_scope(|world, mut p: Mut<Plants>| {
        let s = world.resource::<Site>();
        let days = p.days;
        p.spin_up(world, s, years, rng, month_end);
        p.days = days;
    });
    let p = world.resource::<Plants>();
    let fuel = Fuel((0..p.water.len()).map(|i| p.fuel(i)).collect());
    world.insert_resource(fuel);
}

impl Plugin for PlantsPlugin {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn build(&self, app: &mut SimApp) {
        let mut rng = app.stream(Self::NAME);
        let world = app.world_mut();
        let land = world
            .get_resource::<Land>()
            .expect("PlantsPlugin needs LandPlugin added first");
        assert!(
            world.get_resource::<Weather>().is_some(),
            "PlantsPlugin needs WeatherPlugin added first"
        );
        let n = land.size() * land.size();
        let s = site(land);
        let mut p = Plants::new(n, land);
        p.spin_up(world, &s, self.config.spin_up_years, &mut rng, |_, _| {});
        p.days = 0;
        let fuel = Fuel((0..n).map(|i| p.fuel(i)).collect());
        app.insert_resource(Stream::<PlantsStream>::new(rng))
            .insert_resource(s)
            .insert_resource(p)
            .insert_resource(fuel)
            .add_systems(Phase::Life, live);
    }

    fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
        for s in world.resource::<Stream<PlantsStream>>().rng.state() {
            h.u64(s);
        }
        world.resource::<Plants>().hash_into(h);
    }
}

/// Plants living on their own, outside a running world (a training arena): what the land
/// offers each cell, worked out once, and the world's own day of growth.
#[derive(Clone, Debug)]
pub struct Growth {
    site: Site,
}

impl Growth {
    pub fn new(land: &Land) -> Growth {
        Growth { site: site(land) }
    }

    /// One day under `weather` (its warmth, rain, wind and the water the soil takes in), as
    /// [`PlantsPlugin`] lives it, without fire. Returns whether anything grew.
    pub fn day(&self, plants: &mut Plants, weather: &Weather, rng: &mut Rng) -> bool {
        let day = Day {
            days: 1,
            grow_every: STEP_DAYS,
            month: weather.month as usize,
            temperature: weather.temperature as f64,
            rain: weather.rain as f64,
            gale: if weather.storm { weather.wind } else { 0 } / 10,
        };
        plants.live_day(&self.site, day, None, Some(&weather.water_in), None, rng)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn live(
    tick: Res<Tick>,
    calendar: Res<Calendar>,
    land: Res<Land>,
    weather: Res<Weather>,
    mut site: ResMut<Site>,
    mut stream: ResMut<Stream<PlantsStream>>,
    mut plants: ResMut<Plants>,
    mut fuel: ResMut<Fuel>,
) {
    if !tick.0.is_multiple_of(calendar.ticks_per_day.max(1) as u64) {
        return;
    }
    // The ground moved (a quake, a new ash bed): what each cell offers is worked out again.
    if site.shape != land.reshaped {
        *site = self::site(&land);
    }
    let day = Day {
        days: 1,
        grow_every: STEP_DAYS,
        month: weather.month as usize,
        temperature: weather.temperature as f64,
        rain: weather.rain as f64,
        gale: if weather.storm { weather.wind } else { 0 } / 10,
    };
    let p = &mut *plants;
    // Fuel changes when the plants grow or burn.
    if p.live_day(
        &site,
        day,
        Some(&weather.burn),
        Some(&weather.water_in),
        Some(&weather.ash),
        &mut stream.rng,
    ) {
        for (i, f) in fuel.0.iter_mut().enumerate() {
            *f = p.fuel(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::{LandConfig, LandPlugin};
    use crate::weather::WeatherPlugin;

    #[test]
    fn black_clay_drinks_through_its_cracks_then_sheds_rain() {
        let clay = SoilKind::BlackClay.drainage();
        // Dry and cracked: the first rain pours in whole.
        assert_eq!(soil_intake(clay, true, 0.2, 100.0), 100.0);
        // Swollen shut: most of it runs off.
        assert_eq!(soil_intake(clay, true, 0.8, 100.0), 35.0);
        // Plain loam takes it all.
        assert_eq!(
            soil_intake(SoilKind::Loam.drainage(), false, 0.8, 100.0),
            100.0
        );
    }

    fn sim(seed: u64, years: u32) -> Sim<NoGame> {
        SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig {
                    spin_up_years: years,
                },
            })
            .build()
    }

    #[test]
    fn oaks_drop_their_leaves_in_winter_and_shrubs_keep_theirs() {
        let mut s: Sim<NoGame> = SimBuilder::new(3)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    latitude: 55,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig { spin_up_years: 5 },
            })
            .build();
        let mut oak = [0u8; 12];
        let mut shrub = [0u8; 12];
        for _ in 0..DAYS_PER_YEAR {
            s.step();
            let m = s.world().resource::<Weather>().month as usize;
            let p = s.world().resource::<Plants>();
            oak[m] = oak[m].max(p.leafing[Kind::Oak as usize]);
            shrub[m] = shrub[m].max(p.leafing[Kind::Shrub as usize]);
        }
        assert_eq!(oak[0], 0, "oaks in leaf in January: {oak:?}");
        assert_eq!(oak[6], 255, "oaks bare in July: {oak:?}");
        assert!(shrub.iter().all(|&v| v == 255), "{shrub:?}");
    }

    #[test]
    fn blur_keeps_the_mean_of_a_flat_field() {
        let v = vec![500u16; 16 * 16];
        assert!(blur(&v, 16, 3).iter().all(|&x| (x - 500.0).abs() < 1e-9));
        let mut one = vec![0u16; 9 * 9];
        one[40] = 9 * 9 * 10;
        let b = blur(&one, 9, 1);
        assert_eq!(b[40], 90.0);
        assert_eq!(b[0], 0.0);
    }

    #[test]
    fn bare_ground_grows_over() {
        let s = sim(3, 0);
        let p = s.world().resource::<Plants>();
        assert_eq!(p.cover.iter().flatten().filter(|&&c| c > 0).count(), 0);
        let s = sim(3, 40);
        let p = s.world().resource::<Plants>();
        let n = p.water.len();
        let green = (0..n)
            .filter(|&i| p.layer(Layer::Ground, i) + p.layer(Layer::Shrub, i) > FULL / 4)
            .count();
        assert!(green > n / 2, "{green} of {n} cells green");
        assert!(p.count(Kind::Shrub, FULL / 10) > 0);
        assert!(p.count(Kind::Oak, FULL / 10) > 0);
    }

    #[test]
    fn wet_kinds_keep_to_wet_ground() {
        let s = sim(5, 40);
        let p = s.world().resource::<Plants>();
        let land = s.world().resource::<Land>();
        for k in [Kind::Reed, Kind::Willow] {
            let t = k.traits();
            for (i, &table) in land.water.table.iter().enumerate() {
                if p.get(k, i) > FULL / 5 {
                    assert!(table <= t.needs_table_cm, "{} on dry ground at {i}", t.name);
                }
            }
        }
        assert!(p.count(Kind::Reed, FULL / 5) > 0, "reeds by the brook");
    }

    #[test]
    fn fire_burns_plants_back() {
        let mut s = sim(7, 30);
        let n = s.world().resource::<Plants>().water.len();
        let before: u64 = {
            let p = s.world().resource::<Plants>();
            (0..n).map(|i| p.layer(Layer::Shrub, i) as u64).sum()
        };
        // Set the whole map burning, then let a day pass.
        s.world_mut().resource_mut::<Weather>().burn.fill(255);
        s.step();
        let p = s.world().resource::<Plants>();
        let after: u64 = (0..n).map(|i| p.layer(Layer::Shrub, i) as u64).sum();
        assert!(after * 2 < before, "{before} -> {after}");
    }

    #[test]
    fn plants_age_and_grow() {
        // A seedling is small, and a plant grows fast while young and slows near full size.
        for k in ALL {
            let (t0, _) = k.size_at(0.0);
            let (t1, _) = k.size_at(k.traits().half_grown_years);
            let (t9, w9) = k.size_at(1000.0);
            assert!(t0 < 0.1 * k.traits().tall_m, "{} seedling", k.traits().name);
            assert!((t1 / k.traits().tall_m - 0.5).abs() < 0.05);
            assert!(t9 > 0.95 * k.traits().tall_m && w9 <= k.traits().wide_m);
        }
        // Woods grown from bare ground for 40 years hold trees of many ages, none older than
        // the woods.
        let s = sim(3, 40);
        let p = s.world().resource::<Plants>();
        let oaks: Vec<f64> = (0..p.water.len())
            .filter(|&i| p.get(Kind::Oak, i) > FULL / 10)
            .map(|i| p.age_years(Kind::Oak, i))
            .collect();
        assert!(!oaks.is_empty());
        assert!(oaks.iter().all(|&a| a <= 40.0), "{oaks:?}");
        let (lo, hi) = oaks
            .iter()
            .fold((f64::MAX, 0.0f64), |(l, h), &a| (l.min(a), h.max(a)));
        assert!(hi - lo > 5.0, "ages {lo}..{hi}");
    }

    #[test]
    fn fire_starts_scrub_over_but_trees_keep_their_age() {
        let mut s = sim(7, 30);
        s.world_mut().resource_mut::<Weather>().burn.fill(255);
        let oak_before: u64 = {
            let p = s.world().resource::<Plants>();
            p.age[Kind::Oak as usize].iter().map(|&a| a as u64).sum()
        };
        s.step();
        let p = s.world().resource::<Plants>();
        assert!(p.age[Kind::Shrub as usize].iter().all(|&a| a == 0));
        let oak_after: u64 = p.age[Kind::Oak as usize].iter().map(|&a| a as u64).sum();
        assert!(oak_after * 2 > oak_before, "{oak_before} -> {oak_after}");
    }

    #[test]
    fn same_seed_same_plants() {
        let hash = |seed| {
            let mut s = sim(seed, 5);
            for _ in 0..120 {
                s.step();
            }
            s.state_hash()
        };
        assert_eq!(hash(2), hash(2));
        assert_ne!(hash(2), hash(3));
    }

    fn rift(seed: u64, years: u32) -> Sim<NoGame> {
        SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    ..LandConfig::rift_floor()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig {
                    spin_up_years: years,
                },
            })
            .build()
    }

    #[test]
    fn each_belt_grows_its_own_trees() {
        // On the rift floor near the equator: thorn trees and fever trees, never an oak.
        let s = rift(3, 60);
        let p = s.world().resource::<Plants>();
        assert!(p.count(Kind::Acacia, FULL / 10) > 0, "no thorn trees");
        assert_eq!(p.count(Kind::Oak, 1) + p.count(Kind::Willow, 1), 0);
        // Fever trees keep to a shallow water table.
        let land = s.world().resource::<Land>();
        for (i, &table) in land.water.table.iter().enumerate() {
            if p.get(Kind::FeverTree, i) > FULL / 5 {
                assert!(table <= 250, "fever tree on dry ground at {i}");
            }
        }
        // In the temperate patch: oaks, and no thorn trees.
        let s = sim(3, 40);
        let p = s.world().resource::<Plants>();
        assert!(p.count(Kind::Oak, FULL / 10) > 0);
        assert_eq!(p.count(Kind::Acacia, 1) + p.count(Kind::FeverTree, 1), 0);
    }

    #[test]
    fn grass_fire_kills_thorn_saplings_but_not_grown_trees() {
        let mut s = rift(3, 60);
        let n = s.world().resource::<Plants>().water.len();
        // One young stand and one old, side by side, then everything burns.
        let (young, old) = (n / 2, n / 2 + 1);
        {
            let mut p = s.world_mut().resource_mut::<Plants>();
            for (i, years) in [(young, 1), (old, 40)] {
                p.cover[Kind::Acacia as usize][i] = FULL / 2;
                p.age[Kind::Acacia as usize][i] = years * DAYS_PER_YEAR;
            }
        }
        s.world_mut().resource_mut::<Weather>().burn.fill(255);
        s.step();
        let p = s.world().resource::<Plants>();
        assert!(
            p.get(Kind::Acacia, young) < FULL / 20,
            "{}",
            p.get(Kind::Acacia, young)
        );
        assert!(
            p.get(Kind::Acacia, old) > FULL / 3,
            "{}",
            p.get(Kind::Acacia, old)
        );
    }

    #[test]
    fn deep_ash_buries_the_grass_and_its_soil_feeds_it_later() {
        let mut s = sim(3, 20);
        let grass = |s: &Sim<NoGame>| {
            let p = s.world().resource::<Plants>();
            (0..p.water.len())
                .map(|i| p.get(Kind::Grass, i) as u64)
                .sum::<u64>()
        };
        let before = grass(&s);
        {
            let world = s.world_mut();
            let land = world.resource::<Land>().clone();
            crate::ash::fall(&mut world.resource_mut::<Weather>().ash, &land, 150.0);
        }
        for _ in 0..90 {
            s.step();
        }
        let buried = grass(&s);
        assert!(buried * 10 < before * 8, "{before} -> {buried}");
        assert!(richer(0.7, 100, 20.0) > 1.05 && richer(0.7, 100, 0.0) == 1.0);
    }

    #[test]
    fn what_is_given_back_makes_lush_grazing_and_wears_off() {
        // Two copies of one world; in one, a patch gets the dung and bones of a herd's resting
        // place and a carcass (20 g of nitrogen per m²).
        let mut fed = rift(3, 30);
        let mut bare = rift(3, 30);
        let n = fed.world().resource::<Land>().size();
        let patch: Vec<usize> = (n / 2 - 6..n / 2 + 6)
            .flat_map(|y| (n / 2 - 6..n / 2 + 6).map(move |x| y * n + x))
            .collect();
        {
            let mut p = fed.world_mut().resource_mut::<Plants>();
            for &i in &patch {
                p.enrich(i, 20.0);
            }
        }
        let start: f64 = patch
            .iter()
            .map(|&i| fed.world().resource::<Plants>().rich[i] as f64)
            .sum();
        let grazing = |s: &Sim<NoGame>| -> f64 {
            let p = s.world().resource::<Plants>();
            patch
                .iter()
                .map(|&i| p.food(i, Mouth::Graze, 0.0).kg_m2)
                .sum()
        };
        for _ in 0..DAYS_PER_YEAR {
            fed.step();
            bare.step();
        }
        let (a, b) = (grazing(&fed), grazing(&bare));
        assert!(a > b * 1.05, "fed {a:.2} against {b:.2}");
        for _ in 0..DAYS_PER_YEAR * 4 {
            fed.step();
        }
        let left: f64 = patch
            .iter()
            .map(|&i| fed.world().resource::<Plants>().rich[i] as f64)
            .sum();
        assert!(
            left < start * 0.2,
            "{left:.0} of {start:.0} still there after five years"
        );
    }

    #[test]
    fn dead_wood_feeds_fire_rots_slowly_and_gives_back_to_the_soil() {
        // A sapling is twigs; a grown tree is trunk.
        let (young, old) = (Kind::Acacia.wood_kg_m2(1.0), Kind::Acacia.wood_kg_m2(60.0));
        assert!(
            young < old * 0.1,
            "sapling {young:.2} against grown {old:.2} kg/m²"
        );
        assert_eq!(Kind::RedOatGrass.wood_kg_m2(5.0), 0.0);

        // Two copies of one world; in one, a patch of grown trees has just been thrown down.
        let mut felled = rift(3, 30);
        let mut bare = rift(3, 30);
        let n = felled.world().resource::<Land>().size();
        let patch: Vec<usize> = (n / 2 - 6..n / 2 + 6)
            .flat_map(|y| (n / 2 - 6..n / 2 + 6).map(move |x| y * n + x))
            .collect();
        let wood = |s: &Sim<NoGame>| -> f64 {
            let p = s.world().resource::<Plants>();
            patch.iter().map(|&i| p.wood[i] as f64).sum()
        };
        let rich = |s: &Sim<NoGame>| -> f64 {
            let p = s.world().resource::<Plants>();
            patch.iter().map(|&i| p.rich[i] as f64).sum()
        };
        let before = wood(&bare);
        let (fuel_bare, fuel_felled) = {
            let mut p = felled.world_mut().resource_mut::<Plants>();
            let f0: u32 = patch.iter().map(|&i| p.fuel(i) as u32).sum();
            for &i in &patch {
                p.wood[i] += 3.0;
            }
            (f0, patch.iter().map(|&i| p.fuel(i) as u32).sum::<u32>())
        };
        assert!(
            fuel_felled > fuel_bare,
            "fuel {fuel_felled} against {fuel_bare}"
        );
        let start = wood(&felled);
        for _ in 0..DAYS_PER_YEAR {
            felled.step();
            bare.step();
        }
        // Fungi alone, with no termites, take only a few percent a year (fires may take more).
        let gone = 1.0 - (wood(&felled) - wood(&bare)) / (start - before);
        assert!(
            (0.01..0.6).contains(&gone),
            "{:.0}% gone in a year",
            gone * 100.0
        );
        assert!(
            rich(&felled) > rich(&bare),
            "rotting wood gave {:.1} against {:.1} g N",
            rich(&felled),
            rich(&bare)
        );
    }

    #[test]
    fn ground_trodden_hundreds_of_times_a_year_goes_bare_and_mends() {
        let mut trodden = rift(3, 30);
        let mut quiet = rift(3, 30);
        let n = trodden.world().resource::<Land>().size();
        let patch: Vec<usize> = (n / 2 - 4..n / 2 + 4)
            .flat_map(|y| (n / 2 - 4..n / 2 + 4).map(move |x| y * n + x))
            .collect();
        let ground = |s: &Sim<NoGame>| -> f64 {
            let p = s.world().resource::<Plants>();
            patch
                .iter()
                .map(|&i| p.layer(Layer::Ground, i) as f64)
                .sum()
        };
        // A year of a herd crowding in to drink: each bit of ground stepped on 2,000 times.
        for _ in 0..DAYS_PER_YEAR {
            {
                let mut p = trodden.world_mut().resource_mut::<Plants>();
                for &i in &patch {
                    p.tread(i, 2000.0 / DAYS_PER_YEAR as f64, 1.0);
                }
            }
            trodden.step();
            quiet.step();
        }
        let (bare, b) = (ground(&trodden), ground(&quiet));
        assert!(bare < b * 0.5, "trodden {bare:.0} against {b:.0}");
        // Left alone, the ground mends and the grass creeps back.
        for _ in 0..DAYS_PER_YEAR * 3 {
            trodden.step();
        }
        let back = ground(&trodden);
        assert!(
            back > bare * 1.2,
            "still bare after three years: {back:.0}, was {bare:.0}"
        );
    }

    /// Share of the ground layer, over the whole map, that kinds passing `keep` make up.
    fn ground_share(p: &Plants, keep: impl Fn(Kind) -> bool) -> f64 {
        let n = p.water.len();
        let all: u64 = (0..n).map(|i| p.layer(Layer::Ground, i) as u64).sum();
        let some: u64 = ALL
            .iter()
            .filter(|&&k| k.traits().layer == Layer::Ground && keep(k))
            .map(|&k| (0..n).map(|i| p.get(k, i) as u64).sum::<u64>())
            .sum();
        some as f64 / all.max(1) as f64
    }

    #[test]
    fn the_rift_grows_many_kinds_each_where_it_belongs() {
        let s = rift(3, 60);
        let p = s.world().resource::<Plants>();
        let land = s.world().resource::<Land>();
        // Many kinds, in every layer.
        for l in [Layer::Ground, Layer::Shrub, Layer::Canopy] {
            let kinds = ALL
                .iter()
                .filter(|k| k.traits().layer == l && p.count(**k, FULL / 10) > 0)
                .count();
            assert!(kinds >= 3, "{l:?}: {kinds} kinds");
        }
        // Salt: the salt-proof kinds hold the salty ground, and papyrus never stands on it.
        let salty: Vec<usize> = (0..p.water.len())
            .filter(|&i| land.soil.salt[i] > 150)
            .collect();
        if !salty.is_empty() {
            let (mut proof, mut all) = (0u64, 0u64);
            for &i in &salty {
                for k in ALL.iter().filter(|k| k.traits().layer == Layer::Ground) {
                    let c = p.get(*k, i) as u64;
                    all += c;
                    if k.traits().salt_ok >= 0.8 {
                        proof += c;
                    }
                }
                assert!(
                    p.get(Kind::Papyrus, i) < FULL / 10,
                    "papyrus on salt at {i}"
                );
            }
            assert!(proof * 2 > all, "salt-proof {proof} of {all}");
        }
        // Groundwater kinds keep to a shallow water table.
        for k in [Kind::DoumPalm, Kind::SycamoreFig, Kind::ToothbrushBush] {
            for (i, &table) in land.water.table.iter().enumerate() {
                if p.get(k, i) > FULL / 5 {
                    assert!(
                        table <= k.traits().needs_table_cm,
                        "{} dry at {i}",
                        k.traits().name
                    );
                }
            }
        }
        // No cool-country kind on the hot rift floor.
        for k in [Kind::Grass, Kind::Shrub, Kind::Oak, Kind::Willow] {
            assert_eq!(p.count(k, 1), 0, "{}", k.traits().name);
        }
    }

    #[test]
    fn heavy_grazing_turns_tall_tussock_to_runner_grass_and_weeds() {
        // The same rift, left alone and grazed hard every day for six years.
        let run = |grazed: bool| {
            let mut s = rift(3, 30);
            for _ in 0..6 * DAYS_PER_YEAR {
                if grazed {
                    let mut p = s.world_mut().resource_mut::<Plants>();
                    for i in 0..p.water.len() {
                        p.eat(i, Mouth::Graze, 0.0, 0.04);
                    }
                }
                s.step();
            }
            let p = s.world().resource::<Plants>();
            let tussock = ground_share(p, |k| k == Kind::RedOatGrass);
            let shunned =
                ground_share(p, |k| k == Kind::StarGrass || k.traits().forage.taste < 0.3);
            (tussock, shunned)
        };
        let (wild_tussock, wild_shunned) = run(false);
        let (grazed_tussock, grazed_shunned) = run(true);
        assert!(
            grazed_tussock < wild_tussock * 0.7,
            "red oat grass {wild_tussock:.2} -> {grazed_tussock:.2}"
        );
        assert!(
            grazed_shunned > wild_shunned * 1.3,
            "runner grass and what nothing eats {wild_shunned:.2} -> {grazed_shunned:.2}"
        );
    }

    #[test]
    fn browse_keeps_its_protein_through_the_dry_season_and_grass_does_not() {
        let mut s = rift(3, 30);
        s.world_mut().resource_mut::<Plants>().dry.fill(255);
        let p = s.world().resource::<Plants>();
        let n = p.water.len();
        let cell = |mouth| {
            (0..n)
                .map(|i| p.food(i, mouth, 2.0))
                .find(|f| f.kg_m2 > 0.02)
                .expect("something to eat")
        };
        let (grass, leaves) = (cell(Mouth::Graze), cell(Mouth::Browse));
        // Cured grass falls under the ~7% crude protein an animal needs to hold its weight.
        assert!(grass.protein < 7.0, "{grass:?}");
        assert!(leaves.protein > 10.0, "{leaves:?}");
        assert!(leaves.digest > grass.digest, "{leaves:?} vs {grass:?}");
    }
}
