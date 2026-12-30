# 遷移說明

[English](migrating.md)

這份文件給 coding agent 讀。`s10x update` 列出 `## s10x` 段落過期的 repo，並印出一段提示。提示列出這些 repo。提示要 agent 照這份文件處理它們。`s10x init` 只寫入新版需要的內容，不刪除舊版留下的東西。這份文件說明怎麼清理舊版留下的東西。

## 規則

- 每次刪除前，先問使用者。得到同意後，才刪除。刪除包含檔案、檔案裡的行、label、branch 與留言裡的行。
- 某一步失敗時，停下這個 repo，告訴使用者原因。
- push、修改 issue 或修改留言前，照 `s10x:post` skill 的 `Push` 與 `Post` 兩節，用 gitleaks 掃描。
- 不要合併 PR。

## 每個 repo 的步驟

`<default>` 是 repo 的預設 branch。

1. 在 repo 的主目錄執行 `git fetch origin`。下列任一項成立時，停下這個 repo，告訴使用者：
   - 主目錄不在 `<default>`。
   - `<default>` 和 `origin/<default>` 不同。
   - `AGENTS.md`、`CLAUDE.md` 或 `.s10x.toml` 有還沒 commit 的改動。
   - origin 有開著的 PR 來自 `s10x/init-` 開頭的 branch。
2. 在主目錄執行 `s10x init`，不帶 `--noconfirm`。沒有終端機時，init 只印出會做的變更，不寫入。init 最後印出 `no terminal, so nothing was written: run s10x init in a terminal, or run s10x init --noconfirm`，以錯誤結束。這是預覽的正常結果。
3. 讀下面每一節開頭的條件，找出這個 repo 符合的節。
4. 把每個 repo 會改的內容列給使用者：init 印出的變更，與符合的節會做的事。等使用者同意。
5. 在主目錄執行 `s10x init --noconfirm`。
6. init 建立了 `.s10x.toml` 時，把它的內容給使用者看。預覽沒有啟動 setup agent，所以預覽不含這份檔案裡的 `lint` 與 `smoke`。使用者要改時，先改這份檔案。
7. init 印出一行以 `through a new branch and PR:` 結尾的說明。執行它下一行的指令。這個指令 commit init 寫入的檔案，push branch `s10x/init-<id>`，開 PR，再切回 `<default>`。
8. init 最後執行 `s10x doctor`。doctor 有失敗的項目時，init 以錯誤結束。這時變更已經寫入。在報告列出失敗的項目與 doctor 印出的 `fix:` 指令。不要執行這些指令。
9. 執行 `git fetch origin`。執行 `git worktree add .worktrees/s10x/init-<id> -b s10x/init-<id> origin/s10x/init-<id>`，在這個 worktree 工作。
10. 照符合的節修改 repo。
11. 執行 repo 的 lint 與測試。`.s10x.toml` 的 `[build]` 設了 `lint` 時，執行這個指令。
12. commit，再 push 到 `s10x/init-<id>`。init 開的 PR 會帶上這些 commit。
13. 為每個 repo 寫一段簡短的報告：改了什麼，留下什麼與原因。

## 把畫面設計移到設計階段

`AGENTS.md` 的 `## s10x: build` 段落提到畫面設計，或 `AGENTS.md` 指定 Gate 卡連到設計的位置時，照這一節做。

舊版的 build 製作靜態的畫面設計，不等待核准。新版由選用的設計階段在 `prototypes/` 製作 prototype，需求者核准後才開發。repo 裡每一條要求設計的指示，現在都會啟動這個階段。

1. 把說明哪些變更需要設計的指示移到 `## s10x: design` 段落。
2. 刪除指定畫面設計形式的指示。[prototypes 資料夾](prototypes.zh-TW.md)說明新的形式。
3. 有指示說明在哪裡分享設計時，把它移到 `## s10x: design`，寫成分享 `s10x protozero build` 匯出的資料夾的方式。

## 拿掉 shape 階段與 OpenSpec

init 改寫之前，`AGENTS.md` 的 `## s10x` 段落寫著 shape 時，照這一節做。

舊版的 issue 先經過 shape 階段。shape 用 OpenSpec 在 branch `s10x/<n>` 的 `openspec/changes/<change>/proposal.md` 寫需求。shape 接著貼 Gate 1 卡等核准。small flow 跳過 Gate 1。build 結束時貼 Gate 2 卡。

新版的 issue 經過 build 與 ship，build 之前有選用的設計階段。build 結束時貼的卡叫 Gate 卡。build 從 issue body 的 `## Completion conditions` 讀完成條件。驗收情境寫在 `docs/features/`。新流程的第一次 build 建立這個目錄。

### `openspec/` 目錄

1. 列出 `openspec/` 底下的檔案。
2. 讀 `openspec/specs/` 底下的每個 spec。一個 spec 描述的使用者可見行為 app 現在還有時，在報告寫一行：spec 的路徑，與它描述的行為。不要把 spec 轉成 `docs/features/` 的 feature file。
3. 在 worktree 執行 `git rm -r openspec`。

### 描述舊流程的文字

1. 在 worktree 執行下面的指令。repo 有不是 `.sh` 的腳本時，把它們的路徑加在指令最後。

   ```sh
   git grep -n -i -E 'shap(e|ing)|gate ?[12]|small flow|--small|s10x-flow|proposal\.md|tasks\.md|openspec' -- '*.md' .github .claude '*.sh' ':!openspec'
   ```

