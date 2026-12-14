// @vitest-environment node
// The scene views' context menu (05 §3.2 lines 326-328; design note 4 §3.5; M6 C6.1b): the items that act on elements
// name the scene view's selection when the menu opens (found by the D-39 rows: without it the commands' default, the
// Timeline's selected rows, was the target); without a selection they leave the target to the command.
import { describe, expect, it } from 'vitest';

import { fillMappingItems, NO_FILL_TARGET, sceneMenu } from './viewMenus';

const params = (ids: readonly string[], id: string) =>
  sceneMenu(ids)
    .flatMap((g) => g.items)
    .find((i) => i.id === id)?.params;

describe('the scene menu', () => {
  it('names the selection in the items that act on elements', () => {
    const ids = ['el_a', 'el_b'];
    expect(params(ids, 'order.front')).toEqual({ elementIds: ids, to: 'front', order: 'timeline' });
    expect(params(ids, 'collapse')).toEqual({ elementIds: ids, collapsed: true });
    expect(params(ids, 'lock')).toEqual({ elementIds: ids, locked: true });
    expect(params(ids, 'attach')).toEqual({ childIds: ids, parentId: 'next' });
    expect(params(ids, 'detach')).toEqual({ nodeIds: ids });
    // Unlock All and the hierarchy navigation do not name it (all elements; the kernel reads the staging selection).
    expect(params(ids, 'unlockAll')).toEqual({ locked: false, apply: 'all' });
    expect(params(ids, 'select.parent')).toEqual({ relation: 'parent' });
  });

  it("without a selection leaves the target to the command's default", () => {
    expect(params([], 'lock')).toEqual({ locked: true });
    expect(params([], 'detach')).toEqual({});
  });
});

describe("the Edit Texture tool's Fill Mapping items (03 §8.7; design note 3 §6)", () => {
  it('name the manipulated object, as the scene answer names it, and nothing else', () => {
    const [copy, paste] = fillMappingItems({ drawingId: 'dr_1', objectId: 'zn_1' }).items;
    expect([copy?.command, copy?.params, copy?.unavailable]).toEqual([
      'colour.fillMapping.get',
      { drawingId: 'dr_1', objectId: 'zn_1', toClipboard: true },
      undefined,
    ]);
    expect([paste?.command, paste?.params, paste?.unavailable]).toEqual([
      'colour.fillMapping.set',
      { drawingId: 'dr_1', objectIds: ['zn_1'], mapping: 'clipboard' },
      undefined,
    ]);
  });

  it('without a manipulated object both keep their command and carry the reason', () => {
    const items = fillMappingItems(null).items;
    expect(items.map((i) => [i.command, i.unavailable])).toEqual([
      ['colour.fillMapping.get', NO_FILL_TARGET],
      ['colour.fillMapping.set', NO_FILL_TARGET],
    ]);
  });
});
