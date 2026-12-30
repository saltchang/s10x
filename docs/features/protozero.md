# Protozero

`s10x protozero` shows the prototypes in a repo's `prototypes/` folder in the browser. The requester switches between plans, pages, states, params, screen sizes and orientation, and uses the pages. They pick components and copy the components' fixed IDs for an agent. A page can also show the screen of a terminal program in cells. `docs/prototypes.md` describes the folder.

## Sub-features

- `serve`: prints the address of the preview, which answers only requests from this machine. `--port` sets the port.
- `site-map`: lists the pages of the chosen plan with their levels. A click on a page shows it, and a link in a page moves the mark to the new page.
- `states`: switches the state and the params that `site.json` lists for the page. The page reads them from its address.
- `device`: shows the page at the width of a phone (320, 360, 402 or 440 px), a tablet (756, 834 or 1032 px) or a desktop (1280, 1440 or 1920 px). A list has the ten devices. The width of 320 px is the one that WCAG 2.2 AA requires content to reflow at (1.4.10). The line above the page shows the size and the model of a phone or tablet.
- `ruler`: shows the width and the height of the page in its own pixels. The bar above the rulers has the width of each of the ten devices. A click on a width chooses the device. A blue bar is as wide as the page, also in `Responsive`. A window at most 700 px wide has no rulers.
- `zoom`: scales the page from 10 to 400 percent without changing its size in pixels. The user types the zoom, chooses it from the list or changes it with plus and minus. With `Fit the window`, a page that does not fit is scaled down. A page larger than the window scrolls.
- `lock`: gives the device the height of its own screen. A desktop then has the ratio 16:9. Without `lock`, the page fills the height of the space.
- `responsive`: shows the page at any size from 100 to 4000 px a side. When the user drags an edge or the corner of a device, or types a width or height, the size switches to `Responsive`.
- `rotate`: swaps the width and the height, at any size. A device then also gets `lock`. The icon of the button shows whether the page is now wider than high. The copied text names the orientation of a turned device.
- `live-edit`: updates the page after a file is saved. A page with a syntax error shows the error, and the other pages still open.
- `hover`: while the user picks, outlines the component under the mouse and shows its ID. A click picks that component.
- `pick`: picks components without pressing them, and numbers them. `Copy` copies the plan, state, params and screen size, then the number, ID and text of each component.
- `screenshot`: saves PNG files of the current screen, of all ten devices, or of the devices that the user checks. Each device is one file with two pixels per CSS pixel. The page keeps its live data. The picture of the current screen keeps the scroll position, and that of a device starts at the top of the page. Devices follow the orientation on the screen.
- `terminal`: shows a page that `site.json` marks as a terminal screen in columns and rows. The menu has 80 × 24 and 120 × 40. The user can also type a size or drag an edge by whole cells. A wide character, such as a Chinese one, takes two cells. A full-screen page has the chosen size. A page of printed lines wraps and scrolls. The copied text gives the size in columns and rows, and `screenshot` takes the current screen only.
- `palette`: shows a terminal page in dark colours, in light colours or without colours. Without colours, bold and inverse text still show.
- `text`: `s10x protozero text` saves each state of each terminal page as a plain text file and prints the folder's path. `--cols` and `--rows` set the size. It needs no browser. It fails and names the file when a page uses an element, class or style that a terminal page cannot have.
- `language`: shows the interface in Traditional Chinese when the browser's language is Chinese, otherwise in English. A button switches it. The labels of the copied text are in the same language. The IDs do not change.
- `theme`: shows the interface light or dark, as the system is set. A button switches it. The button does not change the page.
- `build`: exports the same preview as a folder of static files, which also works in a CSP sandbox.
- `check`: lists each file whose `data-pz` or `site.json` breaks the format, and fails when there is one.
- `missing`: names Node.js or npm when it is missing or Node.js is too old, and names the format document when the repo has no `prototypes/`.

## How to get to it (user POV)

- Run `s10x protozero [--port <port>]` in a repo with a `prototypes/` folder, then open the address it prints.
- Run `s10x protozero build`, `s10x protozero text` or `s10x protozero check` in the same repo.

## Driving it with verify-s10x

Preconditions:

- Node.js 22.18 or later and npm are on `PATH`, and the npm registry is reachable.
- The browsers and `playwright-core` are installed as "Protozero" in `verify-s10x` says.

