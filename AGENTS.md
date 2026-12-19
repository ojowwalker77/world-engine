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

## Merging and reporting

There are no approvals. The director decided: just do the work, merge when tests pass, and report
the result. When he wants changes, he asks.

1. Work on a branch (`codex/<topic>` for Codex, `claude/<topic>` for Claude), push it and open a
   draft PR. **Merge it as soon as CI is green.**
2. Put the before and after shots (or clips) in the PR body, with a line on what changed in plain
   words. That PR is the record of the change.
3. Once it merges, update the project's Build status page in Notion
   (https://app.notion.com/p/43b4214fbdb98102a98ff4c361e6bdf9): move the item from in review to
   built, change the numbers, and change the date at the top. Plain words, no tables. If you
   can't reach Notion, say so in the PR so the next agent who can does it.
4. When the director asks for changes, make them in a new PR and merge it once green.

The old Director Studio app is retired: don't add shots or notes to it.

## Writing

Commits, PRs and code comments describe the work in this repo's own terms, in plain words.
