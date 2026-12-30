// The outer frame: the Site Map on the left, the toolbar on top and the page in an iframe.
import { useLayoutEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import "./shell.css";

type Named = { id: string; title: string };
type Page = Named & { terminal?: "screen" | "output"; states: Named[]; params: (Named & { values: string[] })[]; children: Page[] };
type Plan = Named & { pages: Page[]; error?: string };
type Place = { plan: string; page: string; query: string };
type Item = { id: string; text: string };

const { plans, live }: { plans: Plan[]; live: boolean } = JSON.parse(document.getElementById("site")!.textContent!);

// CSS pixels: the pixels of the screen divided by its scale, which is 3 on these phones and 2 on these tablets.
const DEVICES = [
  // WCAG 2.2 AA, 1.4.10 Reflow: content that scrolls vertically must work at a width of 320 px. The criterion sets no height; 568 is that of the last iPhone with this width.
  { id: "wcag-320", kind: "phone", model: "WCAG 2.2 Reflow", px: 320, high: 568 },
  { id: "galaxy-s26", kind: "phone", model: "Galaxy S26", px: 360, high: 780 },
  { id: "iphone-18-pro", kind: "phone", model: "iPhone 18 Pro", px: 402, high: 874 },
  { id: "iphone-18-pro-max", kind: "phone", model: "iPhone 18 Pro Max", px: 440, high: 956 },
  { id: "ipad-mini", kind: "tablet", model: "iPad mini (A20 Pro)", px: 756, high: 1158 },
  { id: "ipad-pro-11", kind: "tablet", model: "iPad Pro 11″ (M5)", px: 834, high: 1210 },
  { id: "ipad-pro-13", kind: "tablet", model: "iPad Pro 13″ (M5)", px: 1032, high: 1376 },
  { id: "desktop-1280", kind: "desktop", model: null, px: 1280, high: 720 },
  { id: "desktop-1440", kind: "desktop", model: null, px: 1440, high: 810 },
  { id: "desktop-1920", kind: "desktop", model: null, px: 1920, high: 1080 },
] as const;
const KINDS = ["phone", "tablet", "desktop"] as const;
// Any other size. Changing the size of a device by hand switches to it.
const RESPONSIVE = { id: "responsive", kind: "responsive", model: null, px: 800, high: 600 } as const;
type Device = (typeof DEVICES)[number] | typeof RESPONSIVE;
const [MIN, MAX] = [100, 4000];
// The sizes of a terminal page. terminal.ts makes each cell this many pixels wide and high.
const CELL = { width: 10, height: 20 };
const TERMINALS = [{ cols: 80, rows: 24 }, { cols: 120, rows: 40 }];
type Grid = (typeof TERMINALS)[number];
const PALETTES = ["dark", "light", "none"] as const;
type Palette = (typeof PALETTES)[number];
const gridId = ({ cols, rows }: Grid) => `${cols}x${rows}`;
// Percent. The first and the last are also the limits of a typed zoom.
const ZOOMS = [10, 25, 50, 75, 90, 100, 110, 125, 150, 200, 300, 400];
const clamp = (px: number) => Math.min(MAX, Math.max(MIN, Math.round(px)));
const toGrid = (width: number, height: number): Grid => ({ cols: Math.round(clamp(width) / CELL.width), rows: Math.round(clamp(height) / CELL.height) });

const TEXT = {
  en: {
    map: "Site Map", plan: "Plan", state: "State", live: "Live", default: "Default", size: "Screen size", phone: "Phone", tablet: "Tablet", desktop: "Desktop", responsive: "Responsive", width: "Width", height: "Height", landscape: "Landscape", portrait: "Portrait", toLandscape: "Switch to landscape", toPortrait: "Switch to portrait", lock: "Lock device height", terminal: "Terminal", cols: "Columns", rows: "Rows", colsUnit: "columns", rowsUnit: "rows", custom: "Custom", palette: "Colours", dark: "Dark", light: "Light", none: "No colour", zoom: "Zoom", zooms: "Zoom levels", zoomIn: "Zoom in", zoomOut: "Zoom out", fit: "Fit the window",
    components: "Components", select: "Select components", copy: "Copy", copied: "Copied", failed: "Copy failed",
    shoot: "Screenshot", shootNow: "Current screen", shootAll: "All devices", shootSome: "Checked devices", shooting: "Taking screenshots", shot: "Screenshots taken", notShot: "Screenshot failed", maybeBlocked: "No file? This site can block downloads.",
    settings: "Settings", toDark: "Switch to dark mode", toLight: "Switch to light mode", page: "Page", pages: "Pages", noPage: "No page to show.",
  },
  "zh-Hant": {
    map: "網站地圖", plan: "方案", state: "狀態", live: "實際操作", default: "預設", size: "畫面大小", phone: "手機", tablet: "平板", desktop: "桌面", responsive: "響應式", width: "寬度", height: "高度", landscape: "橫向", portrait: "直向", toLandscape: "切換為橫向", toPortrait: "切換為直向", lock: "鎖定裝置高度", terminal: "終端機", cols: "欄數", rows: "列數", colsUnit: "欄", rowsUnit: "列", custom: "自訂", palette: "色票", dark: "深色", light: "淺色", none: "無顏色", zoom: "比例", zooms: "比例選項", zoomIn: "放大", zoomOut: "縮小", fit: "符合視窗",
    components: "元件", select: "選取元件", copy: "複製", copied: "已複製", failed: "複製失敗",
    shoot: "截圖", shootNow: "目前畫面", shootAll: "所有裝置", shootSome: "勾選的裝置", shooting: "截圖中", shot: "已截圖", notShot: "截圖失敗", maybeBlocked: "沒有收到檔案？這個網站可能禁止下載。",
    settings: "設定", toDark: "切換為深色模式", toLight: "切換為淺色模式", page: "頁面", pages: "頁面", noPage: "沒有可以顯示的頁面。",
  },
};
type Lang = keyof typeof TEXT;

const ICONS = {
  map: <path d="M4 7h16M4 12h16M4 17h10" />,
  landscape: <path d="M4 11h16a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM8 7a6 6 0 0 1 9-1M17 3v3h-3" />,
  portrait: <path d="M4 3h8a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM17 8a6 6 0 0 1 1 9M21 17h-3v-3" />,
  minus: <path d="M6 12h12" />,
  plus: <path d="M6 12h12M12 6v12" />,
  down: <path d="M7 10l5 5 5-5" />,
  select: <path d="M5 4l6 15 2-6 6-2z" />,
  copy: <path d="M11 9h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM15 5H6a2 2 0 0 0-2 2v9" />,
  file: <path d="M7 3h7l5 5v11a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM14 3v5h5" />,
  shoot: <path d="M4 8h3l2-3h6l2 3h3a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1zM8.5 13a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0" />,
  copied: <path d="M5 13l4 4L19 7" />,
  light: <path d="M8 12a4 4 0 1 0 8 0 4 4 0 1 0-8 0M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4" />,
  dark: <path d="M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10z" />,
};

// A CSP sandbox gives the origin "null". It blocks downloads unless it has allow-downloads, and no script can tell.
const { origin } = self;

// The user's own choice of language and theme. In a CSP sandbox without allow-same-origin, localStorage throws and a choice lasts until the reload.
function load(name: string) {
  try {
    return localStorage.getItem(`s10x-protozero.${name}`);
  } catch {
    return null;
  }
}

function save(name: string, value: string | null) {
  try {
    if (value) localStorage.setItem(`s10x-protozero.${name}`, value);
    else localStorage.removeItem(`s10x-protozero.${name}`);
  } catch {
    // See load().
  }
}

const systemDark = matchMedia("(prefers-color-scheme: dark)");

const flat = (pages: Page[]): Page[] => pages.flatMap((p) => [p, ...flat(p.children)]);
// Titles in the copied text. The ID follows, because an agent finds the files by it.
const label = ({ id, title }: Named) => (id === title.toLowerCase() ? title : `${title} (${id})`);
const url = ({ plan, page, query }: Place) => `${encodeURIComponent(plan)}/${page}.html${query}`;

function place(planId: string, pageId: string, query = ""): Place {
  const plan = plans.find((p) => p.id === planId) ?? plans[0];
  const pages = flat(plan?.pages ?? []);
  const page = pages.find((p) => p.id === pageId);
  return { plan: plan?.id ?? "", page: (page ?? pages[0])?.id ?? "", query: page ? query : "" };
}

// The address of the shell holds everything a reload must keep: #<device>[-rotated][-fixed][@<zoom>]/<plan>/<page>?<state and params>, where the device can be responsive-<width>x<height>. For a terminal page, <columns>x<rows>-<palette> takes the place of the device.
function readHash() {
  const [, size = "", plan = "", page = "", query = ""] = location.hash.match(/^#([^/]*)\/([^/]*)\/([^?]*)(.*)$/) ?? [];
  const [, id, rotated, fixed, w, h, zoom] = size.match(/^(.*?)(-rotated)?(-fixed)?(?:-(\d+)x(\d+))?(?:@(\d+))?$/)!;
  const [, cols, rows, palette] = id.match(/^(\d+)x(\d+)-(\w+)$/) ?? [];
  return {
    grid: rows ? toGrid(+cols * CELL.width, +rows * CELL.height) : TERMINALS[0],
    palette: PALETTES.find((p) => p === palette) ?? "dark",
    device: [...DEVICES, RESPONSIVE].find((d) => d.id === id) ?? DEVICES.find((d) => d.id === (innerWidth > 700 ? "desktop-1280" : "iphone-18-pro"))!,
    rotated: !!rotated,
    fixed: !!fixed,
    free: h ? { width: clamp(+w), height: clamp(+h) } : { width: RESPONSIVE.px, height: RESPONSIVE.high },
    // null fits the page to the window.
    zoom: zoom ? Math.min(ZOOMS.at(-1)!, Math.max(ZOOMS[0], +zoom)) : null,
    at: place(decodeURIComponent(plan), page, query),
  };
}

function Icon({ name }: { name: keyof typeof ICONS }) {
  return <svg viewBox="0 0 24 24" aria-hidden="true">{ICONS[name]}</svg>;
}

/** A button with an icon. Its name shows only on hover, or beside the icon with `wide` when there is room. */
function Tool({ icon, name, wide, children, ...props }: { icon: keyof typeof ICONS; name: string; wide?: boolean; children?: ReactNode } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button title={name} {...props}><Icon name={icon} /><span className={wide ? "wide name" : "name"}>{name}</span>{children}</button>;
}

/** A number that applies while it is typed. A value out of range goes away when the field loses the focus. */
function NumberField({ name, value, set, min = MIN, max = MAX }: { name: string; value: number; set: (value: number) => void; min?: number; max?: number }) {
  const [draft, setDraft] = useState<string | null>(null);
  function type(text: string) {
    setDraft(text);
    if (+text >= min && +text <= max) set(Math.round(+text));
  }
  return <input type="number" aria-label={name} min={min} max={max} value={draft ?? value} onChange={(e) => type(e.target.value)} onBlur={() => setDraft(null)} />;
}

/** An edge or corner of the device to drag. The number fields do the same for the keyboard. */
function Grip({ side, drag }: { side: "right" | "bottom" | "corner"; drag: (dx: number, dy: number, start: boolean) => void }) {
  const from = useRef({ x: 0, y: 0 });
  return (
    <div
      className={`grip ${side}`}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        from.current = { x: e.clientX, y: e.clientY };
        // The capture keeps the events here while the pointer is over the iframe.
        e.currentTarget.setPointerCapture(e.pointerId);
        drag(0, 0, true);
      }}
      onPointerMove={(e) => {
        if (e.currentTarget.hasPointerCapture(e.pointerId)) drag(side === "bottom" ? 0 : e.clientX - from.current.x, side === "right" ? 0 : e.clientY - from.current.y, false);
      }}
    />
  );
}

