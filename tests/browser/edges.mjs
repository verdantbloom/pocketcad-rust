// Rounds and bevels a sketch corner, the top of a pad and the opening of a pocket through the interface of the built
// app, in a real browser.

import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { CATCH, DROP } from './sketch.mjs';

const STEPS = 8;
const STEP = Math.PI / 2 / STEPS;
/** What a corner of 90 degrees loses to an arc of this radius. */
const corner = (r) => r * r * (1 - (STEPS / 2) * Math.sin(STEP));
/** Inset and height of the straight pieces of a round and of a bevel. */
const round = (r) =>
  Array.from({ length: STEPS + 1 }, (_, k) => [r * (1 - Math.cos(k * STEP)), r * (1 - Math.sin(k * STEP))]);
const bevel = (d) => [
  [0, d],
  [d, 0],
];

/** Volume between `rim` and the wall it is cut from, where `area(x)` is the area at inset x, quadratic in x. */
const between = (rim, area) => {
  const lost = (x) => Math.abs(area(0) - area(x));
  let sum = 0;
  for (let k = 0; k < rim.length - 1; k++) {
    const [[x, y], [u, v]] = [rim[k], rim[k + 1]];
    sum += ((lost(x) + 4 * lost((x + u) / 2) + lost(u)) / 6) * (y - v);
  }
  return sum;
};

