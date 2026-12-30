# 決策與 roadmap

[English](decisions.md)

這份文件只放程式碼和 skill 說不出來的內容：核心原則、決策與理由、已知限制、roadmap。[feature file](features/README.md) 說明 s10x 做什麼。[設定](configuration.zh-TW.md)說明 s10x 的設定。設計背後的研究在[研究筆記](ai-development-workflow-research.zh-TW.md)。

## 核心原則

目標：你隨時能在 3 秒內知道有沒有事情需要你。

1. **只把正常路徑做好。** 遇到異常狀況時，AI 停下來用卡片問你。s10x 不為每種狀況各寫一條規則。
2. **不先寫規格。** issue 就是需求，程式的設計直接寫成它的結構。經過設計階段之後，開發階段仍然如此：核准的 prototype 說明產品的外觀與行為，不說明怎麼開發。
3. **狀態只放在 issue 和 repo 上。** 產出不會只留在 AI 對話裡或某一台機器上，所以換機器、換 session 都能繼續進行。例外是報告與報告截圖以外的驗證證據，因為它們只用來驗收一次變更。
4. **你看結果，不看程式碼。** 開發只有一個固定的停頓：驗收做完的結果。選用的設計階段有自己的卡片，因為你要操作 prototype 才能決定。
5. **你讀卡片，不讀 AI 的對話紀錄。**
6. **核心不綁環境。** 跟機器、工具或組織有關的設定放在設定檔。
7. **給人讀的文字依同一套寫作原則撰寫。**

## 決策

### Issue 與階段

- **一張 issue 對應一條 branch、一個 PR，不建立 sub-issue，每個階段最多一次 Gate。** 設計 Gate 驗收 prototype，build 的 Gate 驗收做完的結果。你每次驗收的都是整張 issue。
- **`create-issue` 不請你確認完成條件。** 明確的請求只會多等一次確認。issue 會標示 AI 加上的每個完成條件，你可以事後檢查。
- **session 被壓縮後，AI 交接給新的 session。** 壓縮後，AI 容易忘記先前的決定、不再遵守規則，回覆語言也會偏離設定。
- **做完的 session 保持開著。** 你可以回頭看 AI 做了什麼。
- **AI 就地更新同一則狀態留言。** 每次更新都發新留言時，你每次都會收到通知。
- **測試的變更由程式計算，不由 AI 計算。** 變更的作者不回報自己改了哪些測試。
- **CI 會在 pull request 上執行、而且不受變更影響的測試，不在本機執行。** build 在貼出 Gate 卡片前會等 CI 完成，在本機執行只是重複。
- **build 先在本機工作，CI 是合併前的最後檢查。** 透過 CI 修正問題時，每次修正都要多執行一次 CI、多等一次。
- **build 只修正它能重現、而且會阻擋合併的問題。** 這些問題是沒有達成的完成條件、損壞的既有行為，以及資料、安全性或發布的風險。build 列出其他每個問題，由你決定，因為全部修正可能比變更本身更花時間。
- **一次完整審查涵蓋整個變更，之後的審查只涵蓋後來的變更。** 小修正很少弄壞它沒有碰到的部分，所以再做一次完整審查的成本高於它找到的問題。涉及登入、已儲存的資料或 migration 的 issue 不多做完整審查，因為那一次完整審查已經把這些風險列為阻擋問題。
- **上線時，預設 branch 上其他還沒發布的變更一起上線，AI 不另外問你。** 一次 release 不能只挑一張 issue 的變更，而且你已經驗收過其他變更。先前上線失敗留下的變更是例外。
- **套件更新不經過 s10x。** 套件更新交給 Dependabot 或 Renovate。

### 設計

- **設計階段是選用的。** 大部分的變更沿用產品已有的做法，為它們做 prototype 只會多等一次。只有你要看過或操作過才能決定時，s10x 才建議先設計，例如新的頁面或不同的步驟順序。變更的大小不是依據。
- **設計的成果是你核准的標準，不是規格。** issue 記錄目標、範圍與決定。s10x 不另外寫 PRD、UX Spec 或交接文件，因為同一個決定有兩個來源時，內容會漸漸不一致。
- **核准的設計是一個 commit，由 issue 記錄。** 刪除 branch 後，pull request 仍然保留這個 commit，所以任何 clone 之後都能打開這份設計。
- **預設 branch 的 `prototypes/` 只放已核准但還沒開發的設計。** 開發時刪除已完成的頁面。決定不開發的設計也刪除。上線後以產品本身為準，沒有人需要同步 prototype。
- **AI 從不自行更改核准的設計。** 它用例外卡問你，issue 記錄你同意的內容。你隨時可以回到設計階段。
- **產品不沿用 prototype 的程式碼。** 這些程式碼與假資料只需要呈現設計。

### Session

- **s10x 不實作 launcher。** 互動式 session 需要終端機，而每個人提供終端機的方式不同。
- **指令範本只填入 s10x 自己產生的值。** issue 或回覆的文字放進 shell 指令時，可能會被當成指令執行。
- **s10x 不設定 AI 工具的權限。** AI 工具自己的設定管理權限。
- **你自己啟動的 session 不計入 `max_sessions`。** 你已經決定要啟動它。

### Run

