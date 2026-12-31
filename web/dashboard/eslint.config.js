// Only `better-tailwindcss` rules here: Biome does everything else, and the two
// must not disagree.
import babelParser from "@babel/eslint-parser";
import betterTailwindcss from "eslint-plugin-better-tailwindcss";

// Babel's parser: typescript-eslint rejects TS 7. JSX is set per extension
// because in .ts it misparses generics.
const parserFor = (jsx) => ({
  parser: babelParser,
  parserOptions: {
    requireConfigFile: false,
    babelOptions: {
      presets: ["@babel/preset-typescript"],
      plugins: jsx ? ["@babel/plugin-syntax-jsx"] : [],
    },
  },
});

const shared = {
    plugins: { "better-tailwindcss": betterTailwindcss },
    settings: {
      "better-tailwindcss": {
        entryPoint: "src/styles/globals.css",
        // The explicit matcher also covers ternary branches inside `cx()`.
        callees: [["cx", [{ match: "strings" }]]],
        variables: [
          ["base", [{ match: "strings" }]],
          ["variants", [{ match: "objectValues" }]],
          ["styles", [{ match: "strings" }]],
          ["className", [{ match: "strings" }]],
        ],
      },
    },
    rules: {
      "better-tailwindcss/no-conflicting-classes": "error",
      "better-tailwindcss/no-duplicate-classes": "error",
      // Custom classes of globals.css must be listed here.
      ["better-tailwindcss/no-unknown-classes"]: [
        "error",
        { ignore: ["glass", "glass-sheen", "bg-field", "animate-rise", "stagger", "dark", "aura", "aura-card"] },
      ],
      "better-tailwindcss/enforce-canonical-classes": "error",
      "better-tailwindcss/enforce-shorthand-classes": "error",
  },
};

export default [
  { ...shared, files: ["src/**/*.tsx"], languageOptions: parserFor(true) },
  { ...shared, files: ["src/**/*.ts"], languageOptions: parserFor(false) },
];
