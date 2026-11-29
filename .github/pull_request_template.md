## What and why

<!-- What does this change, and why? Link the issue it closes, e.g. "Closes #123". -->

## Checklist

- [ ] Every commit is signed off (`Signed-off-by:`). See the DCO section of [CONTRIBUTING.md](https://github.com/DappleAI/dapple-core/blob/main/CONTRIBUTING.md#developer-certificate-of-origin-dco).
- [ ] I've added or updated tests, or explained below why none are needed.
- [ ] `cargo fmt --all` and `cargo clippy --workspace -- -D warnings` pass locally.
- [ ] For a large change: it was discussed in an issue first.

<details>
<summary>Fixing a missing sign-off</summary>

For the last commit:

```bash
git commit --amend --signoff --no-edit
git push --force-with-lease
```

For several commits on this branch:

```bash
git fetch origin
git rebase --signoff origin/main
git push --force-with-lease
```

</details>
