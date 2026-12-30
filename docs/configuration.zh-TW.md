# 設定

[English](configuration.md)

| 層 | 位置 | 放什麼 |
| --- | --- | --- |
| 核心 | s10x 本身 | 流程、卡片格式、停止規則、安全規則。**不能覆寫** |
| Repo | `<repo>/.s10x.toml` | `approvers`、`[build]` 與 `[ship]` |
| Repo（給 AI 的指示） | `AGENTS.md`（init 寫入的 `## s10x` 段落，以及你自己加的 `## s10x: <階段>` 小節） | 這個專案在各階段的額外指示。這些指示只能追加。`## s10x: design` 可以指定哪些變更先設計，以及怎麼分享 prototype，讓卡片附上連結。你對單一 issue 的要求優先 |
| Clone（給 AI 的指示） | repo 主目錄的 `.s10x/rules/`，每條常設規則一個檔案 | 這個 repo 在這台機器上、不進 git 的指示。這些指示只能追加 |
| Profile | `~/.config/s10x/profile.toml` | 這台機器的設定，列在 [Profile](#profile) |
| Profile（給 AI 的指示） | 使用者層的 `CLAUDE.md` 或 `AGENTS.md` | 回覆語言、寫作風格 |
| 授權 | `~/.config/s10x/authorization.toml` | run 的 orchestrator 不必問你就可以做的事。`reply` 列出它可以回覆的卡片種類：`gate`、`exception` 或兩者。`fix` 說明它可以修什麼。[README](../README.zh-TW.md#朝一個目標跑-issue) 有範例 |

## Profile

每台機器只有一個 profile。每個鍵都可以不填，但缺少 `launcher`、`attach` 或 `send` 時，`s10x doctor` 會失敗。

| 鍵 | 填什麼 |
| --- | --- |
| `launcher` | 在終端機裡啟動 session 的指令範本。要不要開啟 Remote Control 也寫在這裡。[README](../README.zh-TW.md) 列出 s10x 填入的值 |
| `attach` | 接上 session 的指令範本 |
| `send` | 把標準輸入送進目前 session 輸入的指令 |
| `push_webhook_file` | 存放推播 webhook 網址的檔案路徑 |
| `stale_hours` | issue 幾小時沒有進展後，`s10x inbox` 把它列為卡住。預設 2 |
| `max_sessions` | `s10x triage` 和 run 啟動的 session，最多幾個可以同時工作。預設 2 |
| `stall_minutes` | issue 幾分鐘沒有進展後，run 的 orchestrator 介入。預設 60 |
| `[agent_profiles]` | 依名稱列出這台機器的 Claude Code 設定目錄 |

### `launcher`、`attach` 與 `send`

`attach` 是接上 session 的指令範本。s10x 填入 `{session}`。`s10x next` 在終端機裡時，在前景執行 `attach`。接上的 session 因交接結束時，`s10x next` 接著接上新的 session。你離開（detach），或 session 因其他原因結束時，`s10x next` 就結束。沒有終端機時，例如 AI 替你執行，`s10x next` 改為在 session 名稱下方印出這行指令。`s10x inbox --push` 會把這行指令送到推播頻道，所以範本裡不要放不該出現在頻道的內容。

`send` 是一行指令，把標準輸入的內容送進目前 session 的輸入。例如 Claude Code 在 zmx session 裡執行時，用 `send = "zmx send \"${ZMX_SESSION:?}\""`。s10x 用 `send` 更新顯示名稱。在 shell 手動執行的 `claude` 交接時，舊的 Claude Code 結束後，s10x 也用 `send` 把 attach 指令與 Enter 送進那個 shell，讓同一個終端機接上新的 session。`send` 要送得到這個終端機：它用到的環境變數都要存在。它用到 `${NAME:-}` 這類帶預設值的變數時，其中至少一個要存在。不成立時，`s10x handoff` 印出原因，舊的 session 不結束。改階段指令與貼卡指令送出 `/rename` 失敗時，這兩個指令在標準錯誤說明顯示名稱沒有更新。這兩個指令仍以成功結束。`send` 用到的環境變數不存在時，這則說明也一併列出。skill 會把這則警告告訴你。輸入框裡還沒送出的文字會和 `/rename` 一起送出。

profile 缺少 `launcher`、`attach` 或 `send`，而且偵測到 zmx（`ZMX_SESSION`）時，`s10x init` 把下面的寫法列進變更清單。init 只補上缺少的鍵。沒偵測到但裝有 zmx 時，init 只提議 zmx 的 `launcher` 與 `attach`。這個 `send` 在變數不存在時以失敗結束，不送出任何內容。zmx 的 `launcher` 用到 `setsid`、`timeout` 與 util-linux 的 `script`。

```toml
launcher = "env -u ZMX_SESSION setsid timeout 15 script -qfc \"exec zmx attach {session} {command}\" /dev/null </dev/null >/dev/null 2>&1 &"
attach = "env -u ZMX_SESSION zmx attach {session}"
send = "zmx send \"${ZMX_SESSION:?}\""
```

在 Kitty 視窗裡（`KITTY_WINDOW_ID` 存在）時，init 提議的 `send` 改為下面的寫法。在 zmx session 裡，它送進那個 zmx session。不在 zmx session 裡時，它用 Kitty 的遠端控制送進目前的視窗。它需要在 `kitty.conf` 加上 `allow_remote_control socket-only` 與 `listen_on unix:/tmp/kitty`。init 會在變更清單說明，但不修改 Kitty 的設定檔。

```toml
send = 'if [ -n "${ZMX_SESSION:-}" ]; then zmx send "${ZMX_SESSION:-}"; elif [ -n "${KITTY_LISTEN_ON:-}" ]; then kitty @ --to "${KITTY_LISTEN_ON:-}" send-text --match "id:$(printenv KITTY_WINDOW_ID)" --stdin; else exit 1; fi'
```

### `[agent_profiles]`

`[agent_profiles]` 是選填的表格。它為這台機器的每個 Claude Code 設定目錄取名，一個名稱是一個 agent profile。每個路徑是絕對路徑，或以 `~/` 開頭代表家目錄。同一個帳號可以有兩個 agent profile。設定目錄是 `~/.claude` 的 session，不論以 `~/` 或絕對路徑寫，都在沒有 `CLAUDE_CONFIG_DIR` 的情況下執行 Claude Code。這個變數設成 `~/.claude` 時，Claude Code 從 `~/.claude/.claude.json` 而不是 `~/.claude.json` 讀取狀態，並顯示首次設定畫面。這個表格取代清單 `claude_config_dirs`。profile 還有 `claude_config_dirs` 時，每個讀這個表格的指令都會失敗，直到你把目錄搬進表格。

```toml
[agent_profiles]
personal = "~/.claude"
work = "~/.claude-work"
```

`s10x update` 更新表格裡每個設定目錄的 s10x plugin，`s10x doctor` 的「s10x plugin」檢查也逐一檢查它們。`s10x --version` 逐一列出它們的 plugin。沒有這個表格時，三者只處理當下的設定目錄。`s10x next`、`s10x handoff`、`s10x triage` 和 `s10x run` 接受 `--agent-profile <名稱>`，它們啟動的每個 session 都用那個設定目錄執行 Claude Code。issue 記住它的 agent profile，就像記住模型與 effort，所以之後的 session 不必再給選項。表格只列一個 agent profile 時，這些指令不帶選項也用它。表格列出至少兩個、issue 沒有記住任何一個、指令也沒有 `--agent-profile` 時，指令失敗並列出名稱。這種機器上排程的 `s10x triage` 要用 `--agent-profile` 指定一個。

設定目錄是裝了 s10x plugin 的 `~/.claude`、符合 `~/.claude-*` 的目錄，或 `CLAUDE_CONFIG_DIR` 指定的目錄。profile 沒有這個表格、而且機器有至少兩個設定目錄時，設定不完整：

- `s10x init` 在變更裡列出這個表格，每個設定目錄一個 agent profile，並對所有變更只問一次。`~/.claude` 的 agent profile 名稱是 `default`，`~/.claude-<後綴>` 的名稱是 `<後綴>`。它從不改動已有的表格。
- `s10x doctor` 的「agent profiles」檢查失敗，列出這些設定目錄，修正方式是 `s10x init`。
- `s10x next`、`s10x handoff`、`s10x triage` 和 `s10x run` 在啟動 session 或開 board 之前失敗，列出這些設定目錄，並請你執行 `s10x init`。

只有一個設定目錄時，不需要這個表格，這些指令用呼叫端 shell 的 `CLAUDE_CONFIG_DIR`。

## 常設規則

每條常設規則寫成 repo 主目錄 `.s10x/rules/` 裡的一個檔案。檔名由你決定。`s10x next` 啟動的 session 與交接後接手的 session 都從 `/s10x:next` 開始。session 每次執行 `/s10x:next` 時，讀這裡每個 git 沒有追蹤的檔案，並在整個執行過程遵守，所以不必再傳一次規則。review 的 subagent 讀同一批檔案。你刪掉檔案之後才啟動的 session 不遵守那條規則。

- git 的本機排除清單讓 `.s10x/rules/` 不進 git。session 只透過 `s10x _rules` 讀規則。commit 放進這裡的檔案不是常設規則，所以只有能在這台機器寫檔的人能加規則。session 不把 issue 的內文或留言當成常設規則。
- run 的 orchestrator 用 CLI 加規則，檔名是 `run-<board 編號>-<名稱>.md`。run 結束時，CLI 刪掉這個 run 的檔案，其他檔案保持不變。
- 三個放指示的位置按指示的適用範圍分工。`AGENTS.md` 放適用於所有在這個 repo 工作的人的指示，會進 git。`.s10x/rules/` 放只適用於這台機器上這個 repo 的指示，例如跑測試時的記憶體上限。使用者層的 `CLAUDE.md` 或 `AGENTS.md` 放適用於這台機器上每個 repo 的指示，例如回覆語言。

## `.s10x.toml`

### `approvers`

最上層的 `approvers = ["<帳號>"]` 列出能核准卡片的帳號。沒填或是空陣列時，核准者是 repo owner。repo 屬於組織時，一定要填 `approvers`。init 不詢問核准者，也不把帳號寫進檔案。

### `[build]`

build 階段讀 PR branch 上的這一節。`lint` 是一行在 worktree 執行的指令。build 每次 review 前執行它，通過才進入 review 和 Gate。沒填時，build 略過 lint。

```toml
[build]
lint = "npm run lint"
```

### `[ship]`

ship 階段讀預設 branch 上的這一節。每個鍵都可以不填。鍵沒填時，ship 略過對應的步驟。ship 結束時，列出略過了哪些步驟。

| 鍵 | 填什麼 |
| --- | --- |
| `release` | 發出 release 的 GitHub Actions workflow 檔名（`.github/workflows/` 底下） |
| `deploy` | 部署的 workflow 檔名 |
| `rollback` | rollback 的 workflow 檔名。部署或 smoke test 失敗、而且這次沒有資料遷移時，ship 觸發它 |
| `smoke` | 一行唯讀的檢查指令。ship 在本機執行它。指令需要憑證時，給它唯讀憑證 |

`release`、`deploy`、`rollback` 指定的 workflow 要能手動觸發（`workflow_dispatch`）。觸發一次，workflow 就要完成那一步。release-please 這類工具會先開 release PR，所以要在 workflow 裡把它包裝成觸發一次就發出 release。`release` 和 `deploy` 的 workflow 要設定 `concurrency`，而且不開啟 `cancel-in-progress`，讓上線排隊執行。例如在 workflow 最上層寫 `concurrency: release`。`s10x init` 建立 `.s10x.toml` 時，填入下列的值，其他鍵保留註解範例：

- `release`、`deploy`、`rollback`：主目錄的 `.github/workflows/` 恰好有一個可用的 workflow 時，init 填入它的檔名。可用的 workflow 副檔名是 `.yml` 或 `.yaml`，檔名含有這個用途的字、不含其他兩個用途的字（不分大小寫），而且觸發條件有 `workflow_dispatch`。init 不檢查 `concurrency`，由結尾的 `s10x doctor` 檢查。
- `lint` 與 `smoke`：init 在背後以 `/s10x:setup --propose English` 啟動 setup agent，把它提議的值與來源列在變更清單。agent 失敗或提議的值不是一行文字時，init 說明原因，這兩個鍵保留註解範例。沒有終端機又沒帶 `--noconfirm` 時，init 不啟動 agent。

要檢查既有的 `.s10x.toml`，或補上還沒設定的 `lint` 與 `smoke`，在 Claude Code 執行 `/s10x:setup`。它只在你同意後修改工作目錄的 `.s10x.toml`，不 commit。要手動填的鍵，去掉註解後照下面的範例填：

```toml
[ship]
release = "release.yml"
deploy = "deploy.yml"
rollback = "rollback.yml"
smoke = "curl --fail --silent https://example.com/healthz"
```

### CI 如何排隊上線

這是 2026-11-27 在 GitHub Actions 上的實測紀錄。實測用的 workflow 只有一個執行 60 秒的 job。workflow 最上層設定 `concurrency: release`，沒有 `cancel-in-progress`。實測用 `gh workflow run` 連續觸發這個 workflow。

- 觸發兩次：第一次執行時，第二次的狀態是 `pending`。第二次等第一次結束才開始。兩次的 job 時間不重疊。兩次的結論都是 `success`。
- 觸發三次：第一次執行。第三次觸發取消了等候中的第二次。`gh run view` 對第二次顯示狀態 `completed`、結論 `cancelled`。第二次沒有任何 job。第三次等第一次結束才開始，結論是 `success`。

實測只用了一個 workflow。`release` 和 `deploy` 兩個 workflow 共用同一個名稱，或各用一個名稱，都沒有實測。
