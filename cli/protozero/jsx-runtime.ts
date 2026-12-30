// The JSX runtime of terminal pages. It puts each character outside ASCII in a box of one or two cells, because the fonts that draw them have other widths. A page needs to know nothing about it.
import type { ReactNode } from "react";
import { Fragment, jsx as element, jsxs as elements } from "react/jsx-runtime";
import { cells } from "./cells.ts";

export { Fragment };

const ASCII = /^[\n -~]*$/;

function boxed(node: ReactNode, key?: string): ReactNode {
  if (Array.isArray(node)) return node.map((n, i) => boxed(n, `cells-${i}`));
  if (typeof node !== "string" || ASCII.test(node)) return node;
  const parts: ReactNode[] = [];
  for (const { text, width } of cells(node)) {
    if (!ASCII.test(text)) parts.push(element("span", { className: width === 2 ? "cell wide" : "cell", children: text }));
    else if (typeof parts.at(-1) === "string") parts[parts.length - 1] += text;
    else parts.push(text);
  }
  return elements(Fragment, { children: parts }, key);
}

const boxing = (create: typeof element): typeof element => (type, props: any, key) =>
  // A component gets its text as it is, because it can count or cut it.
  create(type, (typeof type === "string" || type === Fragment) && props.children != null ? { ...props, children: boxed(props.children) } : props, key);

export const jsx = boxing(element);
export const jsxs = boxing(elements);
