C63B-R2L-01 - P2 - Bone click selection does not sync the current element or Properties.
Requirement: 05_scene_planning.md:396, "Selecting a node in a view selects it in the Timeline and shows its properties".
Reproduce: build the stated rig, create Background so it is current, show the Element Properties page, choose Bone setup, clear staging selection, then real-click Arm's body and Hand's body.
Observed: staging selection replaces correctly, handles follow the clicked bone, and history stays unchanged; app.state.get.element remains Background and Properties continues to show Background with no bone fields.
Expected: Arm then Hand in the Timeline selection and the respective bone Properties page.
Evidence: step6.json (app, Properties, Timeline and selection reads); step6-cycle-message.png (whole window after Hand click).
