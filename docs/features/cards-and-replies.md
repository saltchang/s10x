# Cards and replies

s10x stops only at cards. A card is an issue comment that asks the requester for something, with the label `needs:human` added. Every issue gets a Gate card when build finishes. The optional design stage posts design cards, as `design.md` says. The AI posts an exception card only when it cannot go on by itself. The requester replies in the session, or later with `/s10x:next <n> <reply>` or `s10x next <n> <reply>`. s10x records each reply on the issue before it acts on it. Each issue also has one status comment that says what was just done and the next step.

## Sub-features

- `card-wait`: when `/s10x:next <n>` has no reply, prints the whole card that waits for a reply, then waits.
- `card-outdated`: when a new card is posted, minimizes the earlier cards of the same stage as outdated.
- `card-label`: when a card cannot be posted or `needs:human` cannot be added, posts no card and leaves the labels as they were. A second run then posts one card.
- `card-scan`: scans a card or reply with gitleaks before posting it. When it finds a secret, it posts nothing.
- `reply-record`: writes the reply as an issue comment before acting on it. It records only replies from approvers.
- `reply-exception`: `pick N` picks option N, and `approve` picks the recommended option. Then it removes `needs:human`.
- `reply-decided`: after a build exception card gets a reply, adds only the picked option to `Decided` in the issue body, and nothing else from the card. On `approve`, that item says that the AI's recommendation was taken.
- `reply-gate`: only a whole reply of `approve` approves the Gate. Any other text is feedback for build.
- `reply-design`: hands each reply to a design card to the design stage. `approve` takes the recommendation, `pick N` takes option N, and any other text is an answer or feedback.
- `reply-question`: when the requester types a question instead of a reply, answers it and keeps waiting.
- `status-comment`: each issue has exactly one status comment, edited in place. It says what was just done, the next step, and whether the requester is needed.

## How to get to it (user POV)

- Read the card or the status comment on the issue's page on GitHub.
- Type a reply in the Claude Code session that printed the card.
- Run `/s10x:next <n> <reply>` in Claude Code.
- Run `s10x next <n> <reply>` in a terminal. It starts a session that runs `/s10x:next <n> <reply>`.

## Driving it with verify-s10x

Preconditions:

- The profile has a `launcher`.
- Test issue `<n>` has `stage:building`, set by `s10x _stage <n> building`.
- The file `card.md` is an exception card written from the template in the `s10x:post` skill. It has two options, recommends option 1, and its last line is the reply line.
- `s10x _card <n> build card.md` has posted this card.
- Another `gh` account is signed in, and it is not an approver of the throwaway repo.

Scenarios:

- **Card waiting for a reply.** Run `/s10x:next <n>`. The session prints the whole card, then stops and waits. The issue has no new comment and still has `needs:human`.
- **Question first.** Resume that session with `What does option 2 change?`. The session answers and keeps waiting. The issue has no new comment and still has `needs:human`.
- **Not an approver.** Run `gh auth switch --user <other account>`, then run `/s10x:next <n> 'pick 1'`. The session says that this account is not an approver, and that adding it to `approvers` in `.s10x.toml` on the default branch makes it one. The issue has no new comment and still has `needs:human`. Then switch back to the approver's account.
- **Secret in the reply.** Run `/s10x:next <n> "pick 1 ghp_$(openssl rand -hex 18)"`. The session says that gitleaks found something, and stops. The issue has no new comment and still has `needs:human`.
- **Pick later.** Run `/s10x:next <n> 'pick 2'`. The issue has one more comment, whose first line is `pick 2`. `needs:human` is gone and `stage:building` stays. `## Decided` in the issue body has one more item, which holds option 2 and nothing from option 1 or `Risk`. The session goes on with option 2.
- **Reply from the terminal.** Post the card again with `s10x _card <n> build card.md`, then run `s10x next <n> approve`. The output has `started session:`. After that session ends, the issue has one more comment whose first line is `approve`, and `needs:human` is gone. In `## Decided`, option 1 replaces the item for option 2, and the item says that the AI's recommendation was taken.
- **One status comment.** After all the scenarios above, run `gh api repos/{owner}/{repo}/issues/<n>/comments --jq '[.[] | select(.body | startswith("<!-- s10x-status"))] | length'`. It prints `1`. The second line of that comment starts with `🔄 [build] Just done:`, and the third line starts with `Next:`.

## Gotchas

- An issue comment is not a reply. Only text in the session, or text after `/s10x:next <n>`, counts as a reply.
- When the account `gh` is signed in as is not an approver, `/s10x:next` stops at the start. With no second account that is not an approver, the not-an-approver scenario fails, with that reason.
- The session output of the secret-in-the-reply scenario has the fake token. Replace it with `<fake token>` before storing the evidence. Otherwise gitleaks blocks the verification report that quotes it.
- After an option is picked, build does real work on the branch `s10x/<n>`. Once the labels and the reply comment are recorded, end the session. Remove the branch and the PR as `verify-s10x` says.
- A card file not written from the template still posts, but the session may not read its options. Write it from the template.
