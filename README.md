# world-engine

> **New here? Read `HANDOFF.md` and the top of `AGENTS.md` first.** The game built on this
> engine is now *Shore of deeds*, a deed-card game about a band of settlers on a northern shore
> (playable reference: `docs/shore-of-deeds/index.html`). This README describes the engine; parts
> about Godot views, the path-traced window and the Rift Coast setting are older directions.

A deterministic world simulation core. The engine simulates the world; anything built on it is
a thin layer of plugins on top. Dependencies point down only: a layer on top imports the engine,
the engine never imports it.

## Layout

```
crates/
  we-core/      time and ticks, stable ids, seeded random streams, commands, log, replay, hashes
  we-world/     shared world plugins: `land` (rock, relief, streams, climate), `weather`, `life` (plants, animals, people's bodies), and `drift`, placeholder walkers
  we-know/      know-how held only in people's heads: learned by doing, watching and being taught, lost with its last holder
  we-headless/  zero-player runner: no game, no graphics; replay tests live here
  we-scene/     what a view draws: per-cell heights and colours, a day-by-day history to scrub
  we-sound/     which recordings play and how, mixed from the ground under them (rules in data/sounds.json)
  we-app/       the world in its own window, drawn with wgpu (no Godot): `world`, or `world --shot out.png` for a still
  we-view/      Godot bridge (gdext): `ValleyView` and `WorldView` nodes, sim on its own thread
godot/        Godot project: the land in 3D (valley/), the bridge in addons/world_engine/ (library in bin/)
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
layers below it. The default is a small patch, about 500 m across (128 x 128 cells of 4 m): a
stretch of a valley floor with a brook running through it, low rises either side capped with
limestone, and side gullies. Enough ground for a few people to know every rock of it. The patch
is part of a longer valley, so its brook comes in at the north edge carrying the water of 300 ha
upstream (`upstream_ha`). Bigger presets are kept for later: a 2.5 km valley of 20 m cells
(`LandConfig::valley()`, `--valley`) and a Rift Coast region (`LandConfig::rift_coast()`, `--rift`).

1. **Rock column.** Limestone caprock over a shale band over sandstone over granite, thicknesses
   varying and dipping gently east (plus a basalt volcano on the Rift Coast).
2. **Shape.** The template sets the broad form. Valley: two ridges and a winding floor tilting
   south, the stream leaving at the south edge, a small fault crossing it. Rift Coast: sea on
   the west, an upland rising to a wobbly fault, a sinking rift floor, a far shoulder.
3. **Carve.** Rounds of lifting and river erosion (implicit stream power, Braun and Willett
   2013): every cell drains to its steepest lower neighbour, streams cut in proportion to the
   square root of the area upstream and to how soft the rock is, steep slopes slump down to what
   their rock holds, and hollows slowly fill with sediment. Water only gathers into a cutting
   channel once it drains about 2,000 m²; above that, soil creep rounds the slopes off (this
   matters at 4 m cells and vanishes at 20 m and up). Cuts expose the layers below and
   hard limestone keeps cliffs.
4. **Floodplain.** Ground standing only a little above its nearest stream (more for bigger
   streams) is covered with alluvium.
5. **Climate.** Yearly mean temperature (latitude, 6.5 C per km of height, distance from the
   sea), the summer-winter swing, rain carried by a west wind (more where it climbs, a shadow
   behind ridges), how much falls in winter, potential evaporation and day length per month.
6. **Water.** Each month, rain less what evaporates (Turc-Pike) either runs off or soaks in,
   depending on the rock. Groundwater follows the slope through rock that lets it pass and comes
   up as a spring where it meets rock that does not, or a fault; where it reaches a stream it
   feeds it from below. Streams carry it all downhill month by month, so some stop in the dry
   months. Hollows fill until evaporation matches the inflow: full ponds spill on, the rest have
   no outlet and turn to salt lakes and salt flats. Marsh forms on flat ground with the water
   table at the surface.
7. **Soil.** Depth from how fast the rock weathers (warmth, rain) against how fast slopes shed
   it; bare rock on cliffs. Clay and sand from the rock, sorted by water. Humus from what the
   climate would grow and how slowly it rots (peat where it never dries). pH from the rock less
   leaching by rain. Salt where water cannot leave. Fertility from all of these, refreshed on
   floodplains.
8. **Deposits.** Flint in limestone, potter's clay in shale and wet clay ground, salt crusts,
   copper on faults through granite or basalt, obsidian at the vent, tin in streams below
   granite.

Each cell keeps its height (cm), surface rock, sediment (cm), flags (sea, fault, volcano,
outlet, inlet), climate, water, soil and deposits. The patch or valley builds in about 0.3 s, a 256 x 256 Rift Coast in about 1.4 s.
`--map DIR` on the headless runner writes `relief.png`, `rock.png`, `rain.png`, `heat.png`, `water.png` and `soil.png` (and `plants.png`).

Land generation uses `f64` but only `+ - * /` and `sqrt`, which IEEE 754 rounds identically on
every machine; no `sin`, `exp` or `powf`. Loops run in fixed order with nothing summed in
parallel, and the results are stored as integers.

## Weather, fire and hazards

`WeatherPlugin` (needs the land) plays the climate out one day at a time; a day is 24 ticks by
default, a year 12 months of 30 days. Each day: whether it rains (a two-state chain, so wet days
come in spells, with about one wet day per 9 mm of the month's rain), how much (exponential
draw), the temperature (month mean plus a drifting anomaly), the wind (mostly from the west,
strong in storms) and whether a storm breaks (summer heat, winter fronts, the odd dry
thunderstorm). Whole half years run wet or dry as well, each drawn on 1 January and 1 July and
carrying a little into the next, so a year's rain varies about as much as at real dry-country
stations (20-40%; days with no memory past yesterday sum to years all alike). From those: dry spells and drought (90-day rain against normal), fire danger,
lightning that lights dry ground, fires that spread downwind and uphill and grow back, floods
when a heavy day lifts the streams over low ground, landslides of soaked soil on steep slopes,
and about one felt earthquake on the fault every 50 years. Today's values and events are in the
`Weather` resource; `WeatherBias` lets a game shift rain, storm chance, wind, temperature and
fire spread.

Fire burns the `Fuel` on each cell. Plants write it as they grow and dry; without them it is the
land's standing cover. A fire runs through the day and mostly dies down overnight, carrying on
into the next day only when the danger is high; thin fuel barely carries it. On the patch, about
a tenth of the ground burns in an average year, with a big fire every ten years or so.

## Plants

`PlantsPlugin` (needs the land and the weather) grows 27 kinds. Seven are the cool-country
grass, scrub, oak and willow plus common reed and two tropical trees; twenty more are the plants
of an East African rift floor:

- **Ground:** red oat grass (*Themeda*), star grass (*Cynodon*), guinea grass, wire grass
  (*Aristida*), salt grass (*Sporobolus spicatus*), lakeshore sedge, papyrus, sodom apple.
- **Bushes:** leleshwa (*Tarchonanthus*), croton, toothbrush bush (*Salvadora*), raisin bush
  (*Grewia*), aloe, bowstring hemp (*Sansevieria*).
- **Trees:** umbrella thorn, fever tree, whistling thorn, myrrh (*Commiphora*), candelabra
  (*Euphorbia*), doum palm, sycamore fig, desert date (*Balanites*).

Each cell holds how much of it each kind covers. Nothing is placed: a kind spreads from its
neighbours' seed (and a thin rain of seed from beyond the map, only of the kinds of the land's
latitude belt) and grows wherever its needs are met.

- **Water.** Each cell has a root-zone bucket sized by soil depth and texture. The day's rain
  fills it; the sun and the plants on it draw it down; a shallow water table wicks up into it.
  Deep roots drink from the water table itself; some kinds (doum palm, fig, toothbrush bush,
  fever tree, reeds) live only where it is shallow.
- **Warmth.** Nothing grows under 5 C; growth stalls in great heat. Each kind also has the
  yearly mean temperature it does best in, so lowland palms stay off cool ground and highland
  bushes off hot.
- **Soil.** Too thin for a kind's roots, poor or salty ground holds it back, each kind by how
  hungry it is for a rich soil and how much salt it shrugs off. Black cracking clay suits
  whistling thorn and the grasses and tears most tree roots. Standing water drowns all but
  the kinds that stand in it (sedge a few centimetres, reeds a metre, papyrus more).
- **Light.** Three layers: canopy shades bushes, both shade the ground. Kinds in one layer share
  its room, and within a layer the taller kinds shade the shorter.
- **Change.** Grasses cure gold in the dry season and green again with the rain. The tufts live
  on from year to year, but their leaf (`Plants::stand`) is grown anew each wet season from the
  water the soil takes in (less the first that the bare top gives back to the air), cropped by grazers, burnt by fire and weathered away while cured, so
  a dry year stands thin and feeds thin fires. Succulents (candelabra, aloe, bowstring hemp)
  open their pores only at night and draw about a fifth of the water an ordinary leaf does. Some trees drop
  their leaves in the cold, others in a long drought. Fire burns each kind back by how well it
  survives, cured grass fuelling it by how much of it stands; young trees die in it until they
  outgrow the grass. Gales throw some tall trees. Trees arrive one sapling at a time.
- **Food.** Each kind has a taste to animals, crude protein and digestibility (green and dry),
  standing dry matter, and how much of a bite it keeps. `Plants::food(cell, mouth, reach)` says
  what a grazer or browser finds on a cell and how good it is; `Plants::eat` takes it, each kind
  by what it offered. Grazing so falls on the sweet tussocks and makes room for runner grass and
  for what nothing eats.

A new world starts bare and is grown for `spin_up_years` (default 60) on the climate's average
year, so it opens on plants that belong there. The kinds are a table of traits (`TRAITS`), one
row each, with the facts behind each in its doc comment. `--map DIR` also writes `plants.png`;
`--plants YEARS` sets the spin-up.

The Godot view (`ValleyView`) gives a renderer the sim's facts and nothing more:
`get_plant_kinds()` (layer, full size, leaf habit, curing, water, salt, fire), `get_cover(day,
kind)` and `get_age(day, kind)` per cell, `get_plant_size(kind, age)`, `get_leaves(day)`,
`get_stands(day, kind)` (the commonest bush and tree per cell) and the ground's greenness in
`get_frame`.

## Animals

`AnimalsPlugin` (`we_world::life::animals`, needs the land and the plants) keeps every animal on
the land as one body: species, sex, age, weight (growing from birth weight to grown), food in
the body (days of its needs), water (days before thirst kills it), sleep owed, and whether it
carries young. Twenty-three kinds for now, each a row of field numbers in `species.rs` (weight,
speed, group size, what it eats and how much, how often it drinks, when it is about, how far it
sees, smells and hears, how it hunts and how often that works, when it breeds and how long it
lives), sources named there:

- **herd prey**: zebra, wildebeest, buffalo, Grant's gazelle, impala, giraffe, warthog
- **megaherbivores**: elephant (breaks grown trees), hippo (needs a pool a metre deep)
- **hunters**: lion, leopard (hauls kills up trees), cheetah, wild dog, spotted hyena
  (eats bone), black-backed jackal
- **primates**: olive baboon (sleeps in tall trees or on cliffs)
- **birds**: white-backed vulture, lesser flamingo (filters the bloom of salt and soda water)
- **water**: Nile crocodile (lies in water a metre deep, eats fish and takes drinkers at the
  edge)
- **the north**: moose (browses up to 3 m, pants from 14 °C), roe deer, mountain hare, wolf
  (runs prey down; moose calves first)

Each kind lives wild only in its belt and between its latitudes, so a rift land sees only the
savanna kinds and the north shore only the northern ones.

Kinds in one group share one way of deciding. The northern kinds live by trained brains
(`minds.rs`, below); the rest still by a few plain rules each group reads its members' needs
into: run, drink, eat at a kill, hunt, feed, rest. The land is a corner of a much larger country, so animals come in across the edge in
groups at the rate the country carries them (savanna plant-eater weight from the rain, Coe et
al. 1976; northern plant-eaters from field counts per km², moose 1.3 as in south-east and middle
Norway, Lavsund et al. 2003; hunter weight from the prey, Carbone and Gittleman 2002, with
wolves checked against Fuller 1989's packs per moose and deer), stay hours to days and go out again.
Nothing appears in place; what is born here is born to a mother who walked in.

- **Bodies.** Every hour burns food and water (more running, in the heat, carrying or suckling
  young) and adds sleep owed while awake. Out of food it starves, out of water it dies of
  thirst; age, fire, hunters and prey that fights back kill too. Each death leaves a carcass.
- **Moving** (`body.rs`). Each walking animal has a body with its own heading and speed. What
  drives it (the group's rules, or the animal's brain) asks only for a direction and a
  gait; the body does what a real one could: gaits change where real animals change them (walk
  to trot at a Froude number of 0.5, trot to gallop at 1.53 × kg^0.24 m/s), speeding up is held
  by grip and muscle power, turns by grip at speed, braking by the kind, top speeds come from
  collared wild animals where they exist (Wilson et al. 2018), and every metre is paid for
  (Taylor et al. 1982) out of a day's field metabolic rate (Nagy et al. 1999). Members walk the
  way their group went to their own spot, round ground they cannot cross; a group is where its
  members are and leaves over the edge only once they have walked there. Birds still fly
  straight. `we-headless --bodies` prints what each body can do.
- **Eating.** Each animal eats from the plants under its own feet: grass cropped, shoots browsed
  back (saplings set back, grown trees only by elephants), small things found in cover; green
  food gives water too. Group members spread over their own ground, so the weak go short first.
- **Brains** (`brain.rs`, `think.rs`, `minds.rs`). Moose, roe deer and mountain hare share the
  herd prey brain, wolves the hunter brain (trained weights in `crates/we-world/brains/`). Each
  animal carries its own copy and chooses every 20 s (every 4 s while a hunter and prey are
  near) from what it can sense (`think::encode`: the nearest others it can see, food above
  the snow, water in sight, slope, cover, its own body, the light, the snow and the time of
  year), and its body does the rest under the same rules as above. A wolf kills when its body
  reaches prey and the prey does not get away; an animal that walks over the edge has gone on
  into the country. Nothing tells a brain where to go. `we-headless --rules` runs the world
  with every kind on the plain rules, `--brains DIR` with other brains. Brains are trained
  headless by `we-train` (`--map sandbox --months 0,3,6,9` lives through every season); a
  brain saved before a sense was added still loads, with nothing drawn from the new sense, so
  training always carries on from the last brain.
- **Senses.** `senses::Senses::around` is the only way an animal learns of others: sight (range by
  size, dark, haze; shrubs and crowns thin it, higher ground blocks it, tall grass hides what
  is lower than it), smell downwind only (carcasses stronger with age), sound (chases, kills,
  hyenas at a carcass and a lion's roar carry far).
- **Hunting.** A hunter picks the likeliest prey it senses (young, weak, old, near, not one that
  fights), creeps or trots up and makes its rush. Whether it kills starts from its field rate
  and is tilted by labelled `Stat` modifiers: seen coming, cover, dark, pack, young, weak, old,
  fights back, herd stands, mother guards. Prey that senses a hunter coming runs.
- **Carcasses.** Rot by the hour (faster in heat); the strongest group at one eats and the rest
  wait or go (lions hold off a few hyenas, a big clan takes it); vultures soaring by day spot
  them from beyond the edge and drop in; leopards cache theirs in trees.
- **Life cycle.** Mothers conceive in their season (any month, the rains, or set months: the
  October rut of moose, the July-August rut of roe deer) when in condition, carry for their kind's
  gestation, bear a litter, suckle (paying for the milk) and space births as their kind does.
  A female walks in somewhere in that round: carrying, or some time after her last young.
- **Fields** (`fields.rs`): life too small and many to follow one by one, kept per cell.
  Algae bloom in any water, most in salt and soda water, none past 200 g/L. Fish of five kinds
  (`fish.rs`: tilapia in the tropics; brown trout, Arctic char, perch and pike in the north)
  live in water deep enough for them, warm enough to grow in and not too warm, no saltier than
  40 g/L, and in winter only with enough water left under the ice (running water keeps its
  fish). Each adds young only in a year it found its spawning ground (trout: stream gravel;
  char: lake bottom deeper than the ice; perch: warm shallows; pike: weedy edges); each grows
  toward what the water holds of its own kind, deep water keeps a cool bottom layer through the
  summer, and pike eat the others. Fish swim to the next water, flee water that turns bad and come in only along
  streams from beyond the edge; with nowhere to go they die stranded. A lake too shallow for
  the winter ice keeps only the trout in its brook; a deep one holds all four. Termite colonies (tropical lands only) hold deep, drained ground that is neither sand nor heavy clay, spread from their
  neighbours' swarms, drown in floods and eat dead grass in the dry months; jackals and baboons
  dig them out. Crocodiles come only where deep water holds fish, flamingos only where salt water
  blooms. On the rift floor test map (seed 3) deep water lasts only in some wet seasons, so a
  crocodile comes now and then, and no water turns salty enough for flamingos.

Events (`animals_arrived`, `animals_left`, `animal_born`, `animal_died` with a cause, `hunt`)
feed the balance report through `tally()`. `AnimalBias.arrivals` is what a game pushes.
For views, `ValleyView.get_animals(day, hour)` gives every animal (position, heading, species,
what it is doing, size, condition, sex, carrying, id, group, speed, weight; documented on the
function), `get_carcasses(day, hour)` the carcasses, and `animal_species()`, `animal_doings()`,
`animal_traits(name)` the names and body sizes to draw them by.

`cargo test --release -p we-world balance -- --ignored --nocapture` runs three years and prints,
per species, how many are on the land against what the country carries, body condition, how
the time is spent, deaths by cause and hunts by hunter and prey (`PUSH=9000` brings ten times the
animals, `YEARS=N`).

## People

`we_world::life::people` holds human bodies, and nothing that decides for them. A body
(`people::Body`) is told what it is doing (`Act`: sleep, sit, walk, carry, heavy work, run,
swim), is given food and water, and is put in the air or water the world has there
(`Exposure`: air, wind, rain, water, a fire's heat, the clothes it wears). It then does what a
real body does over that time, in steps of six minutes:

- Food. Resting burn by Schofield's equations (sex, age, weight); each act a multiple of it
  (FAO/WHO/UNU 2004). Stores: about 500 g of sugar, then fat and lean tissue split as Forbes
  found, so a lean body loses muscle sooner. Total fasting with water kills in about 45-75 days.
- Water. Breath (more in cold, dry air and in work), skin, sweat and the least urine; burning
  food gives a little back. Collapse past 10% of weight lost, death at 15%.
- Warmth. Heat from the core through tissue, clothes (clo) and the air's own layer; wind and wet
  thin the clothes; the skin's vessels close, then it shivers (up to 2.5 times resting), then
  the core falls. Confused below 34 °C, unconscious below 30, dead at 25; heat stroke at 42.5.
  Water pulls heat about 25 times faster than air (US Coast Guard survival tables).
- Sleep. Pressure rises awake and falls asleep (Borbély's two-process model), gated by the body
  clock: lying down to sleep it drops off once tired enough, wakes once rested, and past about a
  day and a half awake it falls asleep where it stands.

It tells whatever drives it what it feels (`Feel`: hunger, thirst, cold, heat, sleepiness, wet,
full, weak) and how much of its strength it has (`Body::capacity`). How one person differs from
another is `people::Build`, a few multipliers filled at birth (size, metabolism, cold
insulation, shivering, sweating, fat storage, sleep need, body-clock timing); the body reads it
and never writes it.

A life runs a day at a time (`Body::day`, `people::life`): a child grows toward the height
of its age (WHO to two, then pre-industrial Norwegian children; men about 172 cm, women 160 cm
by 20) only while fed, so a hungry child is stunted; a girl comes of age once tall and fat
enough (about 15-16, as in 1840s Norway); a woman who lies with a man may conceive, as often
as her age, her fat and her nursing allow; pregnancy runs 266 days, may be lost, and births
can kill the mother (about 1 in 100); a sickness the world exposes the body to takes hold as
far as past illnesses leave it open, and kills as far as frailty (babies, the old), hunger and
cold make it vulnerable; past 30 frailty doubles about every 8 years. The world says who lies
with whom, who is near the sick and when a child is weaned; the body answers. Life-course
make-up (growth, ageing, immunity, fertility, strength, endurance) is in `Build` too.

`we-headless --north-shore --land 48 --people DIR [--check]` lives a man and a woman through a
year of the land's own weather by a fixed lab routine (fed, dressed for each hour, working out
of doors, sleeping in an unheated shelter), plus the coldest night out and a fall into the lake,
and follows 10,000 births to death a day at a time, kept fed and warm, against forager and
pre-industrial life tables (`people.rs`).

## Know-how

`we-know` keeps what people know how to do (fire, wood, fishing, planting) in their heads and
nowhere else. Each person has a level in each craft. It grows by doing (a grown person keeps a
fire and works one trade; how good they can get depends on a gift for it and diligence), by
watching the best hand (only the gist), and by being taught as a child by a parent who knows,
or a little by the band's best if neither does. Crafts a grown person stops doing fade. When the
last person who knows a craft dies, the band has lost it; someone may work it out again alone,
rarely. A craft held well for 45 years without a break is a tradition, and a master of a trade
whose family has mastered it three generations in a row can be put forward to lead.

For now it rides on the stand-in band from `we-genes`; wiring it into living bodies comes next.
`cargo run -p we-know --release -- --report DIR` lives 11 founders for 150 years on 400 seeds,
with know-how passed on three ways (not at all, by watching, by watching and teaching).

## Determinism rules

- **Commands are the only way in.** `sim.submit(...)` queues a command; the engine stamps the
  tick, logs it, and puts game commands in `Inbox<G>` for that tick's input phase. A game defines
  its own command type `G`; the engine only wraps it.
- **Seed + log = the same world.** `CommandLog` saves to a small binary file (`postcard`);
  `sim.replay(&log)` checks the seed and plugin list, then reruns it.
- **One random stream per plugin**, derived from the world seed and the plugin's name, so adding
  a plugin never shifts anyone else's dice. The generator (xoshiro256\*\*) lives in this repo so a
  crate update can never change it; a golden test pins its output.
- **Dice.** `SimBuilder::new(seed).dice(n)` rolls other dice on the same land: the land is grown
  from the world seed alone (`SimApp::fixed_stream`), every other stream from the seed and the
  dice (`SimApp::stream`). Dice 0 is the world built without dice. The log keeps the dice, and a
  replay with other dice is refused. `we-headless --dice N` runs one; `--spread DIR --runs N`
  lives the land N times and says whether the worlds come out too alike, too far apart, or as
  far apart as real dry savannas (`spread.rs`; nightly in CI, ten runs of twenty years).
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
cargo run --release -p we-headless -- --seed 1 --ticks 24 --sound sounds  # how footsteps mix here
cargo run --release -p we-headless -- --seed 3 --ticks 0 --map maps   # pictures
cargo run --release -p we-headless -- --rift-floor --land 136 --years 30 --report out --check  # balance report
cargo run --release -p we-headless -- --rift-floor --land 136 --seeds 1..300 --years 3 --survey seeds --jobs 3  # rank seeds
cargo run --release -p we-headless -- --rift-floor --land 136 --seed 85 --runs 10 --years 20 --spread spread --jobs 4  # how different the worlds turn out
cargo build -p we-view                       # the Godot extension (slow first build)
```

