# Releasing

1. Set the same version in `Cargo.toml`, `package.json` and `src-tauri/tauri.conf.json`, run
   `cargo check` and `npm install` so the lock files follow, and commit.
2. Tag it `v<version>` and push the tag.
3. The [release workflow](../.github/workflows/release.yml) tests, builds and signs the installer,
   installs it on a clean Windows, then **drafts** a release.
4. Read the draft, try its installer, and publish it. Installed apps find it within a day.

A version that was published must not be replaced: release the next one.

## The update key

Kabegami only installs an update signed with its private key (made by `tauri signer generate`; the
public half is in `src-tauri/tauri.conf.json`). This is not Windows' code signing.

- The private key is **never in the repository**. The workflow reads it from two secrets:
  `TAURI_SIGNING_PRIVATE_KEY`, and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if it has a password.
- **Keep a copy of it somewhere safe.** If it is lost, no installed app can be updated any more:
  everyone has to install again by hand. If it leaks, anyone who can publish a release can send
  their own program to every user.

## Code signing

Without it, Windows warns that the publisher is unknown. The plan is
[SignPath Foundation](https://signpath.org), free for open source. It needs a public project that
was already released, MFA for everyone who can push, and a "Code signing policy" section in the
README. Add that section when the project is accepted, not before.
