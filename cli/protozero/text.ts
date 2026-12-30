// Lays out the static HTML of a terminal page in cells, as terminal.ts makes the browser do. It refuses everything that docs/prototypes.md does not allow, so that the text never differs from the preview without a message.
import { cells } from "./cells.ts";

type Element = { tag: string; classes: string[]; style: string; children: Node[] };
type Node = string | Element;
type Box = { left: number; top: number; right: number; bottom: number };

const CLASS = /^(pane|bold|inverse|[fb]g-(bright-)?(black|red|green|yellow|blue|magenta|cyan|white))$/;
const ENTITIES: Record<string, string> = { "&amp;": "&", "&lt;": "<", "&gt;": ">", "&quot;": '"', "&#x27;": "'" };
const plain = (html: string) => html.replace(/&(amp|lt|gt|quot|#x27);/g, (entity) => ENTITIES[entity]);

/** The elements of the HTML that React writes, where every attribute has quotes and every special character is an entity. */
function parse(html: string) {
  const root: Element = { tag: "div", classes: [], style: "", children: [] };
  const open = [root];
  for (const [, close, tag, attributes, text] of html.matchAll(/<(\/?)([\w-]+)([^>]*)>|([^<]+)/g)) {
    if (close) open.pop();
    else if (text) open.at(-1)!.children.push(checked(plain(text)));
    else {
      const read = (name: string) => plain(attributes.match(new RegExp(` ${name}="([^"]*)"`))?.[1] ?? "");
      const el = { tag, classes: read("class").split(/\s+/).filter(Boolean), style: read("style"), children: [] };
      if (!["div", "span", "a"].includes(tag)) throw new Error(`a terminal page cannot use <${tag}>, only <div>, <span> and <a>`);
      const unknown = el.classes.find((name) => !CLASS.test(name));
      if (unknown) throw new Error(`a terminal page cannot use the class "${unknown}"`);
      if (el.style && !el.classes.includes("pane")) throw new Error(`only an element with the class pane can have a style, not style="${el.style}"`);
      open.at(-1)!.children.push(el);
      open.push(el);
    }
  }
  return root;
}

function checked(text: string) {
  const control = text.match(/[\0-\x09\x0b-\x1f\x7f-\x9f]/)?.[0];
  if (control) throw new Error(`a text has the control character ${JSON.stringify(control)}; use spaces, and classes for colours`);
  return text;
}

function place({ style }: Element) {
  const sides = Object.fromEntries(style.split(";").map((rule) => rule.split(":")));
  const [left, top, width, height] = [["left", "ch"], ["top", "lh"], ["width", "ch"], ["height", "lh"]].map(([name, unit]) => {
    const { [name]: value = "", ...rest } = sides;
    if (Object.keys(rest).length !== 3 || !new RegExp(`^(0|\\d+${unit})$`).test(value)) {
      throw new Error(`a pane needs a style with only left and width in whole ch, and top and height in whole lh, not style="${style}"`);
    }
    return parseInt(value);
  });
  return { left, top, right: left + width, bottom: top + height };
}

/** The text of the screen. Without `rows`, the page prints lines: they wrap at `cols`, and there is one row for each. */
export function layout(html: string, cols: number, rows: number | null) {
  const grid: string[][] = [];
  const row = (y: number) => {
    while (grid.length <= y) grid.push(Array(cols).fill(" "));
    return grid[y];
  };
  if (rows) row(rows - 1);

  // The second cell of a wide character is "". When one half is covered, the other half becomes empty.
  function put(x: number, y: number, text: string, width: number) {
    const line = row(y);
    if (line[x] === "") line[x - 1] = " ";
    if (line[x + width] === "") line[x + width] = " ";
    line[x] = text;
    if (width === 2) line[x + 1] = "";
  }

  function draw(nodes: Node[], at: Box, clip: Box) {
    const panes: Element[] = [];
    let [x, y, begun] = [0, 0, false];
    const next = () => ([x, y, begun] = [0, y + 1, false]);
    const flow = (nodes: Node[]) => {
      for (const node of nodes) {
        if (typeof node === "string") {
          for (const { text, width } of cells(node)) {
            if (text === "\n") {
              next();
              continue;
            }
            if (!rows && x + width > cols) next();
            const [left, top] = [at.left + x, at.top + y];
            if (top < clip.bottom) {
              if (left + width <= clip.right) put(left, top, text, width);
              else if (left < clip.right) put(left, top, " ", 1);
            }
            x += width;
            begun = true;
          }
        } else if (node.classes.includes("pane")) {
          if (!rows) throw new Error('a page with the terminal type "output" cannot use the class pane');
          panes.push(node);
        } else {
          if (node.tag === "div" && begun) next();
          flow(node.children);
          if (node.tag === "div" && begun) next();
        }
      }
    };
    flow(nodes);
    // The browser draws panes over the text around them, in the order of the page.
    for (const pane of panes) {
      const { left, top, right, bottom } = place(pane);
      const box = { left: at.left + left, top: at.top + top, right: at.left + right, bottom: at.top + bottom };
      const inside = { ...box, right: Math.min(box.right, clip.right), bottom: Math.min(box.bottom, clip.bottom) };
      for (let y = inside.top; y < inside.bottom; y++) for (let x = inside.left; x < inside.right; x++) put(x, y, " ", 1);
      draw(pane.children, box, inside);
    }
  }

  const screen = { left: 0, top: 0, right: cols, bottom: rows ?? Infinity };
  draw(parse(html).children, screen, screen);
  return grid.map((line) => `${line.join("").replace(/ +$/, "")}\n`).join("");
}
