// Runs in the iframe of a terminal page: the grid of cells, the colours and the Tab key. text.ts lays out the same elements and classes without a browser.

const NAMES = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
const ALL = [...NAMES, ...NAMES.map((name) => `bright-${name}`)];
// The background, the text, then the 16 colours in the order of ALL.
const PALETTES = {
  dark: "#1b1d22 #d8dbe2 #1b1d22 #f0616d #7fc77a #e3b341 #6ca4f8 #cf8ef4 #4fc1cf #d8dbe2 #7f8795 #ff8a93 #a2e09c #f5d071 #9cc2ff #e2b3ff #86dde8 #ffffff",
  light: "#ffffff #24292f #24292f #b3202c #1a6e2e #7d5600 #1f56c4 #8330b5 #0a6a78 #d5d9e0 #646c78 #d02f3c #22863a #946800 #2f6be0 #9a46cc #0d7e8e #f3f5f8",
};

const palette = (values: string) => {
  const [back, text, ...colours] = values.split(" ");
  return `--background:${back};--foreground:${text};${ALL.map((name, i) => `--${name}:${colours[i]}`).join(";")}`;
};

// Without colours, the colour classes have no rule at all, as a terminal then gets no colour codes. So a text in an inverse line stays readable.
const COLOURED = ':where(:root:not([data-palette="none"]))';
const CSS = `
:root { ${palette(PALETTES.dark)} }
:root[data-palette="light"] { ${palette(PALETTES.light)} }
@media (prefers-color-scheme: light) { :root[data-palette="none"] { ${palette(PALETTES.light)} } }
html { overflow: hidden; scrollbar-width: none; line-height: 20px; font-family: ui-monospace, Menlo, Consolas, "DejaVu Sans Mono", monospace; font-variant-ligatures: none; white-space: pre; color: var(--foreground); background: var(--background); }
body { margin: 0; }
/* Half a cell of room, so that a font a little wider than its cell does not wrap too early. */
html[data-terminal="output"] { overflow: hidden auto; }
html[data-terminal="output"] body { width: calc(100vw + 5px); white-space: break-spaces; line-break: anywhere; }
html::-webkit-scrollbar { display: none; }
a { color: inherit; text-decoration: none; }
/* In px, because a browser rounds 1ch down, and the loss adds up along a line. */
.cell { display: inline-block; width: 10px; height: 20px; vertical-align: top; text-align: center; }
.wide { width: 20px; }
.pane { position: absolute; overflow: hidden; font-weight: 400; color: var(--foreground); background: var(--background); }
.bold { font-weight: 700; }
${ALL.map((name) => `${COLOURED} .fg-${name} { color: var(--${name}); }\n${COLOURED} .bg-${name} { background: var(--${name}); }`).join("\n")}
.inverse { color: var(--background); background: var(--foreground); }
`;

/** The type is "screen" for a program that fills the screen, and "output" for one that prints lines. */
export function terminal(type: "screen" | "output") {
  const html = document.documentElement;
  html.dataset.terminal = type;
  html.dataset.palette = "dark";
  const style = document.createElement("style");
  style.textContent = CSS;
  document.head.append(style);

  // A cell is 10 × 20 px with any font, so that a page can count its columns and rows from the size of its window.
  const probe = document.createElement("span");
  probe.style.cssText = "position:absolute;width:100ch";
  document.body.append(probe);
  let size = 16;
  // The second round corrects the rounding of glyph widths, which differs between font sizes.
  for (let i = 0; i < 2; i++) {
    html.style.fontSize = `${size}px`;
    size *= 1000 / probe.getBoundingClientRect().width;
  }
  html.style.fontSize = `${size}px`;
  probe.remove();

  addEventListener("message", (e) => {
    if (e.source === parent && e.data?.palette) html.dataset.palette = e.data.palette;
  });
  // The page still gets the key. Without this, Tab would also move the focus out of the page.
  addEventListener("keydown", (e) => {
    if (e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey) e.preventDefault();
  });
}
