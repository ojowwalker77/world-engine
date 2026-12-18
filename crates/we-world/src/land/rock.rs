//! Rock types and what each one does to the land, water and soil above it.

/// The rock at the surface of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Rock {
    /// Old hard crust under everything: rounded hills, little groundwater, thin poor soil.
    Granite,
    /// Holds water like a sponge; cliffs and slow springs.
    Sandstone,
    /// Clay and shale: soft, waterproof. Springs rise where it lies under limestone.
    Shale,
    /// Plateaus, gorges and caves. Swallows rain, which comes out far away at big springs.
    Limestone,
    /// Volcanic rock: fractured, very fertile once weathered.
    Basalt,
    /// River and basin sediment: flat floors, fans, deltas. The best farmland.
    Alluvium,
    /// Salt and gypsum left by lakes that dried in closed basins.
    Evaporite,
    /// Volcanic ash laid in beds between lava flows: soft, porous, weathers into rich soil.
    Tuff,
}

impl Rock {
    pub const ALL: [Rock; 8] = [
        Rock::Granite,
        Rock::Sandstone,
        Rock::Shale,
        Rock::Limestone,
        Rock::Basalt,
        Rock::Alluvium,
        Rock::Evaporite,
        Rock::Tuff,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Rock::Granite => "granite",
            Rock::Sandstone => "sandstone",
            Rock::Shale => "shale",
            Rock::Limestone => "limestone",
            Rock::Basalt => "basalt",
            Rock::Alluvium => "alluvium",
            Rock::Evaporite => "evaporite",
            Rock::Tuff => "tuff",
        }
    }

    /// Lava or ash.
    pub fn volcanic(self) -> bool {
        matches!(self, Rock::Basalt | Rock::Tuff)
    }

    /// How easily running water cuts it, relative to sandstone.
    pub fn erodibility(self) -> f64 {
        match self {
            Rock::Granite => 0.45,
            Rock::Sandstone => 1.0,
            Rock::Shale => 2.2,
            Rock::Limestone => 0.55,
            Rock::Basalt => 0.5,
            Rock::Alluvium => 3.0,
            Rock::Evaporite => 3.0,
            Rock::Tuff => 1.8,
        }
    }

    /// Steepest slope (rise over run) it holds before it slumps. Hard caprock keeps cliffs.
    pub fn talus(self) -> f64 {
        match self {
            Rock::Granite => 1.0,
            Rock::Sandstone => 1.2,
            Rock::Shale => 0.35,
            Rock::Limestone => 1.6,
            Rock::Basalt => 1.0,
            Rock::Alluvium => 0.12,
            Rock::Evaporite => 0.12,
            Rock::Tuff => 0.8,
        }
    }

    /// Share of water that sinks into the ground instead of running off, 0..1.
    pub fn permeability(self) -> f64 {
        match self {
            Rock::Granite => 0.05,
            Rock::Sandstone => 0.45,
            Rock::Shale => 0.02,
            Rock::Limestone => 0.7,
            Rock::Basalt => 0.4,
            Rock::Alluvium => 0.35,
            Rock::Evaporite => 0.1,
            Rock::Tuff => 0.35,
        }
    }

    /// Groundwater can travel through it.
    pub fn aquifer(self) -> bool {
        self.permeability() >= 0.3
    }

    /// How long groundwater stored in it takes to drain out, days: the recession constant of
    /// the flow it feeds once rain stops (a linear store loses 1/k of itself a day). Typical
    /// master recession constants: tight crystalline rock and clay empty in weeks, fractured
    /// lava and sandstone in two or three months, chalky limestone over half a year.
    pub fn recession_days(self) -> f64 {
        match self {
            Rock::Granite => 20.0,
            Rock::Sandstone => 80.0,
            Rock::Shale => 15.0,
            Rock::Limestone => 150.0,
            Rock::Basalt => 45.0,
            Rock::Alluvium => 35.0,
            Rock::Evaporite => 20.0,
            Rock::Tuff => 40.0,
        }
    }

    /// Salts dissolved in water that drained off or through it, mg per litre (typical river
    /// waters by rock, after Meybeck 1987: crystalline rock gives the purest water, limestone
    /// and shale several times more, salt beds the most).
    pub fn solutes_mg_l(self) -> f64 {
        match self {
            Rock::Granite => 35.0,
            Rock::Sandstone => 60.0,
            Rock::Shale => 150.0,
            Rock::Limestone => 300.0,
            Rock::Basalt => 110.0,
            Rock::Alluvium => 120.0,
            Rock::Evaporite => 2_000.0,
            Rock::Tuff => 180.0,
        }
    }

    /// Weathering it gives water more bicarbonate than calcium (silicate rock, above all
    /// volcanic glass and lava). A closed lake fed by such water turns to soda as it dries
    /// (the Hardie-Eugster path), the way the rift's alkaline lakes did.
    pub fn gives_soda(self) -> bool {
        matches!(self, Rock::Granite | Rock::Basalt | Rock::Tuff)
    }

    /// How fast it weathers into soil, relative.
    pub fn weathering(self) -> f64 {
        match self {
            Rock::Granite => 0.5,
            Rock::Sandstone => 0.8,
            Rock::Shale => 1.3,
            Rock::Limestone => 0.6,
            Rock::Basalt => 1.2,
            Rock::Alluvium => 1.5,
            Rock::Evaporite => 0.4,
            Rock::Tuff => 1.3,
        }
    }

    /// Nutrients the rock gives its soil, 0..1.
    pub fn nutrients(self) -> f64 {
        match self {
            Rock::Granite => 0.25,
            Rock::Sandstone => 0.3,
            Rock::Shale => 0.55,
            Rock::Limestone => 0.6,
            Rock::Basalt => 0.95,
            Rock::Alluvium => 0.9,
            Rock::Evaporite => 0.1,
            Rock::Tuff => 0.85,
        }
    }

    /// Clay share of the soil it makes, percent.
    pub fn clay(self) -> u8 {
        match self {
            Rock::Granite => 12,
            Rock::Sandstone => 6,
            Rock::Shale => 45,
            Rock::Limestone => 30,
            Rock::Basalt => 35,
            Rock::Alluvium => 25,
            Rock::Evaporite => 20,
            Rock::Tuff => 20,
        }
    }
}

/// Things worth digging up, placed by geology, never sprinkled. Bit flags on a cell.
pub mod deposit {
    /// Chert nodules weathering out of limestone.
    pub const FLINT: u8 = 1 << 0;
    /// Potter's clay in shale and in slow river bends.
    pub const CLAY: u8 = 1 << 1;
    /// Salt crusts in closed basins.
    pub const SALT: u8 = 1 << 2;
    /// Copper where a fault cuts old crust or volcanic rock.
    pub const COPPER: u8 = 1 << 3;
    /// Volcanic glass near the vent.
    pub const OBSIDIAN: u8 = 1 << 4;
    /// Tin in stream gravels below granite. Rare.
    pub const TIN: u8 = 1 << 5;

    pub const ALL: [(u8, &str); 6] = [
        (FLINT, "flint"),
        (CLAY, "clay"),
        (SALT, "salt"),
        (COPPER, "copper"),
        (OBSIDIAN, "obsidian"),
        (TIN, "tin"),
    ];
}
