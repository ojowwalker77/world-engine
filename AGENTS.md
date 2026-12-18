# Notes for agents

This file is read by every coding agent that works here (Codex reads `AGENTS.md`, Claude reads
`CLAUDE.md`, which points here). See `README.md` for how the engine works.

## Visual work

How the world looks lives in `godot/corner/` (the look target: one small corner pushed toward
finished art) and `godot/valley/` (the whole patch), plus `crates/we-scene` (what a view draws
from the sim). Change the look there.

Rules for any change to how something looks:

- **Art is drawn in code.** No textures, images, meshes or other asset files. Shapes, colours and
  light come from shaders and scene code.
- **Everything emerges from the sim.** The scene decides only how sim output looks: rock type,
  height, slope, water, soil, plant cover, weather, day of year. Never hand-place or invent a
  feature (a cliff, a pond, a tree, a colour patch) that the sim didn't produce. If something
  should look different, find the real input that drives it.
- **It must run on a MacBook Air M2 with 8 GB.** Compare frame times before and after with
  `--bench 20`, and say what changed in the PR.
- **One look per change.** Small, focused branches.

## Run and capture

```
./scripts/valley.sh --corner                                  # build the bridge, open the corner
./scripts/valley.sh --corner -- --capture shots               # save stills to shots/ and quit
./scripts/valley.sh --corner -- --seed 11 --day 200 --capture shots
./scripts/valley.sh --corner -- --bench 20                    # frame times
./scripts/valley.sh --run                                     # the whole patch
cargo test                                                    # must pass before a PR
```

Capture the same views before and after a change, so the two can be compared side by side.

## Proposing a look in Studio

The director judges every look change by eye in Director Studio (`../director-studio`, its
`CLAUDE.md` has the details). The review comes after the merge: never wait for it.

1. Work on a branch (`codex/<topic>` for Codex, `claude/<topic>` for Claude), push it and open a
   draft PR. **Merge it as soon as CI is green**, without waiting for Studio.
2. Send the shots:
   `node ../director-studio/bin/studio.js propose <model> before.png after.png --slot look --change <PR link> --note "<what changed, in plain words>" --by codex`
   (use `--by claude` for Claude). Model ids look like `rock:granite`, `plant:oak`; list them
   with `node ../director-studio/bin/studio.js list`. Use `--slot shader` or `--slot camera` when
   that fits better.
3. Check `node ../director-studio/bin/studio.js status <proposal> --json`:
   - `changes`: read the note, make the tweaks in a new PR (merge it once green), and send a new
     round with `studio.js revise <proposal> new.png --note "<what you changed>"`.
   - `approved`: `studio.js done <request> --how "<PR link>"`.
   - `rejected`: undo the change in a new PR (merge it once green).
4. **Never hold a PR for Studio.** The director decided (2026-12-18): merge whenever tests pass,
   review the look afterwards, ask for changes in a new PR.

## Writing

Commits, PRs and code comments describe the work in this repo's own terms, in plain words.
