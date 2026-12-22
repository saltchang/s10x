# 貢獻指南

[English](CONTRIBUTING.md)

s10x 是一個附帶 CLI 的 Claude Code plugin。repo 根目錄有 `.claude-plugin/plugin.json`。每個 skill 是 `skills/<名稱>/SKILL.md`。請先安裝 README 的[需求](README.zh-TW.md#需求)列出的工具。所有參與的人都遵守[行為準則](CODE_OF_CONDUCT.zh-TW.md)。有問題時，見 [SUPPORT.zh-TW.md](SUPPORT.zh-TW.md)。

## 設定測試 repo

測試 skill 時會開 issue 與 pull request，也可能 merge。只對專門用來測試的 repo 測試，不要對這個 repo 測試。

1. 在 GitHub 上建立一個測試 repo。這個 repo 的 fork 或一個新 repo 都可以，公開或私人都可以。GitHub 不讓這個 repo 的擁有者 fork 到同一個帳號，所以擁有者改建一個新 repo。
2. 在測試 repo 的設定裡開啟 Issues。fork 預設關閉 Issues。
3. 在你這個 repo 的 clone 裡，把測試 repo 寫進本機的 git 設定：

   ```sh
   git config s10x.testRepo <擁有者>/<repo>
   ```

這樣不會改變 clone 裡 `gh` 的預設 repo，所以在 clone 裡執行的 `gh` 指令仍然送到這個 repo。驗證 skill `.claude/skills/verify-s10x/SKILL.md` 會確認 `s10x.testRepo` 指向這個 repo 以外的 repo，只在那裡開測試 issue。

## 執行測試

`cli/` 裡的 `s10x` CLI 與 `checks/` 裡的 repo 檢查需要 [Rust toolchain](https://www.rust-lang.org/tools/install)。`checks/` 放規則檢查與 repo 腳本的測試。s10x 不會幫你安裝 Rust。在 repo 根目錄編譯 CLI 並執行測試：

```sh
cargo build --manifest-path cli/Cargo.toml
cargo test --manifest-path cli/Cargo.toml
cargo test --manifest-path checks/Cargo.toml
```

開 pull request 前，先執行 `git fetch origin`，再在 repo 根目錄執行所有檢查。CI 在 pull request 開啟時、每次推送到 pull request 時與每次推送到 `main` 時執行同一個腳本。另一個 workflow `pr-text` 檢查 pull request 的標題與說明，每次編輯後也會檢查。commit 訊息與 gitleaks 檢查 `origin/main..HEAD` 的 commit。推送到 `main` 時，CI 檢查 `main` 上一個最新 commit 之後的 commit，除非這次推送建立或改寫 `main`。

```sh
scripts/check.sh
```

用 rustup 安裝 Rust，rustup 會安裝 `rust-toolchain.toml` 指定的版本。另外安裝 [ShellCheck](https://github.com/koalaman/shellcheck) 0.10.0、[gitleaks](https://github.com/gitleaks/gitleaks) 8.30.1 與 [rumdl](https://github.com/rvben/rumdl) 0.3.10。`checks/` 的測試也需要 [jq](https://jqlang.org)。缺少任一個工具時，腳本會失敗。

## 測試 skill

對你改到的每個 skill，在全新的非互動 session 裡、對你的測試 repo 的 issue 執行一次。以背景指令執行 session，等它結束：

```sh
CLAUDE_CODE_DISABLE_AUTO_MEMORY=1 claude -p "/s10x:<skill> <參數>" --plugin-dir <這份 checkout> --setting-sources project,local --permission-mode bypassPermissions --output-format json
```

- session 停下來問問題時，它已經結束。用 `--resume <session_id>` 回答。
- 只改到後面的階段時，對一張已通過前面 Gate、還開著的測試 issue 附上意見，重新執行那個階段。

測試用的 issue 以 not planned 關閉。在 pull request 說明裡記錄測試 issue 與結果。

## 撰寫文件

文件、issue 與 pull request 說明用英文。給人讀的文件除了 `docs/features/`，都另有一份名為 `<名稱>.zh-TW.md` 的繁體中文版。改其中一版時，在同一個 pull request 裡改另一版。skill 與 `docs/features/` 的 feature file 只有英文版。

## 開 pull request

標題用 [Conventional Commits](https://www.conventionalcommits.org/)，例如 `fix(cli): ...`。引用 issue 時寫 `Refs #<編號>`。不要寫 `Closes` 或 `Fixes`，流程會自己關閉 issue。請填寫 pull request 範本。
