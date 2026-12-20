"""Write tests/fixtures/sample-cv-nurse.pdf: a fictional nurse's CV (sample data) with one smudged date."""
from pathlib import Path

import pymupdf as fitz

OUT = Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "sample-cv-nurse.pdf"
LINES = [
    ("Priya Shah", 20, True), ("Leeds  |  priya.shah@example.com  |  Sample data", 9, False), ("", 6, False),
    ("EXPERIENCE", 10, True),
    ("Staff Nurse, Northgate Hospital, March 2021 to present", 10, True),
    ("- Led medication rounds for a 28-bed acute medical ward", 10, False),
    ("- Mentored 6 student nurses through their placements", 10, False),
    ("- Cut missed observations by a third with a new handover checklist", 10, False), ("", 6, False),
    ("Healthcare Assistant, Meadowbank Care Home, 2018 to 20", 10, True),
    ("- Personal care, observations and record keeping for 40 residents", 10, False), ("", 6, False),
    ("EDUCATION", 10, True), ("BSc Adult Nursing, University of Leeds, 2018 to 2021, 2:1", 10, False), ("", 6, False),
    ("SKILLS", 10, True), ("Medication administration, IV therapy, patient assessment, SystmOne, mentoring", 10, False), ("", 6, False),
    ("ALSO", 10, True), ("NMC registered nurse. Gujarati (fluent).", 10, False),
]

doc = fitz.open()
page = doc.new_page(width=595, height=842)
y = 72
smudge = None
for text, size, bold in LINES:
    if text:
        page.insert_text((60, y), text, fontsize=size, fontname="tibo" if bold else "tiro")
        if text.endswith("2018 to 20"):
            w = fitz.get_text_length(text, fontname="tibo", fontsize=size)
            smudge = fitz.Rect(60 + w, y - size, 60 + w + 22, y + 2)
    y += size * 1.6
page.draw_rect(smudge, color=None, fill=(0.55, 0.55, 0.55))
OUT.parent.mkdir(parents=True, exist_ok=True)
doc.save(OUT)
print(OUT)
