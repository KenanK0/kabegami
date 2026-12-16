# Releasing

1. Set the same version in `Cargo.toml`, `package.json` and `src-tauri/tauri.conf.json`, run
   `cargo check` and `npm install` so the lock files follow, and commit.
2. Tag it `v<version>` and push the tag.
3. The [release workflow](../.github/workflows/release.yml) tests, builds and signs the Windows
   installer and the Mac app, installs them on a clean Windows and a clean Mac, then **drafts** a
   release.
4. Read the draft, try its installer, and publish it. Installed apps find it within a day.

A version that was published must not be replaced: release the next one.

## The update key

Kabegami only installs an update signed with its private key (made by `tauri signer generate`; the
public half is in `src-tauri/tauri.conf.json`). This is neither Windows' code signing nor Apple's. The same key is for both systems.

- The private key is **never in the repository**. The workflow reads it from two secrets:
  `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
- It is made once, in a terminal, with a password that only its owner knows:

  ```powershell
  npx tauri signer generate -w "$env:USERPROFILE\.tauri\kabegami-release.key"
  Get-Content -Raw "$env:USERPROFILE\.tauri\kabegami-release.key" | gh secret set TAURI_SIGNING_PRIVATE_KEY
  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD   # asks for it
  ```

  Then the content of `kabegami-release.key.pub` goes in `pubkey`, in `src-tauri/tauri.conf.json`.
  **After the first release, the key must not change**: installed apps only trust the old one.
- **Keep a copy of it somewhere safe.** If it is lost, no installed app can be updated any more:
  everyone has to install again by hand. If it leaks, anyone who can publish a release can send
  their own program to every user.

## Code signing

Without it, Windows warns that the publisher is unknown. The plan is
[SignPath Foundation](https://signpath.org), free for open source. It needs a public project that
was already released, MFA for everyone who can push, and a "Code signing policy" section in the
README. Add that section when the project is accepted, not before.

The Mac app is signed "ad hoc": that satisfies Apple silicon, not Gatekeeper, so users have to allow
it by hand. Doing better takes an Apple Developer account ($99 a year).
