# Seed 85 · Rift floor

The lake and the fault scarp are on the same 136 × 136 map on day 540. The comparison tables use the same simulation inputs and camera positions in each row. The number and arrangement of individual plants can vary because the renderers sample each stand differently.

## Lake and woodland beyond the opening view

![Comparison at wide zoom and after panning](landscape/comparison.jpg)

Each pair uses the same day, zoom, position and direction. The right column carries the shoreline, branches and meadow beyond the detailed patch. The central lake and the outer water now share the day's lighting.

| View | Previous | Updated |
| --- | --- | --- |
| Opening | [Before](landscape/start-before.png) | [After](landscape/start-after.png) |
| Widest zoom | [Before](landscape/wide-before.png) | [After](landscape/wide-after.png) |
| Quarter turn | [Before](landscape/bank-before.png) | [After](landscape/bank-after.png) |
| 18 m across the bank | [Before](landscape/edge-before.png) | [After](landscape/edge-after.png) |
| Western fault | [Before](landscape/fault-before.png) | [After](landscape/fault-after.png) |

![The same camera through four hours of the day](landscape/day.jpg)

[Low-light comparison and moonlit view](landscape/night.jpg)

The wider terrain and plants use 4,655,542 triangles at the opening, down from 7,142,656 at the same position. Both runs placed 47,317 trees and bushes outside the central patch. These totals count generated triangles before camera culling. They do not measure frame time.

The mesh checks cover the wet centre of a shallow pool, the caps of the crowns, and the triangle counts at each plant detail level. After building the view, run `godot --headless --path godot --script ../scripts/check-corner-meshes.gd` from the repository root.

## Classic and painted views

| Camera | Classic | Painted |
| --- | --- | --- |
| Southern shore | ![Classic shore](lake-before.png) | ![Painted shore](lake-after.png) |
| Looking through the fever trees | ![Classic grove](grove-before.png) | ![Painted grove](grove-after.png) |
| Western scarp | ![Classic scarp](scarp-before.png) | ![Painted scarp](scarp-after.png) |

Run `./scripts/valley.sh --corner` for the opening shoreline. Press V to visit the scarp and again to return. For the classic comparison run `./scripts/valley.sh --corner -- --classic`.

The opening camera frames the southern shore at cell (67, 105). The simulation determines the lake boundary. The scarp camera finds the steepest patch along the fault. At wide angles the transition to the coarse terrain is still visible.

## Southern shore · painted terrain

![Shore comparison](shore/comparison.jpg)

The new opening view faces 260° and looks slightly farther inland. The two pairs below keep the earlier camera for comparison. The same stands supply the species, crown width, height and seasonal leaf cover. The renderer estimates reflections from the bounds of up to 32 nearby plants.

![Opening view](shore/opening.png)

| View | Earlier painted shore | Updated painted shore |
| --- | --- | --- |
| Lake at 225° | ![Earlier shore](shore/lake-before.png) | ![Current shore](lake-after.png) |
| Grove at 315° | ![Earlier grove](shore/grove-before.png) | ![Current grove](grove-after.png) |

[Six camera angles from an earlier pass](shore/angles.jpg) · [Closer view](shore/detail.png) · [Quarter turn from the opening](shore/turn.png)

## Western scarp · painted terrain

These pairs compare the earlier painted ground with the continuous slope from the same four camera settings. The detailed ground meets the surrounding map at the same height. The distant terrain still has fewer stones and plants.

| View | Earlier painted ground | Continuous slope |
| --- | --- | --- |
| Fault | ![Previous fault](cliff/scarp-before.png) | ![Updated fault](scarp-after.png) |
| Close | ![Previous ridge](cliff/ridge-before.png) | ![Updated ridge](cliff/ridge-after.png) |
| Turned 45° | ![Previous side](cliff/side-before.png) | ![Updated side](cliff/side-after.png) |
| Wide | ![Previous wide](cliff/wide-before.png) | ![Updated wide](cliff/wide-after.png) |

## Western scarp · rock layers

Both columns use Seed 85 on day 540, centered on the same patch at (34, 26). The right column uses the height of each exposed point to find its rock layer on both sides of the detailed area. The maximum stable slope of that rock determines how sharply the ground steps down.

| View | Previous continuous slope | Shared rock layers |
| --- | --- | --- |
| Fault | ![Previous fault](strata/scarp-before.png) | ![Updated fault](scarp-after.png) |
| Close | ![Previous ridge](strata/ridge-before.png) | ![Updated ridge](cliff/ridge-after.png) |
| Turned 45° | ![Previous side](strata/side-before.png) | ![Updated side](cliff/side-after.png) |
| Wide | ![Previous wide](strata/wide-before.png) | ![Updated wide](cliff/wide-after.png) |

## Earlier summer pond study

Seed 3, day 540, July. The 48 m patch starts at cell (53, 48). The pool is standing water on alluvium. The stones follow the bank and bed. The oak and willow stands, shrubs, reeds and meadow all come from the same simulation in both views.

| View | Original | Painted |
| --- | --- | --- |
| Pond | ![Pond before](pond-before.png) | ![Pond after](pond-after.png) |
| Bank | ![Bank before](bank-before.png) | ![Bank after](bank-after.png) |
| Close | ![Detail before](detail-before.png) | ![Detail after](detail-after.png) |

[View the first painted pass for comparison](https://github.com/ojowwalker77/world-engine/tree/6411acaec39f4e66d6ba866e4078b309e1901300/review)

Run the study with

```sh
./scripts/valley.sh --corner -- --patch --painted --seed 3 --day 540 --at 53,48
```

Append `--capture shots` to save the views. The pond is `corner-turned.png`. Replace `--painted` with `--classic` for the original renderer.
