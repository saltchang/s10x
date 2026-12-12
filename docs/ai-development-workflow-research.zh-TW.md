# 輕量 AI 開發流程：一手來源研究筆記

[English](ai-development-workflow-research.md)

> 這是設計前的研究筆記；跟方案不一致的地方，以 [ai-dev-workflow.zh-TW.md](ai-dev-workflow.zh-TW.md) 為準。

查核日期：2026-10-29。以下「建議」是根據來源推導的流程設計，不代表工具本身保證品質。

## 1. Artifact 與狀態：維持一條主線

| 用途 | 建議的唯一主要載體 | 一手來源與界線 |
| --- | --- | --- |
| 待辦、問題、故事與里程碑 | GitHub Issue；較大的故事用 sub-issue，發行目標用 milestone | [GitHub sub-issues](https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/browsing-sub-issues)、[milestones](https://docs.github.com/en/issues/using-labels-and-milestones-to-track-work/about-milestones)。這些是追蹤關係，並不替代需求文件。 |
| 變更提案、行為規格、技術設計、實作工作 | 現有 OpenSpec 的 `proposal.md`、`specs/`、`design.md`、`tasks.md` | [OpenSpec quickstart](https://openspec.dev/docs/quickstart)、[預設 schema](https://openspec.dev/docs/schemas/spec-driven)。`openspec/specs/` 表示目前系統行為；封存的 change 保留決策脈絡。 |
| UX/UI 與 prototype | 有使用者介面變更時，將連結、圖與驗收情境放在該 change 的 design 或獨立檔案，並從提案連過去 | [OpenSpec schema 可自訂 artifact 與順序](https://openspec.dev/docs/customize-schemas)。建議先用現有設計文件，只有反覆遺漏 UX/UI 證據時再新增 artifact。 |
| 實作與驗收報告 | PR 本文：變更摘要、規格連結、驗收條件與可重現的測試證據 | [GitHub PR template](https://docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/creating-a-pull-request-template-for-your-repository)、[連結 PR 與 Issue](https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/linking-a-pull-request-to-an-issue)。PR 合併到預設分支時，關閉關鍵字或手動連結可能自動關閉 issue；若要等 production 驗收才關閉，只在 PR 內以普通的 `#n` 引用，或關閉 repo 的自動關閉設定。[設定說明](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/managing-auto-closing-issues) |
| 測試報告 | CI check 顯示通過／失敗；詳報或截圖用該次 workflow artifact | [GitHub Actions artifacts](https://docs.github.com/en/actions/tutorials/store-and-share-data)。保存期限可設定；不要將每次執行的完整報告長期複製進 repo。 |

GitHub 另有可附在 issue 的 Markdown、plan、link 與 HTML **Issue artifacts**，也可由 CLI／MCP／API 管理；截至查核日仍屬 **public preview，介面可能變動**。若重視長期可攜性，建議先讓 repo 內的 OpenSpec／設計文件維持原本來源，Issue artifacts 只放連結或臨時研究材料。[GitHub Issue artifacts](https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/using-artifacts-with-issues)

OpenSpec 官方建議：若只是要加規則，先調整 `config.yaml`；只有要改文件種類、名稱或產生順序時才 fork schema。[自訂選項](https://openspec.dev/docs/customize)。這支持「先沿用現有 OpenSpec，不先導入第二套規格系統」的建議。

## 2. Human gates：在人知道預期與承擔風險的地方設關卡

建議設三種判斷，而非 20 步各簽一次：

1. **範圍／成功定義 gate**：AI 讀完 codebase 與 issue，提出目標、非目標、驗收情境、未知項；人只裁決優先順序、產品語意與不可接受的結果。OpenSpec quickstart 本身含有「proposal → human review → apply」路徑。[OpenSpec quickstart](https://openspec.dev/docs/quickstart)
2. **設計 gate（條件式）**：只在 UX/UI、公開 API、資料遷移、相容性或多個合理方案會造成不同使用者結果時，先讓人看 prototype 或決策紀錄。OpenAI 對自家開源維護流程的描述，也將架構、產品行為、推出策略等選擇留給人處理。[OpenAI OSS 維護實務](https://developers.openai.com/blog/skills-agents-sdk)
3. **發布 gate**：CI 與 AI review 過後，人的注意力集中在可見行為、失敗模式、回滾與發布範圍。GitHub 可用 required status checks 保護合併；**PR 作者不能核准自己的 PR**，所以獨立開發者不應設定「必須有人核准」作為唯一合併條件。可改用「本人確認驗收證據後執行合併」作為人類 gate，並以 required checks 強制技術檢查。環境 reviewers 可保護部署，但私人 repo 的方案支援有限。[PR 作者核准限制](https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/approving-a-pull-request-with-required-reviews)、[branch protection](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)、[deployment environments](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments)

這三個 gate 是流程建議，不是學術研究證成的最佳數目。低風險小修可合併前兩個判斷；有真實資料或不可逆變更時維持獨立決策。

## 3. Loop 銜接與工具選擇

建議每次交接只傳一個可定位的 ID：`Issue #n → OpenSpec change 名稱 → PR #n → CI run → release/deployment`。Issue 記錄預期結果與目前狀態；OpenSpec 記錄行為與設計；PR 記錄這次實作和驗證。GitHub Projects 可對 issue/PR 的開啟、關閉、合併自動更新狀態，Actions 可進一步自動化；但不應將「已合併」誤設成「已完成 production 驗收」。[Projects 內建自動化](https://docs.github.com/en/issues/planning-and-tracking-with-projects/automating-your-project/using-the-built-in-automations)、[Projects 與 Actions](https://docs.github.com/en/issues/planning-and-tracking-with-projects/automating-your-project/automating-projects-using-actions)

若需要腳本串接，先試 Codex 的非互動模式與結構化輸出；OpenAI 的範例示範「review 輸出結構化發現 → repair → 再驗證」。只有當現有 CLI／GitHub Actions 無法清楚表示狀態與中斷點時，才考慮 Codex SDK 或 Claude Agent SDK 做編排。[Codex 非互動模式](https://learn.chatgpt.com/docs/non-interactive-mode)、[OpenAI repair loop 範例](https://developers.openai.com/cookbook/examples/codex/build_iterative_repair_loops_with_codex)、[Codex SDK](https://learn.chatgpt.com/docs/codex-sdk)

## 4. 品質與效率的研究邊界

* DORA 研究指出，小批次變更是 AI 輔助開發中的重要緩衝；較小的變更較容易檢查、測試與整合。它也建議快速自動化回饋與持續整合。[DORA：小批次](https://dora.dev/capabilities/working-in-small-batches/)、[DORA：持續整合](https://dora.dev/capabilities/continuous-integration/)
* DORA 的 2025 報告將 AI 視為放大既有流程強弱的因素；因此應測量整體交付與穩定性，不能只看 AI 產碼速度。[DORA 2025 報告](https://dora.dev/research/2025/dora-report/)
* METR 的 2025 隨機對照研究，在 16 名熟悉大型開源 repo 的開發者與 246 項任務中，早期 AI 工具使完成時間增加 19%。METR 後續指出，較新的代理工具在其另一研究中呈小幅正效益，且樣本選擇與情境限制仍重要。這提醒要在自己的 repo 量測「從 issue 到通過 production 驗收」的總時間；不能把任一研究直接套到個人工作流。[METR 2025 原始研究](https://metr.org/Early_2025_AI_Experienced_OS_Devs_Study-paper.pdf)、[METR 2026 更新](https://metr.org/frontier-risk-report)
* Codex Code Review 官方說明明確將 AI review 定位為額外審查者；測試、分支保護與必要核准仍是硬性關卡。`AGENTS.md` 可放少量 repo 特有的 review 規則。[OpenAI：自訂 Code Review 規則](https://developers.openai.com/blog/custom-code-review-rules-for-codex)
* 一項 **探索性訪談研究**訪問 17 名有經驗的開發者，將人對 agent 的監督歸納成事前控制、共同規劃、執行中監看、事後審查四種。這支持在早期需求與設計階段設 gate 的方向，但樣本小，無法證明某個 gate 數量最佳。[Dhanorkar 等，2026 原始論文](https://arxiv.org/abs/2606.05391)
* 一項 **觀察性研究**分析 300 個 GitHub 開源專案的 278,790 段 code review 對話；人類審查者提供更多理解、測試及知識轉移類回饋，AI 建議的採納率較低。它支持讓 AI review 幫忙篩查、由人判斷關鍵脈絡，但不能從關聯資料推論「加人類 gate 一定提高品質」。[Zhong 等，2026 原始論文](https://arxiv.org/abs/2603.15911)

**可量測的最小儀表板（建議）：** 每個 issue 記錄端到端耗時、人介入次數、PR 重開／修正次數，以及 release 後新開的缺陷 issue 數。先觀察 10 個變更，再決定是否值得增加編排工具或 artifact。這些指標是本筆記提出的實驗方案，不是上述來源提供的標準門檻。
