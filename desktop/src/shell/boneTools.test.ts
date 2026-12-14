// M6 C6.3b (design note 13 §2): the seven bone tools of 05 §13.4 join the Animation tools palette after Motion, in
// 05's order.
import { describe, expect, it } from 'vitest';

import { ANIMATION_TOOLS } from './animationTools';

describe('the Animation tools palette (05 §13.4)', () => {
  it('lists the bone tools after Motion, in 05 order, each labelled', () => {
    const ids = ANIMATION_TOOLS.map((t) => t.tool);
    const at = ids.indexOf('motion');
    expect(ids.slice(at + 1)).toEqual([
      'boneCreate',
      'boneSetup',
      'boneManipulate',
      'boneInverse',
      'boneForward',
      'boneInfluence',
      'boneParent',
    ]);
    expect(ANIMATION_TOOLS.slice(at + 1).map((t) => t.label)).toEqual([
      'Bone creator',
      'Bone setup',
      'Bone manipulator',
      'Natural movement (inverse)',
      'Natural movement (forward)',
      'Bone influence',
      'Bone parent',
    ]);
  });
});
