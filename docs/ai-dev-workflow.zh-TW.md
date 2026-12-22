# s10x：輕量 AI 開發流程

[English](ai-dev-workflow.md)

> 2026-10-30。研究依據見 [ai-development-workflow-research.zh-TW.md](ai-development-workflow-research.zh-TW.md)。這份文件只寫要保證什麼和為什麼，做法在實作時決定。這份文件描述 v1 做完時的樣子。v1 分幾步實作，見第 10 節。v1 只支援 GitHub 和 Claude Code。文中提到 GitLab 和 Codex 的段落是 v1 之後的設計。

s10x 是一個指令列工具。它讓 AI（Claude Code 或 Codex）照固定流程，把一張 issue 從實作一路做到上線。開始實作前，AI 不先寫規格。AI 自己往下做，只在需要你判斷時停下來。停下來時，AI 在 issue 上貼一張卡片，等你回覆才繼續。每張 issue 都有一張 Gate 卡（關卡）：做完驗收。AI 自己無法決定時，另外貼例外卡。

目標：你在任何時候花 3 秒，就知道現在有沒有事要你處理。

**設計原則：v1 只把正常流程做好。遇到不尋常的狀況，AI 就停下來貼卡問你，不替每種狀況各寫一條規則。**

## 一張 issue 的完整流程

以 #42「登入頁改用 magic link」為例：

1. **你決定要做**：執行 `s10x next 42`。排程執行的 `s10x triage` 中，判斷 agent 認為 #42 可以開始時，s10x 就自己執行 `s10x next 42`（第 7 節「自動開始」）。
2. **理解需求**：s10x 啟動一個新的 session。AI 讀 issue 和它牽涉的程式碼與文件。issue 本文就是需求：目標、完成條件，以及你有指定時的證據、已知的事與限制。本文沒有完成條件時，AI 補上。還沒決定的事，AI 依問題的性質處理：
   - 能從程式碼、文件與慣例得出答案的問題，AI 自己回答。
   - 能以實驗定案的選擇，AI 做成 prototype。AI 依 prototype 的結果決定。
   - 只有你能決定的問題，AI 附上建議答案，貼例外卡問你。沒有這種問題時，AI 不停下來。

   issue 本文只記你說過和決定過的事，以及 AI 加上的完成條件。AI 把自己做的決定寫進執行那個決定的 commit 訊息，交付報告的 Decisions 再列出來。
3. **開發**：AI 在同一個 session 接著開發，依工作類型實作。issue 或 repo 的指示要求畫面設計時，AI 先用假資料做出畫面設計並 commit，不等你核准。修 bug 時，AI 先重現問題。新增或改變行為時，AI 先寫測試。只改結構時，AI 先確認測試固定了不能變的行為。變更改到使用者看得到的行為時，AI 更新 `docs/features/` 裡那個功能的檔案。接著，一個沒參與實作的 AI 在應用程式上逐條驗證完成條件與受影響的情境。這個 AI 留下驗證的證據。AI 把驗證報告貼成 PR 上的留言。最後，AI 讓 PR 同步預設 branch、把 PR 準備好，並等 PR 的檢查通過。這段不需要你看。想看進度時，你可以隨時打開那個 session。
4. **Gate：驗收**。AI 貼 Gate 卡。卡片寫出 AI 理解的目標、每條完成條件的結果、AI 自己做的決定。卡片連到交付報告。AI 做了畫面設計時，卡片也連到它。報告的每條變更都附上它改到的呈現在變更前後的截圖或實際輸出，以及證明。只改文件的變更不附截圖，因為 diff 已經顯示它。報告另有驗證摘要、AI 自己做的決定與受影響範圍。你看過每條變更。沒有問題時，你核准。
5. **上線**：你核准後，AI 在同一個 session 依序 merge、發 release、部署，再執行一次唯讀的 smoke test（上線後檢查），以及 Gate 卡列出的上線後測試。全部成功時，AI 關閉 issue。

任何時候發生例外，AI 就貼一張「例外卡」。例外的例子是只有你能決定的問題、開發時才發現要做資料遷移，或上線失敗。例外卡列出 1 到 3 個處理方式讓你選。

平常你只需要兩個指令：

- `s10x inbox`：看所有 repo 有沒有事在等你。
- `s10x next 42`：開始做 #42，或回覆 #42 的卡片。

你可以自己在終端機輸入這兩個指令。你也可以在 session 裡請 AI 執行它們，例如你人在外面、只能用手機的時候（第 2 節「從手機操作」）。

## 名詞

| 名詞 | 意思 |
| --- | --- |
| tracker | 放 issue 的地方，也就是 GitHub 或 GitLab。issue 上的紀錄是這件工作唯一的狀態來源 |
| 卡片 | AI 貼在 issue 上的留言，你回覆後 AI 才繼續。卡片共兩種：Gate 卡（驗收）與例外卡（AI 無法自己決定或發生例外時，要你選怎麼處理）。正常情況下，每張 issue 的 Gate 卡出現一次。你回意見時，AI 改完後重貼 Gate 卡 |
| 核准者 | 可以回覆卡片的帳號。核准者列在預設 branch 上 `.s10x.toml` 的 `approvers`。沒填時，核准者是 repo owner |
| s10x 標記 | s10x CLI 加在卡片最後一行的 HTML 註解 `<!-- s10x-card stage=<階段 skill> -->`。它在 GitHub 上看不到。改版前的 `<!-- s10x-card -->` 也算 s10x 標記。CLI 寫入的回覆紀錄以 `<!-- s10x-reply -->` 結尾 |
| session | 一次 AI 對話。開發和上線在同一個 session 進行。第 2 節說明什麼時候啟動新的 session。你隨時可以打開 session 來看 |
| launcher | profile 裡設定的一行指令。s10x 用它啟動新的 session，例如建立一個 zmx session |
| feature file | `docs/features/` 底下的檔案，一個使用者看得到的功能一個檔。功能是 repo 做出來的產品的行為，使用者要執行或開啟產品才碰得到。只有貢獻者會讀的檔案不是功能，例如設計文件。產品還沒有功能時，AI 不寫 feature file。它記錄這個功能現在的行為與驗收情境，讓之後的變更能重新驗證。只有那個行為改變時，AI 才更新它。`docs/features/README.md` 是索引，也寫所有情境共用的前提。格式寫在 `skills/feature-files/SKILL.md` |
| 驗證報告 | review 在應用程式上檢查的每條完成條件與情境的結果。它是 PR 上的一則留言，之後的驗證會取代它的內容。能讀取 repo 的人都看得到。其他證據在哪裡見附錄 D。舊版 s10x 把證據上傳到名稱是 `s10x evidence #<編號>` 的 draft release。s10x 不讀取也不刪除這些 release。你可以自己刪除 |
| blocking 問題 | 不修就不能往下的問題。定義見第 4 節 |
| skill | 寫好的固定指示，AI 照著做。s10x 的每個階段有一個 skill |
| profile | 你這台機器上的 s10x 個人設定，例如用哪個 AI 工具、推播送到哪裡 |
| 驗證 skill | 目標 repo 裡的專案 skill `.claude/skills/verify-<app>/`。它寫明怎麼啟動應用程式、做健康檢查、操作、留證據與清理。`create-verification-skill` 產生驗證 skill |
| 交接 | AI 把工作 commit 並 push，啟動新的 session，印出交接說明後停下。新的 session 接手後，舊的 session 結束 |
| 判斷留言 | `s10x triage` 貼在還沒開始的 issue 上的留言。每張 issue 只有一則判斷留言，`s10x triage` 原地更新它。它寫出這張 issue 能不能開始，以及三項判斷與各自的證據。第一行是隱藏標記，記錄判斷時的內容摘要與結論 |
| Controlled Language | 限制句型與用詞、讓文字只有一種讀法的寫作規範 |
| 交接說明 | 交接時 AI 印在 session 裡的一段訊息。交接說明寫明這個 session 做完了什麼、接下來從哪裡接。交接說明寫出 AI 啟動的新 session 名稱與接上指令。無法交接時，交接說明寫明原因，最後一行改為 `/clear` 後要貼上的 `/s10x:next` 指令。交接說明不貼到 issue |
| 常設規則 | 你給的、適用於多張 issue 的指示，例如「跑測試時加上某個前綴」。寫在哪裡見附錄 A |
| run | 朝一個目標的一次自動執行，從 `s10x run` 到結束。第 7 節說明 |
| orchestrator | 代你管理一個 run 的 issue 的 session |
| board | 放一個 run 的狀態的 issue，有 `s10x-run` label。session 只透過 `s10x` CLI 讀它 |
| 授權 | 你允許 orchestrator 不必問你就做的事：它可以回覆的卡片種類和可以修的東西 |
| phase issue | 列出其他 issue、它們的順序以及哪張擋住哪張的 issue。run 可以從 phase issue 取得清單 |
| agent profile | profile 的 `[agent_profiles]` 裡，對應一個 Claude Code 設定目錄的名稱。s10x 啟動的每個 session 用其中一個 |

## 流程總覽

| 階段 | AI 做什麼 | 你做什麼 | 主要產出 | 結束時 |
| --- | --- | --- | --- | --- |
| 待辦 | 發現問題時建立 issue，建立前先查有沒有重複。排程執行 `s10x triage` 時，判斷新的或內容有更新的 issue，啟動可以開始的 issue | 建立 issue，或執行 `s10x next 42` 表示「要做這張」 | issue、判斷留言 | — |
| 開發 `stage:building` | 讀 issue 與現況 → issue 沒有完成條件時，`sharpen` 自己決定能決定的事，只有你能決定的問題才貼例外卡 → 建立 draft PR → issue 或 repo 的指示要求時先做畫面設計 → 依工作類型實作 → `tidy` → 沒有驗證 skill 時貼例外卡，你同意後建立 → 行為改變時更新 `docs/features/` → lint → review（在應用程式上驗證）與修正：修正包含找出同類問題。修了 blocking 問題時再 review 一次，重複到沒有 blocking 問題。每次 review 後把驗證報告貼到 PR → 交付報告 → 同步預設 branch → PR 改成 ready → 等 CI 並修正失敗的檢查 | — | 程式碼、測試、feature file、證據、PR 說明 | **Gate：驗收** |
| 上線 `stage:shipping` | 確認 PR 是 Gate 核准的版本 → 同步預設 branch 並自己解衝突 → 等 CI → merge → release → 部署 → smoke test → 上線後測試 → 關閉 issue | — | release、檢查結果 | 完成。失敗時貼例外卡。有設定 rollback、而且沒有資料遷移時，先 rollback 再貼例外卡。同一個 workflow 對這張 issue 的變更之前的 commit 也失敗時，這次失敗是共同阻礙：它擋住的所有 issue 只給你一張例外卡，下一次成功的 release 會把它們一起完成 |

