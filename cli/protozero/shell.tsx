// The outer frame: the Site Map on the left, the toolbar on top and the page in an iframe.
import { useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import "./shell.css";

type Named = { id: string; title: string };
type Page = Named & { states: Named[]; params: (Named & { values: string[] })[]; children: Page[] };
type Plan = Named & { pages: Page[]; error?: string };
type Place = { plan: string; page: string; query: string };
type Item = { id: string; text: string };

const { plans, live }: { plans: Plan[]; live: boolean } = JSON.parse(document.getElementById("site")!.textContent!);

const WIDTHS = [
  { id: "phone", title: "Phone", px: 390 },
  { id: "tablet", title: "Tablet", px: 768 },
  { id: "desktop", title: "Desktop", px: 1280 },
];

const flat = (pages: Page[]): Page[] => pages.flatMap((p) => [p, ...flat(p.children)]);
const label = ({ id, title }: Named) => (id === title.toLowerCase() ? title : `${title} (${id})`);
const url = ({ plan, page, query }: Place) => `${encodeURIComponent(plan)}/${page}.html${query}`;

function place(planId: string, pageId: string, query = ""): Place {
  const plan = plans.find((p) => p.id === planId) ?? plans[0];
  const pages = flat(plan?.pages ?? []);
  const page = pages.find((p) => p.id === pageId);
  return { plan: plan?.id ?? "", page: (page ?? pages[0])?.id ?? "", query: page ? query : "" };
}

// The address of the shell holds everything a reload must keep: #<width>/<plan>/<page>?<state and params>
function readHash() {
  const [, width, plan = "", page = "", query = ""] = location.hash.match(/^#([^/]*)\/([^/]*)\/([^?]*)(.*)$/) ?? [];
  return { width: WIDTHS.find((w) => w.id === width) ?? WIDTHS[innerWidth > 700 ? 2 : 0], at: place(decodeURIComponent(plan), page, query) };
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
  const [at, setAt] = useState(initial.at);
  const [mapOpen, setMapOpen] = useState(innerWidth > 700);
  const [picking, setPicking] = useState(false);
  const [items, setItems] = useState<Item[]>([]);
  const [copied, setCopied] = useState("");
  const [area, setArea] = useState({ width: 0, height: 0 });
  const frame = useRef<HTMLIFrameElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  // The listeners below live as long as the shell, so they read the current values here.
  const now = useRef({ at, picking });
  now.current = { at, picking };

  const plan = plans.find((p) => p.id === at.plan);
  const page = flat(plan?.pages ?? []).find((p) => p.id === at.page);
  const query = new URLSearchParams(at.query);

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
        setCopied("");
      }
    };
    const onHash = () => {
      const next = readHash();
      setWidth(next.width);
      go(next.at);
    };
    addEventListener("message", onMessage);
    addEventListener("hashchange", onHash);
    if (live) {
      new EventSource("events").onmessage = (e) => (e.data === "site" ? location.reload() : go(now.current.at));
    }
    const observer = new ResizeObserver(([entry]) => setArea(entry.contentRect));
    observer.observe(stage.current!);
  }, []);

  useLayoutEffect(() => {
    history.replaceState(null, "", `#${width.id}/${encodeURIComponent(at.plan)}/${at.page}${at.query}`);
  }, [width, at]);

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
      `Width: ${width.title}`,
    ];
    const lines = items.map(({ id, text }, i) => `${i + 1}. ${id}${text && ` "${text}"`}`);
    setCopied((await toClipboard([head.join(" / "), ...lines].join("\n"))) ? "Copied" : "Copy failed");
  }

  // Desktop fills the space; a width that does not fit is scaled down, so the page's breakpoints still see the chosen width.
  const px = width.id === "desktop" ? Math.max(width.px, area.width) : width.px;
  const scale = area.width ? Math.min(1, area.width / px) : 1;

  return (
    <div className={mapOpen ? "shell map-open" : "shell"}>
      <header>
        <button aria-expanded={mapOpen} onClick={() => setMapOpen(!mapOpen)}>Site Map</button>
        <label>State
          <select value={query.get("state") ?? ""} onChange={(e) => choose("state", e.target.value)}>
            <option value="">Live</option>
            {page?.states.map((s) => <option key={s.id} value={s.id}>{s.title}</option>)}
          </select>
        </label>
        {page?.params.map((p) => (
          <label key={p.id}>{p.title}
            <select value={query.get(p.id) ?? ""} onChange={(e) => choose(p.id, e.target.value)}>
              <option value="">Default</option>
              {p.values.map((v) => <option key={v}>{v}</option>)}
            </select>
          </label>
        ))}
        <div role="group" aria-label="Width">
          {WIDTHS.map((w) => <button key={w.id} aria-pressed={w === width} onClick={() => setWidth(w)}>{w.title}</button>)}
        </div>
        <div role="group" aria-label="Components">
          <button aria-pressed={picking} onClick={pick}>Select components</button>
          <button disabled={!items.length} onClick={copy}>Copy{items.length > 0 && ` (${items.length})`}</button>
        </div>
        <span role="status">{copied}</span>
      </header>
      <nav aria-label="Site Map" hidden={!mapOpen}>
        <label>Plan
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
          title="Page"
          hidden={!page}
          src={initial.at.page ? url(initial.at) : undefined}
          style={{ width: px, height: area.height / scale, transform: `scale(${scale})`, marginLeft: Math.max(0, (area.width - px) / 2) }}
        />
        {!page && <p>No page to show.</p>}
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
