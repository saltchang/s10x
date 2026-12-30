// Drives `s10x protozero` in a headless browser, on a copy of examples/prototypes. Run it from the root of the checkout:
// node .claude/skills/verify-s10x/protozero.mjs <run dir> <evidence dir> [web|terminal]
// It prints one line per check and exits with 1 when one fails. SKILL.md says how to install the browsers and playwright-core.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import path from "node:path";

const tools = path.resolve("cli/target/verify-tools");
process.env.PLAYWRIGHT_BROWSERS_PATH ??= `${tools}/browsers`;
const { chromium, webkit } = createRequire(`${tools}/`)("playwright-core");
const s10x = path.resolve("cli/target/debug/s10x");
const [run, evidence] = process.argv.slice(2, 4).map((d) => path.resolve(d));
const part = process.argv[4];
fs.mkdirSync(evidence, { recursive: true });

let failed = 0;
function check(name, got, want = true) {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) failed++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`}`);
}

// The product repo: only prototypes/ and no package.json.
const repo = fs.mkdtempSync(path.join(run, "protozero-"));
fs.cpSync("examples/prototypes", path.join(repo, "prototypes"), { recursive: true });
const git = (...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", ...args], { cwd: repo, encoding: "utf8" });
git("init", "-q");
git("add", "-A");
git("commit", "-qm", "test");

const servers = [];
const blank = await listen((request, response) => response.writeHead(200, { "content-type": "text/html" }).end("<title>paste</title>"));
try {
  const preview = spawn(s10x, ["protozero", "--port", "0"], { cwd: repo });
  servers.push(() => preview.kill());
  const address = await new Promise((resolve, reject) => {
    let out = "";
    preview.stdout.on("data", (d) => (out += d) && /http\S+/.test(out) && resolve(out.match(/http\S+/)[0]));
    preview.on("exit", () => reject(new Error(`the preview ended: ${out}`)));
  });
  const out = execFileSync(s10x, ["protozero", "build"], { cwd: repo, encoding: "utf8" }).trim();
  check("build leaves git status clean", git("status", "--porcelain"), "");
  const [folder, sandbox] = [await serveFolder(out, false), await serveFolder(out, true)];
  if (part !== "terminal") {
    await Promise.all([drive(address, "preview"), drive(folder, "export"), drive(sandbox, "export-sandbox")]);
    await shots(address);
    await edits(address);
  }
  if (part !== "web") {
    const want = { ...texts(80, 24), ...texts(120, 40) };
    await Promise.all([terminal(address, "terminal", want), terminal(folder, "terminal-export", want), terminal(sandbox, "terminal-sandbox", want)]);
    await Promise.all([terminal(address, "terminal-webkit", want, webkit), terminal(folder, "terminal-webkit-export", want, webkit)]);
  }
  check("the preview leaves git status clean", git("status", "--porcelain"), "");
} finally {
  servers.forEach((stop) => stop());
  fs.rmSync(repo, { recursive: true, force: true });
}
console.log(failed ? `${failed} checks failed` : "all checks passed");
process.exitCode = failed ? 1 : 0;

async function listen(answer) {
  const server = http.createServer(answer);
  servers.push(() => (server.close(), server.closeAllConnections()));
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  return `http://127.0.0.1:${server.address().port}/`;
}

// Serves the export under a subpath.
async function serveFolder(dir, sandbox) {
  const address = await listen((request, response) => {
    const file = path.join(dir, new URL(request.url, "http://x").pathname.replace("/some/path/", "/").replace(/\/$/, "/index.html"));
    if (!fs.existsSync(file)) return response.writeHead(404).end();
    const headers = { "content-type": "text/html" };
    if (sandbox) headers["content-security-policy"] = "sandbox allow-scripts allow-forms";
    response.writeHead(200, headers).end(fs.readFileSync(file));
  });
  return `${address}some/path/`;
}

// Waits until `read` gives `want`, and records the last value it gave.
async function until(name, read, want) {
  let got;
  for (let i = 0; i < 50; i++) {
    got = await read().catch((e) => e.message);
    if (JSON.stringify(got) === JSON.stringify(want)) break;
    await new Promise((r) => setTimeout(r, 100));
  }
  check(name, got, want);
}

// Each call has a browser of its own, because a headless browser has one clipboard for all its pages.
async function open(address, name, engine = chromium) {
  const browser = await engine.launch(engine === chromium ? { executablePath: `${tools}/chrome-headless-shell-linux64/chrome-headless-shell` } : {});
  const outside = [];
  const errors = [];
  const view = async (width, height, options) => {
    const page = await browser.newPage({ viewport: { width, height }, ...options });
    page.on("request", (r) => !r.url().startsWith(new URL(address).origin) && !r.url().startsWith("data:") && outside.push(r.url()));
    page.on("pageerror", (e) => errors.push(e.message));
    await page.goto(address);
    return { page, frame: page.frameLocator("iframe") };
  };
  // A page in the sandbox cannot read the clipboard, so another page does.
  const paste = async () => {
    const context = await browser.newContext({ permissions: ["clipboard-read"] });
    const page = await context.newPage();
    await page.goto(blank);
    const text = await page.evaluate(() => navigator.clipboard.readText());
    await context.close();
    return text;
  };
  const named = (text) => `[${name}] ${text}`;
  return {
    browser, view, paste, outside, errors,
    check: (text, ...rest) => check(named(text), ...rest),
    until: (text, read, want) => until(named(text), read, want),
  };
}

async function drive(address, name) {
  const { browser, view, paste, outside, errors, check, until } = await open(address, name);
  const { page, frame } = await view(1700, 900);
  const button = (text) => page.getByRole("button", { name: text });
  const map = page.getByRole("navigation", { name: "Site Map" });
  const heading = () => frame.getByRole("heading", { level: 1 }).innerText();
  const current = () => map.locator('[aria-current="page"]').innerText();

  await until("the Site Map lists the pages of plan a", () => map.getByRole("button").allInnerTexts(), ["Products", "Cart"]);
  check("Cart is one level below Products", await map.locator("ul ul button").allInnerTexts(), ["Cart"]);
  await until("the first page shows", heading, "Products");

  // Live data, links and the Site Map.
  await frame.getByRole("button", { name: "Add" }).nth(1).click();
  await frame.getByRole("link", { name: "Cart" }).click();
  await until("a link in the page changes the page", heading, "Cart");
  await until("the Site Map marks the new page", current, "Cart");
  await until("the data of the first page is still there", () => frame.getByRole("listitem").allInnerTexts(), ["Tea cup × 1"]);
  await map.getByRole("button", { name: "Products" }).click();
  await until("the Site Map opens a page", heading, "Products");
  await until("the data survives the Site Map too", () => frame.getByText("1 in the cart").count(), 1);
  await map.getByRole("button", { name: "Cart" }).click();
  await until("Cart shows again", heading, "Cart");

  // State and params.
  await page.getByLabel("State").selectOption("empty");
  await until("the state shows its made-up data", () => frame.getByText("Your cart is empty.").count(), 1);
  check("the page reads the state from its address", new URL(page.frames()[1].url()).search, "?state=empty");
  await page.getByLabel("State").selectOption("full");
  await page.getByLabel("Currency").selectOption("EUR");
  await until("state and param both apply", () => frame.getByText("Total").innerText(), "Total €228");

  // Devices and breakpoints.
  const device = (id) => page.getByLabel("Screen size").selectOption(id);
  await map.getByRole("button", { name: "Products" }).click();
  await until("Products shows", heading, "Products");
  const columns = () => frame.locator(".grid").evaluate((e) => getComputedStyle(e).gridTemplateColumns.split(" ").length);
  for (const [id, px, count] of [["wcag-320", 320, 1], ["galaxy-s26", 360, 1], ["iphone-18-pro", 402, 1], ["iphone-18-pro-max", 440, 1], ["ipad-mini", 756, 2], ["ipad-pro-11", 834, 2], ["ipad-pro-13", 1032, 3], ["desktop-1440", 1440, 3], ["desktop-1920", 1920, 3], ["desktop-1280", 1280, 3]]) {
    await device(id);
    await until(`${id} is ${px} px wide with ${count} columns`, async () => [await frame.locator("html").evaluate(() => innerWidth), await columns()], [px, count]);
  }

  // Landscape and the locked height.
  const lock = page.getByRole("checkbox", { name: "Lock device height" });
  const size = () => frame.locator("html").evaluate(() => [innerWidth, innerHeight]);
  const box = () => page.locator("iframe").boundingBox();
  await lock.check();
  for (const [id, ...sides] of [["desktop-1280", 1280, 720], ["desktop-1440", 1440, 810], ["desktop-1920", 1920, 1080], ["iphone-18-pro", 402, 874], ["iphone-18-pro-max", 440, 956], ["ipad-mini", 756, 1158], ["ipad-pro-11", 834, 1210], ["ipad-pro-13", 1032, 1376], ["wcag-320", 320, 568], ["galaxy-s26", 360, 780]]) {
    await device(id);
    await until(`a locked ${id} is ${sides.join(" by ")} px`, size, sides);
  }
  check("the size line names the device", (await page.locator(".size").innerText()).includes("(Galaxy S26)"));
  const turn = (to) => button(`Switch to ${to}`).click();
  await turn("landscape");
  await until("a phone in landscape is 780 by 360 px", size, [780, 360]);
  await page.screenshot({ path: `${evidence}/${name}-landscape.png` });
  await page.setViewportSize({ width: 1700, height: 300 });
  await until("a landscape page higher than the space is scaled down", async () => {
    const { y, width, height } = await box();
    return [await size(), y + height <= 300, Math.round((width / height) * 100)];
  }, [[780, 360], true, 217]);
  await page.setViewportSize({ width: 1700, height: 900 });
  for (const [id, ...sides] of [["iphone-18-pro", 874, 402], ["ipad-mini", 1158, 756], ["ipad-pro-11", 1210, 834]]) {
    await device(id);
    await until(`${id} keeps the landscape and is ${sides.join(" by ")} px`, size, sides);
  }
  await turn("portrait");
  await until("the button turns back to portrait", size, [834, 1210]);
  await device("desktop-1280");
  await turn("portrait");
  await until("a desktop turns to portrait", size, [720, 1280]);
  await device("iphone-18-pro");
  await until("a phone after a turned desktop starts in portrait", size, [402, 874]);
  await lock.uncheck();
  await device("ipad-pro-13");
  await until("an unlocked tablet fills a low space, so it is wider than high", async () => { const [w, h] = await size(); return [w, h < w]; }, [1032, true]);
  await turn("portrait");
  await until("turning it gives the height of the device", async () => [await size(), await lock.isChecked()], [[1032, 1376], true]);
  await lock.uncheck();

  // Rulers.
  const widths = page.locator(".widths button");
  await device("iphone-18-pro");
  check("the ruler has the ten widths", await widths.count(), 10);
  for (const [id, x, px] of [["wcag-320", 0, 320], ["galaxy-s26", null, 360], ["iphone-18-pro-max", null, 440], ["ipad-pro-11", null, 834], ["desktop-1920", null, 1920], ["desktop-1440", null, 1440], ["iphone-18-pro", null, 402]]) {
    // Each width is clicked at its left end, the only part that no smaller width covers.
    const band = await widths.nth([320, 360, 402, 440, 756, 834, 1032, 1280, 1440, 1920].indexOf(px)).boundingBox();
    await page.mouse.click(x === 0 ? band.x + band.width / 2 : band.x + 5, band.y + 12);
    await until(`a click on the ruler chooses ${id}`, async () => [await page.getByLabel("Screen size").inputValue(), (await size())[0]], [id, px]);
  }
  const near = (a, b) => Math.abs(a - b) < 1.5;
  const [chosen, shownBox, top, left] = [await page.locator(".widths .now").boundingBox(), await box(), await page.locator(".ruler.top").boundingBox(), await page.locator(".ruler.left").boundingBox()];
  check("the blue bar lines up with the page", near(chosen.x, shownBox.x) && near(chosen.width, shownBox.width));
  check("the rulers have the length of the page", near(top.x, shownBox.x) && near(top.width, shownBox.width) && near(left.y, shownBox.y) && near(left.height, shownBox.height));
  check("the ruler has numbers", (await page.locator(".ruler.top text").allTextContents()), ["0", "100", "200", "300"]);
  await page.screenshot({ path: `${evidence}/${name}-rulers.png` });

  // The current width is one bar: no width on it has a colour of its own, except under the mouse.
  const backs = () => widths.evaluateAll((all) => all.map((e) => getComputedStyle(e).backgroundColor));
  await page.mouse.move(5, 500);
  const clear = "rgba(0, 0, 0, 0)";
  check("the current width is one bar", [new Set(await backs()).size, (await backs())[0]], [1, clear]);
  const last = await widths.nth(5).boundingBox();
  await page.mouse.move(last.x + 5, last.y + 12);
  await until("the width under the mouse is orange and named", async () => [(await backs())[5], await page.locator(".widths span").innerText()], ["rgb(255, 224, 189)", "iPad Pro 11″ (M5) · 834 px"]);
  await page.mouse.move(5, 500);
  await device("desktop-1920");
  await until("the blue bar is as wide as a page that is scaled down", async () => near((await page.locator(".widths .now").boundingBox()).width, (await box()).width), true);
  await device("iphone-18-pro");

  // Zoom.
  const zoom = page.getByRole("spinbutton", { name: "Zoom" });
  const scaled = async () => [await zoom.inputValue(), Math.round(((await box()).width / 402) * 100)];
  await lock.check();
  const fitted = await scaled();
  check("a page that fits the window shows its zoom", +fitted[0] === fitted[1] && fitted[1] < 100);
  await zoom.fill("60");
  await until("a typed zoom applies and keeps the size of the page", async () => [await scaled(), await size()], [["60", 60], [402, 874]]);
  await button("Zoom in").click();
  await until("plus goes to the next level", scaled, ["75", 75]);
  await button("Zoom out").click();
  await button("Zoom out").click();
  await until("minus goes to the level before", scaled, ["25", 25]);
  await page.getByLabel("Zoom levels").selectOption("200");
  await until("the list sets the zoom", scaled, ["200", 200]);
  await page.locator(".view").evaluate((e) => e.scrollTo(0, 1e6));
  await until("a page larger than the window scrolls to its end", async () => { const { y, height } = await box(); return y + height < 900 && y < 0; }, true);
  check("the ruler stays in sight", (await page.locator(".ruler.top").boundingBox()).y > 57);
  await page.screenshot({ path: `${evidence}/${name}-zoom.png` });
  await page.reload();
  await until("a reload keeps the zoom", scaled, ["200", 200]);
  await page.getByLabel("Zoom levels").selectOption("");
  await until("the page fits the window again", scaled, fitted);
  await lock.uncheck();

  // The export-sandbox run cannot download, so it only shows that the page can be drawn there.
  await button("Screenshot").click();
  await button("Current screen").click();
  await until("a screenshot is taken", async () => (await page.getByText("Screenshots taken 1/1").innerText()).includes("No file?"), name.endsWith("sandbox"));

  // Responsive.
  const drag = async (side, dx, dy) => {
    const { x, y, width, height } = await page.locator(`.grip.${side}`).boundingBox();
    await page.mouse.move(x + width / 2, y + height / 2);
    await page.mouse.down();
    await page.mouse.move(x + width / 2 + dx, y + height / 2 + dy, { steps: 5 });
    await page.mouse.up();
  };
  const field = (text) => page.getByRole("spinbutton", { name: text });
  const chosenDevice = () => page.getByLabel("Screen size").inputValue();
  await device("galaxy-s26");
  await field("Height").fill("500");
  await until("a typed height switches to Responsive", async () => [await size(), await chosenDevice()], [[360, 500], "responsive"]);
  await until("Responsive has the blue bar too", async () => near((await page.locator(".widths .now").boundingBox()).width, (await box()).width), true);
  await field("Height").fill("5");
  await until("a height out of range changes nothing", size, [360, 500]);
  await drag("bottom", 0, 100);
  await until("dragging the bottom edge changes the height", size, [360, 600]);
  await drag("corner", 50, -100);
  await until("dragging the corner changes both sides", size, [460, 500]);
  await drag("right", 20, 30);
  await until("dragging the right edge changes only the width", size, [500, 500]);
  await zoom.fill("50");
  await drag("right", 50, 0);
  await until("dragging follows the mouse at 50% too", size, [700, 500]);
  await zoom.fill("300");
  await until("the page is wider than the window", async () => (await box()).width, 2100);
  await page.locator(".view").evaluate((e) => e.scrollTo(1e6, 400));
  await drag("right", -150, 0);
  await until("dragging follows the mouse on a page wider than the window", size, [650, 500]);
  await page.getByLabel("Zoom levels").selectOption("");
  await field("Width").fill("700");
  await until("a typed width applies", size, [700, 500]);
  await turn("portrait");
  await until("turning swaps the two sides", size, [500, 700]);
  check("the button now offers landscape", await button("Switch to landscape").count(), 1);
  await page.screenshot({ path: `${evidence}/${name}-responsive.png` });
  await page.reload();
  await until("a reload keeps the size", async () => [await size(), await chosenDevice()], [[500, 700], "responsive"]);
  check("Responsive has no height to lock", await lock.isDisabled());
  await device("iphone-18-pro");
  await until("a device fills the space again", async () => { const [w, h] = await size(); return [w, h !== 700 && h > 600]; }, [402, true]);
  await lock.check();
  await until("the phone is locked", size, [402, 874]);
  const before = (await box()).height / 874;
  await drag("corner", 40, -80);
  await until("dragging the corner of a locked device switches to Responsive", async () => { const [w, h] = await size(); return [await chosenDevice(), Math.abs(w - 402 - 80 / before) < 2, Math.abs(h - 874 + 80 / before) < 2]; }, ["responsive", true, true]);
  await device("iphone-18-pro");
  await device("responsive");
  await until("Responsive starts from the size on the screen", size, [402, 874]);
  await device("iphone-18-pro");
  await lock.uncheck();

  // Picking.
  await map.getByRole("button", { name: "Cart" }).click();
  await until("Cart shows for picking", heading, "Cart");
  await page.getByLabel("State").selectOption("full");
  await until("the many items show", () => frame.getByText("Total $228").count(), 1);
  await device("galaxy-s26");
  await lock.check();
  const label = (id) => frame.getByText(id, { exact: true }).count();
  await frame.getByText("Total $228").hover();
  check("without picking, the mouse marks no component", await label("cart/CartSummary"), 0);
  await button("Select components").click();
  check("the mouse outside the page marks no component", await label("cart/CartSummary"), 0);
  await frame.getByText("Total $228").hover();
  await until("the mouse shows the ID of the component under it", () => label("cart/CartSummary"), 1);
  await frame.getByRole("button", { name: "Checkout" }).hover();
  await until("the innermost component wins", async () => [await label("cart/CartSummary/Button.checkout"), await label("cart/CartSummary")], [1, 0]);
  check("the mouse alone picks nothing", await button("Copy").textContent(), "Copy");
  await frame.getByRole("button", { name: "Checkout" }).click();
  await page.mouse.move(5, 500);
  await until("the ID goes away with the mouse", () => label("cart/CartSummary/Button.checkout"), 0);
  await frame.getByText("Total $228").hover();
  await until("a component around a picked one shows its ID", () => label("cart/CartSummary"), 1);
  await page.screenshot({ path: `${evidence}/${name}-hover.png` });
  await frame.getByText("Total $228").click();
  await frame.getByRole("link", { name: "Products" }).click();
  await until("three components are picked", () => button("Copy").textContent(), "Copy (3)");
  check("picking a button does not press it", await frame.getByText("Thank you").count(), 0);
  check("picking a link does not follow it", await heading(), "Cart");
  await page.screenshot({ path: `${evidence}/${name}-picked.png` });
  await button("Copy").click();
  await until("copy reports success", () => page.getByRole("status").innerText(), "Copied");
  const copied = await paste();
  check("the copied text", copied.split("\n"), [
    "Plan: Separate cart page (a) / State: Many items (full) / Currency: Default / Screen size: Phone 360 × 780 px (Galaxy S26)",
    '1. cart/CartSummary/Button.checkout "Checkout"',
    '2. cart/CartSummary "Green tea × 12 Tea cup × 6 Teapot × 2 Total $228 Name Checkout"',
    '3. cart/ShopHeader "Cart Products Cart"',
  ]);
  fs.writeFileSync(`${evidence}/${name}-copied.txt`, `${copied}\n`);

  await page.getByLabel("State").selectOption("empty");
  await until("the empty cart shows", () => frame.getByText("Your cart is empty.").count(), 1);
  await frame.getByRole("button", { name: "Checkout" }).click({ force: true });
  await until("a disabled button can be picked", () => button("Copy").textContent(), "Copy (1)");
  await map.getByRole("button", { name: "Products" }).click();
  await until("Products shows while picking", heading, "Products");
  await frame.getByRole("button", { name: "Add" }).nth(1).click();
  await until("picking stays on after a page change", () => button("Copy").textContent(), "Copy (1)");
  await button("Copy").click();
  await until("repeated components get a number", async () => (await paste()).split("\n")[1], '1. products/ProductCard#2/Button.add "Add"');
  await button("Select components").click();
  await until("ending the selection clears it", () => button("Copy").textContent(), "Copy");

  // Plans and reload.
  await page.getByLabel("Plan").selectOption("b");
  await until("the Site Map lists the pages of plan b", () => map.getByRole("button").allInnerTexts(), ["Order", "Order placed"]);
  await frame.getByLabel("Name").fill("Alex");
  await frame.getByRole("button", { name: "Order one teapot" }).click();
  await until("a form opens the next page with its data", () => frame.getByText("Thank you").innerText(), "Thank you, Alex!");
  await page.getByLabel("Plan").selectOption("a");
  await map.getByRole("button", { name: "Cart" }).click();
  await until("Cart shows before the reload", heading, "Cart");
  await page.getByLabel("State").selectOption("full");
  await page.getByLabel("Currency").selectOption("EUR");
  await device("ipad-mini");
  await turn("landscape");
  await until("the page before the reload", () => frame.getByText("Total").innerText(), "Total €228");
  await page.reload();
  await until("a reload keeps plan, page, state, param, size and landscape", async () => [
    await page.getByLabel("Plan").inputValue(),
    await current(),
    await page.getByLabel("State").inputValue(),
    await page.getByLabel("Currency").inputValue(),
    await page.locator('[aria-pressed="true"]').evaluateAll((all) => all.map((e) => e.getAttribute("aria-label"))),
    await size(),
    await frame.getByText("Total").innerText(),
  ], ["a", "Cart", "full", "EUR", ["iPad mini (A20 Pro) · 1158 px"], [1158, 756], "Total €228"]);

  // Language and theme.
  const back = () => page.locator("body").evaluate((e) => getComputedStyle(e).backgroundColor);
  const [light, dark] = ["rgb(236, 239, 243)", "rgb(19, 21, 24)"];
  check("the theme follows the system", await back(), light);
  await button("Switch to dark mode").click();
  await until("the button turns the frame dark", back, dark);
  await button("中文").click();
  await until("the button turns the frame Chinese", () => page.locator("header label").allInnerTexts().then((all) => all[0].split("\n")[0]), "狀態");
  check("the document says its language", await page.locator("html").getAttribute("lang"), "zh-Hant");
  await button("選取元件").click();
  await frame.getByRole("button", { name: "Checkout" }).click();
  await until("a component is picked in Chinese", () => button("複製").textContent(), "複製 (1)");
  await page.screenshot({ path: `${evidence}/${name}-dark-zh.png` });
  await button("複製").click();
  await until("the success message is Chinese", () => page.getByRole("status").innerText(), "已複製");
  check("the labels of the copied text are Chinese", (await paste()).split("\n")[0], "方案: Separate cart page (a) / 狀態: Many items (full) / Currency: EUR / 畫面大小: 平板 1158 × 756 px (iPad mini (A20 Pro), 橫向)");
  await page.reload();
  // In the sandbox, a page has no storage that survives a reload.
  const kept = !name.endsWith("sandbox");
  await until("the choice after a reload", async () => [await page.locator("html").getAttribute("lang"), await back()], kept ? ["zh-Hant", dark] : ["en", light]);
  if (kept) {
    await button("切換為淺色模式").click();
    await page.getByRole("button", { name: "EN", exact: true }).click();
  }
  await until("English and light again", async () => [await page.locator("html").getAttribute("lang"), await back()], ["en", light]);
  await page.emulateMedia({ colorScheme: "dark" });
  await until("back at the system's theme, the frame follows the system again", back, dark);
  const chinese = await view(390, 844, { locale: "zh-TW", colorScheme: "dark" });
  await until("a Chinese browser with a dark system starts in both", async () => [
    await chinese.page.getByRole("button", { name: "網站地圖" }).count(),
    await chinese.page.locator("body").evaluate((e) => getComputedStyle(e).backgroundColor),
  ], [1, dark]);
  await chinese.page.screenshot({ path: `${evidence}/${name}-390-dark-zh.png` });

  // A small screen.
  const small = await view(390, 844);
  const toggle = small.page.getByRole("button", { name: "Site Map" });
  const smallMap = small.page.getByRole("navigation", { name: "Site Map" });
  const smallWidth = async () => (await small.page.locator("iframe").boundingBox()).width;
  await until("at 390 px the page fills the browser", smallWidth, 390);
  check("at 390 px the toolbar has three rows", (await small.page.locator("header").boundingBox()).height, 141);
  check("at 390 px the Site Map starts collapsed", await smallMap.isVisible(), false);
  await toggle.click();
  check("the Site Map opens at 390 px", await smallMap.isVisible());
  await small.page.screenshot({ path: `${evidence}/${name}-390-map.png` });
  await toggle.click();
  check("the Site Map collapses at 390 px", [await smallMap.isVisible(), await smallWidth()], [false, 390]);
  await small.page.getByLabel("Screen size").selectOption("desktop-1280");
  await until("the desktop width is scaled down to 390 px", async () => [await smallWidth(), await small.frame.locator("html").evaluate(() => innerWidth)], [390, 1280]);
  await small.page.screenshot({ path: `${evidence}/${name}-390.png` });
  await small.page.getByLabel("Screen size").selectOption("iphone-18-pro");
  await small.page.getByRole("button", { name: "Switch to landscape" }).click();
  await until("a phone in landscape is scaled down to 390 px", async () => [await smallWidth(), await small.frame.locator("html").evaluate(() => [innerWidth, innerHeight])], [390, [874, 402]]);
  await small.page.screenshot({ path: `${evidence}/${name}-390-landscape.png` });
  const touch = await view(390, 844, { hasTouch: true });
  await touch.page.getByRole("button", { name: "Select components" }).tap();
  await touch.frame.getByRole("button", { name: "Add" }).first().tap();
  await until("a tap picks a component", () => touch.page.getByRole("button", { name: "Copy" }).textContent(), "Copy (1)");
  check("a tap leaves no ID on the screen", await touch.frame.getByText("products/ProductCard#1/Button.add", { exact: true }).count(), 0);
  check("no request leaves the server", outside, []);
  check("no script error", errors, []);
  await browser.close();
}

// The share of pixels that differ, in the whole picture and in each area.
function compare(page, real, file, areas = []) {
  return page.evaluate(async ([a, b, areas]) => {
    const read = async (text) => {
      const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${text}`)).blob());
      const context = new OffscreenCanvas(image.width, image.height).getContext("2d");
      context.drawImage(image, 0, 0);
      return { size: [image.width, image.height], pixels: (x, y, w, h) => context.getImageData(x, y, w, h).data };
    };
    const [one, two] = [await read(a), await read(b)];
    const share = (...area) => {
      const [p, q] = [one.pixels(...area), two.pixels(...area)];
      let count = 0;
      for (let i = 0; i < p.length; i += 4) if (Math.abs(p[i] - q[i]) + Math.abs(p[i + 1] - q[i + 1]) + Math.abs(p[i + 2] - q[i + 2]) > 60) count++;
      return (count * 400) / p.length;
    };
    return { sizes: [one.size, two.size], all: share(0, 0, ...one.size), areas: areas.map((area) => share(...area)) };
  }, [real.toString("base64"), fs.readFileSync(file).toString("base64"), areas]);
}

/** Compares the downloaded pictures with what the browser itself shows. */
async function shots(address) {
  const { browser, view, check, until, errors } = await open(`${address}#ipad-mini-fixed@100/a/cart?state=full`, "shots");
  const { page, frame } = await view(1700, 1500, { deviceScaleFactor: 2 });
  const button = (text) => page.getByRole("button", { name: text });
  const files = [];
  page.on("download", (d) => files.push(d));
  const names = () => files.map((d) => d.suggestedFilename());
  await until("the page shows", () => frame.getByText("Total $228").count(), 1);
  await frame.getByLabel("Name").fill("Alex");
  await frame.getByLabel("Name").blur();
  await page.locator(".screen").evaluate((e) => (e.style.borderRadius = 0));
  const real = await page.locator(".screen").screenshot();
  const screen = await page.locator(".screen").boundingBox();
  const area = async (locator) => {
    const box = await locator.boundingBox();
    return [box.x - screen.x, box.y - screen.y, box.width, box.height].map((n) => Math.round(n * 2));
  };
  const areas = [await area(frame.getByRole("button", { name: "Checkout" })), await area(frame.getByRole("link").first())];

  check("the menu starts closed", await button("Current screen").count(), 0);
  await button("Screenshot").click();
  await page.screenshot({ path: `${evidence}/shots-menu.png` });
  check("without a checked device, there is nothing to take", await button("Checked devices").isDisabled());
  await button("Current screen").click();
  await until("the current screen is one file", async () => names(), ["a-cart-full-ipad-mini-756x1158.png"]);
  await files[0].saveAs(`${evidence}/shots-current.png`);
  const differ = await compare(page, real, `${evidence}/shots-current.png`, areas);
  check("the picture has two pixels per CSS pixel", differ.sizes, [[1512, 2316], [1512, 2316]]);
  check(`the picture is what the browser shows (${differ.all.toFixed(2)}% differ, ${differ.areas.map((n) => n.toFixed(2)).join("% and ")}% in the button and a link)`, differ.all < 0.5 && differ.areas.every((n) => n < 1));

  files.length = 0;
  await button("Screenshot").click();
  await page.getByRole("checkbox", { name: "Galaxy S26" }).check();
  await page.getByRole("checkbox", { name: "1440" }).check();
  await button("Checked devices (2)").click();
  await until("each checked device is one file", async () => names(), ["a-cart-full-galaxy-s26-360x780.png", "a-cart-full-desktop-1440-1440x810.png"]);

  files.length = 0;
  await button("Screenshot").click();
  await button("All devices (10)").click();
  await page.getByText("Screenshots taken 10/10").waitFor();
  await until("all devices give ten files", async () => new Set(names()).size, 10);
  await until("the page has its size and its live data again", () => frame.getByLabel("Name").evaluate((e) => [innerWidth, innerHeight, e.value]), [756, 1158, "Alex"]);

  // A page whose <body> scrolls, with a font size in percent. The place of the red box depends on the scroll position, the size of the monospace text and its own translate. The green box is fixed. The blue header is sticky. The purple dialog covers a bar.
  await frame.locator("body").evaluate((body) => {
    document.documentElement.style.cssText = "height:100%;overflow:hidden;font-size:62.5%";
    body.style.cssText = "height:100%;overflow:auto";
    for (const old of body.children) old.style.display = "none";
    body.insertAdjacentHTML("beforeend", `<div id="sticky" style="position:sticky;top:0;margin:0 100px;height:60px;background:#00c"></div><div><pre style="line-height:2">${"monospace text\n".repeat(40)}</pre><div id="red" style="width:200px;height:200px;margin-left:50%;translate:-50% 0;background:#c00"></div><div id="fixed" style="position:fixed;right:40px;bottom:40px;width:10rem;height:4rem;background:#0a0"></div><div style="height:2000px"></div></div><div style="position:fixed;z-index:10;left:40px;bottom:40px;width:100px;height:60px;background:#00c"></div><div style="position:relative"><div id="dialog" style="position:fixed;z-index:50;left:40px;bottom:40px;width:100px;height:60px;background:#c0c"></div></div>`);
    body.scrollTop = 400;
  });
  const scrolled = await page.locator(".screen").screenshot();
  const around = ([x, y, width, height]) => [x - 20, y - 20, width + 40, height + 40];
  const boxes = [around(await area(frame.locator("#red"))), around(await area(frame.locator("#fixed"))), await area(frame.locator("#sticky")), await area(frame.locator("#dialog"))];
  files.length = 0;
  await button("Screenshot").click();
  await button("Current screen").click();
  await until("the scrolled page is one file", async () => files.length, 1);
  await files[0].saveAs(`${evidence}/shots-scrolled.png`);
  fs.writeFileSync(`${evidence}/shots-scrolled-real.png`, scrolled);
  const moved = await compare(page, scrolled, `${evidence}/shots-scrolled.png`, boxes);
  check(`the picture of a scrolled <body> is what the browser shows (${moved.areas.map((n) => n.toFixed(2)).join("%, ")}% differ around the boxes)`, moved.areas.every((n) => n < 0.1));
  check("no script error", errors, []);
  await browser.close();
}

/** The files that `s10x protozero text` saves at this size, as { "80x24/orders.ship": text }. */
function texts(cols, rows) {
  const out = execFileSync(s10x, ["protozero", "text", "--cols", cols, "--rows", rows], { cwd: repo, encoding: "utf8" }).trim();
  return Object.fromEntries(fs.readdirSync(`${out}/c`).map((f) => [`${cols}x${rows}/${f.replace(/\.txt$/, "")}`, fs.readFileSync(`${out}/c/${f}`, "utf8")]));
}

/** Runs in a terminal page. Reads the character that shows at the place of each cell, so that the text comes from the screen and not from the document. */
function readCells() {
  const [cols, rows] = [innerWidth / 10, Math.max(innerHeight, document.body.scrollHeight) / 20];
  const grid = Array.from({ length: rows }, () => Array(cols).fill(" "));
  const range = document.createRange();
  const texts = document.createTreeWalker(document.getElementById("root"), NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const node = texts.currentNode;
    let end = 0;
    for (const char of node.data) {
      range.setStart(node, end);
      range.setEnd(node, (end += char.length));
      const cell = node.parentElement.closest(".cell");
      const { left, right, top, bottom } = (cell ?? range).getBoundingClientRect();
      const middle = (top + bottom) / 2;
      const [x, y] = [Math.round(left / 10), Math.floor((middle + scrollY) / 20)];
      if (char === "\n" || left === right || x >= cols || y >= rows) continue;
      // A pane can cover the character. Below the screen nothing can, because only a page without panes scrolls.
      const covered = middle < innerHeight && [left + 3, right - 3].some((px) => document.elementFromPoint(px, middle) !== node.parentElement);
      if (covered) continue;
      grid[y][x] = char;
      if (cell?.classList.contains("wide")) grid[y][x + 1] = "";
    }
  }
  return grid.map((line) => `${line.join("").trimEnd()}\n`).join("");
}

/** The terminal pages of plan c. */
async function terminal(address, name, want, engine) {
  const { browser, view, paste, outside, errors, check, until } = await open(`${address}#80x24-dark@100/c/orders`, name, engine);
  const { page, frame } = await view(1700, 1000, { deviceScaleFactor: 2 });
  const button = (text) => page.getByRole("button", { name: text });
  const html = frame.locator("html");
  const size = () => html.evaluate(() => [innerWidth / 10, innerHeight / 20]);
  const field = (text) => page.getByRole("spinbutton", { name: text });
  const typed = async () => [+(await field("Columns").inputValue()), +(await field("Rows").inputValue())];
  const sizes = page.getByLabel("Screen size");
  const screen = () => html.evaluate(readCells);
  const line = async (n) => (await screen()).split("\n")[n];
  const show = (title) => page.getByRole("navigation").getByRole("button", { name: title, exact: true }).click();

  // Sizes and cells.
  await until("the menu lists the terminal sizes only", () => sizes.locator("option").allInnerTexts(), ["80 × 24", "120 × 40"]);
  check("a terminal has no landscape and no locked height", [await button(/^Switch to (landscape|portrait)$/).count(), await page.getByLabel("Lock device height").count()], [0, 0]);
  for (const [title, id, states] of [["Orders, full screen", "orders", ["", "empty", "ship"]], ["shop orders", "list", ["", "terminal", "pipe"]]]) {
    await show(title);
    for (const grid of ["80x24", "120x40"]) {
      await sizes.selectOption(grid);
      for (const state of states) {
        await page.getByLabel("State").selectOption(state);
        const file = `${grid}/${id}${state && `.${state}`}`;
        // Two states can look the same, so the address tells them apart. The page can be higher than its last line, which the file does not show.
        await until(`the characters on the screen are those of the text file ${file}`, async () => [await html.evaluate(() => location.search), (await screen()).trimEnd()], [state && `?state=${state}`, want[file].trimEnd()]);
        const { cells, spread } = await html.evaluate(() => {
          const rights = [...document.querySelectorAll('[data-pz="Box.list"] > .cell, [data-pz="OrderTable"] .cell')].filter((e) => /[│┐┘┤]/.test(e.textContent)).reduce((rows, e) => {
            const { left, top } = e.getBoundingClientRect();
            return rows.set(top, Math.max(left, rows.get(top) ?? 0));
          }, new Map());
          return { cells: rights.size, spread: Math.max(...rights.values()) - Math.min(...rights.values()) };
        });
        if (state !== "pipe") check(`the right border of ${file} is straight in ${cells} rows (${spread.toFixed(3)} px)`, cells > 15 && spread < 1);
      }
    }
  }
  await page.getByLabel("State").selectOption("terminal");
  await until("kana, Hangul and full-width marks take two cells, and lines take one", () => html.evaluate(() => ["ま", "ィ", "유", "茶", "（", "─", "│"].map((c) => {
    const { left, right } = [...document.querySelectorAll(".cell")].find((e) => e.textContent === c).getBoundingClientRect();
    return Math.round(right - left);
  })), [20, 20, 20, 20, 20, 10, 10]);

  // Lines that are printed wrap and scroll. A full screen does not scroll.
  await sizes.selectOption("80x24");
  const scrolls = async () => {
    await html.evaluate(() => scrollTo(0, 0));
    const { x, y } = await page.locator("iframe").boundingBox();
    await page.mouse.move(x + 100, y + 100);
    await page.mouse.wheel(0, 200);
    await new Promise((r) => setTimeout(r, 300));
    return html.evaluate(() => scrollY > 0);
  };
  check("printed lines scroll", await scrolls());
  await show("Orders, full screen");
  await until("the full screen shows", async () => (await line(0)).includes("Orders 訂單 (26)"), true);
  check("a full screen does not scroll", await scrolls(), false);
  check("at 80 columns the detail is under the list", [(await line(0)).includes("Detail"), (await line(18)).includes("Detail")], [false, true]);
  await sizes.selectOption("120x40");
  await until("at 120 columns the detail is beside the list", async () => (await line(0)).includes("Detail"), true);
  await field("Columns").fill("100");
  await field("Rows").fill("30");
  await until("a typed size applies", size, [100, 30]);
  check("another size is Custom", await sizes.locator("option:checked").innerText(), "Custom");
  await field("Columns").fill("5");
  await until("a size out of range changes nothing", size, [100, 30]);
  const drag = async (side, dx, dy) => {
    const { x, y, width, height } = await page.locator(`.grip.${side}`).boundingBox();
    await page.mouse.move(x + width / 2, y + height / 2);
    await page.mouse.down();
    const steps = [];
    for (let i = 1; i <= 10; i++) {
      await page.mouse.move(x + width / 2 + (dx * i) / 10, y + height / 2 + (dy * i) / 10);
      steps.push(...(await size()));
    }
    await page.mouse.up();
    return steps.every(Number.isInteger);
  };
  // The page is centred, so its width grows by twice the way of the mouse.
  check("dragging the right edge gives whole columns on the way", await drag("right", 33, 0));
  await until("dragging changes the columns", async () => [await size(), await typed()], [[107, 30], [107, 30]]);
  check("dragging the bottom edge gives whole rows on the way", await drag("bottom", 0, -47));
  await until("dragging changes the rows", async () => [await size(), await typed()], [[107, 28], [107, 28]]);
  // The preview applies each digit, so 50 rows start as 5.
  await sizes.selectOption("80x24");
  await until("80 × 24 before typing", size, [80, 24]);
  await field("Rows").selectText();
  await page.keyboard.type("50", { delay: 100 });
  await until("the page survives the sizes on the way to a typed one", async () => [await size(), await frame.locator("[data-pz^='Box.']").count()], [[80, 50], 2]);

  // Keys.
  await sizes.selectOption("80x24");
  await until("80 × 24 again", size, [80, 24]);
  const before = [page.url(), await page.locator("header").innerText()];
  const active = () => html.evaluate(() => [...document.querySelectorAll("[data-pz^='Box.'].bold")].map((e) => e.dataset.pz));
  await frame.locator("#root").click({ position: { x: 300, y: 100 }, force: true });
  const press = async (...keys) => { for (const key of keys) await page.keyboard.press(key); };
  await press("ArrowDown", "ArrowDown", "ArrowUp");
  await until("the arrow keys move the selection", () => frame.locator("[data-pz=OrderRows] .inverse").innerText().then((t) => t.trim().slice(0, 4)), "1043");
  await press("Enter");
  await until("Enter opens the dialog", () => frame.locator("[data-pz=ShipDialog]").count(), 1);
  await press("Escape");
  await until("Esc closes it", () => frame.locator("[data-pz=ShipDialog]").count(), 0);
  await press("Tab");
  await until("Tab goes to the other box", active, ["Box.detail"]);
  await press("s", "a", "m");
  await until("letters filter the list", async () => [(await line(0)).includes("(5)"), (await line(23)).includes("Filter: sam")], [true, true]);
  check("the frame did not react to the keys", [page.url(), await page.locator("header").innerText()], before);
  check("the focus is still in the page", await page.evaluate(() => document.activeElement.tagName), "IFRAME");
  await page.screenshot({ path: `${evidence}/${name}-keys.png` });

  // Colours.
  const palette = page.getByLabel("Colours");
  await page.getByLabel("State").selectOption("ship");
  await until("the dialog shows", () => frame.locator("[data-pz=ShipDialog]").count(), 1);
  const names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"].flatMap((n) => [n, `bright-${n}`]);
  // The 16 colours as a text and as a background, then the colours of the page itself.
  const colours = () => html.evaluate((html, names) => {
    const [text, back] = ["fg", "bg"].map((kind) => names.map((n) => {
      const el = document.createElement("span");
      el.className = `${kind}-${n}`;
      document.body.append(el);
      const { color, backgroundColor } = getComputedStyle(el);
      el.remove();
      return kind === "fg" ? color : backgroundColor;
    }));
    const { color, backgroundColor } = getComputedStyle(html);
    const used = new Set([...document.querySelectorAll("#root *")].flatMap((e) => [getComputedStyle(e).color, getComputedStyle(e).backgroundColor]));
    return { text, back, used: [...used].filter((c) => ![color, backgroundColor, "rgba(0, 0, 0, 0)"].includes(c)).length, page: [color, backgroundColor] };
  }, names);
  const seen = {};
  for (const id of ["dark", "light", "none"]) {
    await palette.selectOption(id);
    await until(`the page gets the palette ${id}`, () => html.getAttribute("data-palette"), id);
    seen[id] = await colours();
    await page.screenshot({ path: `${evidence}/${name}-${id}.png` });
  }
  for (const id of ["dark", "light"]) {
    check(`${id} has 16 colours, the same for text and background`, [new Set(seen[id].text).size, JSON.stringify(seen[id].text) === JSON.stringify(seen[id].back), seen[id].used > 2], [16, true, true]);
  }
  check("no colour of dark is one of light", seen.dark.text.filter((c) => seen.light.text.includes(c)), []);
  check("without colours, the page has only its two colours", [new Set(seen.none.text).size, seen.none.used], [1, 0]);
  check("without colours, bold and inverse still show", await html.evaluate((html) => {
    const [bold, inverse, own] = [document.querySelector("[data-pz=KeyHelp] .bold"), document.querySelector("[data-pz=OrderRows] .inverse"), html].map((e) => getComputedStyle(e));
    return [bold.fontWeight, inverse.color === own.backgroundColor, inverse.backgroundColor === own.color];
  }), ["700", true, true]);

  // Reload.
  await palette.selectOption("light");
  await field("Columns").fill("101");
  await field("Rows").fill("31");
  await until("the size before the reload", size, [101, 31]);
  await page.reload();
  await until("a reload keeps the size, the palette and the state", async () => [await size(), await typed(), await palette.inputValue(), await html.getAttribute("data-palette"), await frame.locator("[data-pz=ShipDialog]").count()], [[101, 31], [101, 31], "light", "light", 1]);

  // Picking and copying.
  await page.getByLabel("State").selectOption("");
  await sizes.selectOption("80x24");
  await until("the list shows for picking", () => frame.locator("[data-pz=ShipDialog]").count(), 0);
  await button("Select components").click();
  await frame.getByText("1043").hover();
  await until("the mouse shows the ID of the component", () => frame.getByText("orders/Box.list/OrderRows", { exact: true }).count(), 1);
  await frame.getByText("1043").click();
  await until("a component is picked", () => button("Copy").textContent(), "Copy (1)");
  await page.screenshot({ path: `${evidence}/${name}-picked.png` });
  if (!engine) {
    // Only Chromium lets a test read the clipboard.
    await button("Copy").click();
    await until("copy reports success", () => page.getByRole("status").innerText(), "Copied");
    const copied = (await paste()).split("\n");
    check("the copied text gives the size in columns and rows", copied[0], "Plan: Orders in the terminal (c) / State: Live / Screen size: Terminal 80 columns × 24 rows");
    check("the copied text has the ID", copied[1].startsWith('1. orders/Box.list/OrderRows "1042 paid Green tea'));
  }
  await button("Select components").click();

  // Screenshots. In the sandbox, the browser blocks the file.
  if (!engine && !name.endsWith("sandbox")) {
    await page.locator(".screen").evaluate((e) => (e.style.borderRadius = 0));
    for (const [title, id] of [["Orders, full screen", "orders"], ["shop orders", "list"]]) {
      await show(title);
      await until(`${id} shows`, async () => (await screen()).trimEnd(), want[`80x24/${id}`].trimEnd());
      if (id === "list") await html.evaluate(() => scrollTo(0, 100));
      await page.mouse.move(5, 500);
      const real = await page.locator(".screen").screenshot({ path: `${evidence}/${name}-${id}-real.png` });
      const file = `${evidence}/${name}-${id}.png`;
      await button("Screenshot").click();
      check("there is no device to choose", await page.locator("#shoot button").allInnerTexts(), ["Current screen"]);
      const [download] = await Promise.all([page.waitForEvent("download"), button("Current screen").click()]);
      check(`the file name of ${id} has the size`, download.suggestedFilename(), `c-${id}-80x24-800x480.png`);
      await download.saveAs(file);
      const { sizes, all } = await compare(page, real, file);
      // The edges of the printed text are about 0.1 px off in the picture, which makes 2.1% of the pixels differ. Text that is 0.5 px off makes 5% differ.
      check(`the picture of ${id} is what the browser shows (${all.toFixed(2)}% differ)`, [sizes[1], all < 3], [[1600, 960], true]);
    }
  }
  await page.getByLabel("Plan").selectOption("a");
  await until("a web page has its devices again", () => sizes.locator("option").count(), 11);
  check("no request leaves the server", outside, []);
  check("no script error", errors, []);
  await browser.close();
}

async function edits(address) {
  const { browser, view, paste, check, until } = await open(`${address}#desktop-1280/a/cart?state=full`, "edits");
  const { page, frame } = await view(1400, 800);
  const file = (name) => path.join(repo, "prototypes", name);
  const change = (name, edit) => fs.writeFileSync(file(name), edit(fs.readFileSync(file(name), "utf8")));
  const button = (text) => page.getByRole("button", { name: text });
  const pick = async () => {
    await button("Select components").click();
    await frame.getByRole("button", { name: /Checkout|Pay/ }).click();
    await until("one component is picked", () => button("Copy").textContent(), "Copy (1)");
    await button("Copy").click();
    await until("it is copied", () => page.getByRole("status").innerText(), "Copied");
    await button("Select components").click();
    return (await paste()).split("\n")[1].split(" ")[1];
  };
  await until("the page shows", () => frame.getByRole("button", { name: "Checkout" }).count(), 1);
  const before = await pick();
  change("a/components/CartSummary.tsx", (s) => s.replace("Checkout\n", "Pay now\n").replaceAll("\n", "\n\n"));
  await until("saving a component updates the page", () => frame.getByRole("button", { name: "Pay now" }).count(), 1);
  check("blank lines in the file keep the ID", [before, await pick()], Array(2).fill("cart/CartSummary/Button.checkout"));

  change("a/pages/cart.tsx", (s) => s.replace("return (", "return (("));
  await until("a syntax error shows in the page area", async () => /cart\.tsx:\d+/.test(await frame.getByRole("alert").innerText()), true);
  await page.screenshot({ path: `${evidence}/preview-error.png` });
  await page.getByRole("navigation").getByRole("button", { name: "Products" }).click();
  await until("the Site Map still opens other pages", () => frame.getByRole("heading", { level: 1 }).innerText(), "Products");

  change("a/site.json", (s) => s.replace('"title": "Products"', '"title": "All products"'));
  await until("saving site.json updates the Site Map", () => page.getByRole("navigation").getByRole("button").first().innerText(), "All products");
  change("a/site.json", (s) => s.slice(1));
  await until("a broken site.json shows its error", async () => /site\.json/.test(await page.getByRole("alert").innerText()), true);
  await page.getByLabel("Plan").selectOption("b");
  await until("the other plan still opens", () => frame.getByRole("button", { name: "Order one teapot" }).count(), 1);
  git("checkout", "-q", ".");
  await until("a repaired site.json brings the plan back", () => page.getByLabel("Plan").locator("option").allInnerTexts(), ["Separate cart page", "Order in one step", "Orders in the terminal"]);
  await browser.close();
}