/** The width of each size, centred like the page, and a bar as wide as the page. A click chooses the size. */
function Widths({ sizes, px, scale, room }: { sizes: { name: string; px: number; current: boolean; choose: () => void }[]; px: number; scale: number; room: number }) {
  const [hint, setHint] = useState<string | null>(null);
  const sorted = [...sizes].sort((a, b) => a.px - b.px);
  // A width that does not fit keeps a strip of 14 px at each end, so that every size can be clicked.
  const widths = sorted.map((d, i) => Math.min(d.px * scale, room - 28 * (sorted.length - 1 - i)));
  return (
    <div className="widths">
      <i style={{ width: widths.at(-1) }} />
      {sorted.map(({ name, current, choose }, i) => (
        // The list of sizes does the same for the keyboard.
        <button key={name} tabIndex={-1} aria-label={name} aria-pressed={current} style={{ width: widths[i], zIndex: sorted.length - i }} onClick={choose} onPointerEnter={() => setHint(name)} onPointerLeave={() => setHint(null)} />
      ))}
      {/* Over the wider sizes and under the others, so that each shows its colour under the mouse. */}
      <i className="now" style={{ width: px * scale, zIndex: widths.filter((w) => w > px * scale).length }} />
      <span aria-hidden="true">{hint}</span>
    </div>
  );
}