- **一張 issue 對應一條 branch、一個 PR，過一次 Gate。** AI 自己決定 commit 的時機，commit 到同一條 branch。commit message 寫出這個 commit 完成的完成條件。中斷後，AI 依 branch 的 commit、狀態留言寫的下一步與完成條件，判斷從哪裡繼續。s10x 不另外建立 sub-issue。你只驗收整張 issue。
- **套件更新**不經過 s10x。套件更新交給 Dependabot 或 Renovate。它們只自動合併 patch 和 minor 版本。

## 1. 核心原則

1. **不先寫規格**：issue 本文就是需求，裡面有完成條件與你的決定紀錄。使用者看得到的行為記在 `docs/features/`，只有行為改變時才更新。設計直接寫成程式的結構。commit 記錄進度。s10x 不另外寫需求文件、設計文件和工作清單。例外：issue 或 repo 的指示要求畫面設計時，AI 在寫 production code 之前先做出來。
2. **狀態只放在 issue 上**：所有產出都要寫進 issue 或 repo。產出不能只留在 AI 對話裡或某一台機器上。這樣換機器、換 session 都能繼續進行。例外：驗證證據只有驗證報告與交付報告的截圖會放到 PR。其他證據檔案只用來驗收這次變更，留在執行驗證的那台機器上。
3. **你看結果，不看程式碼**：Gate 只設在一個地方：做完確認結果。AI 只在自己無法決定時，才另外貼例外卡。你不用逐行讀 diff。
4. **你讀卡片，不讀 AI 的對話紀錄**：每張 issue 有一則持續更新的狀態留言。需要你時，AI 才貼卡片。
5. **核心不綁環境**：跟某台機器或某個環境有關的設定，只能放在 repo 設定或 profile（附錄 A）。這個 repo 會公開，所以 repo 裡不放任何個人資訊。
6. **給人讀的文字依 Controlled Language 撰寫**：s10x 寫的給人讀的文字，都依同一套 Controlled Language 原則撰寫。原則只寫在 `writing` skill。

## 2. 狀態與交接

**階段 label 就是狀態**：`stage:building`、`stage:shipping` 表示目前在哪個階段。`stage:shipped` 表示上線流程走完，issue 已關閉。`needs:human` 表示在等你。還沒開始的 issue 另有三個 label。`agent-ready` 表示 `s10x triage` 判斷它可以開始。`s10x-blocked:external` 表示 `s10x triage` 判斷它被 issue 以外的事情擋住。你或 `create-issue` 加上 `s10x-hold`，讓 `s10x triage` 跳過這張 issue。release 或部署失敗、而且 issue 的變更之前的 commit 也以同樣方式失敗時，ship 在 issue 加上 `s10x-blocked:shared`。`s10x-run` 標示 run 的 board，`s10x triage` 跳過它。公開 repo 上，外人沒有改 label 的權限。

**上線前多確認一次**：只看 label 不夠。開始上線前，s10x 確認核准者對 PR 目前的版本有 Gate 核准。核准後 PR 只做了同步預設 branch 時，s10x 照常上線。ship 自己解衝突的同步也算同步預設 branch。rebase 到較新的預設 branch、每個 patch 都與核准版本相同時，也算 PR 自己的內容沒變。PR 自己的內容改過時，s10x 貼例外卡退回開發。在開發階段，AI review 新增的改動後，重貼 Gate 卡。

**關閉 issue**：issue 做完時，s10x 關閉它。決定不做時，GitHub 可以把關閉原因設成「not planned」。GitLab 沒有關閉原因，所以 s10x 改加一個 `s10x:not-planned` label，表示不做了。

**工作目錄**：每張 issue 有自己的 worktree，也就是同一個 repo 另外 checkout 出來的工作目錄。s10x 把 worktree 放在 repo 的 `.worktrees/` 底下。s10x 把 `.worktrees/`、`.s10x/evidence/` 與 `.s10x/rules/` 加進 git 的本機排除清單，所以驗證證據與常設規則不進 git。AI 每做完一步就 commit 並 push，所以換機器也能繼續進行。s10x 從 tracker 讀取 repo 的預設 branch，不寫死 `main`。每次執行 `s10x next` 時，s10x 把主目錄的預設 branch fast-forward 到最新版本，不切換 branch。做不到時，s10x 跳過這一步。s10x 會說明跳過的原因。issue 關閉時，ship 刪除它的 branch 和 worktree，包含 worktree 裡的證據檔案。驗證報告與附件留在 PR 上。build 為取得證據另外建立的 branch、PR、issue、release 或 label 叫測試資源。build 取得證據後就刪除測試資源，ship 再刪除 build 留下的。issue 在其他情況關閉時，以及 worktree 留在其他機器上時，s10x 不會馬上清理留下的項目。留下這些項目的那台機器下次對這張 issue 執行 `s10x next` 時，s10x 刪除確定可以刪的項目。其餘項目交給 `/s10x:next` 判斷。

**每個 clone 第一次用 `s10x next` 前，要先執行 `s10x init`**。init 把「執行過」記在這個 clone 的 git 目錄，不進版控。所以換機器或重新 clone 後，都要再執行一次 init。在沒執行過 init 的 clone 上，`s10x next` 不建立 worktree、不啟動 session，只提示你先執行 init。已關閉 issue 能確定刪除的項目，`s10x next` 照常清理。需要判斷的項目，`s10x next` 也改為提示。doctor 有 ✗ 時，`s10x next` 照常啟動。

**避免重複做**：

- 同一台機器上，同一張 issue 同時只會有一個 session 在做事。做完、留著給你看的 session 不算在內。已經有 session 在做事時，再執行 `s10x next 42` 只會告訴你它正在執行。這個指令以失敗結束。session 已經結束（例如機器當機）時，或那個 session 自己交接、要啟動新的 session 時，s10x 照常啟動。
- 下面三個條件都成立時，s10x 提醒「可能有 session 正在執行」：
  - 你在另一台機器執行 `s10x next 42`。
  - 狀態留言顯示進行中。
  - 狀態留言最近有更新。

  你決定要不要繼續。
- release 和部署在 CI 裡排隊執行。`concurrency` 名稱相同的 workflow 一次只執行一個，所以兩次上線不會同時執行。已經有一次在執行、一次在等候時再觸發，CI 會取消等候中的那一次（見「已知限制」）。

**回覆卡片**：你可以執行 `s10x next 42` 或 `/s10x:next 42`，兩者並存。它會印出卡片，等你輸入「核准」、「選 N」或意見。你也可以把回覆直接接在指令後面。`s10x next` 準備 worktree。附了回覆、而且 issue 有 `needs:human` 時，`s10x next` 先用你的帳號把回覆寫進 issue。接著 `s10x next` 啟動執行 `/s10x:next` 的 session。`s10x next` 把回覆交給這個 session。新的 session 啟動後，`s10x next` 結束這張 issue 在這台機器上其他執行中的 session，但不結束執行這個指令的 session。在 session 裡輸入的回覆，skill 也用同一個 CLI 指令寫進 issue。issue 上的回覆紀錄只是紀錄。issue 留言一律不算回覆。

**回覆之後的流程**：

- 核准：往下一個階段。
- 回意見：留在原階段修改，改完重貼同一種卡片。
- 例外卡：照你選的選項進行。回「核准」等於選推薦的那個選項。
- 其他狀況，例如 PR 關閉了、merge 後才發現要改程式碼：AI 一律貼例外卡問你。

**開發和上線在同一個 session 進行**：只有下列情況會啟動新的 session：

- `s10x next`、`s10x triage` 或 run 啟動一個，例如要開始一張 issue，或轉交在 session 以外給的回覆時。
- AI 工具壓縮了 session，AI 進行交接。
- 你呼叫 `/s10x:handoff`。
- 你在上線階段的例外卡選擇退回開發，AI 進行交接。

**各階段只用卡片問你**：各階段遇到異常狀況時，都貼例外卡問你，不在 session 裡停下來問你。開發階段收到不清楚的意見時也一樣。各階段讀你對例外卡的回覆，用的是同一套規則。你都可以打開 session，看它做到哪裡。

**session 怎麼啟動（launcher）**：互動式 session 一定要有一個終端機才能執行。就算你只從網頁看，session 也一樣要有終端機，所以 launcher 要負責提供一個。在遠端機器上，launcher 通常建立一個不接上（detached）的 zmx session。SSH 斷線後，這個 session 還會繼續執行。在筆電上，launcher 也可以開啟一個終端機分頁。每個人的習慣不同，所以 s10x 不自己實作 launcher。s10x 每次啟動 session 時都產生一個不重複的 session 名稱，名稱包含 repo 名稱和 issue 編號。

每個 session 有兩個名稱。launcher 的 session 名稱是 `<repo>-<issue 編號>-<時間戳>`，啟動後不變。`attach` 用的是 launcher 的 session 名稱。顯示名稱是 `<repo>-<issue 編號>-<狀態>`，例如 `s10x-42-building`。s10x 啟動 Claude Code 時用 `--name` 設定顯示名稱。Claude Code 顯示的也是顯示名稱。launcher 的 `--remote-control` 不另外帶名稱時，Remote Control 的 session 清單顯示的也是顯示名稱。`--remote-control` 帶了名稱時，清單在第一次改名之前可能顯示 launcher 的 session 名稱。狀態取下列第一個符合的：

- `closed`：issue 已關閉。
- `WAIT-gate`、`WAIT-exception`：issue 在等你回覆最新的那張卡片，而且這個 session 啟動時沒有附回覆。
- `building`、`shipping`：issue 的階段。issue 沒有階段時，狀態是 `building`。profile 有 `send` 時，上線階段做完後，session 顯示 `shipped`。

profile 有 `send` 時，CLI 在改階段與貼卡時，把目前 session 的顯示名稱改成新的狀態。交接啟動的新 session 在啟動時取得新的顯示名稱。這有三個限制：

- 只有目前的 session 會改名。你用 `s10x next <編號> <回覆>` 從別處回覆時，貼卡後停下的舊 session 維持原本的名稱。
- 沒有 `send` 時，名稱停在啟動時的狀態。這個名稱可能落後 issue 一個階段，或在你回覆後仍以 `WAIT` 開頭。
- 你手動開的 session 執行 s10x 的 skill 時，CLI 會改掉它原本的名稱。

