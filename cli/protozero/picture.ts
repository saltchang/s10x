// Draws this document as a PNG without a browser on the server: an SVG image holds a copy of the document, and a canvas draws that image.
// shortcut: docs/features/protozero.md lists under Gotchas what the copy lacks, such as :hover and video; use a headless browser on the server when a prototype needs it.

/** Pixels of the PNG per CSS pixel. */
const SHARP = 2;

const CLEAR = "rgba(0, 0, 0, 0)";

/** What a clone of `el` lacks: values typed by the user, pixels, scrolling and the top layer. */
function complete(el: HTMLElement, copy: HTMLElement) {
  const style = getComputedStyle(el);
  if (el instanceof HTMLInputElement) {
    if (el.type !== "file") copy.setAttribute("value", el.value);
    copy.toggleAttribute("checked", el.checked);
  }
  if (el instanceof HTMLTextAreaElement) copy.textContent = el.value;
  if (el instanceof HTMLOptionElement) copy.toggleAttribute("selected", el.selected);
  // Rules that a script inserted are not in the text of the element.
  if (el instanceof HTMLStyleElement && !el.textContent!.trim()) copy.textContent = [...(el.sheet?.cssRules ?? [])].map((r) => r.cssText).join("\n");
  if (el instanceof HTMLImageElement) {
    copy.removeAttribute("loading");
    if (el.currentSrc.startsWith("blob:") && el.naturalWidth) copy.setAttribute("src", pixels(el, el.naturalWidth, el.naturalHeight).toDataURL());
  }
  if (el instanceof HTMLCanvasElement && el.width && el.height) {
    const image = document.createElement("img");
    for (const { name, value } of copy.attributes) image.setAttribute(name, value);
    image.src = el.toDataURL();
    image.style.cssText += `;width:${style.width};height:${style.height}`;
    copy.replaceWith(image);
    return;
  }
  if (el.scrollTop || el.scrollLeft) scrollAll(el, copy, el);
  if (style.position === "sticky") {
    // An image does not scroll, so the element is moved to where it sticks now.
    const [before, stuck] = [el.style.cssText, el.getBoundingClientRect()];
    el.style.cssText += ";position:relative!important;inset:auto!important";
    const free = el.getBoundingClientRect();
    el.style.cssText = before;
    const { scrollLeft, scrollTop } = el.parentElement!;
    copy.style.cssText += `;position:relative!important;inset:${stuck.top - free.top - scrollTop}px auto auto ${stuck.left - free.left - scrollLeft}px!important`;
  }
  if (el.matches(":modal, :popover-open")) {
    const { left, top, width, height } = el.getBoundingClientRect();
    const shade = `0 0 0 100vmax ${getComputedStyle(el, "::backdrop").backgroundColor}`;
    const shadow = style.boxShadow === "none" ? shade : `${style.boxShadow}, ${shade}`;
    copy.style.cssText += `;display:${style.display}!important;position:fixed!important;inset:${top}px auto auto ${left}px!important;width:${width}px!important;height:${height}px!important;max-width:none!important;max-height:none!important;box-sizing:border-box!important;margin:0!important;z-index:2147483647!important;box-shadow:${shadow}!important`;
  }
}

function scrollAll(from: Element, copy: Node, parent: HTMLElement) {
  const twins = [...copy.childNodes];
  from.childNodes.forEach((child, i) => scroll(child, twins[i], parent));
}

/** Moves the copy of a child of `parent` to where `parent` is scrolled. A transform would also hold the fixed elements inside, so this changes the insets. */
function scroll(child: Node, copy: ChildNode, parent: HTMLElement) {
  const [x, y] = [parent.scrollLeft, parent.scrollTop];
  const move = (el: HTMLElement, position: string, [top, right, bottom, left]: number[]) => {
    el.style.cssText += `;position:${position}!important;inset:${top - y}px ${right + x}px ${bottom + y}px ${left - x}px!important`;
  };
  if (child instanceof Text && child.data.trim()) {
    const holder = document.createElement("pz-text");
    copy.replaceWith(holder);
    holder.append(copy);
    move(holder, "relative", [0, 0, 0, 0]);
  }
  if (!(child instanceof Element)) return;
  const { display, position, zIndex, top, right, bottom, left } = getComputedStyle(child);
  if (display === "contents") return scrollAll(child, copy, parent);
  if (position === "static") move(copy as HTMLElement, "relative", [0, 0, 0, 0]);
  // The static siblings get a position too, and would cover a sticky header that comes before them.
  // On a relative or absolute element, a z-index would also hold back a dialog inside that has its own.
  else if (zIndex === "auto" && (/sticky|fixed/.test(position) || !hasLayers(child))) (copy as HTMLElement).style.setProperty("z-index", "1", "important");
  // An absolute element scrolls only with a parent that is positioned.
  if (position === "relative" || (position === "absolute" && getComputedStyle(parent).position !== "static")) {
    move(copy as HTMLElement, position, [top, right, bottom, left].map((side) => parseFloat(side) || 0));
  }
}

