import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

/* The phone page (phone.html), served by src-tauri/src/remote.rs. A build of
   its own because it has to run on iOS 12 (Safari 12.1), the last system for an
   iPhone 6: esbuild rewrites the syntax, `oldBrowsers` the CSS, and
   src/phone/compat.ts adds the missing browser features. */

interface Decl {
  prop: string;
  value: string;
}
interface Rule {
  selector: string;
  selectors: string[];
  nodes: (Decl | object)[];
  parent?: { type: string; name?: string };
  cloneAfter(o: object): Rule;
  removeAll(): void;
  append(d: Decl): void;
}

/** `a:is(.b, .c) d` -> [`a.b d`, `a.c d`]. */
export function expandIs(selector: string): string[] {
  const at = selector.indexOf(":is(");
  if (at < 0) return [selector];
  const parts: string[] = [];
  let depth = 1;
  let from = at + 4;
  let i = from;
  for (; depth > 0; i++) {
    const c = selector[i];
    if (c === undefined) throw new Error(`unbalanced: ${selector}`);
    if (c === "(" || c === "[") depth++;
    else if (c === ")" || c === "]") depth--;
    if (depth === 0 || (c === "," && depth === 1)) {
      parts.push(selector.slice(from, i).trim());
      from = i + 1;
    }
  }
  return parts.flatMap((p) => expandIs(selector.slice(0, at) + p + selector.slice(i)));
}

/** Where the browser has no flex gap (`nogap`, set by compat.ts), margins stand in. */
export function gapFallback(decls: Decl[]): Decl | null {
  const get = (p: string) => decls.find((d) => d.prop === p)?.value;
  const gap = get("gap");
  if (!gap || !/flex$/.test(get("display") ?? "")) return null;
  const [row, column = row] = gap.split(/\s+/) as [string, string?];
  return (get("flex-direction") ?? "row").startsWith("column")
    ? { prop: "margin-top", value: row }
    : { prop: "margin-left", value: column! };
}

const oldBrowsers = {
  postcssPlugin: "old-browsers",
  Once(css: { walkRules(cb: (r: Rule) => void): void }) {
    css.walkRules((rule) => {
      if (rule.parent?.name?.endsWith("keyframes")) return;
      if (/:is\(|:where\(/.test(rule.selector)) {
        rule.selectors = rule.selectors
          .map((s) => s.replace(/:where\((\.svelte-\w+)\)/g, "$1"))
          .flatMap(expandIs);
      }
      const margin = gapFallback(rule.nodes.filter((n): n is Decl => "prop" in n));
      if (margin) {
        const selectors = rule.selectors.map(
          (s) => `${s.startsWith(":root") ? s.replace(":root", ":root.nogap") : `:root.nogap ${s}`} > * + *`,
        );
        const extra = rule.cloneAfter({ selectors });
        extra.removeAll();
        extra.append(margin);
      }
    });
  },
};

export default defineConfig({
  plugins: [svelte()],
  define: { "import.meta.env.VITE_PHONE": JSON.stringify("1") },
  css: { postcss: { plugins: [oldBrowsers as never] } },
  build: {
    target: "safari12",
    cssTarget: "safari12",
    emptyOutDir: false,
    rollupOptions: { input: "phone.html" },
  },
});
