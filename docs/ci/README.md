# GitHub Actions CI

`github-actions-ci.yml` in this directory is the workflow that runs the test suite in CI. It is not
at `.github/workflows/ci.yml` because the GitHub App that made this commit does not hold the
`workflows` permission, and GitHub refuses any push or API write that creates a workflow file
without it:

```
! [remote rejected] feat/improve-learner-and-ci -> feat/improve-learner-and-ci
  (refusing to allow a GitHub App to create or update workflow `.github/workflows/ci.yml`
   without `workflows` permission)
error: failed to push some refs to 'https://github.com/asmond-lab/ord-lab.git'
```

## Installing it

Copy it into place on `main` (or on the branch of this pull request) and commit:

```
mkdir -p .github/workflows
git mv docs/ci/github-actions-ci.yml .github/workflows/ci.yml   # or: cp, then delete the copy here
git commit -m "Run the workspace test suite in CI"
git push
```

The same edit can be made in the GitHub web UI ("Add file → Create new file", name
`.github/workflows/ci.yml`, paste this file). Either way needs an account that may write workflows;
alternatively grant the Pickle GitHub App the **Workflows** permission on
<https://github.com/apps/pickle/installations/new> and this run can be repeated as-is.

## What it runs

`cargo test --workspace --locked --no-fail-fast` from `rust/`, on the `rust-toolchain.toml` pin
(1.93.1). The map unpack it needs is committed (`waves/ordr-2331-rules/unpack`), so the corpus
dependent tests run rather than skipping.
