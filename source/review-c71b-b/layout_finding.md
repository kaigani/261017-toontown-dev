### C71B-R1B-01 - P2: colour-picker chips are invisible

Requirement: spec `03_colour.md` line 474 requires "Two chips: the colour being edited and the colour at the moment the editor opened; activating the previous chip reverts to it."

Reproduce: fresh fixture, select Red, click Edit Colour. Both chip spans have bounding rectangles 0 by 0 and neither is visible. Expected two visible chips; the already-known noninteractive behavior is excluded. The window also shows seven unlabelled numeric fields and a 64 by 64 colour canvas inside a 360 by 67 input region. Evidence: `reviews/evidence/M7-C7.1b-r1b/step01.json`, `step01-controls.png`.

The same visible-chip problem affects Tint Blend: its blend-colour span is also 0 by 0, so the chip required by spec 03 line 391 is absent, although the numeric values, preview and blend result are correct. Evidence: `reviews/evidence/M7-C7.1b-r1b/step25.json`, `step25-tint-dialog.png`, `step25-calculations.json`.