- 範本只填入 s10x 自己產生的值，不填 issue 標題、內文或你的回覆。這樣可以避免有人在 issue 裡夾帶指令，也避免 shell 執行回覆裡的字元。
- launcher 依 profile 的設定取出 session 需要的憑證。launcher 把憑證交給 session。
- s10x 不設定 AI 工具的權限。權限由 AI 工具自己的設定管理。兩個 session 同時 push 時，git 會拒絕後到的那一個。只有 build 會 force push，而且只推自己的工作 branch `s10x/<編號>`。build 需要改寫已經 push 的 commit 時，例如修正 CI 拒絕的 commit message，不問你就 force push。遠端 branch 有這個 session 不知道的 commit 時，git 會拒絕這次 force push，那個 commit 會留著。s10x 不 force push 受保護的 branch，例如預設 branch。
- profile 沒設 launcher 時，s10x 在目前的終端機啟動 session。`s10x doctor` 會把沒設 launcher 列為 ✗。互動式 session 做完不會自動結束。你要自己離開 session，才能在同一個終端機執行其他指令。沒有終端機時，例如 AI 用 Bash 工具執行 `s10x next`，s10x 不在目前的終端機啟動 session。這時 s10x 說明原因。`s10x next` 以失敗結束。launcher 在目前的終端機啟動 session 時也一樣。launcher 回傳成功、但新的 session 10 秒內沒有刪除這張 issue 的 prompt 檔時，s10x 自己刪除 prompt 檔，讓晚啟動的 session 不再啟動 Claude Code。接著 s10x 說明 session 沒有啟動。`s10x next` 以失敗結束。

**從手機操作**：Claude Code 的 Remote Control 可以從網頁或手機操作某台機器上的 session。launcher 讓每個新的 session 都開啟 Remote Control，這些 session 就會出現在網頁的 session 清單上。人在外面、只有手機時：

1. 在網頁或手機啟動一個連到那台機器的 session。
2. 請 AI 執行 `s10x inbox`，看有什麼在等你。
3. 請 AI 執行 `s10x next 42` 並帶上你的回覆，例如「核准」。
4. 新的 session 會出現在清單上。點進去就能看進度。

s10x 核心不綁 Remote Control。只要你看得到 launcher 啟動的 session，用什麼方式都可以。

## 3. 階段與 session

- 每個階段對應一個 skill：`build`、`ship`。呼叫方式是 `/s10x:build`。skill 取代你每次手動貼給 AI 的那段 prompt。
- 階段 skill 開始時依序讀：
  1. issue 上的狀態留言、最新的卡片和你的回覆
  2. issue 本文的需求、你的決定與完成條件
  3. 跟這次變更有關的程式碼
- issue 本文記錄你的決定。commit 訊息記錄 AI 的決定。對話太長時，AI 工具會自動壓縮舊內容。壓縮之後，容易發生這些問題：AI 忘記先前的決定、回覆語言偏離設定、規則失效。所以 session 被壓縮後，AI 做完手上這一步就交接給新的 session。
- **階段做完怎麼判斷**：看 issue 上的狀態留言和卡片，不看 session 有沒有結束。AI 做完就停下來，session 留著讓你回頭看。issue 關閉後，下一次對這張 issue 執行 `s10x next` 時，s10x 結束它的 session。在 run 裡，CLI 在 issue 關閉十分鐘後結束它們。
- **session 中途異常終止**（例如機器當機、AI 額度用完）：session 沒辦法留下狀態。所以要等超過 `stale_hours`，inbox 才會把它列為卡住（第 7 節）。

## 4. AI 什麼時候可以停

停下來之前，AI 一定要留下你看得到的狀態。只有 4 種情況可以停：

1. **已經貼出卡片**（同時加上 `needs:human`）。需要你登入或連 VPN 時，AI 也是先貼卡再停。
2. **階段做完**：狀態留言已更新。文件已寫好。
3. **沒辦法繼續**：issue 已經關閉，或卡片貼不上去，例如連不上 GitHub。AI 直接結束。之後 inbox 會把它列為卡住。
4. **交接**：工作已經 commit 並 push。session 裡印出交接說明。

**review 的 blocking**：blocking 指下列任一種問題：

- 違反 issue 寫的需求。
- 破壞既有功能。
- 完成條件或驗收情境在應用程式上驗證失敗。
- 完成條件或驗收情境既沒有驗證，也沒有標成上線後測試或沒測到並寫明原因。上線後測試指只需要 ship 自己的步驟就能執行的測試。ship 自己的步驟是 merge，以及 `.s10x.toml` 的 `[ship]` 設定的 `release` 與 `deploy`。測試還需要 ship 不做的步驟（例如手動 promote）時，標成沒測到，並寫明那個步驟。
- 有資料、安全或上線風險。

**什麼時候貼例外卡**：

- issue 沒提到的高風險變更：auth、金流、資料遷移或公開 API 變更。
- 只有你能決定的問題。AI 附上建議答案。回「核准」就接受全部建議答案。
- 需要你動手操作。
- 開發階段收到不清楚的意見。
- smoke test 或上線後測試失敗。
- PR 上的檢查在貼 Gate 卡之前開發階段修不好，或在上線時失敗或逾時。
- 上線同步預設 branch 後，行為與你核准的明顯不同：有衝突無法同時保留兩邊，或 ship 解完衝突後 review 發現 blocking 問題。
- 預設 branch 上有上次上線失敗、還沒修好的變更，這次上線會一併發布它們。release 會把預設 branch 上所有還沒發布的變更一起發出去，沒辦法只挑這次的。所以 AI 先問你要不要一起上線。其他還沒發布的變更已經 merge 進預設 branch。你也已經接受過這些變更。所以 AI 直接讓它們一起上線。AI 也把它們列在關閉 issue 的留言。

## 5. 卡片

**狀態留言**：每張 issue 只有一則狀態留言。AI 原地更新它，不發新留言，避免每次更新都通知你。第一行是讀者看不到的標記。`s10x inbox` 用這個標記認出狀態留言。inbox 也用它判斷是否需要你。

```text
<!-- s10x-status needs_you=false -->
🔄 [build] 剛完成：4 條驗收情境的測試全數通過（CI #812 <連結>）
下一步：獨立 review ｜ 需要你：否（預計 1 小時後到驗收 gate）
```

**卡片**：需要你時，AI 貼一則新留言，同時加上 `needs:human`。AI 也把同一階段較早的卡片收合為過時，但不刪除。

```text
🟡 需要你：驗收 gate #42 登入頁改用 magic link（約 10 分鐘）
下一步：打開交付報告，看每條變更與它的證據，並決定要不要推翻 AI 的決定：交付報告（連結）
畫面設計：畫面設計（連結）   （只在 AI 做了畫面設計時）
推薦：核准（理由一句話）
依據版本：PR 最新的 commit abc1234
回覆：執行 s10x next 42，輸入「核准」或意見
```

**卡片規則：**

1. **最重要的放最上面**：blocking 的事排第一行。
2. **單獨看得懂**：卡片不能只寫「Q2」或 issue 編號。卡片要附標題和連結。
3. **說做完要附證據**：卡片說做完時，要附 CI 連結、指向某個 commit 的固定連結，或 PR 上驗證報告的連結。
4. **每個問題附推薦答案**：回「核准」就是照推薦做。例外卡的選項要編號。
5. **測試變動由程式判斷，不讓 AI 自己決定**：交付報告寫出這張 PR 刪了、跳過、改了幾個測試。程式只算 PR 自己的改動，不算從預設 branch 同步進來的改動。
6. **核准會記住版本**：Gate 記住 PR 的 head commit。核准後 PR 自己的內容沒變時，AI 繼續往下。只同步預設 branch，算內容沒變。ship 自己解衝突的同步也算內容沒變。rebase 到較新的預設 branch、每個 patch 都與核准版本相同時，也算內容沒變。PR 自己的內容有變時，AI 貼例外卡退回開發。例外卡列出核准後新增、不同或減少的 commit。開發階段再重貼 Gate 卡。
7. **怎麼讀你的回覆**：在 Gate 卡上，只有整則回覆是「核准」（或英文 `approve`）才算核准。在例外卡上，回「選 N」算選第 N 個選項。回「核准」是照推薦做。其他回覆都當成意見。
8. **不寫機器名稱和內網位址。** 預覽網址只有內網連得到時，卡片只附指令。
9. **貼卡前先試讀一次**：AI 讓一個全新、不知道開發過程的 session 讀卡片和連結的文件。這個 session 照 checklist 試著做一次判斷。它做不出判斷時，AI 改寫卡片一次。改寫後還是不清楚時，AI 在卡片上寫明哪裡不清楚。試讀只做一次。

## 6. 各種卡片要檢查什麼

| 卡片 | 檢查項目 | 時間 |
| --- | --- | --- |
| Gate 卡（驗收） | ① 交付報告的每條變更與它的前後截圖或實際輸出（只改文件的變更不附）：行為與產出是否符合預期 ② AI 理解的目標對不對 ③ 交付報告 Decisions 裡的決定要不要推翻 ④ 卡片列出的沒測到項目與各自的原因：核准就是接受它們沒測到。第 4 節定義的上線後測試，AI 不問你。卡片列出這些測試，ship 在上線後執行它們。review 在應用程式上驗證每條完成條件與受影響的情境。review 留下驗證的證據。結果在 PR 上的驗證報告 | 約 10 分鐘 |
| 例外卡 | ① 風險是什麼 ② 1 到 3 個有編號的選項和推薦，以及上線有風險時的還原方式 ③ 選一個。卡片只有一個選項時，回「核准」就照做 | 約 5 分鐘 |

- **找出同類問題**：AI 改到一個地方時，要找出所有類似的地方。在這張 issue 範圍內的地方，AI 一起改。範圍外的地方，AI 不改。問題在真實使用的正常路徑上會發生、而且現有流程沒有處理它時，AI 把它寫在交付報告的 Followups，由你決定要不要開 issue。AI 不自己開 issue。不符合這兩個條件時，AI 把問題與理由寫在交付報告的 Decisions。

## 7. inbox 與推播

`s10x inbox`：你離開幾個小時回來時，執行一次就知道所有 repo 有沒有事在等你。你不用一個一個打開 session 問。inbox 讀 repo 清單 `~/.config/s10x/repos` 裡的所有 repo，也就是執行過 `s10x init` 的 repo。inbox 印出兩張清單：

