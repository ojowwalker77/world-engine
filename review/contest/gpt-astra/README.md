# Two ways to see the same valley

Seed 5, land 48, day 180, 1280 × 720. Animals are enabled. The sim returned no animal positions that day. Wide looks along heading 1 at 16 h, morning along heading 3 at 9 h, and close uses the afternoon camera at 6×. The two overviews pull back to fit the cut. The close view keeps the original framing.

## Diorama

A tabletop model makes the depth of the valley legible at a glance. The shore leads the eye from the water up to the trees, while the cut below shows how much rock lies under each bank. The sim supplies the height of the land and the beds exposed at each height. The base follows the projected edges of that cut, with a brass lip, dark enamel sides and a soft shadow. A warmer fill lifts the shaded crowns and a narrow band of focus gives the impression of looking through a macro lens. Use `--look diorama` with `--shot`.

## Atlas

I wanted a series of prints you could put side by side to watch a forest change. The same inks recur each day, so a shift in the extent of a grove or the line of a shore is easy to follow. The path tracer draws the day's plant cover, exposed ground and water in the light of the chosen hour. Their colour and brightness select pine green, ochre and blue inks, with a darker impression along edges and a little grain on the paper. Use `--look atlas` with `--shot`.

Both finishes use the same calmer water and a blue mask on the flat ground beyond the cut. Heath shares the woodland floor paint to free a slot for that mask. The plants themselves are unchanged. Omit the flag for the original rendering.

## Still times

Apple M2, release build. Seconds from growing the world through writing the PNG, excluding the lock wait. One run per view on a shared laptop. The first baseline spent 9.3 seconds growing the world, so the wide times are especially sensitive to machine load.

| View | Baseline | Diorama | Atlas |
| --- | ---: | ---: | ---: |
| Wide | 19.70 s | 8.86 s | 9.41 s |
| Morning | 8.67 s | 9.38 s | 9.25 s |
| Close | 9.65 s | 11.89 s | 14.50 s |

Mean wall time per settling frame over 257 frames, in wide, morning and close order, was 10.1, 10.6 and 11.3 ms for the baseline, 7.2, 7.5 and 13.6 ms for Diorama, and 7.2, 7.0 and 11.7 ms for Atlas. The finish runs once after those frames. The baseline images are the supplied comparison set, timed with separate runs of the default look.
