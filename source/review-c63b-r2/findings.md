C63B-R2L-01 - P2 - Bone click selection does not sync the current element or Properties.
Requirement: 05_scene_planning.md:396, "Selecting a node in a view selects it in the Timeline and shows its properties".
Reproduce: build the stated rig, create Background so it is current, show the Element Properties page, choose Bone setup, clear staging selection, then real-click Arm's body and Hand's body.
Observed: staging selection replaces correctly, handles follow the clicked bone, and history stays unchanged; app.state.get.element remains Background and Properties continues to show Background with no bone fields.
Expected: Arm then Hand in the Timeline selection and the respective bone Properties page.
Evidence: step6.json (app, Properties, Timeline and selection reads); step6-cycle-message.png (whole window after Hand click).

C63B-R2L-02 - P2 - The first standalone Alt after an Alt drag does not activate the native menu.
Requirement: design note 13 section 2 and ruling F-113 limit consumption to "when Alt was held through a canvas pointer gesture"; altRelease.ts documents standalone Alt as the native menu action.
Reproduce: fresh launch, real Alt press/release establishes active native menu, Escape closes it; choose Bone creator, Alt-drag in Camera, release pointer then Alt; press/release Alt alone without another gesture.
Observed twice in fresh launches: native menu inactive after drag as required, but still inactive after the standalone Alt and after a one-second settle. Trusted event log shows that standalone Alt key-up was not default-prevented, so this is the observed native result, not a claim that the guard consumed that event.
Expected: the standalone Alt activates the menu as it did in this launch's baseline.
Evidence: step10.json (native GUI flags, trusted keys, gesture and baseline).

C63B-R2L-03 - P2 - The deformed outline diverges from the filled skin edge.
Requirement: ruling F-126 applies the skin deformation to its outline display form; 05_scene_planning.md:956 says "Vector drawings are discretised before deformation" without a display-form exception. The live brief's step 20 requires the outline within 3 pixels of the export's bent skin edge.
Reproduce: stated rig, replace Bob's pencil bar with a six-field by 0.6-field rectangle, 2-du black boundary and grey fill; Hand rotation 60 at frame 12; bones hidden, Grabber chosen, zoom 0.25; select Bob and enable box highlighting plus Show outline on selection. Capture after the deformed outline entry is resident. Export the filled frame at 480x270; capture again with the outline off.
Observed, reproduced in a second fresh launch: the blue outline is bent, but lies inside the filled shape along the upper bent edge. Ten independently chosen export-edge points at x=220..254, y=43..9 have nearest outline distances 15.23, 13.89, 12.21, 11.18, 9.85, 8.49, 6.71, 5.83, 4.24 and 2.83 pixels. All are away from the joint, selection-box edges and crop boundary.
Expected: the outline follows the same bent skin edge within 3 pixels. This reports a shape mismatch, not a claim that the outline stays at the rest pose.
Evidence: step20.json, step20-outline-on.png, step20-outline-off.png, step20-export.png; independent measurement in source/review-c63b-r2/outline_measure.py.