### The balance report and sim health

`--report DIR --years N` runs the whole world (land, weather, plants, fire, animals) for N years
with nothing watching and writes `DIR/index.html` (charts, warnings, checks), `report.md` (the
same in text), `data.json` (every monthly number) and plant cover maps for the first and last
day. It records, month by month: cover of every plant kind, animals of every species on the
land against what the country around carries, food standing and eaten, rain, temperature,
drought, burned ground, drinkable water and every weather and animal event; and, by year, what
came, left, was born or died and why. Kinds and species come from the traits tables, and counts
from each event's `tally()` (`we_world::life::tally`), so new ones appear with no change here.

It warns in plain words when a kind never takes hold, dies out, takes over, swings wildly or has
not settled, when a species is never seen, crowds the land, is gone or breeds faster than its mothers could, when animals
eat most of the food, when there is no fire on grassland, and when a month has no water to drink.

`we-headless/src/health.rs` holds the run against the real world, each check with its source:
rain against the climate, days in drought, lightning per km², share of land burned a year,
woody cover against the rain's cap, grass per mm of rain, plant-eater weight against the rain,
and that every animal and every tonne eaten is accounted for. `--check` fails the run on any
check out of range that is not in `health::KNOWN` (each known failure names its fix, and a
known one that starts to pass fails too, so the list stays honest). CI runs 20 years of the
rift floor this way and keeps the report as an artifact.

