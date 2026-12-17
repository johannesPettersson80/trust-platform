import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";

import { adaptPage } from "../../hmiBuilder/drawing/adaptive";
import type { HmiObjectModel, HmiPageModel } from "../../hmiBuilder/drawing/model";

// Specification 39, §4 item 5, "Phone display": the pages and the values of
// src/test/fixtures/hmi-phone-layout/cases.json, worked out by hand. The language server lays a page
// out for the HMI agent's review of a phone viewport (specification 43), and its test reads the same
// file, so the two layouts are held to the same boxes, touch areas, captions and bends.

type Pair = [number, number];

interface Wanted {
  at?: Pair;
  size?: Pair;
  touch?: [number, number, number, number] | null;
  caption?: string[] | null;
}

interface Case {
  name: string;
  catches: string;
  design: Pair;
  area: Pair;
  page: {
    title: string;
    object: Array<Partial<HmiObjectModel> & Pick<HmiObjectModel, "id" | "type" | "at" | "size">>;
    pipe?: HmiPageModel["pipe"];
  };
  expect: { size?: Pair; objects: Record<string, Wanted>; pipes?: Pair[][] };
}

const CASES: Case[] = JSON.parse(
  fs.readFileSync(path.resolve(__dirname, "../../../src/test/fixtures/hmi-phone-layout/cases.json"), "utf8"),
).cases;

/** The page of a case as the drawing's model has it: a rotation and bindings on every object. */
function modelOf(item: Case): HmiPageModel {
  return {
    title: item.page.title,
    object: item.page.object.map((object) => ({ rotation: 0, bind: {}, ...object })),
    pipe: item.page.pipe ?? [],
  };
}

suite("HMI drawing: the phone layout on the pages the language server is tested with", () => {
  test("the fixture holds the cases", () => {
    assert.ok(CASES.length >= 15, `${CASES.length} cases`);
  });

  for (const item of CASES) {
    test(`${item.name} (catches ${item.catches})`, () => {
      const adapted = adaptPage(modelOf(item), item.design, item.area, { phone: true });
      if (item.expect.size) assert.deepStrictEqual(adapted.size, item.expect.size, "the size of the page");
      for (const [id, wanted] of Object.entries(item.expect.objects)) {
        const object = adapted.page.object.find((candidate) => candidate.id === id);
        assert.ok(object, `${id} is on the page`);
        if (wanted.at) assert.deepStrictEqual(object.at, wanted.at, `${id}: its place`);
        if (wanted.size) assert.deepStrictEqual(object.size, wanted.size, `${id}: its size`);
        if (wanted.touch !== undefined)
          assert.deepStrictEqual(object.touch ?? null, wanted.touch, `${id}: its touch area`);
        if (wanted.caption !== undefined)
          assert.deepStrictEqual(object.caption ?? null, wanted.caption, `${id}: its caption`);
      }
      (item.expect.pipes ?? []).forEach((bends, number) =>
        assert.deepStrictEqual(adapted.page.pipe[number].waypoints, bends, `pipe ${number}: its bends`),
      );
    });
  }
});