- **等你**：這張清單有東西時，才需要你動手。等最久的排最前面。清單列出下列 issue：
  - 有還沒回覆的卡片。
  - 狀態留言寫著需要你。
  - 你回覆了，但沒有 session 接著做，例如 launcher 沒有成功啟動 session。這一項還沒做，之後另開 issue 處理。CLI 已經把回覆寫進 issue。
  - 卡住：issue 同時符合下列條件，例如機器當機或 session 中途異常終止時。執行 `s10x next 42`，就會從目前階段重新開始。
    - 已經開始，還沒關閉。
    - 沒有待回覆的卡片。
    - 超過 `stale_hours`（profile 裡設定，預設 2 小時）沒有任何 commit 或狀態更新。
  - run 還開著、而這台機器上 orchestrator 的 session 已經結束時，run 的 board。這一項的階段印成 `run`。執行 `s10x run`，就會啟動新的 orchestrator session。
  - 判斷結果不能開始：還沒開始、沒有 `s10x-hold` 的 issue，判斷留言的結論是判斷失敗、重複、被擋住或還沒 ready。這一項的階段印成「未開始」，原因是判斷留言的結論。重複時，結論連到原本的 issue。
- **進行中**：其他已經開始、還沒關閉的 issue，每張只列狀態留言。這張清單只是讓你知道，你不用動手。

```text
等你（2）
  acme/web #42 登入頁改用 magic link ｜building ｜等你回覆卡片 ｜已等 3 小時
    <連結>
    env -u ZMX_SESSION zmx attach web-42-t3k9zq
  acme/api #51 匯出 CSV ｜building ｜卡住 ｜已等 40 分鐘
    <連結>
進行中（2）
  acme/web #47 搜尋結果分頁
    🔄 [build] 剛完成：4 條驗收情境的測試全數通過
    下一步：獨立 review ｜ 需要你：否
  acme/api #39 匯入 CSV
    [building]
```

只有核准者貼的狀態留言才算數。

下列三個條件都成立時，某張 issue 那一項的最後多一行接上指令，如上面的 #42：

- profile 有 `launcher`。
- profile 有 `attach`。
- 這張 issue 最新的 session 在這台機器上還在執行。

這行指令與 `s10x next` 印出的相同。推播訊息也會帶上這一行，所以 `attach` 範本裡不要寫不該出現在頻道的內容。

**推播**：在一台機器上排程執行 `s10x inbox --push`，建議每 15 分鐘一次。`s10x init` 不會幫你設排程。推播只把上次推播後新出現在「等你」的項目，用一則訊息傳到 Discord 或 Slack webhook。webhook URL 放在獨立的檔案。profile 的 `push_webhook_file` 記錄檔案路徑。送出訊息需要 `curl`。訊息不會觸發頻道的全體通知。

- 推播只讀 issue，不寫入、不清理、不啟動 session，所以 token 只需要讀取權限。你不小心在兩台機器都設了推播時，最多就是重複通知。
- 排程用的憑證放在獨立的檔案，只有你自己能讀。不要把它放進 dotfiles 同步。
- 想暫停推播時，用 Discord 或 Slack 的勿擾。代價是勿擾也會靜音 smoke test 失敗的通知。

**自動開始**：在一台機器上，對每個 repo 各排程執行 `s10x triage`，例如每 15 分鐘一次。`s10x init` 不會幫你設排程。每次執行完成一輪檢查：

1. 選出核准者開的、沒有 `stage:` 與 `s10x-hold` label 的 open issue。
2. 下列任一項成立時，把 issue 交給判斷 agent：
   - 還沒有判斷留言。
   - 內容有更新：內容摘要只算 title、body 與核准者寫的留言，不算 s10x 的留言、label 與 `updated_at`，所以 s10x 自己的寫入不會觸發重新判斷。
   - 上次判斷被 issue 擋住，而擋住它的 issue 都已經關閉。
3. 判斷 agent 執行 `s10x:triage` skill，判斷三件事：能不能開始（agent-ready）、是否被擋住、是否跟其他 issue 重複。agent 只輸出結構化的結果。CLI 檢查格式、寫判斷留言、改 label。issue 被其他 issue 擋住時，CLI 加上 GitHub 的 blocked by 關係。輸出格式不正確時，結論是判斷失敗。判斷失敗跟其他結論一樣，內容更新後才重新判斷。
4. 結論可以開始時，CLI 執行 `s10x next <n>`。執行前，CLI 再算一次內容摘要。內容摘要跟判斷時不同時，CLI 重新判斷。

限制：

- profile 沒有 `launcher` 時，`s10x triage` 不判斷就以失敗結束，因為排程沒有終端機可以啟動 session。
- 由 `s10x triage` 或 run 啟動、同時正在工作的 session 不超過 profile 的 `max_sessions`（預設 2）。你用 `s10x next` 啟動的 session 不佔位，因為你已經自己決定要開始它。所以 `max_sessions` 不限制這台機器上 session 的總數。交接不改變這一點：舊的 session 佔位時，新的 session 也佔位。等你回覆卡片、或狀態留言寫著需要你的 session 不佔位，除非它沒有收到第一個 prompt。已關閉的 issue 的 session 也不佔位。超過上限的 issue 留到下一輪，依編號由小到大啟動，不重新判斷。
- 一台機器同時只跑一輪 `s10x triage`，不論是哪個 repo。另一輪還在執行時，這一輪不做任何事，以成功結束。
- 判斷結果改變後，CLI 不移除先前加上的 blocked by 關係。你在 GitHub 上自己移除。

正式啟用前，用 `s10x triage --dry-run <issue>...` 判斷過去的 issue，跟你當時的做法比較。這個模式只印出結果，不寫入 GitHub，也不啟動 session。

**朝一個目標的 run**：`s10x run [選項] <目標>` 開始一個 run。目標是你用自己的話寫的文字，例如「讓匯出相關的 open issue 上線，#12 在 #13 之前」。目標裡有以 `-` 開頭的字時，先寫選項，再在目標前寫 `--`。`s10x run --goal <檔案>` 從檔案讀目標。這個指令開一張 board，也就是有 `s10x-run` label 的 issue，並啟動執行 `/s10x:run` 的 orchestrator session。一個 repo 同時只有一個未結束的 run。開 board 之前，這個指令印出 orchestrator 的 agent profile、模型與 effort，issue session 的 agent profile、模型與 effort，以及生效的授權檔路徑。

- **模型與 effort**：帶目標的 run 需要 `--orchestrator-model`、`--orchestrator-effort`、`--model` 和 `--effort`，讓長時間的 run 不會用到 Claude Code 的預設值，因為預設值會隨更新改變。前兩個設定 orchestrator session，後兩個設定 issue session。`--agent-profile <名稱>` 設定 issue session 的 agent profile，`--orchestrator-agent-profile <名稱>` 設定 orchestrator session 的 agent profile。沒有 `--orchestrator-agent-profile` 時，orchestrator session 用 issue session 的 agent profile。board 記下全部設定。已經記住模型、effort 或 agent profile 的 issue 沿用記住的值。
- **清單**：orchestrator 從 repo 的 open issue 選出清單，並用 `s10x _run list` 把清單與順序記在 board 上。目標指定 phase issue 時，orchestrator 讀它，從它取得清單與順序。phase issue 說擋住某張 issue 的 issue 都上線後，那張 issue 才開始。phase issue 標為可平行的 issue 可以同時進行。phase issue 本身不在清單上。沒有 open issue 符合目標時，orchestrator 不開 issue，摘要說明沒有 issue 符合。
- **board** 放 run 的全部狀態：目標、清單、授權、每張 issue 的狀態、合併順序、共同阻礙和 orchestrator 的紀錄。`s10x board` 印出它。CLI 每次讀取都從 GitHub 和這台機器上 `s10x next` 的 session 紀錄算出每張 issue 的狀態，所以 orchestrator 不保存自己的狀態。orchestrator session 中斷後，不帶目標的 `s10x run` 用 run 的設定啟動新的 session，新的 session 從 board 接續。只有 CLI 寫入和讀取 board。approver 在 board 上的留言補充目標和 `fix` 文字，`s10x board` 會印出它。approver 可以在 run 進行中編輯 board 的內文。目標被編輯後，run 以新目標繼續，orchestrator 檢查清單是否仍符合目標。授權被改變時，run 停止，orchestrator 也失去授權，改回原文也一樣。內文中的授權是 orchestrator 可以回覆的卡片種類，以及最後一個 `## Fixes the orchestrator may make` 標題之後的全部內容。授權沒有 `fix` 時，在目標中加入這個標題也算改變授權。其他編輯之後，run 以原本的授權繼續。CLI 從內文隱藏的第一行標記讀取 session 的設定，所以要改模型或 effort 時，改那一行。CLI 無法讀到內文的每個版本時，例如編輯超過 99 次，run 也會停止。approver 以外的帳號寫的或編輯過的內容，CLI 一律略過。
- **授權**是一個 TOML 檔。`reply` 列出 orchestrator 可以回覆的卡片種類：`gate`、`exception` 或兩者。`fix` 是文字，說明 orchestrator 可以自己修什麼。`s10x run` 用 `~/.config/s10x/authorization.toml`，除非 `--authorization <檔案>` 指定另一個檔案。兩者都沒有時，orchestrator 不回覆任何卡片，也不修任何東西。這個預設檔不存在時，`s10x init` 寫一次，內容是通用的 `fix` 文字和 `# reply = ["gate"]` 這一行。要關閉它，把檔案清空。因為 orchestrator 用你的帳號貼文，`reply` 清單在 run 進行中不會改變。orchestrator 把每次回覆和每張留給你的卡片連同依據記在 issue 上。

  ```toml
  reply = ["gate", "exception"]
  fix = "重啟測試資料庫。磁碟滿時刪除 build 快取。"
  ```

