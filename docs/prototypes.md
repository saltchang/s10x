# The prototypes folder

[繁體中文](prototypes.zh-TW.md)

A prototype shows how a planned feature looks and behaves, with one or more plans to compare. It lives in `prototypes/` at the root of the product repo. `s10x protozero` shows it in the browser. The [design stage](features/design.md) of s10x makes one, and deletes it once the product has its pages. The pages use nothing from Protozero, and Protozero knows nothing about a page other than what this document describes.

```sh
s10x protozero          # preview; prints the address
s10x protozero check    # check the IDs and each site.json
s10x protozero build    # export a folder of static files; prints its path
s10x protozero text     # save each terminal page as plain text; prints the folder's path
```

The commands need Node.js 22.18 or later with npm. The first run downloads the engine to `~/.cache/s10x/protozero/`. The product repo needs no `package.json`.

A prototype is code that runs. Preview only prototypes you trust.

## Folders

```text
prototypes/
  components/      basic components that every plan uses, such as Button and Input
  a/
    site.json      the pages, states and params of plan a
    components/    components of plan a only, such as CartSummary
    pages/         one file per page, such as cart.tsx
  b/
```

- A folder in `prototypes/` that has a `site.json` or a `pages/` folder is a plan. The folder name is the plan's ID.
- `prototypes/components/` holds only basic components. Components with a layout or a flow belong in the `components/` folder of their plan.
- Build a page from components. Before you write a component, look for it in both `components/` folders.
- Pages and components are `.tsx` files. Other files, such as `.css` files, images, fonts and `.ts` files with made-up data, can be anywhere in `prototypes/`. Import them from the files that use them.

## site.json

```json
{
  "title": "Separate cart page",
  "pages": [
    {
      "id": "products",
      "title": "Products",
      "children": [
        {
          "id": "cart",
          "title": "Cart",
          "states": [{ "id": "empty", "title": "Empty" }],
          "params": [{ "id": "currency", "title": "Currency", "values": ["USD", "EUR"] }]
        }
      ]
    }
  ]
}
```