/** A scale along one side of the device, in units of this many of the page's own pixels. */
function Ruler({ side, px, scale, unit }: { side: "top" | "left"; px: number; scale: number; unit: number }) {
  const step = [100, 200, 500].find((s) => s * scale >= 50) ?? 1000;
  const marks = Array.from({ length: Math.floor((px / step) * 10) + 1 }, (_, i) => ({ at: (i * step * scale) / 10, long: i % 10 === 0 ? 18 : i % 5 === 0 ? 8 : 4, value: (i * step) / 10 / unit }));
  const [length, top] = [px * scale, side === "top"];
  return (
    <svg className={`ruler ${side}`} aria-hidden="true" width={top ? length : 18} height={top ? 18 : length}>
      <path d={marks.map(({ at, long }) => (top ? `M${at} 18v${-long}` : `M18 ${at}h${-long}`)).join("")} />
      {marks.filter(({ at, long }) => long === 18 && at + 30 < length).map(({ at, value }) => (
        <text key={value} transform={top ? `translate(${at + 3} 9)` : `translate(1 ${at + 3}) rotate(90)`}>{value}</text>
      ))}
    </svg>
  );
}

/** The zoom to type, to choose from a list, or to change by one step. */
function Zoom({ text, zoom, percent, set }: { text: (typeof TEXT)[Lang]; zoom: number | null; percent: number; set: (zoom: number | null) => void }) {
  const [less, more] = [ZOOMS.findLast((z) => z < percent), ZOOMS.find((z) => z > percent)];
  const levels = [...new Set([...ZOOMS, zoom ?? 100])].sort((a, b) => a - b);
  return (
    <div role="group" aria-label={text.zoom} className="zoom">
      <Tool icon="minus" name={text.zoomOut} disabled={!less} onClick={() => set(less!)} />
      <NumberField name={text.zoom} value={percent} set={set} min={ZOOMS[0]} max={ZOOMS.at(-1)} />
      <span>%</span>
      <span className="levels">
        <Icon name="down" />
        <select aria-label={text.zooms} title={text.zooms} value={zoom ?? ""} onChange={(e) => set(+e.target.value || null)}>
          <option value="">{text.fit}</option>
          {levels.map((z) => <option key={z} value={z}>{z}%</option>)}
        </select>
      </span>
      <Tool icon="plus" name={text.zoomIn} disabled={!more} onClick={() => set(more!)} />
    </div>
  );
}

