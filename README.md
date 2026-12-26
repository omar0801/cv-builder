# CV Builder

**A CV and cover letter made for each job you apply to, from things you have really done.**

A free desktop app for Windows and Mac. Add your experience once, paste a job ad, and get a CV and letter as PDFs, ready to send.

**[Download the latest version](../../releases/latest)** for Windows, Apple silicon or Intel Mac

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/documents-dark.png">
  <img src="assets/readme/documents-light.png" alt="A finished CV in CV Builder, with its template, one-page and section choices beside it">
</picture>

## How it works

1. **Add your material once.** Import your old CV (PDF or Word), check what was read, then add the roles, projects, volunteering and achievements that never fitted on one page.
2. **Paste a job ad**, or its link. The AI shows what the ad asks for, what you have that meets it, and what is missing.
3. **Choose what goes on.** Untick anything you would rather leave out, and edit the summary and letter.
4. **Get your PDFs.** Pick a template, move or leave off sections, or fit it all on one page.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/match-dark.png">
  <img src="assets/readme/match-light.png" alt="The Match step: what the ad asks for, marked as met or missing">
</picture>

## What you get

- **Honest CVs.** The AI picks from your material. If the ad asks for something you don't have, the app tells you and leaves it off the CV.
- **Readable by employers' systems.** Every CV is read back as an applicant tracking system (ATS) would read it, and you see the result.
- **For any kind of work**, including a first job with no paid experience yet.
- **Your files stay yours.** Everything is saved in a folder on your computer. Your material goes to the AI you choose only when you ask for an import or a match.
- **Every application saved**, so you can reopen it, change it and make it again.

## Six templates

![The same sample CV in the Classic, Clean, Centred, Modern, Formal and Technical templates](assets/readme/templates.png)

Classic, Clean and Centred on the top row; Modern, Formal and Technical below.

## Install

| Your computer | File to download |
|---|---|
| Windows | `CVBuilder-Setup-<version>.exe` |
| Mac with an Apple chip (M1 or newer) | the `.dmg` ending in `arm64` |
| Mac with an Intel chip | the `.dmg` ending in `x86_64` |

The app is not code-signed yet, so your computer will ask once if you trust it:

- **Windows** may say "Windows protected your PC". Click **More info**, then **Run anyway**.
- **Mac** says the app could not be checked. Close the message, open **System Settings > Privacy & Security**, scroll down and click **Open Anyway**. On macOS 14 and older, right-click the app and choose **Open**.

The first CV you make downloads about 40 MB, once. After that, making PDFs works offline. When there is a new version, the app offers **Restart to update**.

## Choosing an AI

The app is free. An AI does the reading and matching, in one of two ways:

| | Free, with the AI you already use | With a Claude API key |
|---|---|---|
| **How** | Copy the app's prompt into Claude, ChatGPT, Gemini or another AI chat, then paste the reply back | One click in the app. Choose the model in **Settings** |
| **You need** | An account with that AI. A free one works | A key from the Claude Console, added in **Settings** |
| **Rough cost per application** | Nothing extra | Opus 5.5 $0.10, Sonnet 5.5 $0.05, Haiku 5.5 under $0.01 |

The prompt is long, so an AI with a short message limit (such as free Copilot) may not take it. API use is billed separately from a claude.ai subscription. Your key is kept in Windows Credential Manager or the macOS Keychain, never in a file.

## Your files

Everything is in **Documents/CVBuilder**. Updating or uninstalling the app never touches that folder, and you can copy it to another computer.

## For developers

Built with Rust and [Tauri](https://tauri.app). [Tectonic](https://tectonic-typesetting.github.io) typesets the PDFs and [PDFium](https://pdfium.googlesource.com/pdfium/) reads them back. To build, test or release it, see [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).
