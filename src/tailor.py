"""Match a job ad to the user's material: what Claude picks, and why.

Claude sees the material as a numbered library (E1, E1.2, P1 ...) and the job ad, and returns
the ad's requirements with evidence, the achievements to show for each role, projects and
volunteering worth including, skills (only from the library), a summary and a cover letter.
Everything it returns is checked against the library here, so nothing invented reaches a CV.
Two routes, as in src/ai.py: tailor() with an API key, or chat_prompt()/parse_chat_reply().
"""
from __future__ import annotations

import json
import re
from typing import Literal

from pydantic import BaseModel, Field

from src import ai

PREFIX = {"experience": "E", "projects": "P", "volunteering": "V"}

SYSTEM_PROMPT = """You help a job seeker tailor their CV and cover letter to one job ad, in any role or industry.

You receive their material as a numbered library: roles (E1, E2 ...), projects (P1 ...) and volunteering (V1 ...), each with numbered achievements (E1.1, E1.2 ...), plus education (D1 ...), skills (K1 ...), certifications (C1 ...) and languages (L1 ...). Return:

1. requirements: the 5 to 10 things the ad asks for most, in the ad's order of importance. For each: text (a short phrase, under 10 words), terms (1 to 3 words or short phrases an applicant tracking system would search for, as written in the ad), status ("met" when the library clearly shows it, "partial" when it shows something close, "missing" when nothing does), evidence (ids of achievements, education, skills, certifications or languages that show it, empty when missing).
2. experience: one entry per role in the library, in the library's order. For each, id and achievements: the ids of the 2 to 5 achievements that best fit this job, strongest first. Older or less relevant roles get fewer. Every role keeps at least one.
3. projects and volunteering: only items that help for this job, with their best achievements. Empty lists are fine.
4. skills: up to 15 skills copied exactly from the library's skills list (the text, not the id), most relevant first.
5. summary: 2 to 3 sentences, 35 to 70 words, CV style without "I" (for example "Staff nurse with ..."). It may only state facts in the library.
6. cover_letter: the body of the letter, 3 or 4 short paragraphs, 180 to 300 words, separated by a blank line. No greeting and no sign-off (the template adds "Dear Hiring Manager," and "Kind regards"). Name the company and the role, and connect specific requirements to specific achievements. End with one short closing paragraph.
7. notes: one or two sentences for the job seeker about the biggest gap, and how to address it honestly. Empty if there is no real gap.

Rules:
- Use only facts in the library. Never invent employers, dates, qualifications, skills, numbers or results. Do not claim a missing requirement; the cover letter may say the person is keen to learn it.
- Use only ids that are in the library.
- Match the spelling of the ad (British or American English).
- Write plainly and specifically. Avoid cliches such as "I am writing to express my interest", "passionate", "dynamic", "leverage" and "synergy".
- Never use em dashes or en dashes. Use commas, full stops, colons or brackets instead."""

CHAT_FORMAT = """Reply with only a JSON object in a ```json code block, with exactly these keys:
{"requirements": [{"text": "", "terms": [""], "status": "met", "evidence": ["E1.2"]}],
 "experience": [{"id": "E1", "achievements": ["E1.2", "E1.1"]}],
 "projects": [], "volunteering": [], "skills": [""],
 "summary": "", "cover_letter": "", "notes": ""}
Use \\n\\n inside cover_letter to separate paragraphs."""


class Requirement(BaseModel):
    text: str
    terms: list[str] = Field(default_factory=list)
    status: Literal["met", "partial", "missing"]
    evidence: list[str] = Field(default_factory=list)


class Pick(BaseModel):
    id: str = Field(description="Item id, e.g. E1")
    achievements: list[str] = Field(default_factory=list, description="Achievement ids, strongest first, e.g. E1.2")


class Tailored(BaseModel):
    requirements: list[Requirement]
    experience: list[Pick]
    projects: list[Pick] = Field(default_factory=list)
    volunteering: list[Pick] = Field(default_factory=list)
    skills: list[str] = Field(default_factory=list)
    summary: str
    cover_letter: str
    notes: str = ""


# ---- the library Claude sees ------------------------------------------------

def _dates(e: dict) -> str:
    s, t = e.get("start", ""), e.get("end", "")
    return f" ({s} to {t})" if s and t else f" ({s or t})" if s or t else ""


def library(m: dict) -> tuple[str, dict]:
    """The material as numbered text, and a map from each id to (section, entry id, achievement index)."""
    lines, ids = [], {}
    heads = {"experience": "ROLES", "projects": "PROJECTS", "volunteering": "VOLUNTEERING"}
    for sec, p in PREFIX.items():
        if not m.get(sec):
            continue
        lines.append(heads[sec])
        for n, e in enumerate(m[sec], 1):
            key = f"{p}{n}"
            ids[key] = (sec, e["id"], None)
            org = f", {e['organisation']}" if e.get("organisation") else ""
            lines.append(f"{key} {e.get('title', '')}{org}{_dates(e)}")
            for k, a in enumerate(e.get("achievements", []), 1):
                ids[f"{key}.{k}"] = (sec, e["id"], k - 1)
                lines.append(f"  {key}.{k} {a}")
        lines.append("")
    if m.get("education"):
        lines.append("EDUCATION")
        for n, e in enumerate(m["education"], 1):
            ids[f"D{n}"] = ("education", e["id"], None)
            extra = f": {'; '.join(e['achievements'])}" if e.get("achievements") else ""
            org = f", {e['organisation']}" if e.get("organisation") else ""
            lines.append(f"D{n} {e.get('title', '')}{org}{_dates(e)}{extra}")
        lines.append("")
    for key, head, p in (("skills", "SKILLS", "K"), ("certifications", "CERTIFICATIONS", "C"), ("languages", "LANGUAGES", "L")):
        if m.get(key):
            lines.append(head)
            for n, item in enumerate(m[key], 1):
                ids[f"{p}{n}"] = (key, None, n - 1)
                lines.append(f"{p}{n} {item}")
            lines.append("")
    return "\n".join(lines).strip(), ids


