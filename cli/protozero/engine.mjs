// The Protozero engine that `s10x protozero` runs: node engine.mjs serve|build|text|check <prototypes dir> [port|output dir] [columns] [rows]
import { parse } from "@babel/parser";
import * as esbuild from "esbuild";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import vm from "node:vm";
import { layout } from "./text.ts";

const [, , command, root, arg, cols, rows] = process.argv;
const here = import.meta.dirname;
const module = (name) => path.join(here, "node_modules", name);
const ID = /^[\w-]+$/;

const files = (dir) =>
  fs.existsSync(dir)
    ? fs.readdirSync(dir, { recursive: true, withFileTypes: true })
        .filter((f) => f.isFile())
        .map((f) => path.join(f.parentPath, f.name))
        .sort()
    : [];
const components = (dir) => files(path.join(dir, "components")).filter((f) => f.endsWith(".tsx"));
const flat = (pages) => pages.flatMap((p) => [p, ...flat(p.children)]);
const shown = (file) => path.join("prototypes", path.relative(root, file));

// The plans, each with its site.json in one full form: every title set, every list present. `error` says what is wrong with it.
function loadPlans() {
  return fs.readdirSync(root, { withFileTypes: true })
    .filter((d) => d.isDirectory() && ["site.json", "pages"].some((f) => fs.existsSync(path.join(root, d.name, f))))
    .map((d) => d.name)
    .sort()
    .map((id) => {
      const file = path.join(root, id, "site.json");
      try {
        const site = JSON.parse(fs.readFileSync(file, "utf8"));
        const pages = list(site.pages, "pages", page);
        const ids = flat(pages).map((p) => p.id);
        const twice = ids.find((p, i) => ids.indexOf(p) !== i);
        if (twice) throw new Error(`the page ${twice} is listed twice`);
        return { id, title: String(site.title ?? id), pages };
      } catch (e) {
        const error = e.code === "ENOENT" ? "the file is missing" : e.message;
        return { id, title: id, pages: [], error: `${shown(file)}: ${error}` };
      }
    });
}

function list(value, name, each) {
  if (!Array.isArray(value)) throw new Error(`${name} must be a list`);
  return value.map(each);
}

function named(value, name) {
  if (typeof value?.id !== "string" || !ID.test(value.id)) {
    throw new Error(`each item of ${name} needs an id of letters, digits, _ or -`);
  }
  return { id: value.id, title: String(value.title ?? value.id) };
}

function page(value) {
  if (![undefined, "screen", "output"].includes(value?.terminal)) throw new Error('terminal must be "screen" or "output"');
  return {
    ...named(value, "pages"),
    terminal: value.terminal,
    states: list(value.states ?? [], "states", (s) => named(s, "states")),
    params: list(value.params ?? [], "params", (p) => {
      const param = named(p, "params");
      if (param.id === "state") throw new Error("the param id state is taken by the states");
      return { ...param, values: list(p.values, `values of the param ${param.id}`, String) };
    }),
    children: list(value.children ?? [], "children", page),
  };
}

async function bundle(contents, minify, jsxImportSource = "react") {
  const out = await esbuild.build({
    stdin: { contents, resolveDir: here, loader: "tsx" },
    bundle: true,
    write: false,
    outdir: "out",
    format: "iife",
    target: "es2022",
    minify,
    logLevel: "silent",
    // Pages and the engine must share one React, also when the product repo has its own.
    alias: { react: module("react"), "react-dom": module("react-dom") },
    define: { "process.env.NODE_ENV": minify ? '"production"' : '"development"' },
    loader: Object.fromEntries(
      ["png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "woff", "woff2"].map((e) => [`.${e}`, "dataurl"]),
    ),
    // The product repo's tsconfig.json and the sideEffects of its package.json must not change how a page builds.
    tsconfigRaw: { compilerOptions: { jsx: "react-jsx", jsxImportSource } },
    ignoreAnnotations: true,
  });
  const text = (ext) => out.outputFiles.find((f) => f.path.endsWith(ext))?.text ?? "";
  return { js: text(".js"), css: text(".css") };
}

const escape = (text) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);

// Everything is inline: in a CSP sandbox without allow-same-origin, a page cannot load module scripts or fonts from its own server.
const html = (title, { js, css }, head = "") => `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
${head}
<link rel="icon" href="data:,">
<title>${escape(title)}</title>
<style>${css.replaceAll("</style", "<\\/style")}</style>
<div id="root"></div>
<script>${js.replaceAll("</script", "<\\/script").replaceAll("<!--", "<\\!--")}</script>
</html>
`;

// Keeps a page from loading anything from another site, in the preview as in the export.
const CSP = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:">`;

const source = (plan, id) => JSON.stringify(path.join(root, plan.id, "pages", `${id}.tsx`));