/** The page shows a new document; `browser` is as for testSketch. */
export async function testEdges(name, browser) {
  const { state, when, click, write } = browser;
  const near = (got, want) => Math.abs(got - want) <= 1e-6 * want;
  const volume = (what, want) => when(`${what}: volume ${want}`, (s) => s.volume && near(s.volume, want));
  const shot = async (what) => {
    if (!process.env.SHOTS) return;
    await new Promise((done) => setTimeout(done, 300));
    writeFileSync(join(process.env.SHOTS, `edges-${what}-${name}.png`), Buffer.from(await browser.screenshot(), 'base64'));
  };
  const put = async (x, y) => {
    const { origin, scale } = (await state()).sketch;
    await browser.clickAt({ x: origin[0] + x * scale, y: origin[1] - y * scale });
  };
  const last = (s) => JSON.parse(s.document).features.at(-1);
  const step = (s, id) => JSON.parse(s.document).features.find((f) => f.id === id);
  const size = async (kind, line, value, dof) => {
    await click(`entity:${line}`);
    await click(`constrain:${kind}`);
    await when(`the ${kind}`, (s) => s.sketch.selection[0]?.startsWith('k'));
    await write(value);
    const s = await when(`${kind} ${value}`, (s) => s.sketch.dof === dof && last(s).constraints.at(-1).value === Number(value));
    await click(`constraint:${s.sketch.selection[0]}`);
    await when('nothing selected', (s) => s.sketch.selection.length === 0);
  };

  await browser.run(CATCH);
  await click('New sketch');
  await click('sketch:XY');
  await when('the sketch', (s) => s.sketch);
  await click('tool:Rectangle');
  await put(0, 0);
  await put(40, 30);
  await when('a rectangle', (s) => s.sketch.dof === 2);
  await click('tool:Select');
  await size('distance', 'l1', '40', 1);
  await size('distance', 'l2', '30', 0);

  // A corner by its two lines, then its radius.
  await click('entity:l1');
  await click('entity:l2');
  await when('two lines', (s) => s.sketch.selection.length === 2);
  await click('corner:round');
  await when('the arc', (s) => last(s).entities.some((e) => e.type === 'arc') && s.sketch.dof === 0);
  await write('6');
  const drawn = await when('radius 6', (s) => last(s).constraints.find((k) => k.type === 'radius')?.value === 6);
  assert.equal(drawn.sketch.redundant, 0);
  assert.equal(drawn.sketch.open, null);
  const radius = last(drawn).constraints.find((k) => k.type === 'radius').id;
  await shot('corner');
  // Too large for the lines: refused, with nothing changed.
  await click(`field:${radius}.value`);
  await write('35');
  const refused = await when('the refusal', (s) => s.field_problems.length === 1);
  assert.match(refused.field_problems[0], /Nothing was changed/);
  assert.equal(refused.document, drawn.document);
  await click(`field:${radius}.value`);
  await write('5');
  await when('radius 5', (s) => last(s).constraints.find((k) => k.id === radius).value === 5);
  await click('Finish sketch');
  await click('Pad');

  // Moving every edge of a polygon inward by x leaves area - length * x + x^2 * (sum of tan(turn / 2)): three square
  // corners, and the turns along the arc of radius 5, half as large at its ends.
  const length = 2 * (40 + 30) - 2 * 5 + STEPS * 2 * 5 * Math.sin(STEP / 2);
  const turns = 3 + (STEPS - 1) * Math.tan(STEP / 2) + 2 * Math.tan(STEP / 4);
  const plate = (x) => 40 * 30 - corner(5) - length * x + turns * x * x;
  const padded = plate(0) * 10;
  await volume('the pad with a round corner', padded);

  await click('round:top');
  await when('the round', (s) => s.selected === 'round1' && s.volume);
  await write('3');
  const rounded = padded - between(round(3), plate);
  await volume('the rounded top', rounded);
  await shot('top');
  // Too large: the arc would turn inside out. The step says so, and undo brings the solid back.
  await click('field:r');
  await write('6');
  const fault = await when('the fault', (s) => s.problems.length === 1 && s.volume === null);
  assert.match(fault.problems[0], /"round1": it is too large/);
  await shot('too-large');
  await click('Undo');
  await volume('the solid again', rounded);
  await click('Redo');
  await when('the fault again', (s) => s.volume === null);
  await click('field:r');
  await write('2');
  const top = padded - between(round(2), plate);
  await volume('radius 2', top);

  // A pocket from above, whose opening is bevelled, and its floor rounded.
  await click('New sketch');
  await click('sketch:XY');
  await when('the second sketch', (s) => s.sketch);
  await click('field:offset');
  await write('10');
  await when('the offset', (s) => last(s).offset === 10);
  await click('tool:Rectangle');
  await put(10, 10);
  await put(25, 20);
  await when('a second rectangle', (s) => s.sketch.dof === 4);
  await click('Finish sketch');
  await click('Pocket');
  await volume('the pocket', top - 15 * 10 * 5);
  await click('bevel:mouth');
  await when('the bevel', (s) => s.selected === 'bevel1');
  await write('1');
  const around = (x) => (15 + 2 * x) * (10 + 2 * x);
  const opened = top - 750 - between(bevel(1), around);
  await volume('the bevelled opening', opened);
  await click('feature:subtract1');
  await click('round:bottom');
  await when('the floor', (s) => s.selected === 'round2');
  await write('1.5');
  const want = opened + between(round(1.5), (x) => (15 - 2 * x) * (10 - 2 * x));
  const done = await volume('the rounded floor', want);
  await shot('pocket');
  // In the file they are on the pad, and the cut comes last.
  assert.deepEqual(
    JSON.parse(done.document).features.map((f) => f.type),
    ['box', 'sketch', 'pad', 'round', 'sketch', 'pad', 'bevel', 'round', 'subtract'],
  );
  assert.deepEqual(JSON.parse(done.document).requires.toSorted(), ['rims', 'sketch']);

  // The floor has its edges in the view; the opening is not offered, as it has its bevel already.
  assert.ok(done.places['edge:bottom:l1'] && !done.places['edge:mouth:l1'] && !done.places['at:mouth']);

  await click('Undo');
  await click('Undo');
  await volume('without the round floor', opened);
  await click('Redo');
  await click('Redo');
  const again = await volume('the round floor again', want);
  assert.equal(again.document, done.document);

  await click('Save');
  const saved = await browser.run('window.savedFile');
  assert.equal(saved, done.document);
  await when('the file to count as saved', (s) => !s.unsaved);
  await click('New');
  await volume('a new document', 8000);

  // On the new box: a click in the view moves a round to the other end, and single sides are picked there.
  await click('bevel:top');
  await when('a bevel on the box', (s) => s.selected === 'bevel1');
  await write('1');
  await volume('the bevelled box', 8000 - between(bevel(1), (x) => (20 - 2 * x) ** 2));
  await click('edge:bottom:y-');
  await when('the bevel at the bottom', (s) => step(s, 'bevel1').at === 'bottom');
  await click('single sides');
  await click('edge:bottom:y-');
  await when('three sides', (s) => step(s, 'bevel1').sides?.length === 3);
  await click('side:x+');
  await click('side:x-');
  await volume('one side', 8000 - 10);
  await shot('one-side');
  await browser.run(DROP(await browser.run('window.savedFile')));
  await click('Discard');
  const back = await volume('the saved file', want);
  assert.equal(back.document, saved);
  console.log(
    `${name}: sketch corner rounded, pad ${padded.toFixed(4)}, top rounded ${top.toFixed(4)}, pocket opening bevelled ${opened.toFixed(4)}, floor rounded ${back.volume.toFixed(4)}; too large refused, undo, redo, saved and reopened the same`,
  );
}
