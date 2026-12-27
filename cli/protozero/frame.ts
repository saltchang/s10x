// Runs in the iframe before the page's own code. It talks to the shell with messages only, because in a CSP sandbox the shell cannot read this document.
import { createElement, type ComponentType } from "react";
import { createRoot } from "react-dom/client";
import { picture } from "./picture.ts";

const root = document.getElementById("root")!;
let pageId = "";

// In a CSP sandbox without allow-same-origin, reading sessionStorage throws. window.name survives a page change inside the iframe, so it holds the data instead.
try {
  window.sessionStorage;
} catch {
  let data: Record<string, string> = {};
  try {
    data = JSON.parse(window.name);
  } catch {
    // The first page of the iframe has no data yet.
  }
  const map = new Map(Object.entries(data));
  const save = () => (window.name = JSON.stringify(Object.fromEntries(map)));
  Object.defineProperty(window, "sessionStorage", {
    value: {
      get length() {
        return map.size;
      },
      key: (i: number) => [...map.keys()][i] ?? null,
      getItem: (k: string) => map.get(String(k)) ?? null,
      setItem: (k: string, v: string) => (map.set(String(k), String(v)), save()),
      removeItem: (k: string) => (map.delete(String(k)), save()),
      clear: () => (map.clear(), save()),
    },
  });
}

const tell = (message: object) => parent.postMessage(message, "*");

export function start(plan: string, page: string) {
  pageId = page;
  tell({ pz: "page", plan, page, query: location.search });
}

export function render(Page: ComponentType) {
  createRoot(root, { onUncaughtError: (e) => showError(String((e as Error)?.stack ?? e)) }).render(createElement(Page));
}

export function showError(message: string) {
  const pre = document.createElement("pre");
  pre.textContent = message;
  pre.setAttribute("role", "alert");
  pre.style.cssText = "margin:0;padding:16px;min-height:100vh;box-sizing:border-box;white-space:pre-wrap;font:13px/1.5 ui-monospace,monospace;color:#8f1d14;background:#fff4f2";
  document.body.style.margin = "0";
  document.body.replaceChildren(pre);
}

// Picking components.

let picking = false;
let picked: Element[] = [];
let pressed: Element | null = null;
let mouse: { x: number; y: number } | null = null;

const layer = document.createElement("div");
// A popover, so that the numbers also show above a modal dialog of the page.
layer.popover = "manual";
layer.style.cssText = "all:initial;position:fixed;inset:0;pointer-events:none";
const shadow = layer.attachShadow({ mode: "open" });

const component = (el: Element) => el.closest("[data-pz]") ?? root;
const outer = (el: Element) => el.parentElement?.closest("[data-pz]") ?? null;

function idOf(el: Element): string {
  if (el === root) return pageId;
  const name = el.getAttribute("data-pz");
  const parent = outer(el);
  const same = [...(parent ?? document).querySelectorAll("[data-pz]")].filter(
    (other) => other.getAttribute("data-pz") === name && outer(other) === parent,
  );
  return `${parent ? idOf(parent) : pageId}/${name}${same.length > 1 ? `#${same.indexOf(el) + 1}` : ""}`;
}

function textOf(el: Element) {
  const field = el as HTMLInputElement;
  const text = (el as HTMLElement).innerText || field.value || field.placeholder || el.getAttribute("aria-label") || el.getAttribute("alt") || "";
  const line = text.replace(/\s+/g, " ").trim();
  return line.length > 80 ? `${line.slice(0, 80)}…` : line;
}

function report() {
  tell({ pz: "picked", items: picked.map((el) => ({ id: idOf(el), text: textOf(el) })) });
}

function toggle(target: Element) {
  const el = component(target);
  picked = picked.includes(el) ? picked.filter((p) => p !== el) : [...picked, el];
  layer.hidePopover();
  layer.showPopover();
  report();
}

function boxOver(el: Element, style: string) {
  const { left, top, width, height } = el.getBoundingClientRect();
  const box = document.createElement("div");
  box.style.cssText = `position:fixed;left:${left}px;top:${top}px;width:${width}px;height:${height}px;box-sizing:border-box;${style}`;
  return box;
}