async function pageHtml(plan, { id, title, terminal }, minify) {
  const start = (body) => `import { start } from "./frame.ts";\nstart(${JSON.stringify(plan.id)}, ${JSON.stringify(id)});\n${body}`;
  // The JSX runtime of a terminal page is jsx-runtime.ts.
  const [setup, prepare, runtime] = terminal ? ['import { terminal } from "./terminal.ts";', `terminal(${JSON.stringify(terminal)});`, here] : ["", ""];
  let out;
  try {
    // frame.ts comes first, so that sessionStorage works before the page's own modules run.
    out = await bundle(
      `import { render } from "./frame.ts";\n${setup}\nimport Page from ${source(plan, id)};\n${start(`${prepare}render(Page);`)}`,
      minify,
      runtime,
    );
  } catch (e) {
    if (minify || !e.errors) throw e;
    const message = (await esbuild.formatMessages(e.errors, { kind: "error" })).join("\n");
    out = await bundle(`import { showError } from "./frame.ts";\n${start(`showError(${JSON.stringify(message)});`)}`, false);
  }
  return html(title, out, CSP);
}

async function shellHtml(plans, live) {
  const site = JSON.stringify({ plans, live }).replaceAll("<", "\\u003c");
  return html("s10x Protozero", await bundle('import "./shell.tsx";', !live), `<script id="site" type="application/json">${site}</script>`);
}

function soundPlans() {
  const plans = loadPlans();
  const broken = plans.filter((p) => p.error);
  if (broken.length) throw new Error(broken.map((p) => p.error).join("\n"));
  return plans;
}

/** Replaces the folder `out` with these files and prints its path. */
function save(out, files) {
  fs.rmSync(out, { recursive: true, force: true });
  for (const [name, text] of files) {
    fs.mkdirSync(path.dirname(path.join(out, name)), { recursive: true });
    fs.writeFileSync(path.join(out, name), text);
  }
  console.log(out);
}

async function build(out) {
  const plans = soundPlans();
  const pages = [["index.html", await shellHtml(plans, false)]];
  for (const plan of plans) {
    for (const page of flat(plan.pages)) {
      pages.push([path.join(plan.id, `${page.id}.html`), await pageHtml(plan, page, true)]);
    }
  }
  save(out, pages);
}

/** The first screen of a terminal page as static HTML. Effects and timers do not run, so that each export is the same. */
function firstScreen(js, address, cols, rows) {
  const nothing = () => {};
  let html;
  const window = {
    location: new URL(address, "http://localhost"),
    innerWidth: cols * 10,
    innerHeight: rows * 20,
    sessionStorage: { length: 0, key: () => null, getItem: () => null, setItem: nothing, removeItem: nothing, clear: nothing },
    addEventListener: nothing, removeEventListener: nothing,
    setTimeout: nothing, clearTimeout: nothing, setInterval: nothing, clearInterval: nothing,
    // React's server code makes one when it loads.
    MessageChannel: class { port1 = {}; port2 = { postMessage: nothing }; },
    URL, URLSearchParams, TextEncoder, TextDecoder,
    // Standard output holds only the path.
    console: new console.Console(process.stderr),
    done: (text) => (html = text),
  };
  vm.runInNewContext(js, Object.assign(window, { window, self: window }));
  return html;
}

async function text(out, cols, rows) {
  const files = [];
  for (const plan of soundPlans()) {
    for (const { id, terminal, states } of flat(plan.pages).filter((p) => p.terminal)) {
      const { js, css } = await bundle(
        `import { createElement } from "react";\nimport { renderToStaticMarkup } from "react-dom/server.browser";\nimport Page from ${source(plan, id)};\ndone(renderToStaticMarkup(createElement(Page)));`,
        false,
      );
      const file = shown(path.join(root, plan.id, "pages", `${id}.tsx`));
      if (css) throw new Error(`${file}: a terminal page cannot import CSS`);
      for (const state of [null, ...states.map((s) => s.id)]) {
        const query = state ? `?state=${state}` : "";
        try {
          const html = firstScreen(js, `/${encodeURIComponent(plan.id)}/${id}.html${query}`, cols, rows);
          files.push([path.join(plan.id, `${id}${state ? `.${state}` : ""}.txt`), layout(html, cols, terminal === "screen" ? rows : null)]);
        } catch (e) {
          throw new Error(`${file}${query}: ${e.message}`);
        }
      }
    }
  }
  if (!files.length) throw new Error("no page in prototypes/ has terminal in its site.json");
  save(out, files);
}

