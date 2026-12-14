# M6 C6.2a design note 9: the camera wedge drag in the Top and Side views (05 §12.4; ruling F-3; F-35's fifth step)

Status: built (`scene_gesture.rs` `wedge_command`; the D-39 OS-form row updated, not yet run on the workstation). Plan: `reviews/M6-C6.2-plan.md` §2 (C6.2a: "the wedge drag (F-3: static FOV, or keyed `fov` in dynamic
mode)"); ruling F-3 (C6.1 drew the wedge and refused a press on its handles, naming M6 C6.2).

## 1. What the views draw (C6.1, unchanged)

Each camera of the scene in a Top or Side view (`SceneOrthoCamera`, `canvas.rs`): its position, and a wedge of two edges
from it along its viewing direction (local −Z) at half the field of view each side, the horizontal field of view in Top
(the X/Z plane), the vertical one in Side (the Z/Y plane: half_v = atan(tan(half_h) · H ÷ W), W × H the camera output
size), reaching twice the camera's distance to the table plane; a handle at each edge's end. The roll is not drawn (the
wedge lies in the view's plane); the drag reads the same geometry, so what the window draws is what it drags.

## 2. The drag

- **Press.** A press within the handle radius of a wedge handle, with any scene tool, in a Top or Side view, grabs
  `Grab::Wedge {camera}` (the camera of that handle; the press records it like every grab, and the camera is the
  gesture's target, so a camera deleted or changed during the drag ends in `gesture.targetChanged`). A click on a handle
  does what a click there did before (the selection).
- **Release.** The pointer in plane coordinates q, the camera's position in plane coordinates c (at the frame shown):
  along = the component of q − c on the viewing direction (Top: plane +y, Side: plane +x), lateral = the other
  component. The new half-angle in the view's plane is atan2(|lateral|, along) (an edge dragged behind the camera gives
  more than 90°); Top: FOV = 2 · half; Side: the vertical half-angle converted back, half_h = atan(tan(half_v) · W ÷ H)
  (the inverse of §1). The FOV is clamped to 1…179 and rounded as `tidy` rounds. Either edge sets the same symmetric
  FOV.
- **Command.** `anim.camera.set {cameraId, fov, frame: the frame shown}`: its handler writes the static FOV in static
  mode and keys `fov` at the frame in dynamic mode (05 §12.4 line 903; spec A line 532). One undo step.
- **Preview.** None from the kernel: an edge during the drag is the line from the camera's view position through the
  pointer, which the window draws without a projection (F-4's rule: the window computes none); the committed wedge is
  the next scene answer's.

## 3. Tests

`tests/c62a_wedge.rs`: in Top and Side, a handle dragged outward widens and inward narrows the FOV to the value computed
in the test from the plane geometry (independently: the view's plane mapping read from the answer's camera position
and handle); static mode writes the static FOV, dynamic mode keys `fov` at the frame shown; the clamp at 1 and 179; one
undo step; the three-way row (the window's release and the agent's `anim.camera.set` with the same value give the same
document). `c61_tools::a_wedge_handle_says_its_owner` (a builder test) becomes the drag's test. The gesture table's Top
and Side rows gain `anim.camera.set` for every tool; the c43 battery a wedge drag per view.

## 4. What does not change

The wedge's drawing; `anim.camera.set`; the Camera view (it has no wedge).
