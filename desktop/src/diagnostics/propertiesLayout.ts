// The layout check's rows of the Properties panel (M7 ruling G-47 item 11): every page, of every kind of element and tool
// that has fields of its own, at the docked width and at the least a float has, must be read without scrolling sideways,
// no word of it cut. The panel is given the float's width where it stands: a float shows the same panel in a window that
// wide. Not product code.
import { cutWords, layoutProblems, type LayoutProblem, partedTicks, sideways } from './layoutRules';
import type { EffectLayoutTools } from './effectLayout';
import { el, until } from './waiting';

/** The least width of a floating panel's window, in pixels. */
const LEAST_FLOAT = 160;

const TOOLS = ['select', 'brush', 'eraser', 'pencil', 'polyline', 'contourEditor', 'paint'];

interface Shown {
  /** An element of each kind that has a page, by what its page shows last. */
  readonly elements: readonly (readonly [shows: string, what: string, elementId: string])[];
  readonly cells: string;
  readonly pointId: string;
}

const first = (v: unknown) => (Array.isArray(v) ? String(v[0]) : '');

/** What the pages are judged on, made once. */
export async function layoutElements(
  t: EffectLayoutTools,
  skeletonId: string,
  effects: readonly (readonly [name: string, id: string])[],
): Promise<Shown> {
  const drawing = first((await t.run('element.create', { type: 'drawing', name: 'Cells' }))['elementIds']);
  await t.run('element.drawing.create', { elementId: drawing, name: '1', exposeFrom: 1, exposeTo: 12 });
  const peg = first((await t.run('element.create', { type: 'peg' }))['elementIds']);
  await t.run('anim.path.set', {
    nodeId: peg,
    points: [1, 6, 12].map((frame) => ({ kind: 'key', frame, x: frame / 12, y: 0, z: 0 })),
  });
  const points = (await t.run('anim.path.get', { nodeId: peg }))['points'] as { id?: string }[] | undefined;
  const camera = first((await t.run('element.create', { type: 'camera' }))['elementIds']);
  const sound = first((await t.run('element.create', { type: 'sound', name: 'Voice' }))['elementIds']);
  const bone = await t.run('anim.bone.create', { skeletonId, root: { x: -2, y: 0 }, tip: { x: 0, y: 0 } });
  return {
    elements: [
      ['properties.element.controls', 'a drawing element', drawing],
      ['properties.peg.controls', 'a peg', peg],
      ['properties.camera.roll', 'a camera', camera],
      ['properties.sound.import', 'a sound element', sound],
      ['properties.skeleton.boneColour', 'a skeleton', skeletonId],
      ['properties.bone.rotation', 'a bone', String(bone['boneId'])],
      ...effects.map(([name, id]) => ['properties.effect', name, id] as const),
    ],
    cells: drawing,
    pointId: points?.[1]?.id ?? '',
  };
}

export async function propertiesLayoutRows(t: EffectLayoutTools, made: Shown, at: string): Promise<void> {
  await t.run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
  const judged = async (id: string): Promise<{ controls: number; problems: LayoutProblem[] }> => {
    const root = (await t.settled(id)).closest('[role="tabpanel"]');
    if (!root) throw new Error(`${id} stands in no page`);
    const { controls, problems } = layoutProblems(root, false);
    return { controls, problems: [...problems, ...sideways(root), ...cutWords(root), ...partedTicks(root)] };
  };
  const narrow = document.createElement('style');
  narrow.textContent = `.properties-panel { width: ${String(LEAST_FLOAT)}px }`;
  for (const wide of ['docked', `${String(LEAST_FLOAT)} wide`]) {
    if (wide !== 'docked') document.head.append(narrow);
    const where = `, ${wide}${at}`;
    try {
      await t.click('properties.page.toolOptions');
      for (const toolId of TOOLS)
        await t.row(`Properties, the options of ${toolId}${where}`, async () => {
          await t.run('tool.active.set', { toolId });
          return judged('toolOptions');
        });
      await t.run('app.context.set', { elementId: made.cells, frame: 1 });
      for (const [page, id, name] of [
        ['pen', 'pen', 'Pen'],
        ['drawing', 'inspector', 'Drawing'],
        ['cells', 'properties.cells.panel', 'Cells'],
      ] as const)
        await t.row(`Properties, ${name}${where}`, async () => {
          await t.click(`properties.page.${page}`);
          return judged(id);
        });
      await t.click('properties.page.element');
      for (const [id, what, elementId] of made.elements)
        await t.row(`Properties, ${what}${where}`, async () => {
          const name = (await t.run('element.get', { elementId }))['name'];
          await t.run('app.context.set', { elementId, frame: 1 });
          await until(
            `the page of ${what}`,
            () => el('properties.element.name')?.dataset['ttValue'] === name,
          );
          return judged(id);
        });
      await t.row(`Properties, a motion point${where}`, async () => {
        await t.run('anim.path.point.select', { pointIds: [made.pointId], moveCurrentFrame: false });
        await t.click('properties.page.motionPoint');
        return judged('properties.motionPoint');
      });
    } finally {
      narrow.remove();
    }
  }
  await t.click('properties.page.element');
}