| Key | Meaning |
| --- | --- |
| `title` | The name that Protozero shows. A plan, page, state or param without one shows its ID. |
| `pages` | The pages of the plan, in the order of the Site Map. Required. |
| `id` | Required for each page, state and param. It has only letters, digits, `_` and `-`. A page ID appears once in a plan. |
| `children` | The pages one level below this page. |
| `terminal` | Marks a page as a terminal screen: `"screen"` for a program that fills the screen, `"output"` for a command that prints lines. See [Terminal pages](#terminal-pages). |
| `states` | The states with made-up data that the page can show. |
| `params` | Other values that the page reads, each with its `values`. The param ID `state` is not allowed. |

## Pages

The page `cart` of plan `a` is `prototypes/a/pages/cart.tsx`. Its default export is a React component without props:

```tsx
import CartSummary from "../components/CartSummary";

export default function CartPage() {
  const state = new URLSearchParams(location.search).get("state");
  const cart = state === "empty" ? {} : JSON.parse(sessionStorage.getItem("a.cart") ?? "{}");
  return <CartSummary cart={cart} />;
}
```

- **State and params.** The page reads them from the query of its address, such as `?state=empty&currency=EUR`. Without `state`, the page works with what the user enters. With a state, it shows the made-up data of that state. Without a param, the page uses its own default.
- **Links.** Link to another page of the plan as `<page ID>.html`, such as `<a href="cart.html">`. A query works too, such as `cart.html?state=empty`.
- **Data between pages.** Keep it in `sessionStorage`, with `getItem` and `setItem`. All plans share it, so start each key with the plan's ID.
- **Other sites.** A page cannot load anything from another site. Put images and fonts in `prototypes/` and import them.
- **Packages.** `react` and `react-dom` are always available. Any other package must be installed in the product repo.

## Terminal pages

A page with `terminal` in `site.json` shows the design of a TUI or a CLI. It runs no terminal program. Plan `c` in `examples/prototypes/` of the s10x repo is an example.

```json
{ "id": "orders", "title": "Orders", "terminal": "screen", "states": [{ "id": "empty", "title": "No orders" }] }
```

```tsx
import { useEffect, useState } from "react";

const size = () => ({ cols: Math.floor(innerWidth / 10), rows: Math.floor(innerHeight / 20) });

export default function OrdersPage() {
  const [{ cols, rows }, setSize] = useState(size);
  useEffect(() => {
    const update = () => setSize(size());
    addEventListener("resize", update);
    return () => removeEventListener("resize", update);
  }, []);
  return (
    <>
      <div className="bold">Orders</div>
      <div><span className="fg-green">✓</span> 1042 烏龍茶</div>
      <div className="pane inverse" style={{ left: "0ch", top: `${rows - 1}lh`, width: `${cols}ch`, height: "1lh" }}>
        q quit
      </div>
    </>
  );
}
```

- **Size.** The unit is the cell, which is always 10 × 20 px. The page counts its columns with `innerWidth / 10` and its rows with `innerHeight / 20`, and listens to `resize`. In Protozero, the user chooses 80 × 24 or 120 × 40, types another size, or drags an edge. The page must work at every size from 10 × 5 to 400 × 200, because it also gets the sizes in between while the user types or drags.
- **Elements.** Use only `<div>`, `<span>` and `<a>`. A `<div>` starts on a new line. A line break in a text is `{"\n"}`. Spaces stay as they are. An empty `<div>` takes no line. The page cannot import CSS, and only a pane can have `style`.
- **Panes.** In a `"screen"` page, the class `pane` puts an element at a place on the screen. Its `style` has exactly `left` and `width` in whole `ch`, and `top` and `height` in whole `lh`. The place counts from the pane around it, or from the screen. A pane cuts off what does not fit, and covers what comes before it.
- **Long content.** A `"screen"` page cuts off what does not fit on the screen. An `"output"` page wraps a line at the last column, and scrolls when it has more lines than the screen.
- **Character width.** Chinese, Japanese and Korean characters, full-width punctuation and emoji take two cells. Every other character takes one, also a box line such as `│`. Protozero sets these widths. When a page fills a text with spaces, it counts the cells itself, as `pad` in the example does. Leave out emoji that join several characters, because their width differs between terminals.
- **Colours.** The classes `fg-<name>` and `bg-<name>` set the colour of the text and of the background. The names are the 16 ANSI colours: `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, and each of them with `bright-` in front, such as `fg-bright-black`. `bold` makes the text bold. `inverse` swaps the default colours of the text and of the background. The user switches between a dark palette, a light palette and no colour. Without colour, only `bold` and `inverse` still show, so never show a meaning by colour alone.
- **Keys.** Listen to `keydown` on `window`. The page gets the keys after a click on it.
- **Terminal or pipe.** When a command prints something else to a pipe, make it a state in `site.json`, such as `terminal` and `pipe`.

### Compare the text with the product

`s10x protozero text` saves each state of each terminal page as `<plan>/<page>.<state>.txt`, and the page without a state as `<plan>/<page>.txt`. It needs no browser. `--cols` and `--rows` set the size, which is 80 × 24 by default. Each run replaces the files of the run before. The command names each element, class or style that this document does not allow.

The text is the first screen of the page. Effects, timers and keys do not run, `sessionStorage` is empty, and each param has its default. To save a screen that comes after a key, add a state for it.

A `"screen"` file has one line for each row of the screen. An `"output"` file has one line for each printed row. A file has no colours and no spaces at the end of a line. A character of two cells is there once, with no space after it.

To compare the product with the design:

1. Save the design at the size that the test of the product uses, such as `s10x protozero text --cols 80 --rows 24`.
2. Write the screen of the product to a file in the same form. Ratatui's `TestBackend` and `ink-testing-library` give the text of a screen. Remove the colours and the spaces at the end of each line.
3. Compare the two files:

   ```sh
   LC_ALL=C.UTF-8 git diff --no-index -U0 --word-diff --word-diff-regex=. <design file> <product file>
   ```

   Files with the same text give no output and the exit code 0. Otherwise the line with `@@` has the number of the row, and the row below it shows each different character: `[-茶-]` is in the design and `{+荼+}` is in the product. On a system without the locale `C.UTF-8`, use another UTF-8 locale.

## data-pz

The attribute `data-pz` gives a component a fixed ID. When a user picks a component in Protozero, the ID tells an agent which component it is.

- In each component file, the outermost element has `data-pz` with the component name. The component name is the file name without `.tsx`.
- When a page can use a component more than once, the component takes a purpose and adds it after a dot:

  ```tsx
  // prototypes/components/Button.tsx
  export default function Button({ pz, ...props }) {
    return <button data-pz={pz ? `Button.${pz}` : "Button"} {...props} />;
  }
  ```

  The caller then writes `<Button pz="checkout">`.
- The file must spell out the component name in the value of `data-pz`. A text, a template and a condition with `? :` between them all work.
- Two files that one plan can use never have the same component name. These are the files in `prototypes/components/` and in the plan's own `components/`.

A full ID is the page ID, then the `data-pz` of each component from the outside in, such as `cart/CartSummary/Button.checkout`. When components with the same `data-pz` have the same parent component, each one gets its number, such as `products/ProductCard#2`. When you click outside every component, the ID is the page ID alone.

## Check

After you change a prototype, run `s10x protozero check`. It lists each file with a problem and fails when there is one:

- a component file without `data-pz`;
- a component name in `data-pz` that is not the file name;
- two files with the same component name that one plan can use;
- a page in `site.json` without a file, or a page file that `site.json` does not list;
- a `site.json` that is missing or does not follow this format.

## Share an export

`s10x protozero build` prints the path of a folder with static files only. Each run replaces the previous export of the same repo. Any static file server can serve the folder, also under a subpath, or with the header `Content-Security-Policy: sandbox allow-scripts allow-forms`. In that sandbox, reloading the browser clears the data that pages keep in `sessionStorage`, and the language and theme that the user chose in Protozero.

When the server sends the header `X-Frame-Options: DENY`, the page area stays empty. In that sandbox, `X-Frame-Options: SAMEORIGIN` has the same effect. Only the server's settings can change this.
