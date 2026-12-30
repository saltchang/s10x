# The prototypes folder

[繁體中文](prototypes.zh-TW.md)

A prototype shows how a planned feature looks and behaves, with one or more plans to compare. It lives in `prototypes/` at the root of the product repo. `s10x protozero` shows it in the browser. The [design stage](features/design.md) of s10x makes one, and deletes it once the product has its pages. The pages use nothing from Protozero, and Protozero knows nothing about a page other than what this document describes.

```sh
s10x protozero          # preview; prints the address
s10x protozero check    # check the IDs and each site.json
s10x protozero build    # export a folder of static files; prints its path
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