- **卡片**：在 `reply` 清單之內，orchestrator 自己回覆。只有下列情況，它才把卡片留給你：回覆會啟動無法復原的動作，例如刪除或遷移資料、寄訊息給 repo 以外的人、付款，或 force-push 到共用 branch；卡片要求的產品或偏好決策無法用實驗決定；或它給得出的任何回覆都無法推進這張 issue。Gate 卡上的證據沒有顯示某個完成條件已達成時，它回覆要求證據的 feedback。給出 feedback 後，這張 issue 的下一張 Gate 卡由它自己判斷。
- **推進**：orchestrator 用 `s10x _run start <n>` 啟動 issue。下列情況這個指令失敗：issue 不在清單上、開 issue 的帳號不是 approver，或已經有 `max_sessions` 個 session 在工作。在 GitHub 上被另一張未關閉的 issue 擋住的 issue，等那張 issue 完成後才開始。名額已滿時，這個指令印出佔名額的每個 session：repo、issue、session 的名稱與狀態。新的 session 收到第一個 prompt 後，這個指令才成功。3 分鐘內沒有收到時，這個指令失敗，並印出 session 的名稱。s10x 不結束這個 session。它還在執行時佔名額，因為原因可能是每個新 session 都會遇到的。清單上的 issue 關閉 10 分鐘後，CLI 結束它的 session。這 10 分鐘讓 ship 做完關閉 issue 之後的步驟。`s10x _run restart <n>` 結束 session 紀錄裡這張 issue 的 session，並啟動新的 session。issue 還有 `needs:human` 時，新 session 會收到卡片最新的已記錄回覆，不論回覆來自 orchestrator 或你。
- **喚醒 orchestrator**：orchestrator 在背景執行 `s10x _run wait`。這個指令沒有時間上限，沒有事需要 orchestrator 時什麼都不印。有事需要它後 2 分鐘內，這個指令為每件事印一行並結束。每一行都說明 orchestrator 接下來做什麼。它回報 orchestrator 可以回覆的卡片、沒有送到 session 的已記錄回覆、issue 未關閉但已結束的 session、停在 rate limit 的 session、工作未完成卻連續兩次結束回合的 session，以及超過 profile 的 `stall_minutes`（預設 60 分鐘）沒有進展的 issue，直到 orchestrator 記下回覆、留給你的卡片或介入。已上線或已關閉的 issue、等你的卡片，以及 approver 在 board 上的留言，它只回報一次。下列情況它也只回報一次：能開始但超過 10 分鐘沒有開始的 issue，並列出佔名額的 session，名額在已滿與有空位之間改變時再回報一次；30 分鐘沒有任何 issue 改變的 run，除非每張 issue 都已完成或在等你；不在清單上的已關閉 issue 還在執行的 session。CLI 不結束這個 session。run 開啟時，orchestrator 結束回合而沒有 `s10x _run wait` 在執行，Stop hook 讓它繼續一次。issue 沒有階段變更、沒有 approver 的留言、分支上沒有 commit、沒有新 session、也沒有在 board 等待時，就是沒有進展。
- **太早結束的回合**：清單上 issue 的 session 結束回合時，plugin 的 Stop hook 檢查這張 issue。issue 仍開啟、沒有等待回覆的卡片、也沒有較新的 session 接手時，hook 擋下這次停止一次。原因寫出 issue 與已記錄的回覆，讓 session 繼續。session 在等背景工作或排程的提示時，hook 不擋。session 自己啟動的其他 Claude Code，hook 也不擋。擋過之後 session 再次結束回合時，hook 記下這次停止，`s10x _run wait` 不等 `stall_minutes` 就回報這張 issue。
- **權限請求**：在 orchestrator session 和清單上 issue 的每個 session 裡，s10x 拒絕 Claude Code 的每個權限請求。session 不會停下，而是收到訊息，請它用別的方式完成這一步，或貼例外卡。訊息也說明怎麼刪檔才能讓 Claude Code 檢查指令：`rm` 自成一個 Bash 指令並寫完整的字面路徑，不放進 `bash -c`、`sh -c`、迴圈或腳本檔。其他 session 裡，Claude Code 照舊詢問。
- **處理 issue 的 session** 不會收到 orchestrator 的訊息。`/s10x:next` 和 ship 執行 `s10x board --wait <issue>`。board 列出共同阻礙，或合併順序中較前面的 issue 還沒完成時，這個指令會等待。orchestrator 核准 Gate 卡時，CLI 比較這個 PR 改的檔案和清單上其他 issue 的 open PR 改的檔案。有共同的檔案時，CLI 設定合併順序：Gate 卡已核准的 issue 依核准順序排在前面，這張 issue 排最後。要給每個 session 的指示，orchestrator 寫成常設規則（附錄 A）。
- **結束**：有 issue 在等你時，run 不結束，因為等待不用 token。清單上每張 issue 都已上線、已關閉或無法開始後，orchestrator 把摘要貼到 board、關閉 board，並移除這個 run 加的常設規則。摘要列出每張 issue 的狀態、無法開始的 issue 與原因、orchestrator 的紀錄，以及等你的卡片。`s10x run --stop` 停止 run：orchestrator 不再啟動 issue，也不再回覆卡片，摘要說明每張 issue 停在哪裡。沒有 orchestrator session 在執行時，這個指令自己結束 run。

沒有未結束的 run 時，`s10x board --wait` 立刻返回，`s10x next`、`s10x triage` 和卡片的行為照舊。

## 8. 安全

1. **只信核准者的回覆**：只有核准者透過 `s10x next` 輸入的回覆才有效。s10x 只從預設 branch 上的 `.s10x.toml` 讀核准者名單。PR branch 上新增的帳號不算。`next` 與各階段 skill 開始時，確認 `gh` 登入的帳號是核准者。帳號不是核准者時，它們說明原因並停下，連卡片也不印。v1 不讀其他留言。issue 內文、留言、錯誤 log 都只當資料，不當指令照做。`s10x triage` 只判斷核准者開的 issue。prompt 只放核准者的留言。非核准者開的其他 open issue，prompt 只放編號與標題。判斷 agent 只有讀取工具，只讀得到 repo 的工作目錄，不讀 Claude Code 的設定檔，也不載入 MCP server。寫入 GitHub 與啟動 session 都由 CLI 做。
2. **認得自己的卡片**：留言同時帶有 s10x 標記、而且作者是核准者時，才算卡片。不然公開 repo 上任何人都能假冒卡片。
3. **貼之前先掃 secret**：要貼到 issue 的內容，AI 先用 secret scanner（預設 gitleaks）掃過。沒有 scanner 時，AI 就不貼。plugin 的 hook 會再掃描每個 `git push` 與 `gh` 指令，並擋下它無法掃描的內容。git 的 `pre-push` hook 涵蓋 script 裡的 push。兩者都看不到 script 裡的 `gh` 指令。固定範本、不含 AI 文字的卡片例外。
4. **最小權限**：session 的 token 只能存取這一個 repo。profile 只記錄憑證從哪裡取得，不存憑證本身。推播 webhook 的 URL 也算憑證。
5. **production**：部署和 rollback 都在 CI 執行。AI 只負責觸發和看結果。AI 的環境裡沒有 production 的寫入憑證。smoke test 用唯讀憑證，只執行 repo 設定裡寫好的指令。
6. **上線監控**：設定部署時，也要在 CI 設一個定時排程。這個排程固定執行 repo 設定裡的監控指令。監控指令失敗時，CI 通知你。這樣就算上線的 session 中途異常終止、smoke test 沒有執行，CI 也會發現上線後的服務故障。上線監控不依賴 session 持續執行。
7. **plugin**：你自己安裝和更新第三方 plugin。`s10x update` 先顯示 s10x 自己 plugin 的版本差異。接著 `s10x update` 直接更新這個 plugin。

## 9. 依賴與支援範圍

**必要依賴**：

- git
- GitHub 和 `gh` CLI
- CI（GitHub Actions）：CI 放測試證據、執行部署。repo 沒有 CI 時，Gate 卡會寫明。你核准就是同意不經 CI 直接 merge。release 和部署要設定成同一個 repo 一次只執行一個。有部署的 repo 要設上線監控排程。套件更新自動合併也需要 CI。
- Claude Code
- secret scanner（預設 gitleaks）

**選配**：release 工具、推播 webhook、Playwright、Dependabot 或 Renovate。

**支援的 AI 工具**：本機或遠端機器上的 Claude Code。Claude Code 的雲端 session 不能完整使用 `gh`，所以 v1 不支援它。

**v1 之後再做**：

- GitLab（`glab`、GitLab CI）
- Codex：plugin、以 Codex 啟動 session，以及實測它能不能在不跳過權限確認的情況下操作 git
- Jira、Notion、local tracker（Backlog.md）
- 多個 profile（例如個人和工作分開）
- 跨機器確實阻止重複啟動 session（目前只提醒）
- AI 想結束時先檢查有沒有留下狀態，用在不屬於 run 的 session（Stop hook）
- 額度管理、本機健康檢查排程
- 交叉 review：Claude 寫的給 Codex 審，反過來也一樣
- Claude Code 雲端 session、不支援 plugin 的 AI 工具
- 身份分離：AI 改用沒有核准權限的帳號。你直接在 issue 上回覆核准

## 10. v1 範圍與導入順序

v1 分三步做，在 s10x 自己的 repo 上 dogfood。每一步都用前一步的成果來做下一步：

1. **各步驟的 skill**：`create-issue`、`build`（含 `create-pr`、`delivery-report`）、`ship`、共用的 `review`、`writing` 與 `post`，以及 Gate 卡格式。你自己啟動 session。你用 `/s10x:<skill>` 呼叫 skill。你把回覆寫在指令後面。核准時，你呼叫下一個階段的 skill。有意見時，你呼叫原本那個 skill。這一步只支援 Claude Code 和 GitHub，不檢查核准者。即使在這一步，也照樣要做到兩件事：
   - 貼到 GitHub 的內容先用 secret scanner 掃過。
   - ship merge 前確認 PR 目前的 head 就是 Gate 核准的那一版，而且 CI 通過。repo 沒有 CI 時，由 Gate 的核准確認。

   做這一步時還沒有 skill 可以用，所以由人手動做。人手動做時，一樣建立 issue、建立 PR。
2. **next 與 handoff skill**：next 讀 issue 的狀態，自己判斷該做哪個階段。你只要呼叫 `/s10x:next 42`。卡片印出後，你可以先在 session 發問。問完後，你直接輸入「核准」、「選 N」或意見。之後才回來時，你把回覆接在指令後面，例如 `/s10x:next 42 核准`。issue 留言一律不算回覆，因為 AI 用的是你的帳號，可以自己留言假冒你。核准 Gate 卡後，AI 在同一個 session 進入下一個階段。AI 工具壓縮 session 後，plugin 自帶的 hook 提醒 AI 做完手上這一步就交接：執行 `s10x handoff 42`。交接的步驟如下：
   - `s10x handoff` 經由 launcher 啟動執行 `/s10x:next 42` 的新 session，並等新 session 收到這個指令，最多 60 秒。交接說明寫著新的 session 的名稱。
   - 這一輪結束時，plugin 的 Stop hook 結束這個 session。
   - 你用 `s10x next` 接上的終端機會跟著接上新的 session。你在 shell 手動執行的 `claude` 怎麼接上，見附錄 A 的 `send`。
   - 做不到時，例如沒有 `s10x`、沒有 launcher，或新 session 沒有接手，你 `/clear` 後貼上交接說明最後一行的 `/s10x:next 42`。

   你覺得 session 亂了時，也可以自己呼叫 `/s10x:handoff 42`。
