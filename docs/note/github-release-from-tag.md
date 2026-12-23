# GitHub Release text from an annotated tag

What goes wrong when a tag-triggered GitHub Actions workflow uses the tag's message as the
Release text. Each lesson has a **Proposed** line until a skill takes it in.

## Lessons

### 1. `actions/checkout` before v6.0.2 replaces the annotated tag with its commit

On a tag push, checkout v4 and v5 fetch `+<commit sha>:refs/tags/<tag>`. The local tag then points
straight at the commit, so `git tag -l --format='%(contents)' <tag>` prints the commit message.
Nothing fails: the command succeeds and its output is not empty, so a fallback for an empty message
never runs. `fetch-depth: 0` does not help, because the overwrite comes after the full fetch.

Either of these keeps the notes:

- Use `actions/checkout` v6.0.2 or later. Its changelog says "preserve annotations"
  ([PR 2356](https://github.com/actions/checkout/pull/2356)), and its source fetches the tag ref
  itself. Not run here.
- Fetch the tag again before reading it. This works with any version, and is what wedi does:

  ```bash
  git fetch --force origin "refs/tags/$TAG_NAME:refs/tags/$TAG_NAME"
  ```

To check a tag in the runner or a clone: `git cat-file -t <tag>` prints `tag` when it is annotated
and `commit` when the notes are lost.

**Proposed** → `create-release-workflow`, §Release Metadata: "annotated tag message as preamble"
should name one of the two ways above. The checkout example in `references/version-gate.md` uses
`@v5`, which has the problem if copied into the publish job.

### 2. A green release run does not show that the Release page is right

The run was green for two releases while the page carried the wrong text. Read the published page
after the run:

```bash
gh release view <tag> --json body,assets --jq '.body, .assets[].name'
```

If the text is wrong, correct it with `gh release edit <tag> --notes-file <file>`. The tag does not
need to move.

**Proposed** → `git-workflow`, release step 7 (auto-release): it gives the Actions link and stops.
Add waiting for the run, then comparing the page's text and files with the tag's notes.

## Cases

- 2026-12-23, wedi: the pages of v0.10.1 and v0.10.2 showed `chore: release vX.Y.Z` instead of the
  tag's notes. The cause was found in the log of the v0.10.2 run and repeated in a fresh clone
  (BACKLOG B36). The next release is the first real run of the fix.