function serve(port) {
  const listeners = new Set();
  const server = http.createServer(async (request, response) => {
    const send = (status, type, text) =>
      response.writeHead(status, { "content-type": `${type}; charset=utf-8`, "cache-control": "no-store" }).end(text);
    try {
      // A page of another site can point its own domain at 127.0.0.1; the Host header then names that domain.
      if (!/^(localhost|127\.0\.0\.1)(:\d+)?$/.test(request.headers.host ?? "")) return send(403, "text/plain", "forbidden host");
      const { pathname } = new URL(request.url, "http://localhost");
      if (pathname === "/") return send(200, "text/html", await shellHtml(loadPlans(), true));
      if (pathname === "/events") {
        response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-store" }).flushHeaders();
        listeners.add(response);
        return request.on("close", () => listeners.delete(response));
      }
      const [, planId, pageId] = pathname.match(/^\/([^/]+)\/([^/]+)\.html$/) ?? [];
      const plan = loadPlans().find((p) => p.id === decodeURIComponent(planId ?? ""));
      const page = plan && flat(plan.pages).find((p) => p.id === pageId);
      if (!page) return send(404, "text/plain", `site.json lists no page for ${pathname}`);
      send(200, "text/html", await pageHtml(plan, page, false));
    } catch (e) {
      send(500, "text/plain", e.message);
    }
  });
  server.on("error", (e) => fail(e.code === "EADDRINUSE" ? `port ${port} is in use: pick another one with --port` : e.message));
  server.listen(port, "127.0.0.1", () => {
    console.log(`Protozero: http://127.0.0.1:${server.address().port}/\nPress Ctrl+C to stop.`);
  });

  // shortcut: reads the times of every file twice a second, because fs.watch misses files that an editor replaces; use a watcher when a prototype has thousands of files.
  const times = (ext) =>
    files(root).filter((f) => f.endsWith("site.json") === ext).map((f) => {
      const stat = fs.statSync(f, { throwIfNoEntry: false });
      return `${f} ${stat?.mtimeMs} ${stat?.size}`;
    }).join("\n");
  const snapshot = () => ({ site: times(true), page: times(false) });
  let before = snapshot();
  setInterval(() => {
    let now;
    try {
      now = snapshot();
    } catch {
      return; // A folder was removed while it was read; the next round sees the result.
    }
    const event = now.site !== before.site ? "site" : now.page !== before.page ? "page" : null;
    before = now;
    if (event) for (const l of listeners) l.write(`data: ${event}\n\n`);
  }, 500);
}

// The component names a data-pz value can have; null stands for one that the file does not spell out.
function names(value) {
  switch (value?.type) {
    case "StringLiteral":
      return [value.value.split(".")[0]];
    case "JSXExpressionContainer":
      return names(value.expression);
    case "ConditionalExpression":
      return [...names(value.consequent), ...names(value.alternate)];
    case "TemplateLiteral": {
      const head = value.quasis[0].value.cooked;
      return [value.expressions.length === 0 || head.includes(".") ? head.split(".")[0] : null];
    }
    default:
      return [null];
  }
}

function ids(node) {
  if (Array.isArray(node)) return node.flatMap(ids);
  if (typeof node?.type !== "string") return [];
  if (node.type === "JSXAttribute" && node.name.name === "data-pz") return names(node.value);
  return Object.values(node).flatMap(ids);
}

function check() {
  const problems = [];
  const report = (file, message) => problems.push(`${shown(file)}: ${message}`);
  const read = (dir) =>
    components(dir).map((file) => {
      const want = path.basename(file, ".tsx");
      try {
        const found = [...new Set(ids(parse(fs.readFileSync(file, "utf8"), { sourceType: "module", plugins: ["typescript", "jsx"] }).program))];
        if (!found.length) report(file, "no element has data-pz");
        for (const name of found.filter((n) => n !== want)) {
          report(file, name === null
            ? `data-pz must spell out the component name "${want}"`
            : `data-pz has the component name "${name}", but the file is named "${want}"`);
        }
        return { file, names: found.filter((n) => n !== null) };
      } catch (e) {
        report(file, e.message);
        return { file, names: [] };
      }
    });

  const shared = read(root);
  for (const plan of loadPlans()) {
    const dir = path.join(root, plan.id);
    const own = read(dir);
    const all = [...shared, ...own];
    for (const { file, names } of all) {
      for (const name of names) {
        for (const other of all) {
          if (other.file !== file && other.names.includes(name)) report(file, `${shown(other.file)} has the same component name "${name}"`);
        }
      }
    }
    if (plan.error) {
      problems.push(plan.error);
      continue;
    }
    const listed = flat(plan.pages).map((p) => path.join(dir, "pages", `${p.id}.tsx`));
    const exist = files(path.join(dir, "pages"));
    for (const file of listed.filter((f) => !exist.includes(f))) report(file, "site.json lists this page, but the file is missing");
    for (const file of exist.filter((f) => f.endsWith(".tsx") && !listed.includes(f))) report(file, "site.json does not list this page");
  }
  const unique = [...new Set(problems)];
  if (unique.length) fail(unique.join("\n"));
  console.log("prototypes: no problems");
}

function fail(message) {
  console.error(message);
  process.exit(1);
}

try {
  if (command === "check") check();
  else if (command === "build") await build(arg);
  else if (command === "text") await text(arg, Number(cols), Number(rows));
  else serve(Number(arg));
} catch (e) {
  fail(e.message);
}
