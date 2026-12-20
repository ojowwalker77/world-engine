# Handoff: the soft look and the deed-card game

Where the work on moving the game to a simple, readable look stands, and what comes next.
Written 2026-12-20 for whoever picks it up (a person or another coding agent).

## The goal

The game is a small band of settlers landing on a northern lake shore. The player never steers
anyone directly: they play **deed cards** (light a fire, raise a lean-to, build a drying rack, dig
a store pit...) and watch the band live. A web prototype of the feel ("Shore of deeds", a single
HTML canvas page, its own toy rules) proved the loop is fun. It is now being rebuilt for real in
this engine (the prototype page is in the repo: `docs/shore-of-deeds/index.html`, open it in a
browser):

1. **The look**: drop the heavy path-traced view for a simple, warm, readable, smooth (not
   pixelated) look drawn in code: the "soft view".
2. **The cards**: only the basic deed cards for now, with the card *feel* perfected.
3. **Watching**: zoom, pan, follow a person, thought bubbles, animals going about their lives.
4. **Moments**: an opening cutscene and short cutscenes for big moments, with narration lines
   shown as subtitles now and voiced later.
5. **A map** of the whole land.

## Rules that hold everything

- **The sim is the truth.** A card is a request the engine checks and pays for: real wood from
  the pile, real hours of a crew's time, and a person who knows how. Its effects come from real
  rules, never from numbers made up for the card.
- **Every card ripples.** Beyond its direct effect, each card has coherent knock-on effects
  through the sim: a fire burns wood from the pile every hour (so wood runs out faster), warms
  people near it (their cold goes down), draws people to sit round it at dusk, and keeps animals
  away (they sense it and keep their distance). Build the knock-ons as rules the people's and
  animals' brains *sense*, not as scripts.
- **No scripted living beings.** People and animals act from trained brains. New things in the
  world reach them as new inputs (zero-initialised, so trained brains carry over; never restart
  training).
- **Game, not lab.** Rules must make sense and feel coherent; fun and readability win over
  real-world accuracy.
- **Art is drawn in code.** No image files. Shapes come from the sim's data.
- **Small steps.** Make something small, show a still or a clip, then expand.
- Merge your own PR when CI is green; update the Notion Build status page and Roadmap after each
  merge (see `AGENTS.md`).

## What is built

Branch `claude/project-thread-vhqrjs`, PR #147 (see its body for details).

`crates/we-app/src/soft/` is the soft view:

| file | what it does |
| --- | --- |
| `mod.rs` | `things()` (every tree, bush, reed and rock the sim grew, as upright sprites), `living()` (the band, their camp and the animals at an hour), `uniform()` (sun, light grade by sun height), `still()` (draws one picture off screen), `lineup()` (a review sheet of every person pose, animal gait and camp thing) |
| `ground.rs` | the ground as two GPU textures at 4 texels per 4 m cell: colour (soil, ground plants, heather, snow, softened between cells) and height, water depth, snow, wetness. Water depth comes from the sim's water level against the smoothed ground, so shores follow the land |
| `render.rs` | wgpu: one full-screen ground shader (colour warp so cells never show, mottling, grass blades as you zoom in, forest floor, hill shading, water by depth with shore line, ripples and glints, snow, vignette, day grade), then instanced sprites back to front with soft shadows cast from the sun and wind sway |
| `sprites.rs` | the atlas: plants drawn in code (spruce, pine, birch, broadleaf, willow, bush, heather, rock, reeds; season, turning leaves, snow, heather bloom), packed with people, animals and camp sprites |
| `folk.rs` | people as small jointed side-on figures: every pose of the sim (stand, sit, eat, drink, pick, stoop, fish, crouch, reach, hoe, tend, huddle, lie) plus 8-frame walk and run cycles, with clothes, hair, beards, headcloths, capes and what they carry. Animals (moose, roe deer, mountain hare, wolf; others fall back to a generic body) standing, feeding, lying, walking and running in 8 frames, winter coats and antlers. Camp: hearth (lit or burnt out), 6 flame frames, log piles, store baskets, a hut by roof progress, the boat, the sail tent |
| `paint.rs` | a tiny anti-aliased painter (ellipses, polygons, strokes) the sprites are drawn with |

People, camp and animals are placed by the existing `people_figures::place_people`,
`people_figures::place_camp` and `figures::place`, so the soft view draws exactly what the sim
recorded.

**Status of the graphics: a rough first try, not the look.** The director judged these stills
not good enough and will redo the graphics himself. Treat `soft/` as a disposable starting point:
keep what helps (the sim-data plumbing in `ground.rs`, the placement calls, the offscreen
`still()` path for checking pictures in CI) and throw away the rest freely. Nothing else in the
engine depends on it; it only runs behind `--soft` and `--soft-lineup`.

