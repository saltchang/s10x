# prototypes 資料夾

[English](prototypes.md)

prototype 呈現規劃中的功能的外觀與行為，可以有一個或多個方案供比較。它放在產品 repo 根目錄的 `prototypes/`。`s10x protozero` 在瀏覽器中顯示它。s10x 的[設計階段](features/design.md)製作 prototype，產品有了這些頁面後就刪除它。頁面不使用 Protozero 的任何東西，Protozero 對頁面的了解也只限於這份文件的內容。

```sh
s10x protozero          # 預覽，印出網址
s10x protozero check    # 檢查 ID 與每個 site.json
s10x protozero build    # 匯出只有靜態檔案的資料夾，印出路徑
s10x protozero text     # 把每個終端機頁面存成純文字檔，印出資料夾路徑
```

這些指令需要 Node.js 22.18 以上的版本與 npm。第一次執行時，會把引擎下載到 `~/.cache/s10x/protozero/`。產品 repo 不需要 `package.json`。

prototype 是會執行的程式碼。只預覽你信任的 prototype。

## 資料夾

```text
prototypes/
  components/      所有方案共用的基本元件，例如 Button 與 Input
  a/
    site.json      方案 a 的頁面、狀態與參數
    components/    方案 a 專用的元件，例如 CartSummary
    pages/         每個頁面一個檔案，例如 cart.tsx
  b/
```

- `prototypes/` 中有 `site.json` 或 `pages/` 資料夾的資料夾是一個方案。資料夾名稱是方案的 ID。
- `prototypes/components/` 只放基本元件。有版面或流程的元件放在該方案的 `components/` 資料夾。
- 頁面由元件組成。寫新的元件前，先在兩個 `components/` 資料夾中找有沒有相同的元件。
- 頁面與元件是 `.tsx` 檔案。其他檔案可以放在 `prototypes/` 的任何位置，例如 `.css` 檔案、圖片、字型與存放假資料的 `.ts` 檔案。由使用它們的檔案 import。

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

