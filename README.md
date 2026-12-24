# CV Builder

A desktop app for Windows and Mac that makes a tailored, ATS-friendly CV and cover letter for each job you apply to.

You set up once: import your old CV (PDF or Word), check what was read, and add the roles, projects, volunteering and achievements that never fitted on one page. It suits any kind of work, and people with no paid work yet. For each job, paste the ad or its link. Claude matches it to your material, you untick anything you'd rather leave out, and the app typesets the CV and letter in one of five templates (Classic, Clean, Centred, Modern, Formal). Sections and achievements can be dragged into another order, and sections left off. An ATS check shows how a machine reads the result, and every application is saved.

The app is written in Rust ([Tauri](https://tauri.app)) with an HTML interface. It bundles [Tectonic](https://tectonic-typesetting.github.io) for LaTeX and [PDFium](https://pdfium.googlesource.com/pdfium/) for reading PDFs, so there is nothing else to install.

---

## Installing

Download the latest release from the **Releases** page:

* **Windows:** `CVBuilder-Setup-<version>.exe`. It installs for your user account without an admin prompt, and removes an earlier version for you.
* **Mac:** the `.dmg` for your Mac (`arm64` for Apple chips such as M1 to M4, `x86_64` for Intel). Open it and drag CV Builder to Applications.

From 2.1 on, the app updates itself: when a new version is out, a note in the sidebar offers **Restart to update**.

The first CV you make downloads about 40 MB of LaTeX files once (internet needed); later builds work offline.

The apps are not code-signed yet, so each system asks once. Windows may show "Windows protected your PC": click **More info**, then **Run anyway**. A Mac says the app could not be checked: close that message, open **System Settings > Privacy & Security**, scroll down and click **Open Anyway** (on macOS 14 and older, right-click the app and choose **Open**).

Your material, applications and settings live in **Documents/CVBuilder**. Updating or uninstalling the app never touches that folder, and you can copy it to another computer: each application finds its PDFs in its own folder.

## Using Claude

* **With an API key** (one click). Add it under **Settings**. It is stored in Windows Credential Manager or the macOS Keychain, never in a file; the `ANTHROPIC_API_KEY` environment variable also works. API use is billed to your Claude Console account, separately from a claude.ai subscription. Rough cost per application, chosen in Settings: Claude Opus 5.5 (default) about $0.10, Claude Sonnet 5.5 about $0.05, Claude Haiku 5.5 under $0.01.
* **Free, without a key.** Copy the prompt the app gives you into a Claude chat (claude.ai or the Claude app, any plan), then paste Claude's reply back.

---

## Development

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
- The CV templates live in `app/src-tauri/src/compose.rs`. To remake the template pictures in Setup, run `tests/templates.rs` with `CVB_THUMBS` set to a folder, then copy the PNGs into `app/ui/tpl/`.
- `tests/fixtures/sample-cv-nurse.pdf` is a fictional CV for tests and demos.
- The app icons are in `app/src-tauri/icons`. Their masters are drawn in HTML in `assets/icon-src/`.
- LaTeX engine order: the bundled Tectonic, then `pdflatex` on PATH, then `tectonic` on PATH. Set `CVBUILDER_TEX_ENGINE=pdflatex` or `=tectonic` to force one.
- Set `CVB_NO_KEY=1` when testing on a computer with a saved Claude API key: the app then never touches the key, so a test cannot spend credit.
- `cv-builder --self-test` checks a built app can find its engines, typeset a sample CV and read it back. It prints the result and writes `self-test.txt` in the current folder.

## Releasing

`.github/workflows/release.yml` builds and tests the Windows installer (Tauri's NSIS installer; `app/src-tauri/installer/hooks.nsh` removes a 1.0 or 2.0 install) and both Mac disk images on GitHub's machines. It installs the Windows build and runs the self-test on each app. Pull requests build everything without publishing.

To release, set `version` in `app/src-tauri/tauri.conf.json` and `Cargo.toml`, add the notes as `.github/release-notes/v<version>.md`, merge, then tag:

```bash
git tag v2.0.0
git push origin v2.0.0
```

The workflow creates a draft release with the installers, the notes and `latest.json`, to check and publish on the Releases page. Publishing it is what makes installed apps offer the update: they read `latest.json` from the newest published release.

**Update signing key.** Updates are signed with a private key kept in the repository secret `TAURI_SIGNING_PRIVATE_KEY`; its public half is `plugins.updater.pubkey` in `tauri.conf.json`. Installed apps accept only updates signed with that key, so keep a backup of the private key: without it, installed copies cannot be updated.
