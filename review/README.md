# A summer pond

Seed 3, day 540, July. The 48 m patch starts at cell (53, 48). The pool is standing water on alluvium. The stones follow the bank and bed. The oak and willow stands, shrubs, reeds and meadow all come from the same simulation in both views.

| View | Original | Painted |
| --- | --- | --- |
| Pond | ![Pond before](pond-before.png) | ![Pond after](pond-after.png) |
| Bank | ![Bank before](bank-before.png) | ![Bank after](bank-after.png) |
| Close | ![Detail before](detail-before.png) | ![Detail after](detail-after.png) |

[View the first painted pass for comparison](https://github.com/ojowwalker77/world-engine/tree/6411acaec39f4e66d6ba866e4078b309e1901300/review)

Run the study with

```sh
./scripts/valley.sh --corner -- --painted --seed 3 --day 540 --at 53,48
```

Append `--capture shots` to save the views. The pond is `corner-turned.png`. Remove `--painted` for the original renderer.
