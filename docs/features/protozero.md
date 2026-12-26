# Protozero

`s10x protozero` shows the prototypes in a repo's `prototypes/` folder in the browser. The requester switches between plans, pages, states, params, widths and landscape, and uses the pages. They pick components and copy the components' fixed IDs for an agent. `docs/prototypes.md` describes the folder.

## Sub-features

- `serve`: prints the address of the preview, which answers only requests from this machine. `--port` sets the port.
- `site-map`: lists the pages of the chosen plan with their levels. A click on a page shows it, and a link in a page moves the mark to the new page.
- `states`: switches the state and the params that `site.json` lists for the page. The page reads them from its address.
- `width`: shows the page at the width of a small phone (360 px), a large phone (430 px), a small tablet (744 px), a large tablet (1024 px) or a desktop (at least 1280 px). A page that does not fit is scaled down.
- `landscape`: turns a small phone to 780 by 360 px, a large phone to 932 by 430 px, a small tablet to 1133 by 744 px and a large tablet to 1366 by 1024 px. The desktop has no landscape. The copied text names the landscape.
- `live-edit`: updates the page after a file is saved. A page with a syntax error shows the error, and the other pages still open.
- `hover`: while the user picks, outlines the component under the mouse and shows its ID. A click picks that component.
- `pick`: picks components without pressing them, and numbers them. `Copy` copies the plan, state, params and width, then the number, ID and text of each component.
- `language`: shows the interface in Traditional Chinese when the browser's language is Chinese, otherwise in English. A button switches it. The copied text keeps its English labels.
- `theme`: shows the interface light or dark, as the system is set. A button switches it. The button does not change the page.
- `build`: exports the same preview as a folder of static files, which also works in a CSP sandbox.
- `check`: lists each file whose `data-pz` or `site.json` breaks the format, and fails when there is one.
- `missing`: names Node.js or npm when it is missing or Node.js is too old, and names the format document when the repo has no `prototypes/`.

## How to get to it (user POV)

- Run `s10x protozero [--port <port>]` in a repo with a `prototypes/` folder, then open the address it prints.
- Run `s10x protozero build` or `s10x protozero check` in the same repo.

## Driving it with verify-s10x

Preconditions:

- Node.js 22.18 or later and npm are on `PATH`, and the npm registry is reachable.
- The browser and `playwright-core` are installed as "Protozero" in `verify-s10x` says.

Scenarios:

- **In the browser.** Run `node .claude/skills/verify-s10x/protozero.mjs "$run" "$run/evidence"` from the root of the checkout. The last line is `all checks passed`, and the exit code is `0`. The run covers `serve`, `site-map`, `states`, `width`, `landscape`, `live-edit`, `hover`, `pick`, `language`, `theme` and `build`. It uses the preview, the export under a subpath and the export in a CSP sandbox. In `$run/evidence/export-sandbox-picked.png`, three components have a frame and the numbers 1 to 3. In `$run/evidence/preview-hover.png`, the component under the mouse has a blue outline and its ID. In `$run/evidence/preview-dark-zh.png`, the interface is dark and in Chinese. In `$run/evidence/preview-landscape.png`, the page is wider than it is high.
- **Check.** Copy `examples/prototypes` into a new git repo and run `s10x protozero check` there. It prints `prototypes: no problems`. Then delete the `data-pz` attribute in `prototypes/a/components/ShopHeader.tsx` and run it again. It prints `prototypes/a/components/ShopHeader.tsx: no element has data-pz` and exits with `1`.
- **No prototypes folder.** Run `s10x protozero` in an empty git repo. Standard error starts with `s10x: this repo has no prototypes/ folder; its format is described in `, then has the path of a file that exists. The exit code is `1`.
- **No Node.js.** Run `s10x protozero` with a `PATH` that has only `git`. Standard error starts with `s10x: missing tools: node, npm;`, and the exit code is `1`. `s10x list --help` with the same `PATH` exits with `0`.
- **The document is enough.** In a repo that holds only a copy of `examples/prototypes`, give an agent `docs/prototypes.md` and ask for one new page with one new component. Do not let it read other files of this repo. Afterwards, `s10x protozero check` prints `prototypes: no problems`, and the page shows in the preview.

## Gotchas

- In a CSP sandbox, a reload clears the chosen language and theme, because the page has no storage there.
- The first run after a change to `cli/protozero/` installs the engine again. Without the network, it fails with `cannot install the Protozero engine: npm ci failed`.
- The CLI holds the engine's files. After a change in `cli/protozero/`, build the CLI before you run a scenario.
- `net::ERR_NETWORK_CHANGED` in the browser run means that a network interface of the machine changed during the run. Run it again.
