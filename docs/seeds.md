> Superseded: these seeds are for the older Rift Coast setting. The game now uses the designed
> northern sandbox (`--sandbox`). See `HANDOFF.md`.

# Candidate seeds

The game will use one world seed. These five came out on top of a survey of seeds 1 to 150 on
the rift floor (136 x 136 cells), each grown and then run 3 years headless:

```
cargo run --release -p we-headless -- --rift-floor --land 136 --seeds 1..150 --years 3 --survey seeds --jobs 3
```

Every seed shares the rift floor's shape (scarp to the west, floor to the east); the seed changes
the details. Scores are ranks within the 150 (batch median 50), so they compare seeds, nothing
more. Two families stand out: a small soda lake that dries to a white crust (24, 103) and a
fresh lake that lasts all year (85, 106, 76).

| rank | seed | total | what stands out |
|---|---|---|---|
| 1 | 24 | 72 | soda lake that dries to crust; most kinds of place; hardest dry season (88% of drinkable water gone), 77 drought days a year |
| 2 | 85 | 69 | most varied relief of the batch (55 m, 23 m drop at the scarp); fresh lake all year; 4 camp places; all 17 animal species |
| 3 | 106 | 68 | big fresh lake and 10 spring groups (most seeds have none) |
| 4 | 103 | 67 | soda lake that dries; tallest scarp drop (24 m); most flat ground near water |
| 5 | 76 | 67 | richest life (5 soil kinds, plant cover well shared); fresh lake with a small island; only 22 drought days a year |

Open one in the corner:

```
./scripts/valley.sh --corner -- --rift-floor --seed 24
./scripts/valley.sh --corner -- --rift-floor --seed 85 --capture shots
```

The full numbers for each seed come from the survey command above (`survey.md`, `survey.json`,
and maps of the top five in `seed-N/`).
