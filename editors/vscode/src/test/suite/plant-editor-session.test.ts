import * as assert from "assert";

import { numberText, typedNumber } from "../../devicesPanel/webview/plant/editorSession";

suite("Plant setup fields", () => {
  test("number fields show finite numbers and send what the text spells", () => {
    assert.strictEqual(numberText(2.5), "2.5");
    assert.strictEqual(numberText(Number.NaN), "");
    assert.strictEqual(numberText(null), "");
    assert.strictEqual(numberText(undefined), "");
    assert.strictEqual(typedNumber(" 3 "), 3);
    assert.ok(Number.isNaN(typedNumber("")), "empty text is no value");
    assert.ok(Number.isNaN(typedNumber("abc")));
  });
});