def user_message(company: str, role: str, job_text: str, m: dict) -> str:
    lib, _ = library(m)
    return (f"<library>\n{lib}\n</library>\n\n<job company=\"{company}\" role=\"{role}\">\n{job_text}\n</job>\n\n"
            "Tailor the CV and cover letter to this job.")


# ---- checking what came back --------------------------------------------------

def resolve(out: Tailored, m: dict) -> dict:
    """Turn Claude's ids into a selection over the material, dropping anything not in it."""
    _, ids = library(m)
    sel = {sec: {} for sec in PREFIX}
    picks = {"experience": out.experience, "projects": out.projects, "volunteering": out.volunteering}
    for sec, items in picks.items():
        for p in items:
            ref = ids.get(p.id.strip())
            if not ref or ref[0] != sec or ref[1] in sel[sec]:
                continue
            order = []
            for a in p.achievements:
                r = ids.get(a.strip())
                if r and r[1] == ref[1] and r[2] is not None and r[2] not in order:
                    order.append(r[2])
            sel[sec][ref[1]] = order
    # Every role stays on the CV: a role Claude skipped keeps its first achievement.
    for e in m.get("experience", []):
        if e["id"] not in sel["experience"]:
            sel["experience"][e["id"]] = [0] if e.get("achievements") else []
        elif not sel["experience"][e["id"]] and e.get("achievements"):
            sel["experience"][e["id"]] = [0]
    known = {s.lower(): s for s in m.get("skills", [])}
    skills = []
    for s in out.skills:
        k = known.get(s.strip().lower())
        if k and k not in skills:
            skills.append(k)
    reqs = []
    for r in out.requirements:
        ev = []
        for x in r.evidence:
            ref = ids.get(x.strip())
            if ref:
                ev.append({"section": ref[0], "entry": ref[1], "index": ref[2]})
        status = r.status if (ev or r.status == "missing") else "missing"
        reqs.append({"text": ai._clean(r.text), "terms": [t.strip() for t in r.terms if t.strip()][:3],
                     "status": status, "evidence": ev})
    return {"requirements": reqs, "selection": sel, "skills": skills,
            "summary": ai._clean(out.summary), "cover_letter": ai._clean(out.cover_letter),
            "notes": ai._clean(out.notes)}


def _check(job_text: str, m: dict) -> str:
    job_text = (job_text or "").strip()
    if len(job_text) < 200:
        raise ai.AIError("Paste the full job ad first: it needs the duties and requirements, not just the title.")
    if not m or not m.get("experience") and not m.get("projects"):
        raise ai.AIError("Your material has no roles or projects yet. Add some in My material first.")
    return job_text[:ai.MAX_JOB_CHARS]


def tailor(company: str, role: str, job_text: str, m: dict, api_key: str | None = None,
           model: str = ai.DEFAULT_MODEL, client=None) -> dict:
    job_text = _check(job_text, m)
    if model not in ai.MODELS:
        model = ai.DEFAULT_MODEL
    response = ai._parse(client, api_key, model=model, max_tokens=16000, system=SYSTEM_PROMPT,
                         messages=[{"role": "user", "content": user_message(company, role, job_text, m)}],
                         output_format=Tailored)
    if response.stop_reason == "max_tokens":
        raise ai.AIError("Claude's answer was cut off. Try again, or shorten the job ad.")
    if response.parsed_output is None:
        raise ai.AIError("Claude's answer could not be read. Try again.")
    return resolve(response.parsed_output, m)


def chat_prompt(company: str, role: str, job_text: str, m: dict) -> str:
    job_text = _check(job_text, m)
    return f"{SYSTEM_PROMPT}\n\n{CHAT_FORMAT}\n\n{user_message(company, role, job_text, m)}"


def parse_chat_reply(reply: str, m: dict) -> dict:
    text = (reply or "").strip()
    found = re.search(r"```(?:json)?\s*(\{.*\})\s*```", text, re.S)
    if found:
        text = found.group(1)
    else:
        start, end = text.find("{"), text.rfind("}")
        if start == -1 or end <= start:
            raise ai.AIError("This is not Claude's reply. In the Claude chat, copy the whole answer "
                             "(the copy button under it), then paste it again.")
        text = text[start:end + 1]
    try:
        out = Tailored.model_validate(json.loads(text))
    except (ValueError, TypeError) as e:
        raise ai.AIError("Claude's reply is not in the expected format. Ask it to "
                         "\"reply with only the JSON code block\", copy that, and try again.") from e
    return resolve(out, m)