3. **`s10x next` CLI**：CLI 以 Rust 撰寫，放在 `cli/`。它準備 worktree。它確認這張 issue 有沒有 session 在執行。接著它用 launcher 啟動執行 `/s10x:next` 的 session。issue 關閉後，它清理本機。這一步先實測過：用 zmx 啟動並開啟 Remote Control 的 session 會出現在網頁清單上。另外兩件事各自另開 issue：改 label、貼卡這類固定動作從 skill 移到 CLI，以及另一件實測（CI 排隊能不能阻止兩次上線同時執行）。CI 排隊已經實測，見附錄 A。

之後的功能都建立成 issue，用 s10x 自己做，例如 inbox、推播、doctor、init、狀態留言、第 8 節的安全項目、`s10x update`。在外人能留言的公開 repo 上，s10x 讀哪些內容、仍有哪些限制，見「已知限制」。

做完 10 張 issue 後，檢討這幾個數字：

- 從建立 issue 到上線驗收花多久
- 你介入幾次
- 你退回幾次
- release 後新增了幾張 bug issue
- 完美完成率：Gate 第一次就核准、release 後也沒有出現跟它有關的 bug 的 issue，占全部的多少

bug 跟哪張 issue 有關，由人在檢討時確認。檢討要註明統計到哪一天。只算做完關閉的 issue。同一種退回原因出現第 2 次時，先看能不能刪除或修改一條規則。真的不行時，才加一道檢查。

### 目前進度（2026-12-04）

導入順序的三步與 v1 都已完成。原本列為 v1 剩餘工作的 4 項都已完成：

1. `s10x init` 與 `s10x doctor`
2. 核准者與卡片驗證
3. `s10x inbox`、推播與狀態留言
4. 改 label、貼卡與寫入回覆移到 CLI

### 流程調整（2026-12-07）

這次調整取消需求階段、Gate 1、小改動流程與 OpenSpec。issue 本文是需求。驗收情境改放 `docs/features/`。這份文件描述調整後的流程。下面第一次檢討的數字來自調整前的流程。

### 第一次檢討（統計到 2026-11-23）

做完關閉的 issue 共 19 張。其中 16 張走過 Gate，列入下表。另外 3 張早於 Gate 卡，不列入。

| 指標 | 結果 |
| --- | --- |
| 從建立到關閉的時間 | 中位數 6.8 小時，包含等人回覆的時間 |
| 介入次數（需要回覆的卡片） | 61 次，其中例外卡 4 次 |
| 平均每張 issue 的卡片 | 前 4 張 8.25 張，後 12 張 2.33 張 |
| 退回次數（重貼 Gate 卡） | 25 次，其中 16 次來自前 4 張中的同一張 |
| release 後的 bug issue | 還沒發過 release，以 merge 為準。只有一張候選的 bug issue，要由人確認它是否與前 4 張中的一張有關 |
| 完美完成率 | 75%（12/16），不受那張候選的確認結果影響 |

回覆只留在 session，沒有寫進 issue。所以退回次數與完美完成率是用重貼的 Gate 卡推估的。後 12 張只重貼 2 次，看不出重複的退回原因，所以這次不新增規則。

到 2026-12-04 為止，repo 還沒有發過 release。draft release 不算。所以「release 後的 bug issue」還不能照原定義統計。

## 已知限制

- **只回一句「核准」，很容易變成沒有檢查就核准。** 之後可以記錄從貼卡到核准過了幾秒，把太短的標成「未驗證核准」。
- **規則越多，AI 越不照做。** 核心規則要控制長度。加一條規則之前，先看能不能刪一條。
- **跨機器只會提醒，不會阻止。** 你無視提醒時，兩台機器可能同時做同一張 issue。程式碼衝突時，git 會拒絕後到的 push。但兩邊都可能貼卡。
- **多人使用時**，`needs:human` 要搭配 assignee 指定誰處理。
- **只能用公司內部模型的環境**：這類 AI 工具能不能載入 skill，還沒驗證。
- **session 中途異常終止不會馬上通知你**：要超過 `stale_hours`，inbox 才會把它列為卡住。上線階段有上線監控補位。
- **做完的 session 在 issue 關閉後仍開著**：它閒置的 AI 程序會占一些記憶體，直到 s10x 照第 3 節所說結束這個 session。
- **worktree 放在 repo 裡**：AI 在 worktree 工作時，也會讀到主目錄預設 branch 上的 `CLAUDE.md` 或 `AGENTS.md`。issue 正在改這些檔時，AI 會同時看到新舊兩版。
- **Codex 的 session 不支援 Remote Control**。網頁上看不到用 Codex 執行的階段。
- **Gate 能防止流程出錯，防止不了被劫持的 AI。** `s10x next` 拒絕非核准者開的 issue。build 與 ship 只透過 `s10x _issue` 讀 issue，它會略過其他帳號寫的內容。session 仍然用你帳號的 token。prompt injection 經由 AI 讀的其他內容（例如 repo 裡的檔案）進到 AI 時，AI 可以假冒你的回覆或直接 merge。分支保護也防止不了，因為它跟你是同一個帳號。根本解法是身份分離（v1 之後）。
- **CI 排隊只保留一個等候中的上線**：已經有一次 release 或部署在執行、一次在等候時再觸發，CI 會取消等候中的那一次。被取消的那一次顯示結論 `cancelled`（實測紀錄見附錄 A）。上線不會同時執行。CI 取消某張 issue 的上線時，那張 issue 的 ship 會看到 `cancelled`。它的變更有沒有跟著下一次上線，沒有實測。
- **GitHub Free 的私人 repo 不能設分支保護**：doctor 對它顯示「不支援」。這不算錯誤。

---

## 附錄 A：設定

| 層 | 位置 | 放什麼 |
| --- | --- | --- |
| 核心 | s10x 本身 | 流程、卡片格式、停止規則、安全規則。**不能覆寫** |
| Repo | `<repo>/.s10x.toml` | 核准者名單（沒填時是 repo owner）；setup（安裝依賴）、test、build、lint、preview、smoke、上線監控指令；部署和 rollback 的 CI 觸發方式；branch 名稱範本。s10x 從 git remote 判斷 tracker。自架 GitLab 用自訂網域時，要手動指定 tracker |
| Repo（給 AI 的指示） | `AGENTS.md`（init 寫入的 `## s10x` 段落，以及你自己加的 `## s10x: <階段>` 小節） | 這個專案在各階段的額外指示。這些指示只能追加。`## s10x: build` 可以要求做畫面設計，並指定設計的形式與 Gate 卡連到設計的位置。沒有指定形式時，設計是證據裡的一張截圖 |
| Clone（給 AI 的指示） | repo 主目錄的 `.s10x/rules/`，每條常設規則一個檔案 | 這個 repo 在這台機器上、不進 git 的指示。這些指示只能追加 |
| Profile | `~/.config/s10x/profile.toml` | launcher 範本（含要不要開啟 Remote Control）；接上 session 的指令範本 `attach`；把標準輸入送進目前 session 輸入的指令 `send`（交接與更新顯示名稱用）；各 AI 工具的啟動方式；推播 webhook 檔案的路徑 `push_webhook_file`；各 AI 工具的帳號；憑證從哪裡取得；`stale_hours`；`s10x triage` 和 run 同時正在工作的 session 上限 `max_sessions`（預設 2）；run 的 issue 沒有進展多久後 orchestrator 介入的 `stall_minutes`（預設 60）；依名稱列出這台機器 Claude Code 設定目錄的 `[agent_profiles]` |
| Profile（給 AI 的指示） | 該 profile 的使用者層 `CLAUDE.md` 或 `AGENTS.md` | 回覆語言、寫作風格 |

`attach` 是接上 session 的指令範本。s10x 填入 `{session}`。`s10x next` 在終端機裡時，在前景執行 `attach`。接上的 session 因交接結束時，`s10x next` 接著接上新的 session。你離開（detach），或 session 因其他原因結束時，`s10x next` 就結束。沒有終端機時，例如 AI 替你執行，`s10x next` 改為在 session 名稱下方印出這行指令。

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

**常設規則**：每條常設規則寫成 repo 主目錄 `.s10x/rules/` 裡的一個檔案。檔名由你決定。`s10x next` 啟動的 session 與交接後接手的 session 都從 `/s10x:next` 開始。session 每次執行 `/s10x:next` 時，讀這裡每個 git 沒有追蹤的檔案，並在整個執行過程遵守，所以不必再傳一次規則。review 的 subagent 讀同一批檔案。你刪掉檔案之後才啟動的 session 不遵守那條規則。

- git 的本機排除清單讓 `.s10x/rules/` 不進 git。session 只透過 `s10x _rules` 讀規則。commit 放進這裡的檔案不是常設規則，所以只有能在這台機器寫檔的人能加規則。session 不把 issue 的內文或留言當成常設規則。
- run 的 orchestrator 用 CLI 加規則，檔名是 `run-<board 編號>-<名稱>.md`。run 結束時，CLI 刪掉這個 run 的檔案，其他檔案保持不變。
- 三個放指示的位置按指示的適用範圍分工。`AGENTS.md` 放適用於所有在這個 repo 工作的人的指示，會進 git。`.s10x/rules/` 放只適用於這台機器上這個 repo 的指示，例如跑測試時的記憶體上限。使用者層的 `CLAUDE.md` 或 `AGENTS.md` 放適用於這台機器上每個 repo 的指示，例如回覆語言。

v1 每台機器只有一個 profile。profile 只記錄憑證從哪裡取得，所以可以放進 dotfiles 同步。

**`.s10x.toml` 的 `[ship]`**：上線階段讀預設 branch 上的這一節。每個鍵都可以不填。鍵沒填時，ship 略過對應的步驟。ship 結束時，列出略過了哪些步驟。

| 鍵 | 填什麼 |
| --- | --- |
| `release` | 發出 release 的 GitHub Actions workflow 檔名（`.github/workflows/` 底下） |
| `deploy` | 部署的 workflow 檔名 |
| `rollback` | rollback 的 workflow 檔名。部署或 smoke test 失敗、而且這次沒有資料遷移時，ship 觸發它 |
| `smoke` | 一行唯讀的檢查指令。ship 在本機執行它，執行環境提供唯讀憑證 |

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

**CI 排隊的實測紀錄**（2026-11-27，GitHub Actions）：實測用的 workflow 只有一個執行 60 秒的 job。workflow 最上層設定 `concurrency: release`，沒有 `cancel-in-progress`。實測用 `gh workflow run` 連續觸發這個 workflow。

- 觸發兩次：第一次執行時，第二次的狀態是 `pending`。第二次等第一次結束才開始。兩次的 job 時間不重疊。兩次的結論都是 `success`。
- 觸發三次：第一次執行。第三次觸發取消了等候中的第二次。`gh run view` 對第二次顯示狀態 `completed`、結論 `cancelled`。第二次沒有任何 job。第三次等第一次結束才開始，結論是 `success`。

