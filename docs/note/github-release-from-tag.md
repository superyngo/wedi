# GitHub Release text from an annotated tag

What goes wrong when a tag-triggered GitHub Actions workflow uses the tag's message as the
Release text, and when the tag is put on the wrong commit. Each lesson has a **Proposed** line until a skill takes it in,
then an **Absorbed** line.

## Lessons

### 1. `actions/checkout` before v6.0.2 replaces the annotated tag with its commit

On a tag push, checkout v4 and v5 without a `ref:` input fetch `+<commit sha>:refs/tags/<tag>`. The
local tag then points straight at the commit, so `git tag -l --format='%(contents)' <tag>` prints the
commit message. Nothing fails: the command succeeds and its output is not empty, so a fallback for an empty message
never runs. `fetch-depth: 0` does not help, because the overwrite comes after the full fetch.

Any of these keeps the notes:

- Use `actions/checkout` v6.0.2 or later. Its changelog says "preserve annotations"
  ([PR 2356](https://github.com/actions/checkout/pull/2356)), and its source fetches the tag ref
  itself. Not run here.
- Fetch the tag again before reading it. This works with any version, and is what wedi does:

  ```bash
  git fetch --force origin "refs/tags/$TAG_NAME:refs/tags/$TAG_NAME"
  ```

- Set `ref: ${{ github.ref }}` on the checkout step, with `fetch-depth: 0`. Checkout then has no commit
  to compare and leaves the tag alone. Seen in the release runs of three other repos on v4 and v5.

To check a tag in the runner or a clone: `git cat-file -t <tag>` prints `tag` when it is annotated
and `commit` when the notes are lost.

**Absorbed** 2026-12-23 → `create-release-workflow` 1.2.0, `references/release-notes.md`: the publish
job fetches the tag again. The skill keeps `@v5` in `version-gate.md`, whose job reads no tag message.

### 2. A green release run does not show that the Release page is right

The run was green for two releases while the page carried the wrong text. Read the published page
after the run:

```bash
gh release view <tag> --json body,assets --jq '.body, .assets[].name'
```

If the text is wrong, correct it with `gh release edit <tag> --notes-file <file>`. The tag does not
need to move.

**Absorbed** 2026-12-23 → `git-workflow` 1.1.0, release step 7.

### 3. `git tag -a` drops lines that start with `#`

With `-m` or `-F`, git treats such lines as comments, so `### Added` or `#42 fixed` vanish from the
tag's message, and from the Release page built on it. Keep them with:

```bash
git tag -a <tag> --cleanup=whitespace -F <file>
```

**Absorbed** 2026-12-23 → `git-workflow` 1.1.0, release step 5.

### 4. Tag the release commit by its ID, after it exists, and check the version in that commit

The commit of a version bump and the script that tags it were started together. The script stored
`HEAD` before the commit had landed, then checked the commit subject with a second read of `HEAD`,
which by then was the new commit. The check passed and the tag went on the parent. The published
binaries of v0.11.0 reported `wedi 0.10.2`, and only a further release (v0.11.1) fixed that. The same
release commit also left out `Cargo.lock`, which the build had rewritten (BACKLOG B49).

So: tag in a step that starts after the commit has succeeded; read the commit ID once and check and
tag that same ID; before tagging, require a clean tree and read the version from the commit itself
(`git show <id>:Cargo.toml`, and the lockfile), not from the working tree.

- Sent (2026-12-25) → git-workflow: in release mode R.5, commit and tag become separate steps, with a clean tree and the version read from the tagged commit, lockfile included

## Cases

- 2026-12-23, wedi: the pages of v0.10.1 and v0.10.2 showed `chore: release vX.Y.Z` instead of the
  tag's notes. The cause was found in the log of the v0.10.2 run and repeated in a fresh clone
  (BACKLOG B36). The next release is the first real run of the fix.
- 2026-12-23, wedi: lesson 4, the v0.11.0 tag (BACKLOG B49, commits `b8b34e7`, `82dd42f`, `1b8c352`).
