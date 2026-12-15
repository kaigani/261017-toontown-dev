# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21,
Q9 by G-22, Q10 by G-23 and Q11 by G-24 (`reviews/M7-C7.1-plan.md` §13). The next question is Q13.

## Q12 — An M2 reviewer test expects `colour.pick` to answer the palette's first style (ruling G-27 item 2)

Not a stop: the fix is built as G-27 asks and the rest of the round goes on. CI is red on this one test until it is
answered.

G-27 says: "If an M2 test expects otherwise, ask before changing it." One does, so far. The touched crates' whole suites
are still running locally; any further test of this kind is added here.

- **The test:** `crates/executor/tests/c22_r4_closure.rs`, `three_reverse_order_styles_share_pick_and_native_click_selection`
  (a reviewer file). It builds a palette with three styles, opens the document, paints a zone and reads `colour.pick`.
  It expects `#123456FF`, the palette's first style.
- **What happens now:** the document's scene selects the second style, so the views show `#ABCDEF88`, and since G-27
  item 1 `colour.pick` answers that too. The test's subject is the order of the styles (by position, not by id), and
  the painted matrix from the same style; it does not look at the scene's style.
- **Proposal:** the scene takes the first style before the paint, one added line, with every assertion unchanged:

  ```rust
  ok(&h, "colour.sceneStyle.set", json!({"paletteId":pal["id"],"styleId":ids[0]}));
  ```

  It goes after `open_document` (line 98). The test then still proves the order by position, through the rule that
  now decides.
- **Alternative:** `colour.pick` keeps the first style when no scene was chosen in the session. The views then show one
  colour and the dropper answers another on a project just opened, which is finding C71B-R1A-03 again. Not proposed.
- **Question:** may I make the one-line edit, declared with its diff in the handoff?
