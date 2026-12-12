---
name: writing
description: Writing rules for every s10x output a person reads - issues, feature files, PR titles and descriptions, cards, and the docs, commit messages and code comments the AI writes in a repo. Holds the s10x Controlled Language principles. Used by the other s10x skills.
user-invocable: false
---

Follow these rules for everything an s10x skill writes for a person:

- issues
- the feature files under `docs/features/`
- PR titles and descriptions, including the delivery report
- Gate cards and exception cards, including their questions
- other text in the repo: the docs, commit messages and code comments the AI writes in a repo, other than the outputs above

These rules do not apply to `review` reports, which only the AI reads.

## Controlled Language

Controlled Language limits sentence patterns and words so that a text has only one reading. s10x writes every text above by these principles:

- Write one instruction or one fact per sentence. Steps of one action that happen in order count as one fact and can share a sentence. Split two independent things into two sentences.
- Put conditions before the action. Turn more than two conditions into a list, also in a scenario in a feature file.
- Write in the active voice, naming who acts.
- Call each concept by one name across the repo, and repeat that name.
- Write full sentences. Use words instead of symbols: write "at least", not `≥`; write "or", not `/`.

## All text

- Write in the language you use with the requester.
- Cut unneeded information, not words. Say each point once.
- Write in a written register and choose the precise, plain word, such as "use", not "leverage". Keep a technical term in its original language when a translation would read looser.
- Leave out machine details, including in command output: write paths relative to the repo root, and remove host names, internal addresses and local account names.
- State actions, or the result once done, without the reasoning behind them. Keep a reason only for a decision that came out of weighing options, and one sentence after a recommended answer.
- Name the mechanism or the number instead of a vague claim such as "greatly improves". Leave out stock phrases, inflated adjectives and adverbs, metaphors, lists forced into threes, and sentences that could appear unchanged in another project's docs.

Two rules above change for other text in the repo:

- Instead of the language you use with the requester, use the language the repo's instructions set. When they set none, use the language that text of the same kind in the repo already uses.
- You may state the reason behind an action.

Except for leaving out machine details, the rules in this skill do not apply to the following, which stay verbatim:

- command and script output, and commands
- links
- H2 (`##`) section headings in issues, PR descriptions and feature files, and the `Preconditions:` line in feature files, which stay in English

Templates are translated. Write their labels, placeholders, sentence patterns and reply keywords, such as `approve` or `pick`, in the requester's language. A reply keyword is not a command, so translate it too.
