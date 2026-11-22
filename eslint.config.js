import js from "@eslint/js";
import pluginVue from "eslint-plugin-vue";
import { defineConfigWithVueTs, vueTsConfigs } from "@vue/eslint-config-typescript";
import eslintConfigPrettier from "eslint-config-prettier";
import globals from "globals";

export default defineConfigWithVueTs(
  // 1. 忽略构建产物与 Tauri(Rust) 侧，由各自的工具链负责
  {
    name: "cogx/ignores",
    ignores: ["**/dist/**", "**/*.min.js", "**/src-tauri/**", "node_modules/**", "**/dist-ssr/**"],
  },

  // 2. 基础 JS 规则（仅处理语法与潜在错误）
  js.configs.recommended,
  // 3. Vue 3 推荐规则
  pluginVue.configs["flat/recommended"],
  // 4. TS + Vue 推荐规则
  vueTsConfigs.recommended,

  // 5. 运行环境与项目约定（只保留代码质量规则，样式全部交给 Prettier）
  {
    name: "cogx/rules",
    languageOptions: {
      globals: {
        ...globals.browser,
        ...globals.node,
      },
    },
    rules: {
      // 未使用变量统一由 TS 版本接管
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
      // 代码语义约束（Prettier 不负责这些）
      // 禁止嵌套三元表达式，可读性差
      "no-nested-ternary": "error",
      // this 别名统一命名为 _this，便于检索
      "consistent-this": ["error", "_this"],
      // 对象属性/方法使用 ES6 简写
      "object-shorthand": "error",
      // if/else/for/while 等分支必须带花括号
      curly: "error",
      // switch 必须包含 default 分支
      "default-case": "error",
      // 未被重新赋值的变量必须用 const
      "prefer-const": "error",
      // 禁止使用 var，统一 let/const
      "no-var": "error",
      // 优先使用模板字符串，禁止复杂字符串拼接
      "prefer-template": "error",
    },
  },
  // 6. 关闭所有与 Prettier 冲突的格式规则（必须置于最后）
  eslintConfigPrettier,
);
