// Drives `s10x protozero` in a headless browser, on a copy of examples/prototypes. Run it from the root of the checkout:
// node .claude/skills/verify-s10x/protozero.mjs <run dir> <evidence dir>
// It prints one line per check and exits with 1 when one fails. SKILL.md says how to install the browser and playwright-core.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import path from "node:path";

const tools = path.resolve("cli/target/verify-tools");
const { chromium } = createRequire(`${tools}/`)("playwright-core");
const s10x = path.resolve("cli/target/debug/s10x");
const [run, evidence] = process.argv.slice(2).map((d) => path.resolve(d));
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
  await Promise.all([
    drive(address, "preview"),
    drive(await serveFolder(out, false), "export"),
    drive(await serveFolder(out, true), "export-sandbox"),
  ]);
  await edits(address);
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
async function open(address, name) {
  const browser = await chromium.launch({ executablePath: `${tools}/chrome-headless-shell-linux64/chrome-headless-shell` });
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

  // Width and breakpoints.
  await map.getByRole("button", { name: "Products" }).click();
  await until("Products shows", heading, "Products");
  const columns = () => frame.locator(".grid").evaluate((e) => getComputedStyle(e).gridTemplateColumns.split(" ").length);
  for (const [width, px, count] of [["Small phone", 360, 1], ["Large phone", 430, 1], ["Small tablet", 744, 2], ["Large tablet", 1024, 3], ["Desktop", 1436, 3]]) {
    await button(width).click();
    await until(`${width} is ${px} px wide with ${count} columns`, async () => [await frame.locator("html").evaluate(() => innerWidth), await columns()], [px, count]);
  }

  // Landscape.
  const size = () => frame.locator("html").evaluate(() => [innerWidth, innerHeight]);
  const box = () => page.locator("iframe").boundingBox();
  check("the desktop has no landscape", await button("Landscape").isDisabled());
  await button("Small phone").click();
  await button("Landscape").click();
  await until("a small phone in landscape is 780 by 360 px", size, [780, 360]);
  await page.screenshot({ path: `${evidence}/${name}-landscape.png` });
  await page.setViewportSize({ width: 1700, height: 300 });
  await until("a landscape page higher than the space is scaled down", async () => {
    const { y, width, height } = await box();
    return [await size(), y + height <= 300, Math.round((width / height) * 100)];
  }, [[780, 360], true, 217]);
  await page.setViewportSize({ width: 1700, height: 900 });
  for (const [device, ...sides] of [["Large phone", 932, 430], ["Small tablet", 1133, 744], ["Large tablet", 1366, 1024]]) {
    await button(device).click();
    await until(`a ${device.toLowerCase()} keeps the landscape and is ${sides.join(" by ")} px`, size, sides);
  }
  await button("Landscape").click();
  await until("the button turns back to portrait", async () => (await size())[0], 1024);

  // Picking.
  await map.getByRole("button", { name: "Cart" }).click();
  await until("Cart shows for picking", heading, "Cart");
  await page.getByLabel("State").selectOption("full");
  await until("the many items show", () => frame.getByText("Total $228").count(), 1);
  await button("Small phone").click();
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
    "Plan: Separate cart page (a) / State: Many items (full) / Currency: Default / Width: Small phone",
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
  await button("Small tablet").click();
  await button("Landscape").click();
  await until("the page before the reload", () => frame.getByText("Total").innerText(), "Total €228");
  await page.reload();
  await until("a reload keeps plan, page, state, param, width and landscape", async () => [
    await page.getByLabel("Plan").inputValue(),
    await current(),
    await page.getByLabel("State").inputValue(),
    await page.getByLabel("Currency").inputValue(),
    await page.locator('[aria-pressed="true"]').allInnerTexts(),
    await size(),
    await frame.getByText("Total").innerText(),
  ], ["a", "Cart", "full", "EUR", ["Small tablet", "Landscape"], [1133, 744], "Total €228"]);

  // Language and theme.
  const back = () => page.locator("body").evaluate((e) => getComputedStyle(e).backgroundColor);
  const [light, dark] = ["rgb(233, 236, 241)", "rgb(37, 40, 46)"];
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
  check("the copied text keeps its English labels", (await paste()).split("\n")[0], "Plan: Separate cart page (a) / State: Many items (full) / Currency: EUR / Width: Small tablet (landscape)");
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
  check("at 390 px the toolbar has two rows", (await small.page.locator("header").boundingBox()).height, 112);
  check("at 390 px the Site Map starts collapsed", await smallMap.isVisible(), false);
  await toggle.click();
  check("the Site Map opens at 390 px", await smallMap.isVisible());
  await small.page.screenshot({ path: `${evidence}/${name}-390-map.png` });
  await toggle.click();
  check("the Site Map collapses at 390 px", [await smallMap.isVisible(), await smallWidth()], [false, 390]);
  await small.page.getByRole("button", { name: "Desktop" }).click();
  await until("the desktop width is scaled down to 390 px", async () => [await smallWidth(), await small.frame.locator("html").evaluate(() => innerWidth)], [390, 1280]);
  await small.page.screenshot({ path: `${evidence}/${name}-390.png` });
  await small.page.getByRole("button", { name: "Large phone" }).click();
  await small.page.getByRole("button", { name: "Landscape" }).click();
  await until("a phone in landscape is scaled down to 390 px", async () => [await smallWidth(), await small.frame.locator("html").evaluate(() => [innerWidth, innerHeight])], [390, [932, 430]]);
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

async function edits(address) {
  const { browser, view, paste, check, until } = await open(`${address}#desktop/a/cart?state=full`, "edits");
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
  await until("a repaired site.json brings the plan back", () => page.getByLabel("Plan").locator("option").allInnerTexts(), ["Separate cart page", "Order in one step"]);
  await browser.close();
}