- **帶目標的 run 要明確指定模型與 effort。** Claude Code 的預設值可能隨更新改變，在很長的 run 途中也一樣。
- **issue 等你時，run 保持開著。** 等待不使用 token。
- **orchestrator 可以回覆的卡片種類在 run 途中不變。** orchestrator 用你的帳號發文，所以 s10x 分不出是它改的還是你改的。

### Prototype

- **prototype 的每個頁面都做成一個包含所有內容的 HTML 檔，預覽與匯出都一樣。** 有些分享服務以 CSP sandbox 提供頁面，這時頁面不能從自己的伺服器載入 script 與字型。只有一種產生頁面的方式，也讓匯出的結果與預覽相同。
- **頁面不知道 Protozero 的存在。** 頁面從網址讀取狀態，並以檔名連到其他頁面。沒有 Protozero 時，產品 repo 仍可保留它的 prototype。
- **CLI 內含引擎，並把引擎安裝在 repo 之外。** 產品 repo 可以使用任何語言，也不需要 `package.json`。

### 安全

- **issue 留言一律不算回覆。** AI 使用你的帳號，所以它可能貼出假冒你的留言。
- **核准者名單只從預設 branch 讀取。** 否則 PR 可以加入自己的核准者。
- **部署和 rollback 只在 CI 執行。** AI 只觸發它們並讀取結果，所以 AI 的環境不需要能寫入正式環境的憑證。不要給它這種憑證。
- **profile 不放憑證。** 這樣你可以把 profile 放進 dotfiles 同步。推播 webhook 的網址也算憑證，所以放在獨立的檔案。排程指令用的憑證放在只有你能讀的檔案，不要放進 dotfiles。
- **推播只讀 issue。** 它的 token 只需要讀取權限。兩台機器不小心都推播時，最多就是重複通知。

## 已知限制

- **只回一句「核准」，很容易變成沒有檢查就核准。** s10x 分不出這兩種核准。
- **規則越多，AI 越不照做。**
- **s10x 看不到其他機器上的 session。** 兩台機器可能同時做同一張 issue。commit 衝突時，git 會拒絕後到的 push，但兩邊都可能貼卡。同一個 repo 的 `s10x triage` 只在一台機器上排程。
- **`needs:human` 不說明由誰處理 issue。** 多人使用同一個 repo 時，你們要自己約定。
- **s10x 沒有在只能用公司內部模型的 AI 工具上驗證過。** 這類工具能不能載入 skill，目前不知道。
- **session 異常終止時不會馬上通知你。** 超過 `stale_hours` 後，`s10x inbox` 才把 issue 列為卡住。session 在部署之後、smoke test 之前終止時，s10x 不會發現服務故障。請用你自己的 CI 排程 workflow 監控已部署的服務。
- **`s10x triage` 可能判斷錯誤。** 排程執行之前，先用 `s10x triage --dry-run <issue>...` 判斷過去的 issue，跟你當時的做法比較。
- **`s10x triage` 不移除它加上的 blocked by 關係。** 判斷結果改變時，你在 GitHub 上自己移除。
- **做完的 session 會占用記憶體，直到 s10x 結束它。**
- **交付報告上傳的截圖無法收回。** 請在 Gate 檢查截圖，公開 repo 上尤其要檢查。
- **worktree 放在 repo 裡。** AI 在 worktree 工作時，也會讀到主目錄的 `CLAUDE.md` 和 `AGENTS.md`。issue 正在改這些檔時，AI 會同時看到新舊兩版。
- **Gate 能防止流程出錯，防止不了被劫持的 AI。** build 與 ship 會略過核准者以外的帳號在 issue 上寫的內容。prompt injection 仍然可能經由其他內容（例如 repo 裡的檔案）進到 AI。session 使用你帳號的 token，所以這時 AI 可以假冒你的回覆或直接 merge。分支保護防止不了，因為 AI 和你用同一個帳號。根本解法是 roadmap 列出的身份分離。
- **s10x 不限制 session 的 token 能存取什麼。** 要減少 AI 被劫持時的損害，請使用只能存取你工作所在 repo 的 token。
- **CI 只保留一個等候中的上線。** 一次上線正在執行、一次在等候時再觸發，CI 會取消等候中的那一次。被取消的上線，它的 ship 階段會看到 `cancelled`。它的變更有沒有跟著下一次上線，沒有實測。實測紀錄在[設定](configuration.zh-TW.md#ci-如何排隊上線)。

## Roadmap

這些項目沒有先後順序，也沒有日期：

- GitLab，包含 `glab` 與 GitLab CI。
- Codex：plugin、用 Codex 啟動 session，以及實測它能不能在不跳過權限詢問的情況下操作 git。Codex 的 session 不支援 Remote Control。
- Jira、Notion，以及 Backlog.md 這類 local tracker。
- 一台機器有多個 profile，例如個人和工作各一個。
- 阻止兩台機器做同一張 issue。
- 在不屬於 run 的 session，AI 結束前檢查有沒有留下狀態。
- 你回覆了 issue、但沒有 session 繼續做時，inbox 列出這張 issue。
- 貼卡後太快核准時，把核准標成未驗證。
- 額度管理與本機健康檢查排程。
- 交叉 review：Claude 寫的給 Codex 審，反過來也一樣。
- Claude Code 雲端 session（它不能完整使用 `gh`），以及不支援 plugin 的 AI 工具。
- 身份分離：AI 改用沒有核准權限的帳號，你直接在 issue 上回覆核准。
