import js from "@eslint/js";
import globals from "globals";
import reactDom from "eslint-plugin-react-dom";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import reactX from "eslint-plugin-react-x";
import tseslint from "typescript-eslint";

export default tseslint.config(
  {
    ignores: ["dist/**", "src-tauri/**", "plugin-runtime/**", "node_modules/**", "src/__tests__/**"],
  },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  reactX.configs["recommended-typescript"],
  reactDom.configs.recommended,
  {
    files: ["src/**/*.{ts,tsx}"],
    plugins: {
      "react-hooks": reactHooks,
      "react-refresh": reactRefresh,
    },
    languageOptions: {
      ecmaVersion: 2022,
      globals: globals.browser,
    },
    rules: {
      "react-hooks/rules-of-hooks": "error",
      "react-hooks/exhaustive-deps": "error",
      "react-x/rules-of-hooks": "off",
      "react-x/exhaustive-deps": "off",
      "react-dom/no-missing-button-type": "error",
      "react-dom/no-dangerously-set-innerhtml": "error",
      "react-dom/no-dangerously-set-innerhtml-with-children": "error",
      "react-dom/no-script-url": "error",
      "react-dom/no-void-elements-with-children": "error",
      "react-x/no-missing-key": "error",
      "react-x/no-duplicate-key": "error",
      "react-x/no-array-index-key": "error",
      "react-x/no-nested-component-definitions": "error",
      "react-x/no-nested-lazy-component-declarations": "error",
      "react-x/set-state-in-render": "error",
      "react-x/no-direct-mutation-state": "error",
      "react-x/no-access-state-in-setstate": "error",
      "react-x/no-set-state-in-component-did-update": "error",
      "react-x/no-forward-ref": "error",
      "react-x/use-state": "error",
      "react-x/set-state-in-effect": "off",
      "react-refresh/only-export-components": "off",
      "@typescript-eslint/no-use-before-define": [
        "error",
        {
          functions: false,
          classes: true,
          variables: true,
          typedefs: false,
        },
      ],
      "@typescript-eslint/no-unused-vars": [
        "error",
        {
          argsIgnorePattern: "^_",
          varsIgnorePattern: "^_",
          caughtErrorsIgnorePattern: "^_",
        },
      ],
    },
  },
);
