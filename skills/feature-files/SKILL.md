---
name: feature-files
description: Keep the feature files under `docs/features/` in line with the app - one file per feature a user sees, with the scenarios that the repo's verification skill runs to check it. Used by build and create-verification-skill.
user-invocable: false
---

Bring the feature files under `docs/features/` in line with the app on the current branch. Run the `s10x:writing` skill and follow it.

A feature is behaviour of the product that the repo builds. A user reaches it only by running or opening that product. A file that only the repo's contributors read is not a feature. Examples are a prototype in `prototypes/`, a design document, a contribution guide and CI configuration.

A feature file describes one feature from the user's side, so that a later change can run its scenarios again. It leaves out how the code works.

## Steps

1. When the product has no feature that a user can reach yet, write no file. Report that, with the reason, and stop.
2. When `docs/features/` holds no feature file, choose the features that most users reach directly, such as a page, a command or an API resource. Choose five or fewer. Write `README.md` and one feature file for each.
3. Otherwise, find the behaviour a user sees that the branch adds, changes or removes. Update the file of each feature it touches. Write a file for a touched feature that has none. Delete the file of a feature the branch removes.
4. Leave every other feature file as it is.

## README

`docs/features/README.md` has these parts:

- an index with one line per feature file, saying what it covers;
- the state that all scenarios need, such as a test issue or a signed-in test user;
- the rules for running any scenario, such as where commands run.

## Feature file

Name the file after the feature, in kebab-case. The file has an H1 title, then one paragraph on what the feature does for the user. Then come four H2 sections, in this order:

1. `Sub-features`: a list of the feature's behaviours. Each item has an ID in backticks, then one sentence.
2. `How to get to it (user POV)`: the commands, pages or menu items where a user starts the feature.
3. `Driving it with <harness>`. `<harness>` is the name of the repo's verification skill. The section has three parts:
   1. The line `Preconditions:`, then a list of the state that the scenarios need.
   2. One line that introduces the scenarios, so that the two lists stay apart.
   3. Three to eight scenarios, one list item each, for the behaviours whose failure would cost users most. Each item has a bold name, then the user's action, the commands or steps to run as written, and the result to look for.
4. `Gotchas`: what makes a scenario fail for a reason outside the feature, and what makes it pass while the feature is broken.

For launching and driving the app, point to the verification skill and repeat nothing from it. A scenario keeps its full expected result, even when the app does not reach it yet. When a precondition can be missing, say under `Gotchas` that the scenario then fails, with that reason.