2. 在報告列出每個結果的檔案與行號。
3. 結果描述 s10x 的流程時，把它改成新版的流程。
4. 結果與 s10x 無關時，例如程式裡的 shape，保持不變。在報告寫下原因。

### `.s10x.toml`

`.s10x.toml` 寫了 `approvers = []` 時，在報告告訴使用者下面這件事。不要改這個檔案。舊版的 `approvers = []` 表示沒有核准者。新版的 `approvers = []` 和沒寫一樣，由 repo owner 核准。

### 進行中的 issue

這幾件事讓舊版的 issue 在新版卡住：

- build 開始時執行 `s10x _stage <n> building`。這個指令不拿掉 `stage:shaping`。
- 帶 `stage:shaping` 的 issue 第一次執行 `/s10x:next` 時進入 build。之後每次執行，`/s10x:next` 都因為 issue 有兩個 `stage:` label 而停下。
- 舊的 Gate 1 卡留言有 `<!-- s10x-card stage=shape -->` 這一行，所以新版把它當成 Gate 卡。對它回覆 `approve` 會執行 ship。舊版的 shape 不開 PR，所以 ship 會停下。
- branch `s10x/<n>` 已經有 commit 時，build 不補寫完成條件。舊版的完成條件只在 `proposal.md` 裡。

步驟：

1. 用 `gh issue list --state open --limit 1000 --json number,title,labels` 列出 open issue。在報告註明哪些帶 `stage:shaping`、`needs:human` 或 `s10x-flow:small`。
2. 對每個 open issue，`origin/s10x/<n>` 存在時，執行 `git ls-tree -r --name-only origin/s10x/<n> -- openspec`。這個 branch 有 `proposal.md` 時，依序做下列事：
   1. 把 `proposal.md` 的 `## Completion conditions` 寫成 issue body 的 `## Completion conditions`，每項是 `- [ ]`。把 `## Decisions` 裡需求者的決定寫成 `## Decided`，每項是 `- `。保留 body 其他的內容。格式照 `s10x:create-issue` skill 的範本。
   2. 把新的 body 給使用者看。使用者同意後，把 body 寫進檔案，掃描，再執行 `gh issue edit <n> --body-file <檔案>`。
   3. 在 issue 的 worktree `.worktrees/s10x/<n>` 刪掉 `openspec/`，commit，訊息帶 `Refs #<n>`，再 push 到 `s10x/<n>`。這個 worktree 不存在時，從 `origin/s10x/<n>` 建立它。這個 worktree 有還沒 commit 的改動時，停下這個 issue，告訴使用者。沒刪掉時，合併這個 branch 會把 `openspec/` 帶回 `<default>`。
3. 對每個帶 `stage:shaping` 的 open issue，在主目錄執行 `gh issue edit <n> --remove-label stage:shaping`，再執行 `s10x _stage <n> building`。`s10x _stage` 也拿掉 `needs:human`。
4. 對每個 open issue，用 `gh api --hostname <host> repos/<owner>/<repo>/issues/<n>/comments --paginate --jq '.[] | select(.body | contains("<!-- s10x-card stage=shape -->")) | .id'` 找出舊的 Gate 1 卡。`<host>` 與 `<owner>/<repo>` 是 origin 的 GitHub host 與 repo。對每則留言，依序做下列事：
   1. 用 `gh api --hostname <host> repos/<owner>/<repo>/issues/comments/<id> --jq .body` 讀出內文，刪掉 `<!-- s10x-card stage=shape -->` 這一行，寫進檔案。
   2. 掃描這個檔案，再執行 `gh api --hostname <host> -X PATCH repos/<owner>/<repo>/issues/comments/<id> -F body=@<檔案>`。
5. 做完步驟 2 到 4 之後，`/s10x:next <n>` 執行 build。build 從 `s10x/<n>` 現有的 commit 繼續。
6. 沒有 open issue 帶 `stage:shaping` 時，執行 `gh label delete stage:shaping --yes`。刪掉 label 也會從已關閉的 issue 拿掉它。
7. 新版不讀 `s10x-flow:small`。執行 `gh label delete s10x-flow:small --yes`。

### prototype branch

舊版的 shape 在改到畫面時，把 prototype push 到 branch `proto/<change>`。

1. 用 `git ls-remote --heads origin 'proto/*'` 列出這些 branch。
2. 請使用者指出哪些是舊版 shape 建立的。
3. 對使用者指出的每個 branch，執行 `git push origin --delete proto/<change>`。

### 本機排除清單

舊版把驗證證據放在 `openspec/changes/**/evidence/`，並把這一行加進本機排除清單。新版的證據在 `.s10x/evidence/`，init 已經把它加進清單。git 沒有這些證據檔案的副本，所以刪掉後無法復原。

1. 用 `git rev-parse --git-path info/exclude` 找到本機排除清單。清單沒有 `openspec/changes/**/evidence/` 這一行時，跳過這一節。
2. 在 `git worktree list` 列出的每個 worktree，執行 `git ls-files --others --ignored --exclude-standard -- openspec | git check-ignore -v --stdin`。保留規則是 `openspec/changes/**/evidence/` 的結果，列給使用者。
3. 沒有這種檔案時，刪掉清單的這一行。
4. 有這種檔案時，告訴使用者刪掉後無法復原，並讓使用者選一項：
   - 刪掉這些檔案，再刪掉清單的這一行。
   - 把這些檔案搬到 repo 外，再刪掉清單的這一行。
   - 保留檔案與這一行。
