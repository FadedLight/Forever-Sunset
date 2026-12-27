# Frame warp (Nuclear Sunset fork)

`engine/nvforever/src/frame_warp.rs`, `frame_warp.wesl`; the row `frame-warp`, off by default. Our own
code: nothing of NVIDIA's Reflex 2 is used. Nothing below has been measured in the game yet.

## What it does

With pipelined rendering the main thread reads the input of frame N + 1 while the graphics card draws
frame N. When N's picture is done, a newer look direction exists. One full-screen pass turns N's picture
to it before the HUD is drawn. Looking around can be shown up to one frame sooner [worked out]. Walking,
shots and moving things are not.

## How

- **The turn.** `publish` tells the render thread the frame's look turn right after the input is read.
  The pass waits for it 1 ms at most and goes on with the last one when it is late, so the picture does
  not shake; late for ten frames, it fades out.
- **Clean edges** (Light, 2026-12-26). The view is drawn 6 % wider (in the angle's tangent) and the pass
  shows its middle. A turn is held to that margin, so a pixel that was not drawn is never shown.

  | Frame rate | Turn followed in full, at a 91 x 60 degree view [worked out] |
  | --- | --- |
  | 60 | about 100 degrees a second |
  | 90 | about 150 |
  | 120 | about 200 |

  A faster turn is followed as far as the margin goes.
- **The price.** The same pixels cover the wider view: 6 % less sharp each way while the row is on. The
  pass reads the picture with a Catmull-Rom filter to keep what there is.
- **The game never sees the margin.** `put_on` runs before the camera's matrices and `give_back` at the
  next frame's start, as split screen does, so markers, aiming and zooms work with the game's own view.
- **Weapon and arms** are known by their share of the depth range and stay in place; the scenery they hid
  is filled from beside them. The HUD is drawn afterwards.
- **Upscalers and TAA** run before the pass and keep their own history.

## Where it does nothing

The turn is zero in menus, third person and while a script holds the view (the margin stays, so nothing
zooms). All of it is off with frame generation and in split screen. With a frame limit well below what
the computer can do, the next frame's input is not read before this frame is shown: nothing to gain.

## To check in the game

Shaking in a steady turn, the weapon's outline, the edges in a flick, the crosshair against a target,
markers on the screen, and whether the picture is too soft.
