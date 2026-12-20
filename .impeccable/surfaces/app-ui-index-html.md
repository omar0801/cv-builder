---
version: 1
slug: "app-ui-index-html"
primary_target: "app/ui/index.html"
related_targets: []
---

# Setup surface (first run)

Scope: the first-run Setup flow of the new Tauri app (Import, Review, Add more, Template), then hand-off to the Application screen. Mode: operate. Audience: job seekers in any role, many non-technical, setting up once and returning to edit later. Job: turn an existing CV into an editable material library without retyping. Proof: their own CV, read and shown side by side with the parsed fields. Constraints: offline except Claude; free copy-prompt route must work; nothing invented, unreadable items flagged; keyboard reachable.

## Direction contract

THESIS: Setup turns an old CV into an honest, editable library in minutes, with the original shown beside every parsed field; it refuses the category default of a blank multi-page wizard that makes people retype their working life.

OWN-WORLD: Stripe-dashboard precision on a light, cool ground: #F6F8FA page, white cards ringed 1px #E3E8EE with a soft 2px/5px shadow, ink #0A2540, slate #425466 and #697386 for secondary text, one purple #635BFF for the primary action, current step and selection. Done is green #0E6245 on #CBF4C9; "check this" is amber #7A4D00 on #FFF8E6 with a full tinted border. Inter at 13 to 22px with tabular numerals, pill status badges, stroked 16px icons.

STORY: A job seeker drops in their old CV, sees Claude read it, checks the parsed details against the original side by side, fixes the one flagged date, adds achievements that never fitted before, picks an ATS-friendly template and lands on their first application.

FIRST VIEWPORT: Header with the CV mark, "Set up CV Builder", a four-step bar (Import, Review, Add more, Template) and Skip for now. Import: a large drop zone card (PDF or Word) with a "Start from scratch" secondary, the AI route choice (your Claude key, or free copy prompt), and a side panel saying what happens to the file. Review: parsed fields in cards at left, the original CV rendered at right, flagged items amber, "Looks right, continue" bottom right.

FORM: canon, the usual CV-builder layout held to the Stripe dashboard's craft (user-chosen from the decision page); seed:36b8eddd4ff82ebc

FINISH: "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
