// Ruling F-40 step 3 and F-45 item 4 (design note 4 §8.3): what a scene view hands the back end each frame. The overlay
// is two parts: the still part (the elements edge-on, the paths, ticks, ghosts, arms; the Camera view's frame) and the
// moving part (the furniture and, in Top and Side, the selected elements edge-on), drawn by the GPU through the drag's
// preview, so a drag's frame joins and uploads nothing. The paths are smoothed by the answer's `smoothPaths`, the
// furniture by its `antialiasToolOverlays`; each option changes only its part.
import { IDENTITY, type Affine, type ViewTris } from './geometry';
import type { StagingDisplay } from './sceneStaging';

export interface SceneFrameParts {
  /** The still part (under the moving one). */
  readonly overlay: ViewTris | null;
  /** The still part's smoothing, when the answer says (absent: the preference decides). */
  readonly overlaySmooth?: boolean;
  readonly moving: { tris: ViewTris; transform: Affine; smooth: boolean } | null;
}

/** The parts of a scene view's frame: `preview` is the drag's affine when the selection follows it, else null. */
export function sceneFrameParts(
  still: ViewTris | null,
  moving: ViewTris | null,
  display: StagingDisplay | null,
  preview: Affine | null,
): SceneFrameParts {
  return {
    overlay: still,
    ...(display ? { overlaySmooth: display.smoothPaths } : {}),
    moving: moving
      ? { tris: moving, transform: preview ?? IDENTITY, smooth: display?.antialiasToolOverlays ?? true }
      : null,
  };
}