const hasLayers = (el: Element) => [...el.querySelectorAll("*")].some((inner) => getComputedStyle(inner).zIndex !== "auto");

function pixels(image: CanvasImageSource, width: number, height: number) {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [width, height];
  canvas.getContext("2d")!.drawImage(image, 0, 0, width, height);
  return canvas;
}

/** The font size of <html>. The browser draws monospace text smaller while the size is relative to its default, which the computed value hides. */
function fontSize(html: HTMLElement) {
  const probe = document.createElement("span");
  html.append(probe);
  const measure = (css: string) => {
    probe.style.cssText = `all:initial;position:fixed;${css}`;
    return parseFloat(getComputedStyle(probe).fontSize);
  };
  const own = parseFloat(getComputedStyle(html).fontSize);
  const [mono, normal] = [measure("font-size:inherit;font-family:monospace"), measure("")];
  probe.remove();
  return own === mono ? `${own}px` : `${(own / normal) * 100}%`;
}

function svg(without: Element) {
  const html = document.documentElement;
  const size = fontSize(html);
  const copy = html.cloneNode(true) as HTMLElement;
  const copies = [...copy.querySelectorAll<HTMLElement>("*")];
  [...html.querySelectorAll<HTMLElement>("*")].forEach((el, i) => {
    if (el === without || el instanceof HTMLScriptElement) copies[i].remove();
    else if (el instanceof HTMLElement) complete(el, copies[i]);
  });

  // The SVG is the root of the copy, so <html> gets what :root gave it, and the SVG gets the attributes that :root selectors look for.
  const own = getComputedStyle(html);
  // The computed value of these colours is the text colour of <html>, which would replace the colours of all its text.
  for (const name of own) if (!/text.*color/.test(name)) copy.style.setProperty(name, own.getPropertyValue(name));
  copy.style.cssText += `;display:flow-root;width:auto;inline-size:auto;margin:${-scrollY}px 0 0 ${-scrollX}px;overflow:visible;font-size:${size};animation:none;transition:none`;
  const root = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  for (const { name, value } of html.attributes) if (name !== "style") root.setAttribute(name, value);

  // The background of <html>, or else that of <body>, belongs to the whole screen.
  const filled = (el: Element) => getComputedStyle(el).backgroundColor !== CLEAR || getComputedStyle(el).backgroundImage !== "none";
  const [from, to] = filled(html) ? [html, copy] : [document.body, copy.querySelector("body")!];
  const { background, backgroundColor } = getComputedStyle(from);
  to.style.background = "none";
  copy.style.background = background;
  root.setAttribute("width", String(innerWidth));
  root.setAttribute("height", String(innerHeight));
  root.style.cssText = `all:initial;display:block;width:${innerWidth}px;height:${innerHeight}px;font-size:${size};color-scheme:${own.colorScheme};background:${backgroundColor === CLEAR ? "Canvas" : backgroundColor}`;

  // An image starts its animations again, so they are held at their end.
  const still = document.createElement("style");
  still.textContent = "*,::before,::after{animation-delay:-1000000s!important;animation-play-state:paused!important;transition:none!important;caret-color:transparent!important}:not(textarea){scrollbar-width:none!important}";
  // Nothing in an image is a link, so links get the browser's own style here, in the weakest layer, and :link rules match by the attribute.
  const links = document.createElement("style");
  links.textContent = "@layer pz-links{:where(a[href]){color:LinkText;text-decoration:underline}}";
  for (const style of copy.querySelectorAll("style")) style.textContent = style.textContent!.replace(/:(any-)?link\b/g, "[href]");
  copy.querySelector("head")!.prepend(links);
  copy.querySelector("head")!.append(still);
  const holder = document.createElementNS("http://www.w3.org/2000/svg", "foreignObject");
  holder.style.cssText = `all:initial;display:block;width:${innerWidth}px;height:${innerHeight}px;overflow:hidden`;
  holder.append(copy);
  root.append(holder);
  // XML allows no control characters.
  return new XMLSerializer().serializeToString(root).replace(/[\0-\x08\x0b\x0c\x0e-\x1f]/g, "");
}

/** The part of the page that is on the screen, without the element `without`. */
export async function picture(without: Element) {
  const image = new Image();
  const [width, height] = [innerWidth, innerHeight];
  await new Promise((resolve, reject) => {
    image.onload = resolve;
    image.onerror = () => reject(new Error("the page cannot be drawn"));
    // A blob: address would make the canvas unreadable.
    image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg(without))}`;
  });
  const canvas = pixels(image, width * SHARP, height * SHARP);
  return new Promise<Blob | null>((resolve) => canvas.toBlob(resolve));
}
