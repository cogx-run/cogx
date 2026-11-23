import js from "@eslint/js";
import pluginVue from "eslint-plugin-vue";
import { defineConfigWithVueTs, vueTsConfigs } from "@vue/eslint-config-typescript";
import eslintConfigPrettier from "eslint-config-prettier";
import globals from "globals";

export default defineConfigWithVueTs(
  // 忽略构建产物和 Rust 文件。
  {
    name: "cogx/ignores",
    ignores: ["**/dist/**", "**/*.min.js", "**/src-tauri/**", "node_modules/**", "**/dist-ssr/**"],
  },

  // JavaScript 推荐规则。
  js.configs.recommended,
  // Vue 推荐规则。
  pluginVue.configs["flat/recommended"],
  // TypeScript 和 Vue 推荐规则。
  vueTsConfigs.recommended,

  // 项目规则；代码格式由 Prettier 处理。
  {
    name: "cogx/rules",
    languageOptions: {
      globals: {
        ...globals.browser,
        ...globals.node,
      },
    },
    rules: {
      // 未使用变量由 TypeScript 规则检查。
      "no-unused-vars": "off",
      "@typescript-eslint/no-unused-vars": [
        "warn",
        {
          argsIgnorePattern: "^_",
          varsIgnorePattern: "^_",
        },
      ],
      "@typescript-eslint/no-this-alias": "off",

      "no-console": [
        "warn",
        {
          allow: ["warn", "error", "info", "group", "groupCollapsed", "groupEnd", "table"],
        },
      ],
      // 禁止嵌套三元表达式。
      "no-nested-ternary": "error",
      // this 别名使用 _this。
      "consistent-this": ["error", "_this"],
      // 对象属性和方法使用简写。
      "object-shorthand": "error",
      // 分支语句必须使用花括号。
      curly: "error",
      // switch 必须包含 default。
      "default-case": "error",
      // 优先使用 const。
      "prefer-const": "error",
      // 禁止使用 var。
      "no-var": "error",
      // 优先使用模板字符串。
      "prefer-template": "error",
    },
  },
  // 关闭与 Prettier 冲突的规则，必须放在最后。
  eslintConfigPrettier,
);