/** The outline and the ID of the component that a click would pick. */
function hoverMark(el: Element) {
  const { left, right, top, bottom } = el.getBoundingClientRect();
  const { clientWidth, clientHeight } = document.documentElement;
  const label = document.createElement("span");
  label.textContent = idOf(el);
  // Above the component, or below it, or at the bottom of the screen, so that it never covers a number. It grows towards the side with more room.
  const y = top >= 20 ? `bottom:${clientHeight - top}px` : `top:${Math.min(bottom, clientHeight - 20)}px`;
  const x = left + right > clientWidth ? `right:${Math.max(0, clientWidth - right)}px` : `left:${Math.max(0, left)}px`;
  label.style.cssText = `position:fixed;${y};${x};max-width:100%;padding:0 6px;box-sizing:border-box;overflow-wrap:anywhere;font:600 12px/20px system-ui,sans-serif;color:#fff;background:#2a4fb8`;
  return [boxOver(el, "border:1px solid #2a4fb8;background:rgb(42 79 184 / .15)"), label];
}

function draw() {
  if (!picking) return;
  if (picked.some((el) => !el.isConnected)) {
    picked = picked.filter((el) => el.isConnected);
    report();
  }
  // Looked up in each frame, because the page can scroll or change under a still mouse.
  const under = mouse && document.elementFromPoint(mouse.x, mouse.y);
  shadow.replaceChildren(
    ...(under ? hoverMark(component(under)) : []),
    ...picked.map((el, i) => {
      const { left, top } = el.getBoundingClientRect();
      const box = boxOver(el, "border:2px solid #d6336c");
      const number = document.createElement("span");
      number.textContent = String(i + 1);
      number.style.cssText = `position:fixed;left:${Math.max(0, left)}px;top:${Math.max(0, top)}px;min-width:20px;padding:0 5px;box-sizing:border-box;text-align:center;font:700 12px/20px system-ui,sans-serif;color:#fff;background:#d6336c`;
      box.append(number);
      return box;
    }),
  );
  requestAnimationFrame(draw);
}

function setPicking(on: boolean) {
  if (on === picking) return;
  picking = on;
  picked = [];
  if (on) {
    document.documentElement.append(layer);
    layer.showPopover();
    draw();
  } else {
    layer.remove();
  }
  report();
}

// Screenshots.

type Shot = { width: number; height: number; top: boolean };
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
let scrolled: { left: number; top: number } | null = null;

/** Sends a picture of the screen once the shell has given the page this size. With `top`, the page is scrolled to its start. */
async function shoot({ width, height, top }: Shot) {
  if (top) scrolled ??= { left: scrollX, top: scrollY };
  try {
    for (let i = 0; innerWidth !== width || innerHeight !== height; i++) {
      if (i === 100) throw new Error("the page did not get its size");
      await wait(20);
    }
    if (top) scrollTo({ left: 0, top: 0, behavior: "instant" });
    // The page can answer to the new size with a script or a transition.
    await wait(300);
    await document.fonts.ready;
    tell({ pz: "shot", image: await picture(layer) });
  } catch (e) {
    console.error(e);
    tell({ pz: "shot", image: null });
  }
}

/** Goes back to where the page was before the screenshots, once it has its old size. */
async function unscroll() {
  const to = scrolled;
  scrolled = null;
  await wait(100);
  if (to) scrollTo({ ...to, behavior: "instant" });
}

window.addEventListener("message", (e) => {
  if (e.source !== parent) return;
  if (typeof e.data?.pick === "boolean") setPicking(e.data.pick);
  if (e.data?.shoot) shoot(e.data.shoot);
  if (e.data?.shoot === null) unscroll();
});

// A finger does not hover.
window.addEventListener("pointermove", (e) => (mouse = e.pointerType === "touch" ? null : { x: e.clientX, y: e.clientY }), true);
window.addEventListener("pointerout", (e) => e.relatedTarget || (mouse = null), true);

// Listens to the pointer events, because a disabled button gets no click event.
for (const type of ["pointerdown", "pointerup", "pointercancel", "mousedown", "mouseup", "touchstart", "touchend", "click", "dblclick", "auxclick", "contextmenu", "submit"]) {
  window.addEventListener(
    type,
    (e) => {
      if (!picking) return;
      e.stopImmediatePropagation();
      // Cancelling a touch would also stop the page from scrolling.
      if (!type.startsWith("touch")) e.preventDefault();
      const target = e.target instanceof Element ? e.target : root;
      if (type === "pointerdown") pressed = (e as PointerEvent).button === 0 ? target : null;
      if (type === "pointercancel") pressed = null;
      if (type === "pointerup" && pressed && component(pressed) === component(target)) toggle(target);
      // A click without a pointer comes from the keyboard.
      if (type === "click" && (e as MouseEvent).detail === 0) toggle(target);
    },
    { capture: true, passive: false },
  );
}