function SiteMap({ pages, current, open }: { pages: Page[]; current: string; open: (page: string) => void }) {
  return (
    <ul>
      {pages.map((p) => (
        <li key={p.id}>
          <button aria-current={p.id === current ? "page" : undefined} onClick={() => open(p.id)}><Icon name="file" />{p.title}</button>
          {p.children.length > 0 && <SiteMap pages={p.children} current={current} open={open} />}
        </li>
      ))}
    </ul>
  );
}

function Shell() {
  const [initial] = useState(readHash);
  const [device, setDevice] = useState<Device>(initial.device);
  const [rotated, setRotated] = useState(initial.rotated);
  const [fixed, setFixed] = useState(initial.fixed);
  const [free, setFree] = useState(initial.free);
  const [grid, setGrid] = useState(initial.grid);
  const [palette, setPalette] = useState<Palette>(initial.palette);
  const [zoom, setZoom] = useState(initial.zoom);
  const [at, setAt] = useState(initial.at);
  const [mapOpen, setMapOpen] = useState(innerWidth > 700);
  const [picking, setPicking] = useState(false);
  const [items, setItems] = useState<Item[]>([]);
  const [copied, setCopied] = useState<"copied" | "failed" | null>(null);
  const [checked, setChecked] = useState<string[]>([]);
  // The size of the page while it is on a screenshot.
  const [pose, setPose] = useState<{ width: number; height: number } | null>(null);
  const [shots, setShots] = useState<{ step: "shooting" | "shot" | "notShot"; done: number; total: number } | null>(null);
  const [lang, setLang] = useState<Lang>(() => (load("lang") ?? navigator.language).startsWith("zh") ? "zh-Hant" : "en");
  const [theme, setTheme] = useState(() => load("theme"));
  const [system, setSystem] = useState(systemDark.matches);
  const [area, setArea] = useState({ width: 0, height: 0 });
  const frame = useRef<HTMLIFrameElement>(null);
  const room = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  // The listeners below live as long as the shell, so they read the current values here.
  const now = useRef({ at, picking, palette });
  now.current = { at, picking, palette };

  const plan = plans.find((p) => p.id === at.plan);
  const page = flat(plan?.pages ?? []).find((p) => p.id === at.page);
  const query = new URLSearchParams(at.query);
  const text = TEXT[lang];
  const other: Lang = lang === "en" ? "zh-Hant" : "en";
  const terminal = page?.terminal;
  const isFree = device === RESPONSIVE;
  const turned = rotated && !isFree && !terminal;
  const locked = fixed && !isFree;
  const dark = theme ? theme === "dark" : system;

  function go(to: Place) {
    setAt(to);
    // replace also reloads the same address, and adds no step to the browser's history.
    if (to.page) frame.current?.contentWindow!.location.replace(new URL(url(to), location.href));
  }

  function choose(name: string, value: string) {
    if (value) query.set(name, value);
    else query.delete(name);
    go({ ...at, query: query.size ? `?${query}` : "" });
  }

  useLayoutEffect(() => {
    const onMessage = ({ source, data }: MessageEvent) => {
      if (source !== frame.current?.contentWindow) return;
      if (data?.pz === "page") {
        setAt({ plan: data.plan, page: data.page, query: data.query });
        setItems([]);
        frame.current!.contentWindow!.postMessage({ pick: now.current.picking, palette: now.current.palette }, "*");
      }
      if (data?.pz === "picked") {
        setItems(data.items);
        setCopied(null);
      }
    };
    const onHash = () => {
      const next = readHash();
      setDevice(next.device);
      setRotated(next.rotated);
      setFixed(next.fixed);
      setFree(next.free);
      setGrid(next.grid);
      setPalette(next.palette);
      setZoom(next.zoom);
      go(next.at);
    };
    addEventListener("message", onMessage);
    addEventListener("hashchange", onHash);
    if (live) {
      new EventSource("events").onmessage = (e) => (e.data === "site" ? location.reload() : go(now.current.at));
    }
    systemDark.addEventListener("change", (e) => setSystem(e.matches));
    const observer = new ResizeObserver(([entry]) => setArea(entry.contentRect));
    observer.observe(room.current!);
  }, []);

  // A phone or tablet keeps its turn beside the others. A desktop is wide already, so it starts unturned.
  const sides = (d: Device) => (turned && (d.kind === "desktop") === (device.kind === "desktop") ? [d.high, d.px] : [d.px, d.high]);
  const [px, high] = terminal ? [grid.cols * CELL.width, grid.rows * CELL.height] : isFree ? [free.width, free.height] : sides(device);
  // null fills the space.
  const set = terminal || isFree || locked ? high : null;
  // A page that does not fit is scaled down, so the page's breakpoints still see the chosen width. The zoom never changes the size of the page.
  const fit = area.width ? Math.min(1, area.width / px, set ? area.height / set : 1) : 1;
  const shown = set ?? area.height / fit;
  const scale = zoom ? zoom / 100 : fit;
  const wide = px > shown;
  const size = terminal ? `${gridId(grid)}-${palette}` : `${device.id}${turned ? "-rotated" : ""}${locked ? "-fixed" : ""}${isFree ? `-${px}x${high}` : ""}`;

  useLayoutEffect(() => {
    history.replaceState(null, "", `#${size}${zoom ? `@${zoom}` : ""}/${encodeURIComponent(at.plan)}/${at.page}${at.query}`);
  }, [size, zoom, at]);

  useLayoutEffect(() => frame.current?.contentWindow!.postMessage({ palette }, "*"), [palette]);

  useLayoutEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.style.colorScheme = theme ?? "";
  }, [lang, theme]);

  function chooseLang() {
    save("lang", other);
    setLang(other);
  }

  function chooseTheme() {
    // Back at the system's theme, the frame follows the system again.
    const next = dark === system ? (dark ? "light" : "dark") : null;
    save("theme", next);
    setTheme(next);
  }

  function pick() {
    setPicking(!picking);
    frame.current?.contentWindow!.postMessage({ pick: !picking }, "*");
  }

  async function copy() {
    const state = page!.states.find((s) => s.id === query.get("state"));
    const notes = [device.model, turned && (wide ? text.landscape : text.portrait)].filter(Boolean);
    const head = [
      `${text.plan}: ${label(plan!)}`,
      `${text.state}: ${state ? label(state) : text.live}`,
      ...page!.params.map((p) => `${label(p)}: ${query.get(p.id) ?? text.default}`),
      `${text.size}: ${terminal ? `${text.terminal} ${grid.cols} ${text.colsUnit} × ${grid.rows} ${text.rowsUnit}` : `${text[device.kind]} ${px} × ${Math.round(shown)} px${notes.length ? ` (${notes.join(", ")})` : ""}`}`,
    ];
    const lines = items.map(({ id, text }, i) => `${i + 1}. ${id}${text && ` "${text}"`}`);
    setCopied((await toClipboard([head.join(" / "), ...lines].join("\n"))) ? "copied" : "failed");
  }

  /** Saves a PNG of each device, or of the current screen. The one page takes each size in turn, so that it keeps its live data. */
  async function shoot(devices: readonly Device[] | null) {
    menu.current!.hidePopover();
    const target = frame.current!.contentWindow!;
    const sizes = devices?.map((d) => ({ id: d.id, size: sides(d) })) ?? [{ id: terminal ? gridId(grid) : device.id, size: [px, Math.round(shown)] }];
    const name = [at.plan, at.page, ...query.values()].join("-");
    let done = 0;
    for (const { id, size: [width, height] } of sizes) {
      setShots({ step: "shooting", done, total: sizes.length });
      const image = reply(target);
      target.postMessage({ shoot: { width, height, top: !!devices } }, "*");
      setPose({ width, height });
      const blob = await image;
      if (!blob) break;
      download(blob, `${`${name}-${id}`.replace(/[^\p{L}\p{N}._-]+/gu, "_")}-${width}x${height}.png`);
      done++;
    }
    setPose(null);
    if (devices) target.postMessage({ shoot: null }, "*");
    setShots({ step: done === sizes.length ? "shot" : "notShot", done, total: sizes.length });
  }

  function resize(width: number, height: number) {
    if (terminal) return setGrid(toGrid(width, height));
    setFree({ width: clamp(width), height: clamp(height) });
    setDevice(RESPONSIVE);
  }

  function chooseDevice(next: Device) {
    if (next === RESPONSIVE) return resize(px, shown);
    setRotated(sides(next)[0] !== next.px);
    setDevice(next);
  }

  function rotate() {
    if (isFree) return resize(shown, px);
    // A height that fills the space has no other side to swap with, so the device takes its own.
    setFixed(true);
    setRotated(device.px > device.high === wide);
  }

  const start = useRef({ px, shown, scale });
  function drag(dx: number, dy: number, first: boolean) {
    if (first) start.current = { px, shown, scale };
    const from = start.current;
    if (!dx && !dy) return;
    // A device is centred while it fits, so its right edge then moves by half of what its width grows.
    const width = from.px * from.scale;
    const edge = Math.max(width, (area.width + width) / 2) + dx;
    resize(dx ? Math.min(edge, 2 * edge - area.width) / from.scale : from.px, from.shown + dy / from.scale);
  }

  return (
    <div className="shell" inert={shots?.step === "shooting"}>
      <header>
        <Tool icon="map" name={text.map} aria-expanded={mapOpen} onClick={() => setMapOpen(!mapOpen)} />
        <div className="params">
          <label>{text.state}
            <select value={query.get("state") ?? ""} onChange={(e) => choose("state", e.target.value)}>
              <option value="">{text.live}</option>
              {page?.states.map((s) => <option key={s.id} value={s.id}>{s.title}</option>)}
            </select>
          </label>
          {page?.params.map((p) => (
            <label key={p.id}>{p.title}
              <select value={query.get(p.id) ?? ""} onChange={(e) => choose(p.id, e.target.value)}>
                <option value="">{text.default}</option>
                {p.values.map((v) => <option key={v}>{v}</option>)}
              </select>
            </label>
          ))}
        </div>
        {terminal && <label className="devices">{text.size}
          <select value={gridId(grid)} onChange={(e) => setGrid(TERMINALS.find((t) => gridId(t) === e.target.value) ?? grid)}>
            {TERMINALS.map((t) => <option key={gridId(t)} value={gridId(t)}>{t.cols} × {t.rows}</option>)}
            {!TERMINALS.some((t) => gridId(t) === gridId(grid)) && <option value={gridId(grid)}>{text.custom}</option>}
          </select>
        </label>}
        {terminal && <label>{text.palette}
          <select value={palette} onChange={(e) => setPalette(e.target.value as Palette)}>
            {PALETTES.map((p) => <option key={p} value={p}>{text[p]}</option>)}
          </select>
        </label>}
        {!terminal && <label className="devices">{text.size}
          <select value={device.id} onChange={(e) => chooseDevice(DEVICES.find((d) => d.id === e.target.value) ?? RESPONSIVE)}>
            {KINDS.map((kind) => (
              <optgroup key={kind} label={text[kind]}>
                {DEVICES.filter((d) => d.kind === kind).map((d) => <option key={d.id} value={d.id}>{d.model ?? text.desktop} · {d.px} × {d.high}</option>)}
              </optgroup>
            ))}
            <option value="responsive">{text.responsive}</option>
          </select>
        </label>}
        {!terminal && <Tool icon={wide ? "landscape" : "portrait"} name={wide ? text.toPortrait : text.toLandscape} onClick={rotate} />}
        {!terminal && <label className="check"><input type="checkbox" disabled={isFree} checked={locked} onChange={(e) => setFixed(e.target.checked)} />{text.lock}</label>}
        <div role="group" aria-label={text.components}>
          <Tool icon="select" name={text.select} wide aria-pressed={picking} onClick={pick} />
          <Tool icon={copied === "copied" ? "copied" : "copy"} name={text.copy} wide disabled={!items.length} onClick={copy}>
            {items.length > 0 && ` (${items.length})`}
          </Tool>
        </div>
        <span role="status" className={copied === "failed" ? "failed" : "name"}>{copied && text[copied]}</span>
        <Tool icon="shoot" name={text.shoot} disabled={!page} popoverTarget="shoot" />
        <div id="shoot" popover="auto" role="group" aria-label={text.shoot} ref={menu}>
          <button onClick={() => shoot(null)}>{text.shootNow}</button>
          {!terminal && <>
            <button onClick={() => shoot(DEVICES)}>{text.shootAll} ({DEVICES.length})</button>
            {KINDS.map((kind) => (
              <fieldset key={kind}>
                <legend>{text[kind]}</legend>
                {DEVICES.filter((d) => d.kind === kind).map((d) => (
                  <label key={d.id} className="check">
                    <input type="checkbox" checked={checked.includes(d.id)} onChange={(e) => setChecked(e.target.checked ? [...checked, d.id] : checked.filter((id) => id !== d.id))} />
                    {d.model ?? text.desktop} · {sides(d).join(" × ")}
                  </label>
                ))}
              </fieldset>
            ))}
            <button disabled={!checked.length} onClick={() => shoot(DEVICES.filter((d) => checked.includes(d.id)))}>{text.shootSome} ({checked.length})</button>
          </>}
        </div>
        {shots && <span role="status" className={shots.step === "notShot" ? "failed" : undefined}>{text[shots.step]} {shots.done}/{shots.total}{shots.step === "shot" && origin === "null" && ` · ${text.maybeBlocked}`}</span>}
        <div role="group" aria-label={text.settings} className="settings">
          <button lang={other} onClick={chooseLang}>{lang === "en" ? "中文" : "EN"}</button>
          <Tool icon={dark ? "light" : "dark"} name={dark ? text.toLight : text.toDark} onClick={chooseTheme} />
        </div>
      </header>
      <nav aria-label={text.map} hidden={!mapOpen}>
        <label className="plan">{text.plan}
          <select value={at.plan} onChange={(e) => go(place(e.target.value, at.page))}>
            {plans.map((p) => <option key={p.id} value={p.id}>{p.title}</option>)}
          </select>
        </label>
        <h2>{text.pages}</h2>
        {plan?.error ? <p role="alert">{plan.error}</p> : <SiteMap pages={plan?.pages ?? []} current={at.page} open={(id) => go(place(at.plan, id))} />}
      </nav>
      <main>
        <div className="size">
          <span className="kind">{text[terminal ? "terminal" : device.kind]} ·</span>
          {terminal ? <>
            <NumberField name={text.cols} value={grid.cols} set={(cols) => setGrid({ ...grid, cols })} min={MIN / CELL.width} max={MAX / CELL.width} />
            <span>×</span>
            <NumberField name={text.rows} value={grid.rows} set={(rows) => setGrid({ ...grid, rows })} min={MIN / CELL.height} max={MAX / CELL.height} />
          </> : <>
            <NumberField name={text.width} value={px} set={(w) => resize(w, shown)} />
            <span>×</span>
            <NumberField name={text.height} value={Math.round(shown)} set={(h) => resize(px, h)} />
            <span>px</span>
          </>}
          {!terminal && device.model && <span className="model">({device.model})</span>}
          <Zoom text={text} zoom={zoom} percent={Math.round(scale * 100)} set={setZoom} />
        </div>
        {/* The space for the page. It is measured apart from the page, whose size depends on it. */}
        <div className="room" ref={room} />
        <div className="view" style={{ overflow: scale > fit ? "auto" : "hidden" }}>
          <div className="sheet">
            <Widths
              sizes={terminal
                ? TERMINALS.map((t) => ({ name: `${t.cols} × ${t.rows}`, px: t.cols * CELL.width, current: gridId(t) === gridId(grid), choose: () => setGrid(t) }))
                : DEVICES.map((d) => ({ name: `${d.model ?? text.desktop} · ${sides(d)[0]} px`, px: sides(d)[0], current: d === device, choose: () => chooseDevice(d) }))}
              px={px} scale={scale} room={Math.max(area.width, px * scale)}
            />
            <div className="device" hidden={!page} style={{ width: px * scale, height: shown * scale }}>
              <div className="along"><Ruler side="top" px={px} scale={scale} unit={terminal ? CELL.width : 1} /></div>
              <div className="down"><Ruler side="left" px={shown} scale={scale} unit={terminal ? CELL.height : 1} /></div>
              <div className="screen">
                {/* src stays the first page. go() changes the page, so that the iframe keeps its window.name. */}
                <iframe
                  ref={frame}
                  title={text.page}
                  src={initial.at.page ? url(initial.at) : undefined}
                  style={{ width: px, height: shown, ...pose, transform: `scale(${scale})` }}
                />
              </div>
              <Grip side="bottom" drag={drag} />
              <Grip side="right" drag={drag} />
              <Grip side="corner" drag={drag} />
            </div>
            {!page && <p>{text.noPage}</p>}
          </div>
        </div>
      </main>
    </div>
  );
}

/** The next picture from the page, or null when the page fails or changes. */
function reply(source: Window) {
  return new Promise<Blob | null>((resolve) => {
    const end = (image: Blob | null) => {
      removeEventListener("message", hear);
      clearTimeout(timer);
      resolve(image);
    };
    const hear = (e: MessageEvent) => {
      if (e.source !== source) return;
      if (e.data?.pz === "shot") end(e.data.image);
      if (e.data?.pz === "page") end(null);
    };
    const timer = setTimeout(end, 20_000, null);
    addEventListener("message", hear);
  });
}

function download(file: Blob, name: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(file);
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

async function toClipboard(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // The Clipboard API is refused when a page that embeds this one does not allow it.
    const area = document.createElement("textarea");
    area.value = text;
    document.body.append(area);
    area.select();
    const done = document.execCommand("copy");
    area.remove();
    return done;
  }
}

createRoot(document.getElementById("root")!).render(<Shell />);
