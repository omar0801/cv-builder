# Developing CV Builder

The code is in `app/`: the back end in `app/src-tauri/src` (Rust), the interface in `app/ui` (HTML, CSS and JavaScript).

1. **Install Rust** (rustup), and on Windows the Visual Studio C++ build tools (or MinGW from WinLibs).
2. **Fetch the engines** into `vendor/` (each download is checked against its published SHA-256):
   ```bash
   scripts/fetch-engines.sh            # this machine; or name a target: windows-x86_64, macos-arm64, macos-x86_64
   ```
   On Windows, run it in Git Bash.
3. **Run the app**, with `CVB_ROOT` pointing at this folder so it finds `vendor/` and keeps its data here (gitignored) instead of in Documents:
   ```bash
   cd app/src-tauri
   CVB_ROOT="$PWD/../.." cargo run
   ```
4. **Or try the interface in a browser:** `cargo run --features devserver --bin devserver` in `app/src-tauri`, then open http://127.0.0.1:5180/. Add `?demo=review` (or `import`, `import-chat`, `more`, `template`, `done`, `job`, `match`, `docs`, `history`, `material`) to see a step with sample data.

**Tests:** `cargo test` in `app/src-tauri`. With `CVB_ROOT` set, `tests/end_to_end.rs` reads the sample CV and typesets a real CV and cover letter, and `tests/templates.rs` typesets every template and runs the ATS check. `tests/live.rs` calls Claude and only runs when asked (`cargo test -- --ignored`, with a key set).

**Notes**
- The CV templates live in `app/src-tauri/src/compose.rs`, except Technical, which is in `technical.rs`. To remake the template pictures in Setup, run `tests/templates.rs` with `CVB_THUMBS` set to a folder, then copy the PNGs into `app/ui/tpl/`.
- `tests/fixtures/sample-cv-nurse.pdf` is a fictional CV for tests and demos.
- The README pictures are in `assets/readme/` and show made-up people only.
- The app icons are in `app/src-tauri/icons`. Their masters are drawn in HTML in `assets/icon-src/`.
- LaTeX engine order: the bundled Tectonic, then `pdflatex` on PATH, then `tectonic` on PATH. Set `CVBUILDER_TEX_ENGINE=pdflatex` or `=tectonic` to force one.
- Set `ANTHROPIC_API_KEY` to use a key without saving it in the app. Set `CVB_NO_KEY=1` when testing on a computer with a saved Claude API key: the app then never touches the key, so a test cannot spend credit.
- `cv-builder --self-test` checks a built app can find its engines, typeset a sample CV and read it back. It prints the result and writes `self-test.txt` in the current folder.

## Releasing

`.github/workflows/release.yml` builds and tests the Windows installer (Tauri's NSIS installer; `app/src-tauri/installer/hooks.nsh` removes a 1.0 or 2.0 install) and both Mac disk images on GitHub's machines. It installs the Windows build and runs the self-test on each app. Pull requests build everything without publishing.

To release, set `version` in `app/src-tauri/tauri.conf.json` and `Cargo.toml`, add the notes as `.github/release-notes/v<version>.md`, merge, then tag:

```bash
git tag v<version>
git push origin v<version>
```

The workflow creates a draft release with the installers, the notes and `latest.json`, to check and publish on the Releases page. Publishing it is what makes installed apps offer the update: they read `latest.json` from the newest published release.

**Update signing key.** Updates are signed with a private key kept in the repository secret `TAURI_SIGNING_PRIVATE_KEY`; its public half is `plugins.updater.pubkey` in `tauri.conf.json`. Installed apps accept only updates signed with that key, so keep a backup of the private key: without it, installed copies cannot be updated.
