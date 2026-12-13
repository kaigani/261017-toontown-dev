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
