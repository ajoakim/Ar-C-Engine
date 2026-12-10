---
name: ci-watch
description: Wait for the latest GitHub Actions run on master, report failing jobs, and only then allow pushing more commits.
disable-model-invocation: true
---
1. `gh run list --limit 1 --json databaseId,headSha,status,conclusion`.
2. If in progress, wait with a background `until [ "$(gh run list --limit 1 --json status -q '.[0].status')" = completed ]; do sleep 30; done` (a push cancels the running CI, so do not push meanwhile).
3. If it failed, run the `ci-triage` agent on that run id, fix the cause, run fmt/clippy/tests locally, push once.
4. Report the head sha and the conclusion.