```
cargo run --release -p we-headless -- --rift-floor --land 136 --seed 3 --years 30 --report out --check
```

About a year a second on the 136-cell rift floor.

To see what one link does, run the same seed again with it cut and compare the two reports:
`--cut animals` (no group comes in, so nothing grazes, browses or hunts), `--cut fire` (fire
never spreads and no front comes in), `--cut nutrients` (dung, carcasses and ash give
nothing back to the soil) or `--cut deadwood` (dead trees and bushes vanish instead of lying to
rot, burn and feed termites) or `--cut seeds` (the seed animals swallow with fruit never comes
out alive). The plants' spin-up keeps every link; the cut starts on the first
day.

```
cargo run --release -p we-headless -- --rift-floor --land 136 --seed 85 --years 20 --report cut --cut fire
```

The headless runner's `--drifters` flag is plugin config, not part of the log yet; pass the same
value when replaying. Plugin config will move into data packs.

## The land in 3D (Godot)

`godot/` is a Godot 4.6+ project that draws the land: one flat-topped column per cell, coloured
by soil and rock, rendered small (about 640 x 360) and blown up with hard pixels, from an
orthographic camera snapped to whole pixels, with stepped zoom, banded light, ledge outlines and
a tilt-shift blur. The `ValleyView` node runs the land and weather on a thread and records every
day, so the timeline can be played and scrubbed; `we-scene` turns the land and each recorded day
into what the view draws (heights, colours, and a small per-cell texture of cover, water, fire
and greenness). Scrub and trees stand on the ground as simple low-poly shapes, one per cell they
cover, sized by how much of it they cover and scorched after a fire.

