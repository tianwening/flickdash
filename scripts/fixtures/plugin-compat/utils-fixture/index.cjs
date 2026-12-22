const React = require("react");
const { List, ActionPanel, Action, Detail, showToast, Toast } = require("@raycast/api");
const { useCachedPromise, useForm, showFailureToast } = require("@raycast/utils");

const { createElement: h } = React;

module.exports = function UtilsFixture() {
  const { data, isLoading } = useCachedPromise(
    async () => "cached-item-1",
    [],
    { key: "compat-utils-item" },
  );
  const form = useForm({ title: "Default Title" }, (values) => {
    if (!values.title) return { title: "Required" };
    return {};
  });

  const label = data ? String(data) : "loading";
  return h(
    List,
    { isLoading, searchBarPlaceholder: "Utils fixture" },
    h(List.Item, {
      key: "item-1",
      title: label,
      subtitle: form.values.title,
      actions: h(
        ActionPanel,
        null,
        h(Action.Push, {
          title: "Open Detail",
          target: h(Detail, {
            markdown: `# Utils Detail\n\nCached: ${label}\nForm: ${form.values.title}`,
            actions: h(
              ActionPanel,
              null,
              h(Action, {
                title: "Mark Reviewed",
                onAction: async () => {
                  const errors = form.validate();
                  if (Object.keys(errors).length > 0) {
                    await showFailureToast(new Error("Validation failed"));
                    return;
                  }
                  await showToast({ style: Toast.Style.Success, title: "Utils OK" });
                },
              }),
            ),
          }),
        }),
      ),
    }),
  );
};
