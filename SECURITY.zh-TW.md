# 安全政策

[English](SECURITY.md)

## 回報安全問題

請私下回報安全問題。不要在公開的 issue、pull request 或 discussion 回報。

1. 在 GitHub 打開這個 repo 的 **Security** 分頁。
2. 選 **Report a vulnerability**。
3. 寫出問題、重現的步驟，以及你用的 s10x 版本。

GitHub 只讓你和維護者看到這份回報。維護者在回報裡回覆你。

## 支援的版本

維護者只在最新的 stable 版本修安全問題。`s10x update` 會安裝這個版本。

## 範圍

請回報 `s10x` CLI、s10x plugin 的 skill 與 hook、`install.sh`，以及 repo 的 GitHub Actions workflow 的問題。例如：

- s10x 沒有用 gitleaks 掃描，就把 secret 貼到 GitHub。
- s10x 接受了不是核准者的帳號的回覆或卡片。
- issue 裡的文字讓 session 執行了需求者沒有要求的指令。

`docs/ai-dev-workflow.zh-TW.md` 的「已知限制」列出已知的限制。已知的限制不算安全問題。
