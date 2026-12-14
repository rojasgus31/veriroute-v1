/**
 * SolRoute code theme for Shiki. Every colour is a CSS variable defined in globals.css
 * (--code-*), so the code blocks follow the site palette: the accent for strings, cyan for
 * keywords, amber for numbers, and the ink ramp for everything quiet.
 */
import type { ThemeRegistration } from "shiki";

const v = (name: string) => `var(--code-${name})`;

export const solrouteInk: ThemeRegistration = {
  name: "solroute-ink",
  type: "dark",
  bg: v("bg"),
  fg: v("text"),
  colors: {
    "editor.background": v("bg"),
    "editor.foreground": v("text"),
  },
  settings: [
    { scope: ["comment", "punctuation.definition.comment"], settings: { foreground: v("comment") } },
    { scope: ["string", "string.quoted", "string.template", "markup.inline.raw"], settings: { foreground: v("string") } },
    { scope: ["string.regexp", "constant.character.escape"], settings: { foreground: v("regex") } },
    { scope: ["constant.numeric", "constant.language", "constant.other"], settings: { foreground: v("number") } },
    { scope: ["keyword", "storage", "storage.type", "keyword.control", "keyword.operator.new"], settings: { foreground: v("keyword") } },
    { scope: ["keyword.operator", "punctuation", "meta.brace", "punctuation.separator"], settings: { foreground: v("punct") } },
    { scope: ["entity.name.function", "support.function", "meta.function-call entity.name.function"], settings: { foreground: v("function") } },
    { scope: ["entity.name.type", "entity.name.class", "support.class", "support.type", "entity.other.inherited-class"], settings: { foreground: v("type") } },
    { scope: ["entity.other.attribute-name", "support.type.property-name", "variable.other.property", "meta.object-literal.key", "entity.name.tag"], settings: { foreground: v("property") } },
    { scope: ["variable", "variable.parameter", "variable.other"], settings: { foreground: v("text") } },
    { scope: ["invalid", "invalid.illegal"], settings: { foreground: v("danger") } },
  ],
};
