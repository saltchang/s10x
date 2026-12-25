// Runs in the iframe before the page's own code. It talks to the shell with messages only, because in a CSP sandbox the shell cannot read this document.
import { createElement, type ComponentType } from "react";
import { createRoot } from "react-dom/client";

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

const layer = document.createElement("div");
// A popover, so that the numbers also show above a modal dialog of the page.
layer.popover = "manual";
layer.style.cssText = "all:initial;position:fixed;inset:0;pointer-events:none";
const shadow = layer.attachShadow({ mode: "closed" });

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

function draw() {
  if (!picking) return;
  if (picked.some((el) => !el.isConnected)) {
    picked = picked.filter((el) => el.isConnected);
    report();
  }
  shadow.replaceChildren(
    ...picked.map((el, i) => {
      const { left, top, width, height } = el.getBoundingClientRect();
      const box = document.createElement("div");
      box.style.cssText = `position:fixed;left:${left}px;top:${top}px;width:${width}px;height:${height}px;box-sizing:border-box;border:2px solid #d6336c`;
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

window.addEventListener("message", (e) => {
  if (e.source === parent && typeof e.data?.pick === "boolean") setPicking(e.data.pick);
});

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
