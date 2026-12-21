# CV/CL Builder — README

A tiny app that assembles a tailored CV (and optional cover letter) from LaTeX templates. It inserts your summary and selected project snippets, compiles to PDF, and stores each application in its own folder.

---

## Quick start (Windows)

1. **Install Python 3.10+**

2. **Install MiKTeX (full + auto-packages)**

   * Download MiKTeX: [miktex.org/download](https://miktex.org/download)
   * During install, set **“Install missing packages on-the-fly” → *Yes***.
   * Open **MiKTeX Console → Updates → Check for updates** and apply all.
   * Verify in a new PowerShell:
     ```ps1
     Get-Command pdflatex
     pdflatex --version
     ```



3. **Create & activate a virtual environment**

   ```bat
   python -m venv .venv
   .venv\Scripts\activate
   python -m pip install --upgrade pip
   ```

4. **Install Python dependencies (from `requirements.txt`)**

   ```bat
   pip install -r requirements.txt
   ```

   > `requirements.txt` includes the optional preview and drag-and-drop packages. If you prefer a minimal setup, remove `PyMuPDF`, `pillow` or `tkinterdnd2`. Build tools (PyInstaller) are in `requirements-build.txt`.

5. **Run the app**

   ```bat
   python -m src.app
   ```

   On first launch the app asks for your name (used on the CV, the cover letter and the file names). Change it later in **Settings, Your name**. It is stored in `settings.json`, which git ignores.

---

## Quick start (macOS)

1. **Install Python 3.10+** from [python.org](https://www.python.org/downloads/macos/). Its installer includes a working Tk; Apple's system Python and Homebrew Python without `python-tk` often do not.

2. **Install a TeX distribution with `pdflatex`**: [MacTeX](https://tug.org/mactex/) (full, about 5 GB) or BasicTeX (`brew install --cask basictex`, small; add missing packages with `sudo tlmgr install <name>`). Open a new Terminal and check:
   ```bash
   which pdflatex   # /Library/TeX/texbin/pdflatex
   ```

3. **Create a virtual environment and install dependencies**
   ```bash
   python3 -m venv .venv
   source .venv/bin/activate
   pip install -r requirements.txt
   ```

4. **Run the app** (it asks for your name on first launch):
   ```bash
   python -m src.app
   ```

---

## Folder layout

```
assets/               # app icon (.ico, .icns, .png); sources in assets/icon-src/, packed by scripts/make_icon.py
base/
  cv.tex              # main CV template (contains the markers below)
  cover_letter.tex    # cover letter template (contains “% PASTE HERE”)
  resume.cls          # class used by cv.tex
  projects.json       # (optional) project list for the UI
modules/
  education.tex       # user-editable section (generic by default)
  skills.tex          # user-editable section (generic by default)
  experience.tex      # user-editable section (generic by default)
  projects/
    template_project.tex  # example project snippet (.tex)
src/
  app.py              # entry point (python -m src.app)
  ui.py               # main window; ui_widgets.py, ui_dialogs.py hold its parts
  jobs.py             # application folders, history, the build pipeline
  latex.py            # escaping, template filling, pdflatex
  paths.py            # where templates are read and output is written
  settings.py         # settings.json (your name)
tests/                # unit tests for the back end (no Tk or LaTeX needed)
jobs/                 # auto-created per application (output)
settings.json         # your settings (auto-created, not committed)
```

---

## The two markers the app needs

Your `base/cv.tex` **must** contain these exact comments so the app knows where to inject:

* `% PASTE SUMMARY HERE` — your summary text goes here
* `% PROJECT PATHS HERE` — `\input{...}` lines for the chosen projects go here

> Keep these markers inside the body (after `\begin{document}`) to avoid LaTeX errors.

---

## Using the app

The window has the form on the left (tabs **Application** and **History**) and the PDF preview on the right. Drag the divider between them to resize.

**Application tab**

1. **Job**: company and role are required. The job link is optional; it is saved with the application and the posting page is downloaded if possible.
2. **CV** (tick to include): your tailored summary, and the projects to include (click to select several). Tick *Summary is raw LaTeX* to insert LaTeX markup as is. *Compile CV to PDF* builds the PDF with `pdflatex`.
3. **Cover letter** (tick to include): the letter body; the app fills `cover_letter.tex` and can compile it.
4. **Clean up LaTeX temporary files** removes `.aux`, `.out` and similar files after compiling.
5. Press **Generate**. Missing fields are highlighted in the form. The status line says what was created and where; on a LaTeX error, **Show LaTeX log** opens the log with the first error at the top.

The form is kept after Generate, so you can fix a typo and generate again (each Generate makes a new folder). **New application** clears it.

**History tab** lists past applications. **Open folder** opens one, **Load into form** fills every field from it, and **Duplicate as new** keeps the summary, projects and cover letter but clears the company, role and link, for a similar job. Applications made with older versions of the app can only be opened.

**Help, How to use** has a short guide inside the app.

### Keyboard shortcuts
On macOS use **Cmd** wherever **Ctrl** is listed below.

- **Ctrl + Enter**: Generate (also from inside the text boxes)
- **Tab / Shift + Tab**: move between fields, including out of the text boxes
- **Ctrl + Mouse Wheel**: zoom the preview in or out
- **Shift + Mouse Wheel**: scroll the preview sideways
- **Ctrl + 0**: reset preview zoom

**Output** (example):

```
jobs/<company>/<role>/
  Last_First_CV.tex
  Last_First_CV.pdf
  Last_First_Cover_Letter.tex   # if selected
  Last_First_Cover_Letter.pdf   # if selected
  job-notes.md
  application.json              # the form inputs, used by the History tab
  job-posting.html              # if a job link was given and could be fetched
```

---

## Adding projects

You have two ways to populate the **Projects** list:

### A) Put `.tex` files in `modules/projects/`

Any `*.tex` you place here will be picked up automatically.

### B) List them in `base/projects.json` (optional)

Provide a stable list with IDs and friendly names:

```json
[
  {"id": 1, "name": "Data Pipeline on AWS", "path": "modules/projects/data_pipeline.tex"},
  {"id": 2, "name": "FPGA Traffic Light Controller", "path": "modules/projects/fpga_traffic_light.tex"}
]
```

> The app also lets you drag‑and‑drop `.tex` files (requires `tkinterdnd2`). Dropped files are copied into `modules/projects/` and added to the list.

Each project snippet should be a self-contained LaTeX chunk, e.g.:

```tex
\begin{rSubsection}{Project Title}{Jan. 2024 – Apr. 2024}{Role / Course}{ }
  \item Built X using Y; achieved Z (\textbf{metrics}).
  \item Deployed on <cloud/board>; automated with CI/CD; tests at N%\,coverage.
\end{rSubsection}
```

---

## Personalising the generic sections

Edit the files in `modules/` to reflect your background:

* `education.tex` — keep it degree‑agnostic if you plan to share the template, or fill in your real institution, degree, and highlights.
* `skills.tex` — group by **Languages**, **Tools**, **Platforms/Cloud**, **Data/ML**, **Hardware** — whatever fits you. Keep it consistent and brief.
* `experience.tex` — duplicate the example `rSubsection` blocks and tailor for your roles.

> The idea: the template ships with **anonymous, reusable** sections so anyone can adopt it. Each user then edits `modules/*.tex` once, and only tailors the Summary and chosen Projects per application.

---

## AI suggestions

Paste the job description into the **Job description** box (or give a job link the app can read). Claude then picks the best projects from your library, writes a tailored summary and drafts the cover letter, using only what is in your own CV sections (`modules/*.tex`) and projects. The result fills the form for you to review and edit; nothing is generated until you press Generate. There are two ways to use it:

* **Suggest with AI** (one click). Needs a Claude API key: **Settings, Claude API key**. Create one at platform.claude.com under API keys. The key is stored in Windows Credential Manager or the macOS Keychain, never in a file; the `ANTHROPIC_API_KEY` environment variable also works. API use is billed to your Claude Console account, separately from a claude.ai subscription (Max, Ultra and Team plans include monthly API credits). Rough cost per application, chosen under **Settings, AI model**:

  | Model | Per application |
  |---|---|
  | Claude Opus 5.5 (default, best writing) | about $0.10 |
  | Claude Sonnet 5.5 | about $0.05 |
  | Claude Haiku 5.5 | under $0.01 |

* **Copy prompt, then Paste reply** (free, no API key). Press **Copy prompt**, paste it into a Claude chat (claude.ai or the Claude app, any plan including free), copy Claude's whole reply, then press **Paste reply**.

The job description is saved with the application (`job-description.txt` in its folder, and in History).

---

## The new window (in progress)

Version 2 replaces the Tkinter window with a Tauri (Rust) window and an HTML interface in `app/`.
Everything runs in Rust (`app/src-tauri/src`), with no Python: reading CVs (PDFium for PDFs),
Claude (the official `anthropic` Rust SDK), writing the LaTeX, typesetting with the bundled Tectonic,
the ATS check and the application history. It uses the same data folder (`Documents/CVBuilder`) and
the same saved API key as the earlier version, so nothing needs setting up again.

The window has the first-run Setup (import a CV, check what Claude read beside the original, add more
material, pick a template), then New application (job, match, documents), Applications and My material.

- **Engines for development:** `python scripts/fetch_tectonic.py` and `python scripts/fetch_pdfium.py`
  put Tectonic and PDFium in `vendor/` (each checked against its published SHA-256).
- **Try it in a browser:** `cd app/src-tauri && cargo run --features devserver --bin devserver`, then open http://127.0.0.1:5180/.
  Add `?demo=review` (or `import`, `import-chat`, `more`, `template`, `done`, `job`, `match`, `docs`,
  `history`, `material`) to see a step with sample data.
- **Run the window:** install Rust and, on Windows, MinGW (WinLibs) or the Visual Studio C++ tools. Then:
  ```
  cd app/src-tauri
  set CVB_ROOT=<path to this folder>
  cargo run
  ```
  With `CVB_ROOT` set, data is kept in this folder (gitignored) instead of `Documents/CVBuilder`.
- **Tests:** `cargo test` in `app/src-tauri`. With `CVB_ROOT` set, `tests/end_to_end.rs` also reads the
  sample PDF and typesets a real CV and cover letter (in a temporary folder).
- **CV templates** (Classic, Clean, Banking, Modern, Formal) live in `app/src-tauri/src/compose.rs`.
  `tests/templates.rs` typesets each one and runs the ATS check. To remake the pictures the Setup step
  shows, run it with `CVB_THUMBS` set to a folder, then copy the PNGs into `app/ui/tpl/`.
- `tests/fixtures/sample-cv-nurse.pdf` is a fictional CV for tests and demos (`scripts/make_sample_cv.py`).

## Installing (no Python or LaTeX needed)

Download the latest release from the repository's **Releases** page:

* **Windows:** `CVBuilder-Setup-<version>.exe`. Run it; it installs for your user account without an admin prompt and adds CV Builder to the Start menu.
* **Mac:** the `.dmg` for your Mac (`arm64` for Apple chips such as M1 to M4, `x86_64` for Intel). Open it and drag CV Builder to Applications.

The apps bundle the Tectonic LaTeX engine, so no MiKTeX or MacTeX is needed. The first PDF you build downloads about 40 MB of LaTeX files once (internet needed); later builds work offline.

Your templates, projects, applications and settings live in **Documents/CVBuilder**. On first launch the app copies `base/` and `modules/` there; edit them in that folder. Uninstalling or updating the app never touches it.

The apps are not code-signed yet: Windows may show "Windows protected your PC" (click **More info**, then **Run anyway**); on a Mac, right-click the app and choose **Open** the first time.

---

## LaTeX engines

The app picks an engine in this order:

1. **Tectonic bundled with the app**, or fetched into `vendor/tectonic/` when running from source (`python scripts/fetch_tectonic.py`).
2. **`pdflatex`** on PATH (MiKTeX, MacTeX, TeX Live).
3. **`tectonic`** on PATH.

Set the environment variable `CVBUILDER_TEX_ENGINE=pdflatex` or `=tectonic` to force one.

---

## Building the installers yourself

Personalise `modules/*.tex` first if you want them bundled as the starting templates. Your name is not bundled; the app asks for it on first launch.

**Windows** (needs Inno Setup for the installer: `winget install JRSoftware.InnoSetup`):

```bat
.venv\Scripts\activate
pip install -r requirements-build.txt
.\build.bat 1.0.0
```

Output: `dist\CVBuilder\CVBuilder.exe` and `dist\CVBuilder-Setup-1.0.0.exe`. Without Inno Setup you get the app folder only.

**Mac** (build on a Mac; PyInstaller cannot cross-compile):

```bash
source .venv/bin/activate
pip install -r requirements-build.txt
./build_mac.sh 1.0.0
```

Output: `dist/CVBuilder.app` and `dist/CVBuilder-1.0.0-<arch>.dmg`. The app runs on the CPU type of the Mac that built it.

Both scripts download Tectonic (checked against its published SHA-256) before building. The build config is `app.spec`; the Windows installer script is `installer/windows/CVBuilder.iss`. The app icon lives in `assets/` (`.ico` for Windows, `.icns` for Mac, PNGs for the window). It is drawn in HTML in `assets/icon-src/` (a white CV page with a turned-down corner on the app's purple), rendered to PNG in a browser, then packed into every size by `python scripts/make_icon.py` (see the notes at the top of that script).

---

## Publishing a release (GitHub Actions)

`.github/workflows/release.yml` runs the tests, then builds the Windows installer and both Mac disk images (Apple silicon and Intel) on GitHub's machines. Each build is checked before release: `scripts/smoke_test.py` makes a CV and cover letter with the bundled Tectonic, and the Mac builds are checked for the right chip type. To publish:

```bash
git tag v1.0.0
git push origin v1.0.0
```

The files appear on the Releases page a few minutes later. **Actions, Release, Run workflow** builds everything without publishing, for testing; the files are then under that run's artifacts.

---

## Running the tests

The back end (template filling, escaping, folders, history, settings) has unit tests that need only Python, no Tk or LaTeX:

```bash
python -m unittest discover -s tests -v
```