Scenarios:

- **In the browser.** Run `node .claude/skills/verify-s10x/protozero.mjs "$run" "$run/evidence"` from the root of the checkout. The last line is `all checks passed`, and the exit code is `0`. The run covers `serve`, `site-map`, `states`, `device`, `ruler`, `zoom`, `lock`, `responsive`, `rotate`, `live-edit`, `hover`, `pick`, `screenshot`, `language`, `theme`, `build`, `terminal` and `palette`. It uses the preview, the export under a subpath and the export in a CSP sandbox. In `$run/evidence/export-sandbox-picked.png`, three components have a frame and the numbers 1 to 3. In `$run/evidence/preview-hover.png`, the component under the mouse has a blue outline and its ID. In `$run/evidence/preview-dark-zh.png`, the interface is dark and in Chinese. In `$run/evidence/preview-landscape.png`, the page is wider than it is high. The terminal pages also run in WebKit. There and in Chromium, the character at each place of the screen is the one in the file of `text`. In `$run/evidence/terminal-dark.png` and `$run/evidence/terminal-webkit-dark.png`, the right border of each box is one straight line.
- **Text of a terminal page.** Copy `examples/prototypes` into a new git repo and run `s10x protozero text` there, with a `PATH` that has no browser. It prints the path of a folder with the files `list.pipe.txt`, `list.terminal.txt`, `list.txt`, `orders.empty.txt`, `orders.ship.txt` and `orders.txt` in `c/`. `orders.txt` has 24 lines. Copy `c/orders.txt`, change one character of the copy and compare the two files with the command in `docs/prototypes.md`. The output has the number of the row and marks only that character.
- **Check.** Copy `examples/prototypes` into a new git repo and run `s10x protozero check` there. It prints `prototypes: no problems`. Then delete the `data-pz` attribute in `prototypes/a/components/ShopHeader.tsx` and run it again. It prints `prototypes/a/components/ShopHeader.tsx: no element has data-pz` and exits with `1`.
- **No prototypes folder.** Run `s10x protozero` in an empty git repo. Standard error starts with `s10x: this repo has no prototypes/ folder; its format is described in `, then has the path of a file that exists. The exit code is `1`.
- **No Node.js.** Run `s10x protozero` with a `PATH` that has only `git`. Standard error starts with `s10x: missing tools: node, npm;`, and the exit code is `1`. `s10x list --help` with the same `PATH` exits with `0`.
- **The document is enough.** In a repo that holds only a copy of `examples/prototypes`, give an agent `docs/prototypes.md` and ask for one new page with one new component. Do not let it read other files of this repo. Afterwards, `s10x protozero check` prints `prototypes: no problems`, and the page shows in the preview.

## Gotchas

- `text` saves the first screen of a page, without effects, timers and keys. A page that fills itself in an effect gives a text without that content.
- In a picture that `screenshot` takes of printed lines, the edges of the text are about 0.1 px off. The characters are at the same places.
- In a CSP sandbox, a reload clears the chosen language and theme, because the page has no storage there.
- The first run after a change to `cli/protozero/` installs the engine again. Without the network, it fails with `cannot install the Protozero engine: npm ci failed`.
- The CLI holds the engine's files. After a change in `cli/protozero/`, build the CLI before you run a scenario.
- In a CSP sandbox without `allow-downloads`, the browser blocks the files of `screenshot` without an error. The status then says that the site can block downloads.
- `screenshot` draws a copy of the page. The copy has no hover or focus style, video, inner iframe or shadow DOM. It shows a half-checked checkbox as unchecked. It shows a scrolled `textarea` from the start. It leaves out scrollbars, and a scrollbar that takes space on the screen makes the text wrap at another place. A link with `color: revert` loses its link style. In an element that scrolls by itself, an absolute element inside a child without a position, or a sticky element inside a child with `display: contents`, can be at another place. There, elements that overlap without a clear `z-index` can also be drawn in another order: a sticky header without a `z-index` stays above cards that cover it on the screen. The picture of a device starts at the top of the page, but an element that scrolls by itself keeps its position. When `<html>` has a gradient and the page is shorter than the screen, the space below the page has no gradient.
- `net::ERR_NETWORK_CHANGED` in the browser run means that a network interface of the machine changed during the run. Run it again.
