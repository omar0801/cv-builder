# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(A desktop app: an HTML/CSS interface inside a Tauri window, shipped for Windows and macOS. "web" here means the interface is built with web technology, not that it runs in a browser.)

## Stack

Tauri (Rust) desktop app with an HTML/CSS interface. Everything runs in Rust: reading CVs (PDFium), Claude (the `anthropic` Rust SDK), writing the LaTeX, typesetting with the bundled Tectonic, the ATS check and the application history. The earlier Python/Tkinter app (1.0) was replaced by 2.0 and removed.

## Users

Job seekers in any role and industry (not only tech), applying to many roles, on their own Windows or Mac computer. They apply to several jobs a week, each needing a CV and cover letter matched to the posting. Most are not technical and have never seen LaTeX. The author is also a user, but the product is built for the public, distributed through the GitHub releases page.

## Product Purpose

Turn one job posting into a tailored, well-typeset CV and cover letter in minutes, using only the user's own real material, and keep every application organised.

Success: a user pastes a job ad, gets a matched CV and cover letter they would send with light edits, and can later find exactly what they sent to each company.

## Positioning

Four things together, which neither a Word template nor a general chatbot gives:

- **Tailored per job, fast:** one job ad in, a matched CV and cover letter out. Claude picks the most relevant projects and writes the summary and letter.
- **Honest content:** everything comes from the user's own material. The AI is instructed to never invent facts, and it says when the material is too thin.
- **Typeset quality:** documents are compiled with LaTeX, so they look better than a word-processor template.
- **Organised history:** every application gets its own folder (company and role) holding the exact PDFs sent, the job description and notes, and it can be reopened from History.

## Operating Context

- Used at a desk during a job hunt, often in bursts: several applications in one sitting.
- Inputs: a job posting (pasted text or a link), the user's material (education, skills, experience, a library of projects).
- Outputs: PDFs saved under `Documents/CVBuilder/jobs/<company>/<role>/`, attached to job applications elsewhere.
- The AI works two ways: one click with the user's own Claude API key (paid per use, a few cents), or free by copying a prompt into any Claude chat and pasting the reply back.

## Capabilities and Constraints

- Generates a CV and a cover letter as PDFs from LaTeX templates; live PDF preview with zoom.
- AI suggestions: selection of roles, achievements and projects with reasons, summary, cover letter, and a warning note. Models: Claude Opus (default), Sonnet, Haiku.
- Applications history: reopen, regenerate, open folder.
- Works offline except for the AI and the first LaTeX compile (Tectonic downloads its packages once).
- Unsigned installers today: users see Windows SmartScreen and macOS Gatekeeper warnings.
- Terminology: "CV" (British), "cover letter", "application", "project", "job description".
- Decided: Setup imports the user's existing CV (PDF or Word). Claude extracts it into editable fields for review, flagging anything unreadable; "start from scratch" with guided forms is the alternative, and the free copy-prompt route works for import too. No user ever edits `.tex` files.
- Decided: the user's material is a library bigger than any one CV, organised by role: work experience (title, employer, dates, achievements), education, skills, certifications, and optional projects, volunteering, languages, awards, publications and interests. Per job, Claude picks achievements and suggests the sections' order; the user can reorder sections and achievements and leave any section but Experience off. It must work as well for someone with no paid work yet as for someone with thirty years of it.
- Decided: CVs are ATS-friendly (single column, standard headings, no tables or text boxes, text that extracts correctly, ligatures off). After each Generate, a built-in ATS check reads the PDF back as plain text and shows section order and which job-ad terms are covered or missing. Documents are PDF only: no Word export. The product never claims "ATS approved": no such certification exists.

## Brand Commitments

- Name: CV Builder (window title today: "CV and Cover Letter Builder").
- Voice: plain, British English, direct. Generated text never uses em or en dashes and avoids clichés.
- No existing logo; the icon is being designed alongside the redesign.
- Look (chosen 20 Dec 2026, over bolder directions): the familiar CV-builder layout (sidebar, step bar, form cards, live preview) held to the craft level of the Stripe dashboard: precise, trustworthy, clear states, careful colour. Light theme; the old dark theme is retired.

## Evidence on Hand

- No testimonials, user counts, reviews or press. Do not invent any.
- The five CV templates are built in (`app/src-tauri/src/compose.rs`). Users bring their own material by importing a CV; there is no bundled sample material beyond the fictional test CV.
- Real screenshots of the current app can be taken; real generated PDFs exist only from test data.

## Product Principles

1. **The user's truth only.** Never put words in their mouth: every claim traces to their own material, and gaps are flagged, not filled.
2. **One posting, one sitting.** The path from job ad to sendable PDFs should be short and obvious.
3. **The document is the product.** The CV and letter preview is what users judge; the interface serves it.
4. **Nothing gets lost.** Every application is kept, labelled and reopenable.
5. **No surprise costs.** Paid AI use is opt-in and clearly marked; the free route always exists.

## Accessibility & Inclusion

No formal standard set yet. Existing keyboard shortcuts (Ctrl+Enter to generate, Ctrl+plus and minus to zoom) must be kept.