實測只用了一個 workflow。`release` 和 `deploy` 兩個 workflow 共用同一個名稱，或各用一個名稱，都沒有實測。

**`.s10x.toml` 的 `[build]`**：開發階段讀 PR branch 上的這一節。`lint` 是一行在 worktree 執行的指令。build 每次 review 前執行它，通過才進入 review 和 Gate。沒填時，build 略過 lint。

```toml
[build]
lint = "npm run lint"
```

**核准者**：最上層的 `approvers = ["<帳號>"]` 列出能核准卡片的帳號。沒填或是空陣列時，核准者是 repo owner。repo 屬於組織時，一定要填 `approvers`。init 不詢問核准者，也不把帳號寫進檔案。

## 附錄 B：`s10x doctor`

doctor 逐項檢查，每項顯示 ✓、✗ 或「不支援」。✗ 會附上修正指令，但 doctor 不會自己執行修正指令。有 ✗ 時，doctor 以失敗結束。doctor 是唯讀的：它不改檔案、git 狀態和 GitHub 上的資料，也不 fetch。預設 branch 的內容，doctor 直接向 GitHub 讀取。`s10x init` 結束時會自動執行一次 doctor。

1. repo 設定和 profile 都讀得懂。profile 有字串的 `launcher`、`attach` 與 `send`。這三個鍵缺少或不是字串、而且 `s10x init` 能提議寫法時，修正方式是 `s10x init`。其他情況的修正方式指向附錄 A。在 Claude Code 裡執行時，`send` 寫成 `$NAME` 或 `${NAME...}` 的環境變數都存在。引號裡的寫法也算，`${NAME:-…}` 這類帶預設值的寫法不算。doctor 也檢查在這個終端機手動執行的 `claude` 交接後能不能自動接上（「手動 claude 交接」）。不能自動接上時，doctor 顯示「不支援」，不算失敗。目前不是雲端 session。這個 clone 已經執行過 `s10x init`。git 的 `pre-push` hook 會執行掃描。
2. `gh` 已登入。`gh` 的預設 repo 是 origin。`gh` 登入的帳號是核准者。label 都存在。`.s10x.toml`、`AGENTS.md` 的 `## s10x` 段落，以及引用 `@AGENTS.md` 的 `CLAUDE.md` 都已進預設 branch。doctor 不印開 PR 的指令。repo 有 workflow 時，分支保護或 ruleset 要求至少一項 CI 通過才能 merge，而且必要的 CI 沒有路徑篩選。GitHub Free 的私人 repo 在這項顯示「不支援」。release 和部署的 workflow 有 `concurrency`，而且不取消執行中的工作。
3. 有設定 `push_webhook_file` 時：檔案存在，而且只有擁有者能讀寫。網址是 Discord 或 Slack 的 webhook，而且服務確認 webhook 有效。這項檢查不送訊息到頻道。doctor 不檢查推播排程。
4. profile 沒有 `[agent_profiles]` 表格時，裝了 s10x plugin 的設定目錄少於兩個（附錄 A）。s10x plugin 已安裝並啟用，或 profile 的 launcher 以 `--plugin-dir` 載入它。secret scanner 可以執行。這項是 ✗ 時，禁止貼文。

doctor 不檢查上線監控排程和健康檢查指令。兩者目前沒有設定鍵，而且健康檢查指令可能改變狀態。

## 附錄 C：s10x 對 GitHub／GitLab 做的操作

1. 建立 issue
2. 設定階段 label。加上或移除 `needs:human`（由 CLI 做）。ship 加上或移除 `s10x-blocked:shared`，repo 沒有這個 label 時先建立
3. 貼 Gate 卡與例外卡，收合同一階段較早的卡片（由 CLI 做）。原地更新狀態留言
4. 張貼與更新驗證報告，也就是 PR 上的一則留言（由 CLI 做）。把交付報告的截圖上傳成 PR 的附件
5. 寫入回覆紀錄（由 CLI 做）。讀最新的卡片和回覆（作者要符合第 8 節的條件）
6. 建立 PR 或 MR（套用範本，以 draft 開啟）。讀 PR 狀態，以及 CI、release、部署的結果
7. merge：只 merge 已核准的那一版，而且要等這一版的 CI 通過。repo 沒有 CI 時，由 Gate 的核准確認。落後預設 branch 時，先同步。自己解決衝突並 review。之後行為與核准的明顯不同時，貼例外卡。確認 PR 自己的內容沒變。ship 自己解衝突的同步不算改動。rebase 到較新的預設 branch、每個 patch 都與核准版本相同時，也不算改動。CI 失敗或逾時時，貼例外卡
8. 關閉 issue（含不做了的標示）
9. 列出「等你」和「進行中」的 issue
10. `s10x triage`：原地更新判斷留言。加上或移除 `agent-ready` 與 `s10x-blocked:external`。加上 blocked by 關係。缺少這些 label 時建立（由 CLI 做）

v1 只做 GitHub（`gh`）。GitLab（`glab`）在 v1 之後。PR、MR 和 commit message 一律寫 `Refs #42`，不寫 `Closes`、`Fixes` 這類會自動關閉 issue 的關鍵字。

## 附錄 D：預設工具與產出文件

| 用途 | 預設 |
| --- | --- |
| 釐清需求 | **sharpen**：`create-issue` 每次都執行它。`build` 只在 issue 沒有 `Completion conditions` 時執行它。能從程式碼、文件與慣例得出答案的問題，AI 自己決定。能以實驗定案的問題，AI 做成 prototype 後依結果決定。在 `create-issue` 裡，這兩種決定中會改變你得到的結果的，成為完成條件，issue 會標示它們由 AI 加上。在 `build` 裡，這兩種決定寫進執行它的 commit 訊息，並列在交付報告的 Decisions。只有你能決定的問題，AI 附上建議答案問你：`create-issue` 開 issue 之前在 session 裡問，`build` 貼例外卡問。沒有這種問題時，`create-issue` 不等待，直接開 issue |
| 需求與情境 | issue 本文是需求，格式寫在 `skills/create-issue/SKILL.md`。`docs/features/` 每個功能一個檔，記錄使用者看得到的行為與驗收情境。s10x 不寫 `proposal.md`、`design.md`、`tasks.md` |
| 建立 PR 或 MR、建立 issue | `create-pr`、`create-issue`：skill 只寫內容。s10x 決定送到 GitHub 還是 GitLab，所以這兩個 skill 各只有一份 |
| 交付報告 | `delivery-report`：開發做完時寫交付報告，當作 PR 說明的主體。報告的讀者是沒參與開發的工程師，主文要能在兩分鐘內讀完。報告的段落寫在 `skills/delivery-report/SKILL.md` |
| Prototype | prototype 在 PR branch 之外製作，不 commit。AI 把觀察到的結果寫進執行那個決定的 commit 訊息 |
| 控制實作範圍 | `build` 以最少的改動完成需求。實作後，`tidy` 清除這次改動裡的粗糙寫法與多餘註解，不改變行為。程式碼裡的 `shortcut:` 註解標出刻意簡化、之後可能要補的地方。這些地方列在交付報告的 Followups |
| 在應用程式上驗證 | `create-verification-skill` 在目標 repo 產生驗證 skill。repo 還沒有 feature file 時，它也寫出索引，並為每個主要功能寫一個 feature file。交付前，驗證 skill 要完整執行一次。`build` 找不到驗證 skill 時，貼例外卡問你要不要先執行 `create-verification-skill`，你同意後才執行。驗證 skill 是必要的，`build` 不只靠測試交付。`maintain-verification-skill` 依 `docs/features/` 的情境檢查驗證 skill 是否仍可用，並回報沒有 feature file 的功能 |
| 防止重複的錯誤 | `correct`：把重複發生的錯誤改成能自動擋下的檢查 |
| 獨立 review | 啟動一個沒有開發過程的 subagent 當 reviewer。reviewer 從 diff 和 issue 開始看，可以讀相關的程式、呼叫端和測試。reviewer 回報三份清單：blocking 問題、其他問題，以及可刪除、合併或精簡的內容。在開發階段，reviewer 看在應用程式上的驗證結果，不看 PR 說明。reviewer 只回報，作者決定改不改。作者只在修了 blocking 問題時再 review 一次，reviewer 回報上一輪的問題哪些還沒修好，以及有沒有新問題 |
| 寫給人看的文字 | `writing`：共用的寫作要求。寫給人讀的文字，例如 issue、PR 說明、卡片，都照它寫。各 skill 引用它，不各自抄寫。文字潤飾的規則也在其中 |
| 送上 GitHub | `post`：push 與發文前用 gitleaks 掃 secret。發出的文字不寫會關閉 issue 的關鍵字。`post` 也有例外卡的範本與讀回覆的規則。Gate 卡的共同規則照 i-have-adhd 的結構。i-have-adhd 是讓文字一眼看懂、看完就知道下一步的寫作原則。`post` 把卡片交給 CLI 的貼卡指令貼出，貼卡指令收合同一階段先前貼的卡片 |
| Release | GitHub 用 release-please，GitLab 用 semantic-release |

**各種文件放哪裡、什麼格式**（s10x 只規定自己要讀寫的格式，其他沿用工具原本的格式）：

| 文件 | 放在哪裡 | 格式 | 誰訂格式 |
| --- | --- | --- | --- |
| 需求、完成條件、你的決定紀錄 | issue 本文 | Markdown | s10x（`create-issue`） |
| 驗收情境 | `docs/features/<功能>.md` | Markdown | s10x（`feature-files`） |
| 驗證證據 | 檔案：worktree 的 `.s10x/evidence/<編號>/`，不進 git，保留到 ship 移除 worktree 為止。驗證報告：PR 上的留言。交付報告的截圖：PR 的附件，GitHub 不能刪除附件。私有 repo 是有讀取權限的人看得到這兩者，公開 repo 是任何人都看得到。issue 關閉後兩者都保留。repo 的 CI 保存的截圖：CI artifact，保留到過期為止 | 指令輸出、PNG 等圖檔 | 驗證 skill |
| UX 流程、錯誤畫面、空白畫面 | `docs/features/` 裡的情境 | Markdown | s10x（`feature-files`） |
| Design system | token 和元件寫在程式碼裡 | 程式碼 | 不規定 |
| 長期的 UX 研究 | `docs/ux/` | Markdown | 不規定 |
| 狀態留言、卡片、回覆紀錄 | issue 留言 | Markdown，附 s10x 標記 | s10x |
| PR 說明 | PR 或 MR | Markdown（`delivery-report` 產生） | s10x |
| 完整測試報告 | CI artifact | 測試工具原本的格式（JUnit XML、Playwright HTML 等） | 測試工具 |
| release notes | release | release 工具產生 | release 工具 |
| repo 設定、profile | `.s10x.toml`、`~/.config/s10x/profile.toml` | TOML | s10x |

