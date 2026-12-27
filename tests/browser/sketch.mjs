// Draws, constrains, pads and pockets a plate through the interface of the built app, in a real browser.

import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

/** Area of the polygon that stands for a circle of 32 segments. */
const polygon = (r) => 16 * r * r * Math.sin(Math.PI / 16);

/** In the page: keeps the text of the file that Save makes, whatever the browser does with the download. */
export const CATCH = `{
  const make = URL.createObjectURL.bind(URL);
  URL.createObjectURL = (blob) => { window.savedFile = blob.text(); return make(blob); };
}`;
export const DROP = (text) => `{
  const data = new DataTransfer();
  data.items.add(new File([${JSON.stringify(text)}], 'again.pcad'));
  document.getElementById('app').dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }));
}`;

/**
 * `browser` has: run(expression), state(), when(what, test), click(place), clickAt({x, y}), write(text) into the field
 * that has the focus followed by Enter, screenshot() as base64 PNG. The page shows a new document.
 */
export async function testSketch(name, browser) {
  const { state, when, click, write } = browser;
  const near = (got, want) => Math.abs(got - want) <= 1e-6 * want;
  const volume = (what, want) => when(`${what}: volume ${want}`, (s) => s.volume && near(s.volume, want));
  const shot = async (what) => {
    if (!process.env.SHOTS) return;
    await new Promise((done) => setTimeout(done, 300));
    writeFileSync(join(process.env.SHOTS, `sketch-${what}-${name}.png`), Buffer.from(await browser.screenshot(), 'base64'));
  };
  /** Clicks a place of the sketch, in millimetres. */
  const put = async (x, y) => {
    const { origin, scale } = (await state()).sketch;
    await browser.clickAt({ x: origin[0] + x * scale, y: origin[1] - y * scale });
  };
  const chosen = async (...ids) => {
    for (const [i, id] of ids.entries()) {
      await click(`entity:${id}`);
      await when(`${id} to be selected`, (s) => s.sketch.selection.length === i + 1);
    }
  };
  /** Adds a size, whose field then has the focus, and types its value. */
  const size = async (kind, ids, value, dof) => {
    await chosen(...ids);
    await click(`constrain:${kind}`);
    await when(`the ${kind}`, (s) => s.sketch.selection[0]?.startsWith('k'));
    const id = (await state()).sketch.selection[0];
    await write(value);
    const want = `${dof} degrees of freedom after ${kind} ${value}`;
    await when(want, (s) => s.sketch.dof === dof && sizeOf(s, id) === Number(value));
    // The label of the new size may be over what comes next.
    await click(`constraint:${id}`);
    await when('nothing selected', (s) => s.sketch.selection.length === 0);
    return id;
  };
  const sizeOf = (s, id) =>
    JSON.parse(s.document).features.flatMap((f) => f.constraints ?? []).find((k) => k.id === id)?.value;

  await browser.run(CATCH);
  await click('New sketch');
  await click('sketch:XY');
  await when('the sketch', (s) => s.sketch);
  await click('tool:Rectangle');
  await put(0, 0);
  await put(50, 30);
  await when('a rectangle', (s) => s.sketch.dof === 2);
  await click('tool:Circle');
  await put(20, 15);
  await put(26, 15);
  await when('a circle', (s) => s.sketch.dof === 5);
  await click('tool:Select');
  const width = await size('distance', ['l1'], '60', 4);
  await click('Fit');
  await size('distance', ['l2'], '40', 3);
  await click('Fit');
  await size('diameter', ['c1'], '10', 2);
  await size('distance_x', ['origin', 'p4'], '20', 1);
  await size('distance_y', ['origin', 'p4'], '15', 0);
  assert.equal((await state()).sketch.redundant, 0);
  assert.doesNotMatch((await state()).document, /\de-|\d\.\d{13}/, 'numbers with noise');
  await shot('constrained');

  await click('Finish sketch');
  await click('Pad');
  const plate = (w) => (w * 40 - polygon(5)) * 10;
  await volume('the pad', plate(60));
  await shot('pad');

  await click('Edit sketch');
  await when('the sketch again', (s) => s.sketch);
  await click(`field:${width}.value`);
  await write('80');
  await volume('a wider plate', plate(80));
  await click('Finish sketch');

  // A pocket from above.
  await click('New sketch');
  await click('sketch:XY');
  await when('the second sketch', (s) => s.sketch);
  await click('field:offset');
  await write('10');
  await when('the offset', (s) => s.document.includes('"offset": 10'));
  await click('tool:Rectangle');
  await put(40, 10);
  await put(60, 30);
  await when('a second rectangle', (s) => s.sketch.dof === 4);
  await click('Finish sketch');
  await click('Pocket');
  const done = await volume('the pocket', plate(80) - 20 * 20 * 5);
  await shot('pocket');

  await click('Undo');
  await volume('without the pocket', plate(80));
  await click('Redo');
  const again = await volume('the pocket again', plate(80) - 20 * 20 * 5);
  assert.equal(again.document, done.document);

  await click('Save');
  const saved = await browser.run('window.savedFile');
  assert.equal(saved, done.document);
  assert.equal(JSON.parse(saved).version, 2);
  await when('the file to count as saved', (s) => !s.unsaved);
  await click('New');
  await volume('a new document', 8000);
  await browser.run(DROP(saved));
  const back = await volume('the saved file', plate(80) - 20 * 20 * 5);
  assert.equal(back.document, saved);
  console.log(`${name}: rectangle with a hole drawn, 0 degrees of freedom, pad ${plate(60)}, wider ${plate(80)}, pocket ${back.volume}, undo, redo, saved and reopened the same`);
}