`we_scene::chronicle` writes a short chronicle of the people from the recorded days, a few plain
lines on a day when something happened (the landing, deaths, births, the first fire and roof,
sowing and reaping, hunger and cold, the first frost and snow, wolves near the camp) and nothing on
a quiet one. Each person gets an Old Norse given name from their id and the seed. Wording varies
with the seed and the day, so a world always reads the same.

```
./scripts/valley.sh          # build the bridge (release) and copy it into godot/addons/
./scripts/valley.sh --run    # open the whole-valley timeline for the same world
```

Keys: Space play/pause, 1-4 speed, Q/E turn the view, mouse wheel or +/- zoom, drag to pan,
Home recentre, End jump to the newest day. `-- --seed N` after the Godot command picks a world.

### Seed 85 on the Rift floor

The project opens on the southern shore of the lake in Seed 85. The desktop and
mobile views share the same 136 × 136 simulation. The initial camera looks across
the shore from the 48 m patch starting at cell (67, 105). This is a camera bookmark.
The simulation supplies the water, terrain and plant stands for the current day.

```sh
./scripts/valley.sh --corner
./scripts/valley.sh --corner -- --capture shots
./scripts/valley.sh --corner -- --scarp --capture scarp
```

Press V to visit the fault scarp or return to the lake, Q/E to turn, and drag or
use WASD to pan. Zoom with the wheel or +/-. Use [ and ] to change days, T to
step the hour, F to show detailed readings, H for settings and G for the grade.

