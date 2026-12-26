// The outer frame: the Site Map on the left, the toolbar on top and the page in an iframe.
import { useLayoutEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import "./shell.css";

type Named = { id: string; title: string };
type Page = Named & { states: Named[]; params: (Named & { values: string[] })[]; children: Page[] };
type Plan = Named & { pages: Page[]; error?: string };
type Place = { plan: string; page: string; query: string };
type Item = { id: string; text: string };

const { plans, live }: { plans: Plan[]; live: boolean } = JSON.parse(document.getElementById("site")!.textContent!);

// `long` is the other side of the screen, which becomes the width in landscape.
const WIDTHS = [
  { id: "small-phone", px: 360, long: 780 },
  { id: "large-phone", px: 430, long: 932 },
  { id: "small-tablet", px: 744, long: 1133 },
  { id: "large-tablet", px: 1024, long: 1366 },
  { id: "desktop", px: 1280, long: null },
] as const;

const TEXT = {
  en: {
    map: "Site Map", plan: "Plan", state: "State", live: "Live", default: "Default", width: "Width", "small-phone": "Small phone", "large-phone": "Large phone", "small-tablet": "Small tablet", "large-tablet": "Large tablet", desktop: "Desktop", landscape: "Landscape",
    components: "Components", select: "Select components", copy: "Copy", copied: "Copied", failed: "Copy failed",
    settings: "Settings", toDark: "Switch to dark mode", toLight: "Switch to light mode", page: "Page", noPage: "No page to show.",
  },
  "zh-Hant": {
    map: "網站地圖", plan: "方案", state: "狀態", live: "實際操作", default: "預設", width: "寬度", "small-phone": "小手機", "large-phone": "大手機", "small-tablet": "小平板", "large-tablet": "大平板", desktop: "桌面", landscape: "橫向",
    components: "元件", select: "選取元件", copy: "複製", copied: "已複製", failed: "複製失敗",
    settings: "設定", toDark: "切換為深色模式", toLight: "切換為淺色模式", page: "頁面", noPage: "沒有可以顯示的頁面。",
  },
};
type Lang = keyof typeof TEXT;

const ICONS = {
  map: <path d="M4 7h16M4 12h16M4 17h10" />,
  "small-phone": <path d="M10 7h4a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2zM11 18h2" />,
  "large-phone": <path d="M9 3h6a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM11 18h2" />,
  "small-tablet": <path d="M7 7h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2zM11 18h2" />,
  "large-tablet": <path d="M6 3h12a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM11 18h2" />,
  desktop: <path d="M5 4h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM9 20h6M12 16v4" />,
  landscape: <path d="M5 11h14a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2zM8 7a6 6 0 0 1 9-1M17 3v3h-3" />,
  select: <path d="M5 4l6 15 2-6 6-2z" />,
  copy: <path d="M11 9h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM15 5H6a2 2 0 0 0-2 2v9" />,
  copied: <path d="M5 13l4 4L19 7" />,
  light: <path d="M8 12a4 4 0 1 0 8 0 4 4 0 1 0-8 0M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4" />,
  dark: <path d="M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10z" />,
};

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
// Titles in the copied text; the frame's own words there stay English in every language.
const label = ({ id, title }: Named) => (id === title.toLowerCase() ? title : `${title} (${id})`);
const url = ({ plan, page, query }: Place) => `${encodeURIComponent(plan)}/${page}.html${query}`;

function place(planId: string, pageId: string, query = ""): Place {
  const plan = plans.find((p) => p.id === planId) ?? plans[0];
  const pages = flat(plan?.pages ?? []);
  const page = pages.find((p) => p.id === pageId);
  return { plan: plan?.id ?? "", page: (page ?? pages[0])?.id ?? "", query: page ? query : "" };
}

// The address of the shell holds everything a reload must keep: #<width>[-landscape]/<plan>/<page>?<state and params>
function readHash() {
  const [, size = "", plan = "", page = "", query = ""] = location.hash.match(/^#([^/]*)\/([^/]*)\/([^?]*)(.*)$/) ?? [];
  const landscape = size.endsWith("-landscape");
  const id = landscape ? size.slice(0, -"-landscape".length) : size;
  return {
    width: WIDTHS.find((w) => w.id === id) ?? WIDTHS.find((w) => w.id === (innerWidth > 700 ? "desktop" : "large-phone"))!,
    landscape,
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

function SiteMap({ pages, current, open }: { pages: Page[]; current: string; open: (page: string) => void }) {
  return (
    <ul>
      {pages.map((p) => (
        <li key={p.id}>
          <button aria-current={p.id === current ? "page" : undefined} onClick={() => open(p.id)}>{p.title}</button>
          {p.children.length > 0 && <SiteMap pages={p.children} current={current} open={open} />}
        </li>
      ))}
    </ul>
  );
}

function Shell() {
  const [initial] = useState(readHash);
  const [width, setWidth] = useState(initial.width);
  const [landscape, setLandscape] = useState(initial.landscape);
  const [at, setAt] = useState(initial.at);
  const [mapOpen, setMapOpen] = useState(innerWidth > 700);
  const [picking, setPicking] = useState(false);
  const [items, setItems] = useState<Item[]>([]);
  const [copied, setCopied] = useState<"copied" | "failed" | null>(null);
  const [lang, setLang] = useState<Lang>(() => (load("lang") ?? navigator.language).startsWith("zh") ? "zh-Hant" : "en");
  const [theme, setTheme] = useState(() => load("theme"));
  const [system, setSystem] = useState(systemDark.matches);
  const [area, setArea] = useState({ width: 0, height: 0 });
  const frame = useRef<HTMLIFrameElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  // The listeners below live as long as the shell, so they read the current values here.
  const now = useRef({ at, picking });
  now.current = { at, picking };

  const plan = plans.find((p) => p.id === at.plan);
  const page = flat(plan?.pages ?? []).find((p) => p.id === at.page);
  const query = new URLSearchParams(at.query);
  const text = TEXT[lang];
  const other: Lang = lang === "en" ? "zh-Hant" : "en";
  const turned = landscape && width.long !== null;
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
        frame.current!.contentWindow!.postMessage({ pick: now.current.picking }, "*");
      }
      if (data?.pz === "picked") {
        setItems(data.items);
        setCopied(null);
      }
    };
    const onHash = () => {
      const next = readHash();
      setWidth(next.width);
      setLandscape(next.landscape);
      go(next.at);
    };
    addEventListener("message", onMessage);
    addEventListener("hashchange", onHash);
    if (live) {
      new EventSource("events").onmessage = (e) => (e.data === "site" ? location.reload() : go(now.current.at));
    }
    systemDark.addEventListener("change", (e) => setSystem(e.matches));
    const observer = new ResizeObserver(([entry]) => setArea(entry.contentRect));
    observer.observe(stage.current!);
  }, []);

  useLayoutEffect(() => {
    history.replaceState(null, "", `#${width.id}${turned ? "-landscape" : ""}/${encodeURIComponent(at.plan)}/${at.page}${at.query}`);
  }, [width, turned, at]);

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
    const head = [
      `Plan: ${label(plan!)}`,
      `State: ${state ? label(state) : "Live"}`,
      ...page!.params.map((p) => `${label(p)}: ${query.get(p.id) ?? "Default"}`),
      `Width: ${TEXT.en[width.id]}${turned ? " (landscape)" : ""}`,
    ];
    const lines = items.map(({ id, text }, i) => `${i + 1}. ${id}${text && ` "${text}"`}`);
    setCopied((await toClipboard([head.join(" / "), ...lines].join("\n"))) ? "copied" : "failed");
  }

  // Desktop fills the space; a page that does not fit is scaled down, so the page's breakpoints still see the chosen width.
  const px = width.id === "desktop" ? Math.max(width.px, area.width) : turned ? width.long : width.px;
  const scale = area.width ? Math.min(1, area.width / px, turned ? area.height / width.px : 1) : 1;

  return (
    <div className="shell">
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
        <div role="group" aria-label={text.width} className="well">
          {WIDTHS.map((w) => <Tool key={w.id} icon={w.id} name={text[w.id]} aria-pressed={w === width} onClick={() => setWidth(w)} />)}
        </div>
        <Tool icon="landscape" name={text.landscape} disabled={width.long === null} aria-pressed={turned} onClick={() => setLandscape(!landscape)} />
        <div role="group" aria-label={text.components}>
          <Tool icon="select" name={text.select} wide aria-pressed={picking} onClick={pick} />
          <Tool icon={copied === "copied" ? "copied" : "copy"} name={text.copy} wide disabled={!items.length} onClick={copy}>
            {items.length > 0 && ` (${items.length})`}
          </Tool>
        </div>
        <span role="status" className={copied === "failed" ? "failed" : "name"}>{copied && text[copied]}</span>
        <div role="group" aria-label={text.settings} className="settings">
          <button lang={other} onClick={chooseLang}>{lang === "en" ? "中文" : "EN"}</button>
          <Tool icon={dark ? "light" : "dark"} name={dark ? text.toLight : text.toDark} onClick={chooseTheme} />
        </div>
      </header>
      <nav aria-label={text.map} hidden={!mapOpen}>
        <label>{text.plan}
          <select value={at.plan} onChange={(e) => go(place(e.target.value, at.page))}>
            {plans.map((p) => <option key={p.id} value={p.id}>{p.title}</option>)}
          </select>
        </label>
        {plan?.error ? <p role="alert">{plan.error}</p> : <SiteMap pages={plan?.pages ?? []} current={at.page} open={(id) => go(place(at.plan, id))} />}
      </nav>
      <main ref={stage}>
        {/* src stays the first page. go() changes the page, so that the iframe keeps its window.name. */}
        <iframe
          ref={frame}
          title={text.page}
          hidden={!page}
          src={initial.at.page ? url(initial.at) : undefined}
          style={{ width: px, height: turned ? width.px : area.height / scale, transform: `scale(${scale})`, marginLeft: (area.width - px * scale) / 2 }}
        />
        {!page && <p>{text.noPage}</p>}
      </main>
    </div>
  );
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