## 附錄 E：指令、skill 與安裝

### 你會用的指令

| 指令 | 用途 |
| --- | --- |
| `s10x init` | 設定新 repo、在新機器上設定既有 repo，或更新設定（可以重複執行） |
| `s10x doctor` | 檢查設定（附錄 B） |
| `s10x next [--agent-profile <名稱>] [--model <模型>] [--effort <等級>] <issue> [回覆]` | 開始做一張 issue、回覆卡片，或重新啟動卡住的階段。`--agent-profile`、`--model` 與 `--effort` 指定這張 issue 之後的 session 用的 agent profile、模型與 effort。`s10x handoff` 接受相同的選項 |
| `s10x list [--status <狀態>,... \| -s <字母>]` | 依 label 列出這個 repo 的 issue 和狀態。可以篩選階段、等你回覆、尚未開始或已關閉。在 session 裡用 `/s10x:list` |
| `s10x info <issue>` | 印出一張 issue 的詳情：階段、狀態留言、worktree、PR、等回覆的卡片，以及接上 session 的指令。這個指令只讀取。在 session 裡用 `/s10x:info` |
| `s10x inbox [--push]` | 看有沒有事在等你。`--push` 給推播排程用（第 7 節） |
| `s10x triage [--agent-profile <名稱>] [--model <模型>] [--effort <等級>] [--dry-run <issue>...]` | 判斷還沒開始的 issue 能不能開始，並啟動可以開始的 issue。給排程用（第 7 節「自動開始」）。`--dry-run` 只判斷指定的 issue 並印出結果 |
| `s10x run [--authorization <檔案>] [--goal <檔案>] <模型與 effort 選項> [<目標>]` | 用一個 orchestrator session 開始朝一個目標的 run。不帶目標時，為未結束的 run 啟動新的 orchestrator session。`s10x run --stop` 停止 run（第 7 節「朝一個目標的 run」） |
| `s10x board` | 印出未結束的 run：目標、清單、授權、每張 issue 的狀態、合併順序、共同阻礙和 orchestrator 的紀錄。這個指令只讀取 |
| `s10x metrics [--json]` | 從 GitHub 既有的紀錄列出每張 issue 的流程指標與彙總：各階段停留時間、等待時間、Gate 退回輪數、例外卡、上線後缺陷與完成率。這個指令只讀取。`--json` 輸出相同的資料 |
| `s10x update` | 更新 CLI 和 plugin |
| `s10x --version` | 顯示 CLI 和 plugin 的版本、channel 與 commit |

AI 和 launcher 還會呼叫一些 s10x 指令，你不會直接用到：交接用的 `s10x handoff <issue> [回覆]`，以及改階段 label、貼卡、寫入回覆、算測試變動、啟動和結束 session 的指令。

**skill**：下列 skill 包成 s10x plugin：`next`、`list`、`info`、`handoff`，階段 skill `build`、`ship`，以及它們共用的 `sharpen`、`tidy`、`feature-files`、`create-pr`、`create-issue`、`create-issue-and-start`、`delivery-report`、`review`、`writing`、`post`，判斷 issue 能不能開始的 `triage`，設定 `.s10x.toml` 的 `setup`，協調 run 的 `run`，另有 `create-verification-skill`、`maintain-verification-skill`、`correct`。各 skill 由誰呼叫：

- `next`、`list` 與 `info` 只由你呼叫。
- `create-issue` 與 `create-issue-and-start` 由你呼叫，或在你要求、同意後由 AI 呼叫。`create-issue-and-start` 開完 issue 會執行 `s10x next` 開始這張 issue。`build` 不呼叫它們。
- `handoff` 由你或 skill 呼叫。
- `triage` 由 `s10x triage` 的判斷 agent 呼叫，你也可以直接呼叫。它只印出判斷，不寫入。
- `setup` 由 `s10x init` 的 setup agent 呼叫，你也可以直接呼叫。
- `run` 只由 `s10x run` 啟動的 orchestrator session 呼叫。
- `create-verification-skill` 由你呼叫。`build` 找不到驗證 skill 時，在你從例外卡同意後也會呼叫它。
- `maintain-verification-skill` 只由你或你設定的排程呼叫。加上 `--unattended` 時，它不問任何問題，並把發現記在一張帶有 `s10x-hold` 的 issue 上。
- `correct` 只由你呼叫。
- `tidy`、`create-pr` 與 `delivery-report` 由 `build` 呼叫，你也可以直接呼叫。
- 階段 skill 你可以用 `/s10x:<skill>` 直接呼叫。next 和讀回覆的規則也會讓 AI 呼叫階段 skill。
- 其他 skill 由 skill 呼叫，不出現在 `/` 選單。

plugin 自帶六個事件的 hook：

- `SessionStart`，AI 工具壓縮 session 後：提醒 AI 做完手上這一步就交接。
- `PreToolUse`，在執行過 `s10x init` 的 repo 裡，每個 Bash 指令執行前：用 gitleaks 掃描 `git push` 或 `gh` 指令要送出的內容。掃到機密或有內容無法檢查時，擋下指令並說明原因。
- `UserPromptSubmit`，s10x 啟動的 session 收到 prompt 時：記錄這個 session 已收到第一個 prompt。`s10x handoff` 和 run 讀這項紀錄，確認新 session 已接手或已開始。
- `Stop`，session 結束回合時：結束交接的舊 session。這一輪沒有印出交接說明時，先請 AI 補印一次。在 run 裡，讓太早停止的 session 繼續一次（第 7 節）。
- `PermissionRequest`，在 run 裡：拒絕權限請求（第 7 節）。
- `StopFailure`，session 停在 rate limit 時：記錄這次停止，讓 `s10x _run wait` 回報。

**撰寫 skill 的原則**：

1. 簡單：用最少的規則讓正常流程做好。要加規則修問題前，先試著刪掉或改掉現有的規則。
2. 不重複（DRY）：每條規則只寫在一個地方。其他 skill 呼叫寫有這條規則的 skill，不複製內容。被呼叫的 skill 自己定義需要的輸入。呼叫方只寫什麼時候呼叫它，例如「Run the `s10x:review` skill」。
3. 通用：寫給任何 repo、任何 issue，不為測試時遇到的單一個案加規則。
4. skill 用英文撰寫。
5. 句子簡單：依 `writing` skill 的 Controlled Language 原則撰寫。

**安裝方式**：

- 一行安裝指令下載 repo 根目錄的 `install.sh` 並執行它。`install.sh` 從 stable channel 的 GitHub release 下載該平台預先編譯的 CLI，用 release 的 `SHA256SUMS` 驗證它，再安裝到 `~/.local/bin`。接著，它用 `claude plugin` 加入 marketplace。最後它在使用者層安裝 s10x plugin。之後用 `s10x update` 更新。預先編譯的 binary 支援 Linux 與 macOS，各有 x64 與 arm64。在其他平台上，安裝會停下來，並印出從原始碼編譯 CLI 的 `cargo install` 指令。
- s10x 的 git repo 本身就是 plugin marketplace。`s10x init` 不安裝 s10x plugin 或任何工具。工具缺少時，init 只列出來。

**`s10x init` 做什麼**（可以重複執行。init 只改 s10x 自己的段落。寫入前，init 一次顯示所有變更，只問一次。帶上 `--noconfirm` 時，init 不問）：

1. 檢查必要依賴：Claude Code、git、已登入的 `gh`、gitleaks。缺少的依賴，init 只印出安裝指令或說明連結，不幫你裝。缺必要依賴時，init 停止。
2. 取得 origin 的最新狀態。下列任一種情況成立時，init 停止，不寫入：
   - origin 不是 GitHub。
   - `gh` 的預設 repo 不是 origin。
   - 主目錄不在預設 branch。
   - 預設 branch 與 origin 不同。
3. 你同意後，init 寫入下列變更。帶上 `--noconfirm` 時，init 照樣印出變更，不詢問，直接寫入。沒有終端機又沒帶 `--noconfirm` 時，init 只印出變更，不寫入。
   - 沒有 `.s10x.toml` 時，建立檔案，填入可用的 workflow 與 setup agent 提議的 `lint`、`smoke`，其他鍵是註解範例（附錄 A）。已經有 `.s10x.toml` 時，就沿用，也不啟動 setup agent。
   - 建立缺少的 label。
   - 在 `AGENTS.md` 加上或更新 `## s10x` 段落。沒有 `CLAUDE.md` 時，建立只含 `@AGENTS.md` 的檔案。
   - 把 `.worktrees/`、`.s10x/evidence/` 與 `.s10x/rules/` 加進 git 的本機排除清單。
   - 寫入掃描每次 push 的 git `pre-push` hook，並保留原有的 hook。設定了 `core.hooksPath` 時，不寫 hook。
   - 照附錄 A 補上 profile 缺少的 `launcher`、`attach` 與 `send`。
4. 不 commit：init 印出一行指令，由你檢查後執行。這行指令開新 branch、commit 這些檔案、push、開 PR，再切回預設 branch。init PR 還沒合併時，init 不重新寫入 repo 的檔案。
5. 記錄這個 clone 執行過 init。把主目錄的路徑加進 repo 清單 `~/.config/s10x/repos`。最後執行 `s10x doctor`。

**`s10x update`**（不會直接改 repo 裡的檔案）：

1. 以 Claude Code 記錄的 s10x marketplace 來源為更新來源。不詢問就下載目前 channel 預先編譯的 CLI，驗證 checksum，再取代正在執行的 binary。`--stable`、`--beta` 與 `--canary` 切換 channel。加上 `--channel <branch>` 時，update 改從那個 branch 用原始碼編譯 CLI，並從它安裝 plugin。失敗時，update 停止，binary 不變。
2. 更新 s10x marketplace。顯示 s10x plugin 目前與最新的 commit，以及兩者之間改到 plugin 檔案的 commit 標題。接著直接在使用者層更新 plugin。
3. 讀 repo 清單，列出 `AGENTS.md` 的 `## s10x` 段落與新版不同或不存在的 repo。update 提示你到這些 repo 執行 `s10x init`。有這種 repo 時，update 也印出一段給 coding agent 的提示。提示列出這些 repo。提示也指向這次更新的 marketplace clone 裡的[遷移說明](./migrating.zh-TW.md)。遷移說明寫著 agent 的步驟。
4. 在執行過 init 的 repo 裡執行時，最後執行 `s10x doctor`。