| 欄位 | 意義 |
| --- | --- |
| `title` | Protozero 顯示的名稱。方案、頁面、狀態或參數沒有 `title` 時，顯示它的 ID。 |
| `pages` | 方案的頁面，依 Site Map 的順序排列。必填。 |
| `id` | 每個頁面、狀態與參數都必填。只能有英文字母、數字、`_` 與 `-`。一個頁面 ID 在一個方案中只出現一次。 |
| `children` | 這個頁面下一層的頁面。 |
| `terminal` | 把頁面標示為終端機畫面：`"screen"` 是佔滿畫面的程式，`"output"` 是逐行輸出的指令。見[終端機頁面](#終端機頁面)。 |
| `states` | 頁面可以用假資料顯示的狀態。 |
| `params` | 頁面讀取的其他值，每個參數以 `values` 列出可選的值。參數的 ID 不能是 `state`。 |

## 頁面

方案 `a` 的頁面 `cart` 是 `prototypes/a/pages/cart.tsx`。它的 default export 是沒有 props 的 React 元件：

```tsx
import CartSummary from "../components/CartSummary";

export default function CartPage() {
  const state = new URLSearchParams(location.search).get("state");
  const cart = state === "empty" ? {} : JSON.parse(sessionStorage.getItem("a.cart") ?? "{}");
  return <CartSummary cart={cart} />;
}
```

- **狀態與參數。** 頁面從網址的查詢參數讀取，例如 `?state=empty&currency=EUR`。沒有 `state` 時，頁面使用使用者輸入的資料。有狀態時，頁面顯示該狀態的假資料。沒有某個參數時，頁面使用自己的預設值。
- **連結。** 以 `<頁面 ID>.html` 連到同一個方案的其他頁面，例如 `<a href="cart.html">`。也可以加上查詢參數，例如 `cart.html?state=empty`。
- **頁面之間的資料。** 以 `getItem` 與 `setItem` 存放在 `sessionStorage`。所有方案共用 `sessionStorage`，所以每個 key 以方案的 ID 開頭。
- **其他網站。** 頁面不能載入其他網站的任何資源。把圖片與字型放在 `prototypes/`，再 import 它們。
- **套件。** `react` 與 `react-dom` 一律可用。其他套件必須安裝在產品 repo 中。

## 終端機頁面

`site.json` 中有 `terminal` 的頁面呈現 TUI 或 CLI 的設計。它不執行任何終端機程式。s10x repo 的 `examples/prototypes/` 中，方案 `c` 是範例。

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

- **尺寸。** 單位是字元格，每格固定為 10 × 20 px。頁面以 `innerWidth / 10` 計算欄數，以 `innerHeight / 20` 計算列數，並監聽 `resize`。使用者在 Protozero 選擇 80 × 24 或 120 × 40、輸入其他尺寸，或拖曳邊緣。頁面在 10 × 5 到 400 × 200 的每個尺寸都必須能運作，因為使用者輸入或拖曳時，頁面也會收到過程中的尺寸。
- **元素。** 只使用 `<div>`、`<span>` 與 `<a>`。`<div>` 從新的一列開始。文字中的換行寫成 `{"\n"}`。空格會保留。空的 `<div>` 不佔任何一列。頁面不能 import CSS，只有 pane 可以有 `style`。
- **pane。** 在 `"screen"` 頁面中，class `pane` 把元素放在畫面上的指定位置。它的 `style` 必須剛好有 `left`、`width`、`top` 與 `height`。`left` 與 `width` 是整數的 `ch`，`top` 與 `height` 是整數的 `lh`。位置從外層的 pane 算起，沒有外層的 pane 時從畫面算起。pane 會裁切放不下的內容，並蓋住在它之前的內容。
- **過長的內容。** `"screen"` 頁面會裁切超出畫面的內容。`"output"` 頁面的內容超過最後一欄時換行，列數超過畫面時可以捲動。
- **字元寬度。** 中文字、日文假名、韓文、全形標點與 emoji 佔兩格。其他字元佔一格，`│` 等框線字元也是。Protozero 會設定這些寬度。頁面以空格補齊文字時，由頁面計算格數，做法見範例的 `pad`。不要使用由多個字元組成的 emoji，因為它們在不同終端機的寬度不同。
- **顏色。** class `fg-<名稱>` 與 `bg-<名稱>` 設定文字與背景的顏色。名稱是 16 個 ANSI 顏色：`black`、`red`、`green`、`yellow`、`blue`、`magenta`、`cyan`、`white`，以及在這些名稱前加上 `bright-` 的顏色，例如 `fg-bright-black`。`bold` 把文字設為粗體。`inverse` 交換文字與背景的預設顏色。使用者可以切換深色、淺色與無顏色三種色票。選擇無顏色時，只有 `bold` 與 `inverse` 仍然顯示，所以不要只以顏色表達意義。
- **按鍵。** 在 `window` 監聽 `keydown`。使用者點擊頁面後，頁面會收到按鍵。
- **終端機或 pipe。** 指令輸出到 pipe 的內容不同時，在 `site.json` 中列為狀態，例如 `terminal` 與 `pipe`。

### 與正式程式比對文字

`s10x protozero text` 把每個終端機頁面的每個狀態存成 `<方案>/<頁面>.<狀態>.txt`，沒有狀態的頁面存成 `<方案>/<頁面>.txt`。它不需要瀏覽器。`--cols` 與 `--rows` 設定尺寸，預設為 80 × 24。每次執行都會取代前一次的檔案。頁面使用這份文件不允許的元素、class 或 style 時，指令會指出是哪一個。

純文字是頁面的第一個畫面。effect、計時器與按鍵都不執行，`sessionStorage` 是空的，每個參數都是預設值。要儲存按鍵之後的畫面時，為它新增一個狀態。

`"screen"` 頁面的檔案中，畫面的每一列是一行。`"output"` 頁面的檔案中，輸出的每一列是一行。檔案沒有顏色，每行的結尾沒有空格。佔兩格的字元只出現一次，後面不補空格。

把正式程式與設計比對的步驟：

1. 以正式程式的測試所用的尺寸儲存設計，例如 `s10x protozero text --cols 80 --rows 24`。
2. 把正式程式的畫面以相同的格式寫入檔案。Ratatui 的 `TestBackend` 與 `ink-testing-library` 可以取得畫面的文字。移除顏色與每行結尾的空格。
3. 比對兩個檔案：

   ```sh
   LC_ALL=C.UTF-8 git diff --no-index -U0 --word-diff --word-diff-regex=. <設計的檔案> <正式程式的檔案>
   ```

   兩個檔案的文字相同時，沒有輸出，exit code 是 0。不同時，`@@` 那一行有列的編號，它的下一行標出每個不同的字元：`[-茶-]` 是設計中的字元，`{+荼+}` 是正式程式中的字元。系統沒有 `C.UTF-8` 這個 locale 時，使用其他 UTF-8 的 locale。

## data-pz

屬性 `data-pz` 為元件加上固定的 ID。使用者在 Protozero 選取元件後，agent 可以從 ID 知道是哪一個元件。

- 在每個元件的檔案中，最外層的元素有 `data-pz`，值是元件名稱。元件名稱是去掉 `.tsx` 的檔名。
- 頁面可能多次使用同一個元件時，元件接受一個用途，並把用途加在點號後面：

  ```tsx
  // prototypes/components/Button.tsx
  export default function Button({ pz, ...props }) {
    return <button data-pz={pz ? `Button.${pz}` : "Button"} {...props} />;
  }
  ```

  使用它的檔案寫 `<Button pz="checkout">`。
- 檔案必須在 `data-pz` 的值中直接寫出元件名稱。可以使用字串、template literal，以及在兩者之間以 `? :` 選擇的條件式。
- 同一個方案可用的兩個檔案不能有相同的元件名稱。可用的檔案是 `prototypes/components/` 與該方案的 `components/` 中的檔案。

完整的 ID 是頁面 ID，加上由外到內每一層元件的 `data-pz`，例如 `cart/CartSummary/Button.checkout`。同一個上層元件中有多個 `data-pz` 相同的元件時，每一個都加上序號，例如 `products/ProductCard#2`。點擊的位置不在任何元件中時，ID 只有頁面 ID。

## 檢查

修改 prototype 後，執行 `s10x protozero check`。它列出每個有問題的檔案，並在有問題時失敗：

- 元件的檔案沒有 `data-pz`；
- `data-pz` 的元件名稱與檔名不同；
- 同一個方案可用的兩個檔案有相同的元件名稱；
- `site.json` 列出的頁面沒有檔案，或頁面的檔案沒有列在 `site.json`；
- `site.json` 不存在或不符合這份格式。

## 分享匯出的資料夾

`s10x protozero build` 印出一個資料夾的路徑，資料夾只有靜態檔案。每次執行都會取代同一個 repo 先前的匯出。任何靜態檔案伺服器都可以提供這個資料夾，也可以放在子路徑，或送出標頭 `Content-Security-Policy: sandbox allow-scripts allow-forms`。在這種 sandbox 中，重新整理瀏覽器會清除頁面存放在 `sessionStorage` 的資料，以及使用者在 Protozero 選擇的語言與深淺色。

伺服器送出標頭 `X-Frame-Options: DENY` 時，頁面的區域是空白的。在上述 sandbox 中，`X-Frame-Options: SAMEORIGIN` 也有相同的結果。只有伺服器的設定可以改變這一點。
