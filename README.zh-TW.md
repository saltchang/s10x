# s10x

[English](README.md)

s10x 是給 Claude Code 與 GitHub 用的輕量 AI 開發流程。你開一張 issue，AI 實作、在執行中的應用程式上驗證，然後上線，開始前不先寫規格。AI 只在 issue 上需要你的卡片停下來：每張 issue 有一張驗收結果的 Gate 卡，AI 自己無法決定時另有例外卡。你要先看過畫面或流程才能決定時，選用的設計階段先給你可以操作並核准的 prototype。所有狀態都記在 issue 上，所以換 session 或換機器都能繼續。

**狀態：** s10x 還在 1.0 版之前的早期開發階段，只支援 Claude Code 與 GitHub。指令、skill 與卡片格式在版本之間可能改變。`s10x next` 只執行核准者開的 issue。在這些 issue 上，每個階段只讀核准者寫的內容。AI 的 session 用你自己的 GitHub 帳號，所以進到 AI 的 prompt injection 可以用你的身分行動，見 [docs/decisions.zh-TW.md](docs/decisions.zh-TW.md#已知限制) 的「已知限制」。

名字的由來：「Scale Everything 10×」聽起來很酷，但其實我只是想把我的名字和 10x 放在一起。

決策、理由與 roadmap 寫在 [docs/decisions.zh-TW.md](docs/decisions.zh-TW.md)。設定寫在 [docs/configuration.zh-TW.md](docs/configuration.zh-TW.md)。想參與貢獻，請讀 [CONTRIBUTING.zh-TW.md](CONTRIBUTING.zh-TW.md)。需要幫忙時，見 [SUPPORT.zh-TW.md](SUPPORT.zh-TW.md)。回報安全問題，請照 [SECURITY.zh-TW.md](SECURITY.zh-TW.md)。

## 安裝

先安裝[需求](#需求)列出的工具與 `curl`，再執行：

```sh
curl -fsSL https://raw.githubusercontent.com/saltchang/s10x/main/install.sh | sh
```

它下載最新 stable 版本預先編譯的 `s10x` CLI 到 `~/.local/bin`，用 release 的 checksum 驗證它，並在使用者層為 Claude Code 安裝 s10x plugin。重新啟動 Claude Code 來載入 plugin。要把 CLI 放到其他目錄時，把 `S10X_INSTALL_DIR` 設成那個目錄。預先編譯的 binary 支援 Linux 與 macOS，各有 x64 與 arm64。在其他平台上，安裝會停下來，並印出用 [Rust toolchain](https://www.rust-lang.org/tools/install) 從原始碼編譯 CLI 的 `cargo install` 指令。

s10x 有三個 channel。每個 channel 是一個附有預先編譯 binary 的 GitHub release，加上這個 repo 裡供 plugin 安裝的一個 branch：

- `stable`：標成 Latest 的 release。維護者試用過 beta 版本後，才把它設為 stable。
- `beta`：最新的 release。一個 workflow 在每週一、三、五發布 beta；預設 branch 自上次發布以來沒有 `feat` 或 `fix` commit 時，它跳過那一次。
- `canary`：`canary` pre-release，從預設 branch 的每個 commit 建置。

要更新時，執行 `s10x update`。它沿用目前的 channel。要切換 channel 時，執行 `s10x update --stable`、`s10x update --beta` 或 `s10x update --canary`。要用安裝指令裝其他 channel 的 CLI 時，把 `S10X_CHANNEL` 設成 `beta` 或 `canary`。要從這個 repo 的其他 branch 用原始碼編譯 CLI（例如為了測試某個 pull request 的 branch）時，執行 `s10x update --channel <branch>`。`s10x update` 會取代正在執行的 `s10x` binary。要查看已安裝的 CLI 與 plugin 的版本、channel 和 commit 時，執行 `s10x --version`。`s10x update` 出現之前安裝的 CLI，要再執行一次上面的安裝指令。

`s10x update` 列出 `AGENTS.md` 的 `## s10x` 段落過期的 repo。它也印出一段提示，讓你貼給 coding agent 處理這些 repo。提示把 agent 指向 [docs/migrating.md](docs/migrating.md)，步驟寫在那份檔案裡。

skill 呼叫 `s10x` CLI 來改 label、貼卡片與記錄回覆，所以只裝 plugin 無法推進 issue。

要開發 s10x 時，改用 `claude --plugin-dir <你的 clone 的路徑>` 載入你的 clone。

## 使用方式

1. 用 `/s10x:create-issue <你要的東西>` 開 issue。要一步開好 issue 並開始時，改執行 `/s10x:create-issue-and-start <你要的東西>`。它開好 issue 後替你執行 `s10x next <issue 編號>`，所以需要 `s10x` CLI。
2. 執行 `/s10x:next <issue 編號>` 開始或繼續一張 issue。它執行 issue 目前所在的階段：design、build 或 ship。
3. 卡片需要你時，在 session 裡回覆 `approve`、在例外卡上回覆 `pick <N>`，或寫下你的意見，任何語言都可以。有選項的設計卡也可以回覆 `pick <N>`。你可以先發問。之後才回來時，把回覆接在指令後面，例如 `/s10x:next 42 approve`。issue 上的留言一律不算回覆。

設計階段是選用的。請求含有你要看過或操作過才能決定的事時，例如新的頁面或不同的步驟順序，`/s10x:create-issue` 建議先設計，由你選擇。要自己啟動這個階段時，執行 `/s10x:design <issue 編號>`，或在 issue 處於 build 或 Gate 時，要求做幾個版本讓你選。這個階段在 `prototypes/` 製作 prototype，只用卡片詢問還沒決定的部分：問題、方向、外觀與細節。每張卡片都說明怎麼打開 prototype。你核准後，issue 記錄核准的 commit。之後 build 照著設計開發，要偏離設計時先問你，Gate 卡列出剩下的每個不一致。issue 也可以在設計核准後就結束，這時 ship 合併 prototype，並列出建議的開發 issue。

session 變亂時，執行 `/s10x:handoff <issue 編號>`。它 commit 並 push 工作，然後執行 `s10x handoff`。profile 有 launcher 時，`s10x handoff` 啟動一個執行 `/s10x:next` 的新 session。新 session 接手後，plugin 的 Stop hook 在舊 session 這一輪結束時結束它。這時交接說明寫出新 session 的名稱。沒有 session 能啟動，或新 session 60 秒內沒有接手時，`s10x handoff` 結束新 session。這時舊 session 繼續執行，交接說明的最後一行改為 `/clear` 後要貼上的指令。Claude Code 壓縮 session 後，s10x 也會自己交接。自動壓縮的門檻接近新 session 讀 issue 與 branch 用掉的 context 時，交接會很頻繁，花掉的 token 跟工作本身差不多。

需要時，自己執行這些 skill。`/s10x:create-verification-skill` 寫出專案 skill，讓 `review` 照著在執行中的應用程式上驗證變更。`/s10x:maintain-verification-skill` 檢查這個 skill 還能用，並列出在 `docs/features/` 下沒有 feature file 的功能。`/s10x:correct` 把一再發生的錯誤改成會自動失敗的檢查。`/s10x:create-pr <issue 編號>` 開這張 issue 的 draft PR，`/s10x:delivery-report <issue 編號>` 寫 PR 說明。build 也會執行這兩個 skill。

要排程執行 `/s10x:maintain-verification-skill` 時，加上 `--unattended`。應用程式與 feature file 不一致，或某個功能沒有 feature file 時，它把發現記在一張帶有 `s10x-hold` label 的 issue 上。這張 issue 還開著時，之後的執行會更新它，並在每項發現都解決後關閉它。驗證 skill 本身過時時，它開一個 PR 修正。`s10x init` 不設定排程，由你自己在一台機器上加。例如，這份 crontab 在每週一 06:00 執行：

```crontab
PATH=/usr/local/bin:/usr/bin:/bin:<claude 與 s10x 所在的目錄>
0 6 * * 1 cd <你的 clone 的路徑> && claude -p "/s10x:maintain-verification-skill --unattended" --permission-mode bypassPermissions >> "$HOME/maintain-verification-skill.log" 2>&1
```

`gh` 登入的帳號必須是核准者。沒有人在場回答，所以執行時不問任何問題。因此 `bypassPermissions` 讓 session 不經你同意就執行指令。log 記錄每次執行的結果。執行被擋住且沒有任何發現時，只有 log 會顯示。

## s10x CLI

skill 呼叫 `s10x` CLI 來改階段 label、貼卡片，並把每則回覆記錄在 issue 上。`s10x next [--agent-profile <名稱>] [--model <模型>] [--effort <等級>] <issue 編號> [回覆]` 從你的終端機替你啟動 session：

- clone 裡還沒執行過 `s10x init` 時，它不啟動任何東西。見[設定 repo](#設定-repo)。
- 它建立或沿用 `.worktrees/s10x/` 底下這張 issue 的 worktree，然後在那裡啟動執行 `/s10x:next <issue 編號> [回覆]` 的 Claude Code session。下列條件都成立時，它改為印出執行中 session 的名稱與 worktree，並以失敗結束：
  - 這張 issue 的 session 還在執行。
  - 這張 issue 沒有在等你。
  - 那個 session 本身沒有在執行交接指令。
- 附了回覆、而且 issue 在等你時，它先用你的帳號把回覆記錄在 issue 上。新的 session 啟動後，它結束這張 issue 在這台機器上其他執行中的 session。這個帳號不是核准者時，它不記錄，也不啟動 session。
- 帶 `--agent-profile` 時，它用 profile 裡 `[agent_profiles]` 對應的設定目錄啟動 Claude Code，並為這張 issue 記住它。profile 列出至少兩個 agent profile、issue 也沒有記住任何一個時，這個選項是必要的。profile 沒有 `[agent_profiles]` 表格、而且 s10x plugin 裝在至少兩個 Claude Code 設定目錄時，`s10x next` 不啟動 session，它列出這些目錄並請你執行 `s10x init`。`s10x handoff`、`s10x run` 和 `s10x triage` 也同樣拒絕。目錄是 `~/.claude` 的 agent profile 在沒有 `CLAUDE_CONFIG_DIR` 的情況下啟動 Claude Code，因為這個變數設成 `~/.claude` 時，Claude Code 會顯示首次設定畫面。
- 帶 `--model` 或 `--effort` 時，它在這台機器上記住這張 issue 的值。之後它為這張 issue 啟動的每個 session，包括 `s10x handoff`，都把記住的值傳給 Claude Code 的 `--model` 與 `--effort`，並印出來。只給其中一個時，另一個沿用記住的值。`--effort` 接受 `low`、`medium`、`high`、`xhigh` 或 `max`。這些選項要放在回覆前面：放在回覆後面時，它們算回覆的一部分。s10x 不改 Claude Code 的設定檔。清理已關閉的 issue 時，記住的值也一併清除。
- issue 關閉後，它結束 session。worktree 與本機 branch 可以安全刪除時，它刪除它們。不然它啟動 `/s10x:next`，跟你一起處理剩下的項目。
- 每次執行時，它把 repo 主目錄的預設 branch fast-forward 到最新，不切換 branch。

[安裝指令](#安裝)會安裝它。

### 設定 repo

在一個 clone 裡第一次執行 `s10x next` 前，先在那裡執行 `s10x init`。它先檢查[需求](#需求)列出的工具，不幫你安裝。除非下列條件都成立，否則它停下來：

- origin 在 GitHub 上。
- `gh` 以 origin 為預設 repo。
- repo 的主目錄在預設 branch 上，而且與 origin 一致。

接著它列出要做的每項變更，只問你一次：

- repo 沒有 `.s10x.toml` 時，它建立一個。它填入找到的 `release`、`deploy` 與 `rollback` workflow，以及 `s10x:setup` skill 提議的 `lint` 與 `smoke`。其他鍵是註解範例。repo 已有這個檔案時，它不改動。之後要檢查時，在 Claude Code 執行 `/s10x:setup`。
- 它建立缺少的 label：`stage:designing`、`stage:building`、`stage:shipping`、`stage:shipped` 與 `needs:human`。
- 它新增或更新 `AGENTS.md` 的 `## s10x` 段落，不動檔案的其他部分，包括你自己的 `## s10x: <階段>` 小節。repo 沒有 `CLAUDE.md` 時，它建立一個只含 `@AGENTS.md` 的檔案。
- 它把 `.worktrees/`、`.s10x/evidence/` 與 `.s10x/rules/` 加進這個 clone 的本機排除清單。
- 它寫入 git 的 `pre-push` hook，用 gitleaks 掃描每次 push 的 commit。它保留已有的 `pre-push` hook，新的 hook 在掃描後執行它。設定了 `core.hooksPath` 時，它不寫 hook，`s10x doctor` 會給出要加進你自己 hook 的那一行。
- profile 沒有 `[agent_profiles]` 表格、而且 s10x plugin 裝在至少兩個 Claude Code 設定目錄時，它加入這個表格，每個目錄一個 agent profile。`~/.claude` 的 agent profile 名稱是 `default`，`~/.claude-<後綴>` 的名稱是 `<後綴>`。它從不改動已有的表格。

要不經詢問就寫入時，執行 `s10x init --noconfirm`。它仍然印出變更。沒有終端機時，例如 AI 替你執行，不帶 `--noconfirm` 的 `s10x init` 只印出變更，然後以失敗結束。它從不 commit。它改為印出一行指令：用 gitleaks 掃描它的檔案、在新 branch 上 commit、push、開 pull request，再切回預設 branch。這個 pull request 包含它列出的每個檔案的全部內容，包括你對這些檔案還沒 commit 的修改。執行這行指令前，先用 `git diff HEAD` 檢查。檢查檔案、執行這行指令、merge 這個 pull request，然後執行 `git pull --ff-only`。這個 pull request 還開著時，`s10x init` 不寫入 repo 的檔案。

你隨時可以再執行 `s10x init`。它只改缺少或過期的部分。它把「執行過」記在這個 clone 的 git 目錄，所以每個新的 clone，不論在哪台機器，都要各執行一次。它最後執行 `s10x doctor`。

`s10x doctor` 以唯讀方式檢查 repo 與這台機器的設定：repo 設定與 profile、這個 clone 執行過 `s10x init`、git 的 `pre-push` hook、`gh` 的登入、它的預設 repo 與你是核准者、label、預設 branch 上的 s10x 檔案、merge 前必須通過的 CI、release 與部署 workflow 的排隊、誰能在 repo 留言、推播 webhook、agent profile、s10x plugin 與 gitleaks。每項檢查顯示 ✓、✗ 或 `not supported`（不支援）。每個 ✗ 都附上修正的指令或步驟，doctor 從不自己執行。每個 ✗ 也讓 doctor 以失敗結束。除非 `.s10x.toml` 在 `approvers = ["<帳號>"]` 列出帳號，否則核准者是 repo owner。

除非你在 `~/.config/s10x/profile.toml` 設定 launcher 範本，否則 session 在目前的終端機啟動。s10x 填入 `{session}`（含 repo 名稱與 issue 編號的新名稱）、`{worktree}`、`{issue}` 與 `{command}`（啟動 Claude Code 的指令）。`{worktree}` 與 `{command}` 已經為 shell 加好引號，所以不要再加引號。`{command}` 後面的選項傳給 Claude Code，放在 prompt 之後。沒有 launcher 時，s10x 執行 `claude`，除了這張 issue 記住的 `--model` 與 `--effort`，不加你的任何選項。Claude Code 接著載入安裝指令裝好的 plugin。你用 `--plugin-dir` 開發 s10x 時，設定 `launcher = "{command} --plugin-dir <你的 s10x clone 的路徑>"`，這樣 session 也在目前的終端機啟動。沒有終端機時，例如 AI 替你執行 `s10x next`，原本要在目前終端機啟動的 session 不會啟動，指令以失敗結束。launcher 回傳成功、但新 session 10 秒內沒有刪除這張 issue 的 prompt 檔時，s10x 刪除它，讓晚到的 session 不會啟動，指令以失敗結束。issue 的文字與你的回覆從不放進範本。下面這個 launcher 在不接上（detached）的 [zmx](https://zmx.sh) session 裡啟動每個 session，並開啟 Remote Control，所以它也出現在 claude.ai 的 session 清單上：

```toml
launcher = "env -u ZMX_SESSION zmx attach {session} {command} --remote-control </dev/null >/dev/null"
```

每個 session 有兩個名稱。`{session}` 是 launcher 的名稱 `<repo>-<issue 編號>-<時間戳>`，不會改變，`attach` 用的是它。顯示名稱是 `<repo>-<issue 編號>-<狀態>`，例如 `s10x-42-building`。s10x 用 Claude Code 的 `--name` 設定它，所以 Claude Code 顯示它。`--remote-control` 沒有自己的名稱時，claude.ai 的 session 清單也顯示它。用 `--remote-control {session}` 時，那個清單在第一次改名前可能顯示 launcher 的名稱。狀態取下列第一個符合的：

- `closed`：issue 已關閉。
- `WAIT-design`、`WAIT-gate` 或 `WAIT-exception`：issue 在等你回覆最新的卡片，而且這個 session 啟動時沒有附回覆。
- `designing`、`building` 或 `shipping`：issue 的階段。沒有階段時，內文有 `Design questions` 的狀態是 `designing`，其他的狀態是 `building`。有 `send` 時，上線完成後 session 顯示 `shipped`。

run（見下方）的 orchestrator session 有自己的兩個名稱。launcher 的名稱是 `<repo>-<board 編號>-orch-<時間戳>`，例如 `s10x-74-orch-tqfye5`。顯示名稱是 `<repo>-<board 編號>-orch`，例如 `s10x-74-orch`，不含狀態。

profile 有 `send`（見下方）時，s10x 每次改階段或貼卡片都會改目前 session 的名稱。你輸入但還沒送出的文字，會和 `/rename` 一起送出。交接啟動的 session 在啟動時取得新的顯示名稱。這有三個限制：

- s10x 只改目前 session 的名稱。你用 `s10x next <issue 編號> <回覆>` 從別處回覆時，貼卡後停下的 session 保留原本的名稱。
- 沒有 `send` 時，名稱停在 session 啟動時的狀態。它可能落後一個階段，或在你回覆後仍以 `WAIT` 開頭。
- 你自己開的 session 執行 s10x skill 後，就失去原本的名稱。

要接上新 session 時，在 profile 設定 `attach`。s10x 填入 `{session}`。在終端機裡，`s10x next` 在前景執行它。接上的 session 交接並結束時，它接上新的 session。你離開（detach）或 session 因其他原因結束時，它就結束。沒有終端機時，例如 AI 替你執行，它改為在 session 名稱下方印出這行指令。在目前終端機啟動的 session 沒有 attach 指令：

```toml
attach = "env -u ZMX_SESSION zmx attach {session}"
```

用 `ctrl+\` 離開，session 會繼續執行。

`send` 是一行指令，把它的標準輸入打進目前的 session。s10x 透過它改 session 名稱。你在 shell 裡自己啟動的 Claude Code 交接後，它也讓終端機接上新 session：那個 Claude Code 結束後，s10x 把 `attach` 指令打進 shell。這需要 `attach`，而且 `send` 要送得到那個終端機。不然 `s10x handoff` 印出原因，讓舊 session 繼續執行。由 `s10x next` 啟動的 session 兩者都不需要，`s10x next` 自己會跟著交接。下面這行適用於在 zmx session 裡執行的 Claude Code：

```toml
send = "zmx send \"${ZMX_SESSION:?}\""
```

`s10x init` 會提議 zmx 的 `launcher`、`attach` 與 `send`，在 Kitty 裡則提議 Kitty 的 `send`。`s10x doctor` 會說明在目前終端機手動啟動的 Claude Code 交接後能不能接上。

`s10x list` 列出 repo 的 open issue：等你的排最前面，其他依新到舊排列。每張 issue 佔兩行：狀態圖示（等你時是 🟡）、編號、狀態與標題，然後是連結。在終端機裡，`s10x list` 為狀態上色。要關掉顏色時，把 `NO_COLOR` 設成任何非空的值。狀態來自 issue 的 label：它的 `stage:` label，沒有時是 `new`，有 `needs:human` 時加上 `waiting for you`。只要列出部分狀態時，用 `--status` 以逗號分隔列出名稱，或用 `-s` 給出它們的字母。issue 符合任一個時，`s10x list` 就列出它：

| 狀態 | 字母 | 列出 |
| --- | --- | --- |
| `designing` | `d` | 有 `stage:designing` 的 open issue |
| `building` | `b` | 有 `stage:building` 的 open issue |
| `shipping` | `i` | 有 `stage:shipping` 的 open issue |
| `waiting` | `w` | 有 `needs:human` 的 open issue |
| `new` | `n` | 沒有 `stage:` label 的 open issue |
| `closed` | `c` | 最新的 30 張已關閉 issue |

例如 `s10x list -s w` 列出等你的 issue。在 session 裡，`/s10x:list` 接受相同的選項並替你執行 `s10x list`，所以也需要 CLI。

`s10x info <issue 編號>` 印出一張 issue 的現況，只讀取。issue 沒有的部分，它寫 `none`：

```text
#42 Add CSV export
https://github.com/<owner>/<repo>/issues/42
stage: building
status comment:
  🔄 [build] Just done: ...
  Next: ... | Needs you: ...
worktree: .worktrees/s10x/42
PR: https://github.com/<owner>/<repo>/pull/57 (draft)
card waiting for a reply: 🟡 Needs you: Gate (acceptance) #42 Add CSV export (about 10 minutes)
  https://github.com/<owner>/<repo>/issues/42#issuecomment-...
session: <你的 attach 指令>
```

- `stage` 是 issue 的 `stage:` label 或 `new`（與 `s10x list` 相同），issue 關閉後是 `closed`。
- `status comment` 是核准者最後更新的狀態留言。
- `PR` 是這個 repo 的 `s10x/<issue 編號>` branch 最新的 PR，從不取 fork 的 PR，並附上狀態：`draft`（草稿）、`open`（開啟）、`merged`（已合併）或 `closed`（已關閉）。
- issue 有 `needs:human` 時，`card waiting for a reply` 顯示核准者最後貼的卡片的第一行與連結。
- `session` 是 attach 指令，只依 `s10x inbox` 的同一條規則出現，見下方。

在 session 裡，`/s10x:info <issue 編號>` 替你執行 `s10x info`，所以也需要 CLI。

### 看有什麼在等你

`s10x inbox` 讀 `~/.config/s10x/repos` 裡的每個 repo，也就是你執行過 `s10x init` 的 repo，並印出兩張清單。它只讀取：不改 issue，也不啟動 session。

- `Waiting for you`（等你），等最久的排最前面：有 `needs:human` 的 issue、狀態留言寫著需要你的 issue、卡住的 issue，以及 run 還開著、而這台機器上 orchestrator 的 session 已經結束時，run 的 board。issue 的 branch 超過 profile 的 `stale_hours`（預設 2 小時）沒有 commit、也沒有狀態更新時，就算卡住。
- `In progress`（進行中）：其他已開始的 issue，各附上狀態留言。

profile 同時有 `launcher` 與 `attach` 時，最新 session 還在這台機器上執行的 issue 會多一行接上它的指令，與 `s10x next` 印出的相同。`s10x inbox --push` 也把這行放進訊息，所以 `attach` 裡不要放 webhook 頻道不該看到的內容。

issue 有 `stage:` label 或狀態留言時，就算已開始。各階段在每張 issue 上維持一則狀態留言，原地編輯。只有核准者的狀態留言才算數。

`s10x inbox --push` 也把上次推播後新出現在 `Waiting for you` 的項目，用一則訊息送到 Discord 或 Slack webhook。沒有新項目時，它不送任何東西。它需要 `curl`。把 webhook URL 單獨放在只有你能讀的檔案裡，在 profile 寫出檔案路徑。URL 是憑證，所以不要把這個檔案放進 dotfiles：

```toml
push_webhook_file = "~/.config/s10x/webhook"
stale_hours = 2
```

要收到通知時，自己排程執行 `s10x inbox --push`，例如用 cron 每 15 分鐘一次。`s10x init` 不設定排程。`s10x doctor` 檢查 webhook，但不送訊息。

### 朝一個目標跑 issue

`s10x run <目標>` 開始一個 run，目標用你自己的話寫，例如 `s10x run --orchestrator-model opus --orchestrator-effort high --model sonnet --effort medium "讓匯出相關的 open issue 上線，#12 在 #13 之前"`。`--goal <檔案>` 從檔案讀目標。帶目標的 run 需要這四個模型與 effort 選項。`--agent-profile` 和 `--orchestrator-agent-profile` 選擇 issue session 和 orchestrator session 的 agent profile。orchestrator session 從 open issue 選出清單，或從目標指定的 phase issue 取得清單。它啟動每張 issue，回覆授權涵蓋的卡片，只在動作無法復原、需要產品或偏好決策，或走不下去時把卡片留給你。只有在有事需要它時，CLI 才喚醒它。它需要 profile 裡有 `launcher`。`s10x board` 印出 run 的狀態。不帶目標的 `s10x run` 為未結束的 run 啟動新的 orchestrator session，`s10x run --stop` 停止 run。

你也可以讓正在使用的 Claude Code session 成為 orchestrator，它保留已經知道的工作內容。在那個 session 輸入 `/s10x:run <目標>`，或用你自己的話要求。它會開 board，不啟動另一個 orchestrator session。進行中的 issue 會加入 run，它們的 session 繼續執行。s10x 為 issue 啟動的 session 不能這樣做。

`/s10x:run <board 的 issue 編號>` 接手既有的 run：

- orchestrator 還在執行時，session 先問你才取代它。被取代的 session 如果由 s10x 啟動，s10x 會結束它。你自己開啟的 session 會繼續執行，成為一般的 session。
- board 已關閉時，包括用 `s10x run --stop` 停止的 run，session 會重新打開 board 並接續 run。因授權被修改而停止的 run 不能恢復。

授權說明 orchestrator 不必問你就可以做什麼。`s10x run` 用 `s10x init` 寫一次的 `~/.config/s10x/authorization.toml`，除非 `--authorization <檔案>` 指定另一個檔案。兩者都沒有時，orchestrator 不回覆任何卡片，也不修任何東西。要讓它回覆 Gate 卡，移除 `reply` 前面的 `#`：

```toml
reply = ["gate"]
fix = "重啟測試資料庫。"
```

[feature file](docs/features/run.md) 說明 run 做什麼。

### 衡量流程

`s10x metrics` 印出 repo 每張 issue 走過 s10x 的情形，最後是彙總。它只讀 GitHub 已有的紀錄，例如階段 label 的變更、卡片與已合併的 PR。它不改 GitHub 或 repo 上的任何東西。時間的單位是小時。

- 結果：`done`（完成）、`unfinished`（沒上線就關閉）、`not started`（從沒有 `stage:` label）或 `in progress`（開著且已開始），以及 issue 停在哪個階段。
- 每個階段的時間、有 `needs:human` 等你的時間，以及從開 issue 起的總時間。
- 退回的 Gate 輪數、各階段的例外卡、ship 退回 design 或 build 的次數，以及卡片數。
- `defect after ship`（上線後缺陷）：完成的 issue 關閉後 14 天內，預設 branch 上有 commit revert 它的 PR、`.s10x.toml` 的 `rollback` workflow 在它的 PR merge 後執行過，或核准者開了一張標題以 `fix` 開頭、提到它的 issue。

`s10x metrics --json` 把相同的資料印成一個 JSON 物件。

### 預覽 prototype

`s10x protozero` 在瀏覽器中顯示 repo 的 `prototypes/` 資料夾中的 prototype，並印出網址。只有這台機器可以打開它。要使用 4870 以外的連接埠時，加上 `--port <連接埠>`。你可以操作頁面，也可以切換方案、頁面、狀態、參數與畫面大小。畫面大小包含較新的手機與平板，以及三種桌面。你也可以點選尺規上的寬度、對調寬度與高度、把高度鎖定為裝置的高度、調整顯示比例，或把頁面拖曳成任意大小。相機按鈕可以把目前畫面、所有裝置或勾選的裝置存成 PNG 檔案。要向 agent 指出某個元件時，按下「選取元件」，點選元件，再按下「複製」。複製的文字有每個元件的固定 ID，標籤使用介面的語言。介面有英文與正體中文，也有淺色與深色。在你使用右上角的兩個按鈕之前，語言跟隨瀏覽器，深淺色跟隨系統。

頁面也可以呈現終端機程式的設計。這時的尺寸是欄數與列數，你可以切換深色、淺色與無顏色三種色票。

`s10x protozero build` 把預覽匯出成只有靜態檔案的資料夾，並印出路徑。`s10x protozero text` 把每個終端機頁面存成純文字，讓 agent 可以拿它與完成的程式的畫面比對。`s10x protozero check` 檢查元件的 ID 與頁面清單。[docs/prototypes.zh-TW.md](docs/prototypes.zh-TW.md) 說明資料夾與它的規則。這些指令需要 Node.js 22.18 以上的版本與 npm。其他 `s10x` 指令不需要。

## 需求

使用 s10x 前，先安裝下列每個工具：

| 工具 | s10x 用它做什麼 | 最低版本 |
| --- | --- | --- |
| [Claude Code](https://code.claude.com/docs/en/setup) | 執行 s10x 的 skill。 | 2.1.0 |
| [git](https://git-scm.com/downloads) | 讓每張 issue 的工作在自己的 worktree 與 branch 進行、commit 與 push。 | 2.36 |
| [GitHub CLI (`gh`)](https://cli.github.com/) | 讀寫 issue、pull request、label 與留言。把截圖上傳到 pull request。merge pull request 並執行 workflow。 | 2.99.0 |
| [gitleaks](https://github.com/gitleaks/gitleaks) | 在任何東西送上 GitHub 前掃描 commit 與文字裡的 secret。 | 8.19.0 |
| [`s10x` CLI](#安裝) | 替 skill 改階段 label、貼卡片、記錄回覆，並啟動 session。 | 用 `s10x update` 與 plugin 一起更新。 |

## 授權

s10x 以 [MIT License](LICENSE) 釋出。部分 skill 改寫自其他以 MIT 授權的專案，見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