Not built: the window in the soft look (the window still uses the path tracer), cards,
cutscenes, the map, fire light at night. Work stopped here on 2026-12-20; nothing is half-done
on the branch.

## Run it

On a Mac (Metal, no setup):

```
cargo build --release -p we-app
./target/release/world --sandbox --days 200 --soft --hour 15 --size 1600x1000 --shot out.png
./target/release/world --sandbox --days 200 --soft --hour 15 --zoom 3.5 --at 70,150 --shot forest.png
./target/release/world --sandbox --days 200 --people-fixture --soft --follow --hour 17 --zoom 9 --shot band.png
./target/release/world --soft-lineup lineup.png      # every pose, gait and camp thing
```

`--zoom 1` shows the whole 256 m sandbox; 3.5 to 10 is gameplay distance. `--at X,Z` centres on
metres from the north-west corner; `--follow` centres on the band. `--hour` sets the sun (19.5 is
golden hour). On Linux with no GPU: `apt-get install mesa-vulkan-drivers` and
`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`.

Tests: `cargo test -p we-app`, `cargo clippy --workspace --all-targets`, `cargo fmt --all --check`.
CI's clippy is newer than most local ones (it flags `for i in 0..n` loops that only index), so
iterate with `enumerate()`.

## Next steps, in order

The graphics steps below (1, 5, 6, 7) assume a new look; redo the soft view first if needed.
Steps 2 to 4 (bubbles, deed cards in the sim, card feel) don't depend on how the world is drawn.

1. **The soft window.** A winit + wgpu window that reuses `soft::render::Renderer` (it already
   draws into any target view). Run the world with `world::Growing` and the band with
   `we_play::Session` on threads, as `live.rs` does for the old view. Each frame: interpolate
   people and animals between their hourly spots, pick walk frames from distance moved (not from
   hour flips), rebuild instances, draw. Camera: drag to pan, wheel/pinch to zoom (1 to 10, ease
   towards the target), click a person to follow, a calm clock (one day about 4 minutes, nights
   quicker). Add fire light: a few point lights in the uniform that warm the ground and sprites
   at night, flicker with the flame frames.
2. **Thought bubbles and the person panel.** Hover/click a person: a small bubble of what they
   want (cold, hungry, tired, a card they hold), their name, what they are doing, memories.
3. **The basic deed cards in the sim** (in `we-world`'s people layer and `we-play`): fire,
   lean-to, drying rack, store pit, then weir and grove if wanted. Each is a command in the
   command log (so replays stay exact), checked (crew free, someone who knows how, wood in the
   pile), paid (wood, the crew's hours, their hunger and tiredness), and leaves a real thing in
   the camp with real rules and knock-ons (see the rules above). New sensed inputs for the
   people's and animals' brains, zero-initialised.
4. **The card feel**, ported from the web prototype (artifact "Shore of deeds", functions
   `stepHand`, `stepDrag`, `drawCard`, `talkLayout`, `start`, `finish`): a fanned hand that
   springs, hover tilt and glow, a weighted drag that tilts with velocity, a ghost of the build
   and the crew's names where it would land, a drop with shake and rings, the card burning away
   into a short build montage, a pick of one card from two dealt face down at the dusk fire and
   flipped. Sound: small synth cues. Type: one book serif.
5. **The opening cutscene.** The boat at sea in a storm (dark swell, rain, lightning, the band
   bailing and holding on), the storm passing, the boat coming in to the sandbox beach, the
   people stepping off, the camera easing down into the gameplay angle. The draft narration is in
   `docs/opening-script.md`; show it as subtitles, one line per beat, each with an id so a voice
   recording can be dropped in per line later.
6. **Moment cutscenes.** Letterbox, a slow push in on the place, the chronicle's line as a
   subtitle: first fire, first death, first frost, first snow, a birth, the first winter survived.
   The chronicle (`we_scene::chronicle`) already writes saga-voice lines.
7. **The map.** A whole-land view in the same look (key M or zoom past the farthest): the camp,
   the people as dots, herds, the shore, names of places the band has given.
8. **Retire the path-traced window** once the soft window does everything it did.

## A prompt to start with

> You're continuing the world-engine game in `~/dev/world-engine`. Read `HANDOFF.md` and
> `AGENTS.md` first, then `crates/we-app/src/soft/`. Build step 1 of "Next steps": a window that
> draws the running world in the soft view, with the band living by their brain
> (`--brain people.bin`), people and animals moving smoothly between hours, walk cycles from
> distance moved, pan, zoom and follow. Keep the sim as the truth, draw everything in code, and
> work in small steps: show me a short clip first. Merge when CI is green.
