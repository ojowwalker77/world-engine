# Seed 85 · Rift floor

The lake and the fault scarp are on the same 136 × 136 map on day 540. Both columns use the same simulation inputs and camera positions. The number and arrangement of individual plants can vary because the renderers sample each stand differently.

| Camera | Classic | Painted |
| --- | --- | --- |
| Southern shore | ![Classic shore](lake-before.png) | ![Painted shore](lake-after.png) |
| Looking through the fever trees | ![Classic grove](grove-before.png) | ![Painted grove](grove-after.png) |
| Western scarp | ![Classic scarp](scarp-before.png) | ![Painted scarp](scarp-after.png) |

Run `./scripts/valley.sh --corner` for the opening shoreline. Turn the camera one quarter for the grove. Press V to visit the scarp and again to return. For the classic comparison run `./scripts/valley.sh --corner -- --classic`.

The opening camera frames the southern shore at cell (67, 105). The simulation determines the lake boundary. The scarp camera finds the steepest patch along the fault. At wide angles the transition to the coarse terrain is still visible.

## Western scarp · painted terrain

These pairs compare the earlier painted ground with the continuous slope from the same four camera settings. The detailed ground meets the surrounding map at the same height. The distant terrain still has fewer stones and plants.

| View | Earlier painted ground | Continuous slope |
| --- | --- | --- |
| Fault | ![Previous fault](cliff/scarp-before.png) | ![Updated fault](scarp-after.png) |
| Close | ![Previous ridge](cliff/ridge-before.png) | ![Updated ridge](cliff/ridge-after.png) |
| Turned 45° | ![Previous side](cliff/side-before.png) | ![Updated side](cliff/side-after.png) |
| Wide | ![Previous wide](cliff/wide-before.png) | ![Updated wide](cliff/wide-after.png) |
