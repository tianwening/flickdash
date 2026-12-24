import assert from "node:assert/strict";
import test from "node:test";
import {
  actionSourcesOf, collectItems, fieldValue, formArguments, handlerOf, nodeProp, primaryAction,
} from "../plugin/pluginTree.ts";

function node(type, id, props = {}, children = []) {
  return { type, id, props, children };
}

const action = node("Action", 3, { title: "Go", onAction: { $fn: "3:onAction" } });
const actions = node("ActionPanel", 2, {}, [action]);

test("Grid and List preserve filtered item order, primary action and panel handler", () => {
  for (const type of ["List", "Grid"]) {
    const detail = node("List.Item.Detail", 8, { metadata: node("Detail.Metadata", 9) });
    const item = node(`${type}.Item`, 5, { actions, detail });
    const root = node(type, 1, {}, [
      node(`${type}.Section`, 4, {}, [node(`${type}.Item`, 6), item]),
    ]);
    const selected = collectItems(root)[1];
    assert.equal(selected, item);
    assert.equal(handlerOf(primaryAction(selected), "onAction"), "3:onAction");
    assert.equal(actionSourcesOf(selected)[0].handlerId, "3:onAction");
    assert.equal(nodeProp(nodeProp(selected, "detail"), "metadata").id, 9);
  }
});

test("Form maps node drafts to field names only for submit handlers", () => {
  const submit = node("Action", 7, { submitForm: true, onAction: { $fn: "7:onAction" } });
  const root = node("Form", 1, {
    actions: node("ActionPanel", 2, {}, [action, submit]), onSubmit: { $fn: "1:onSubmit" },
  }, [
    node("Form.Checkbox", 4, { id: "flag", defaultValue: true }),
    node("Form.TextField", 5, { id: "name", value: "controlled" }),
    node("Form.TagPicker", 6, { id: "tags" }),
    node("Form.Description", 8, { id: "ignored" }),
  ]);
  const draft = Object.freeze({ 4: false, 5: "old", 6: ["demo"] });
  for (const handler of ["7:onAction", "1:onSubmit"]) {
    assert.deepEqual(formArguments(root, handler, draft),
      [{ flag: false, name: "controlled", tags: ["demo"] }]);
  }
  assert.deepEqual(formArguments(root, "3:onAction", draft), []);
  assert.equal(fieldValue(root.children[0], {}), true);
  assert.deepEqual(collectItems(root), []);
});

test("dates can be cleared and dropdown defaults follow section order", () => {
  const date = node("Form.DatePicker", 1, { defaultValue: { $date: "2026-01-01" } });
  assert.equal(fieldValue(date, {}), "2026-01-01");
  assert.equal(fieldValue(date, { 1: null }), null);
  const dropdown = node("Form.Dropdown", 2, {}, [
    node("Form.Dropdown.Section", 3, {}, [node("Form.Dropdown.Item", 4, { value: "one" })]),
  ]);
  assert.equal(fieldValue(dropdown, {}), "one");
});