The painted view draws tapered branches, foliage, grass, stones and water in code.
For development, pass `--classic` to compare the voxel view or `--patch` for the
earlier stream patch. The land editor is available with `--land-tools`. After
`--`, use `--seed N` to inspect other worlds, `--day N` to pick a day or
`--bench SECONDS` to pan with vsync off and print frame times.

The land's real inputs can be changed too, and everything else follows from the land rules:
`--relief M` (metres of rise the land is lifted to), `--rain MM` (a year's rain from the west),
`--latitude DEG`, `--coast KM` (distance to the sea), `--upstream HA` (land draining into the
patch from above; 0 for none), `--erodibility PCT` (how easily water cuts rock, percent of
normal). Rock and soil colours, stream beds wet or dry, marsh and plant cover all come from the
sim. Gentle corners are drawn up to 2x their height so ledges read; steep ones are drawn true to
height with taller ledges. With `--capture`, `emerged.json` records the inputs and what came out
(climate, rock shares, water, cover).

### On an iPhone or iPad

On a phone or tablet the project opens the corner. One finger drags the ground, two fingers
pinch to zoom and twist to turn the view a quarter, a double tap jumps to the next weather event
and a three-finger tap shows the frame rate (`godot/corner/touch.gd`). Nothing is drawn over the
land on a phone: the text and settings stay on the desktop. Quakes, lightning
strikes and floods playing in the corner are felt as vibration. `-- --touch` adds the same
controls on a computer. The phone uses the same Compatibility renderer (OpenGL ES 3) as the
desktop, so it looks the same.

```
./scripts/ios.sh             # on a Mac with Xcode and Godot 4.8 + its iOS export template
```

This builds the bridge for `aarch64-apple-ios`, draws the app icon in code and writes the Xcode
project to `build/ios/`. CI does the same on every PR and keeps the zipped project as the
`world-engine-ios-xcode` artifact. To put it on a phone: open `build/ios/world-engine.xcodeproj`
in Xcode, choose your team (a free Apple ID works) under Signing & Capabilities, plug in the phone
with Developer Mode on, pick it as the destination and press Run.

The older `WorldView` node (placeholder walkers) is still there: read `get_tick()`,
`get_state_hash()` and `get_cells()` from GDScript.

## On the MacBook Air M2 (8 GB)

`cargo test` at the root builds only the three plain crates. The Godot bindings take about a
minute and a half on a first build, so they are left out unless you ask for `-p we-view`. Dev
builds optimise dependencies so the sim runs at usable speed without `--release`.

Speed check (release, 10,000 walkers, one thread): about 6,400 ticks per second on a cloud x86
box.

## License

MIT, see `LICENSE`.
