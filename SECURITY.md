# Security policy

[繁體中文](SECURITY.zh-TW.md)

## Report a vulnerability

Report a security problem privately. Never report it in a public issue, pull request or discussion.

1. Open the repo's **Security** tab on GitHub.
2. Select **Report a vulnerability**.
3. Describe the problem, the steps that reproduce it and the version of s10x you use.

GitHub shows the report only to you and the maintainers. A maintainer replies in the report.

## Supported versions

The maintainers fix security problems in the newest stable version only. `s10x update` installs it.

## Scope

Report problems in the `s10x` CLI, the s10x plugin's skills and hooks, `install.sh` and the repo's GitHub Actions workflows. Examples:

- s10x posts a secret to GitHub without a gitleaks scan.
- s10x accepts a reply or a card from an account that is not an approver.
- Text in an issue makes a session run a command that the requester did not ask for.

`docs/ai-dev-workflow.md` lists known limits under "Known limits". A known limit is not a vulnerability.
