# world-engine

A deterministic world simulation core. The engine simulates the world; anything built on it is
a thin layer of plugins on top. Dependencies point down only: a layer on top imports the engine,
the engine never imports it.

## Layout

```
crates/
  we-core/      time and ticks, stable ids, seeded random streams, commands, log, replay, hashes
  we-world/     shared world plugins: `land` (rock, relief, sea), and `drift`, placeholder walkers
  we-headless/  zero-player runner: no game, no graphics; replay tests live here
  we-view/      Godot bridge (gdext stub): `WorldView` node, sim on its own thread
godot/addons/world_engine/   .gdextension file; the built library goes in bin/
```

## How a tick works

- The sim advances only in whole ticks. A driver (Godot, the headless runner) decides when;
  `FixedClock` turns real time into ticks with a cap so slow frames never snowball.
- Every tick runs the same fixed phases in order: input, world, life, minds, society, belief,
  game, chronicle, snapshot. Plugins add systems to a phase.
- The schedule refuses to build if two systems touch the same data with no order between them,
  so thread timing can never change the result.

## The land

`LandPlugin` builds the ground once from the world seed, bottom-up, so each layer reads only the
layers below it:

1. **Rock column.** Limestone caprock over a shale band over sandstone over granite, thicknesses
   varying and dipping gently east, plus a volcano of basalt.
2. **Lift.** A Rift Coast template: sea on the west, an upland rising to a wobbly north-south
   fault, a sinking rift floor beyond it, a far shoulder at the east edge.
3. **Carve.** 160 rounds of lifting and river erosion (implicit stream power, Braun and Willett
   2013): every cell drains to its steepest lower neighbour, rivers cut in proportion to the
   square root of the area upstream and to how soft the rock is, steep slopes slump down to what
   their rock holds, and hollows slowly fill with sediment. Canyons expose the layers below,
   hard limestone keeps cliffs, the fault becomes an escarpment, and the closed rift fills with
   alluvium below sea level.

Each cell keeps its height (cm), surface rock, sediment (cm) and flags (sea, fault, volcano). A
256 x 256 land (about 30 km across at 120 m cells) builds in about 1.5 s; 512 x 512 in about
7 s. `--map DIR` on the headless runner writes `relief.png` and `rock.png` to look at a seed.

Land generation uses `f64` but only `+ - * /` and `sqrt`, which IEEE 754 rounds identically on
every machine; no `sin`, `exp` or `powf`. Loops run in fixed order with nothing summed in
parallel, and the results are stored as integers.

## Determinism rules

- **Commands are the only way in.** `sim.submit(...)` queues a command; the engine stamps the
  tick, logs it, and puts game commands in `Inbox<G>` for that tick's input phase. A game defines
  its own command type `G`; the engine only wraps it.
- **Seed + log = the same world.** `CommandLog` saves to a small binary file (`postcard`);
  `sim.replay(&log)` checks the seed and plugin list, then reruns it.
- **One random stream per plugin**, derived from the world seed and the plugin's name, so adding
  a plugin never shifts anyone else's dice. The generator (xoshiro256\*\*) lives in this repo so a
  crate update can never change it; a golden test pins its output.
- **Hashes per plugin.** `sim.state_hash()` covers the whole world, `sim.plugin_hashes()` names
  the plugin that drifted. Hash in `StableId` order, never query order.
- **No wall clock, no unseeded randomness, no `std` hasher in sim code.** Keep world state in
  integers where it must hash the same on every machine; CI checks a golden world hash on both
  Apple silicon and x86.

## Run

```
cargo test                                   # core, world and replay tests (skips the Godot bridge)
cargo run --release -p we-headless -- --seed 42 --ticks 10000 --record run.welog
cargo run --release -p we-headless -- --replay run.welog   # prints the same hash
cargo run --release -p we-headless -- --seed 3 --land 512 --ticks 0 --map maps   # pictures
cargo build -p we-view                       # the Godot extension (slow first build)
```

The headless runner's `--drifters` flag is plugin config, not part of the log yet; pass the same
value when replaying. Plugin config will move into data packs.

To try the bridge in Godot 4.6+: build `we-view`, copy `target/debug/libwe_view.dylib` into
`godot/addons/world_engine/bin/`, add a `WorldView` node to a scene, and read `get_tick()`,
`get_state_hash()` and `get_cells()` from GDScript.

## On the MacBook Air M2 (8 GB)

`cargo test` at the root builds only the three plain crates. The Godot bindings take about a
minute and a half on a first build, so they are left out unless you ask for `-p we-view`. Dev
builds optimise dependencies so the sim runs at usable speed without `--release`.

Speed check (release, 10,000 walkers, one thread): about 6,400 ticks per second on a cloud x86
box.
