"""AI suggestions: pick projects, write the summary and draft the cover letter.

Two routes, same prompt:
- suggest(): one Claude API request with the user's own API key. The answer comes
  back as structured output, so it always matches the Suggestion schema.
- chat_prompt() / parse_chat_reply(): for people without an API key. The app copies
  a prompt the user pastes into a normal Claude chat (any plan), then reads the
  JSON reply they copy back.
Nothing here touches Tk: the UI calls these from a worker thread or the clipboard.
"""
from __future__ import annotations

import json
import os
import re
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path

from pydantic import BaseModel, Field

from src import jobs, paths, settings

MODELS = settings.AI_MODELS
DEFAULT_MODEL = "claude-opus-5-5"
KEYRING_SERVICE = "CVBuilder"
KEYRING_USER = "anthropic_api_key"
MAX_JOB_CHARS = 60_000      # job pages larger than this are cut, and the user is told
REQUEST_TIMEOUT = 300       # seconds; thinking on a long posting can take a while


class AIError(Exception):
    """A failure the user should see, worded for them."""


# ---------- API key storage (system keychain, never in settings.json) ----------

def _keyring():
    try:
        import keyring
        from keyring.backends import fail
        if isinstance(keyring.get_keyring(), fail.Keyring):
            return None
        return keyring
    except Exception:
        return None


def get_api_key() -> str:
    """The saved key, else the ANTHROPIC_API_KEY environment variable, else ""."""
    kr = _keyring()
    if kr is not None:
        try:
            key = kr.get_password(KEYRING_SERVICE, KEYRING_USER)
            if key:
                return key
        except Exception:
            pass
    return os.environ.get("ANTHROPIC_API_KEY", "").strip()


def save_api_key(key: str) -> None:
    """Store the key in Windows Credential Manager or the macOS Keychain ("" removes it)."""
    kr = _keyring()
    if kr is None:
        raise AIError("This computer has no system keychain to store the key in. "
                      "Set the ANTHROPIC_API_KEY environment variable instead.")
    try:
        if key:
            kr.set_password(KEYRING_SERVICE, KEYRING_USER, key)
        else:
            try:
                kr.delete_password(KEYRING_SERVICE, KEYRING_USER)
            except Exception:
                pass  # nothing stored
    except Exception as e:
        raise AIError(f"Could not save the API key: {e}")


# ---------- job posting text ----------

class _TextExtractor(HTMLParser):
    SKIP = {"script", "style", "noscript", "svg", "head", "template"}
    BLOCK = {"p", "div", "li", "br", "h1", "h2", "h3", "h4", "h5", "h6", "tr", "section", "ul", "ol"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts: list[str] = []
        self.skip = 0

    def handle_starttag(self, tag, attrs):
        if tag in self.SKIP:
            self.skip += 1
        elif tag in self.BLOCK:
            self.parts.append("\n")

    def handle_endtag(self, tag):
        if tag in self.SKIP and self.skip:
            self.skip -= 1
        elif tag in self.BLOCK:
            self.parts.append("\n")

    def handle_data(self, data):
        if not self.skip:
            self.parts.append(data)


def html_to_text(html: str) -> str:
    p = _TextExtractor()
    try:
        p.feed(html)
        p.close()
    except Exception:
        pass
    text = "".join(p.parts)
    lines = [re.sub(r"[ \t\r\f\v]+", " ", ln).strip() for ln in text.splitlines()]
    out, blank = [], False
    for ln in lines:
        if ln:
            out.append(ln)
            blank = False
        elif not blank and out:
            out.append("")
            blank = True
    return "\n".join(out).strip()


MIN_JOB_CHARS = 600  # less readable text than this means the page has no posting in it

PASTE_HINT = "Open the link in your browser, copy the job description and paste it into the box."


def fetch_job_text(url: str) -> str:
    """Download a job posting and return its readable text. Raises AIError saying why not."""
    from urllib.error import HTTPError
    from urllib.parse import urlparse
    from urllib.request import Request, urlopen
    if urlparse(url.strip()).scheme.lower() not in ("http", "https"):
        raise AIError("The job link must start with http:// or https://. " + PASTE_HINT)
    try:
        req = Request(url.strip(), headers={"User-Agent": "Mozilla/5.0"})
        with urlopen(req, timeout=15, context=jobs.https_context()) as resp:
            charset = resp.headers.get_content_charset() or "utf-8"
            html = resp.read().decode(charset, errors="replace")
    except HTTPError as e:
        if e.code in (401, 403, 429):
            raise AIError(f"The job site refused the download (error {e.code}): it blocks apps "
                          "or needs you to sign in. " + PASTE_HINT)
        raise AIError(f"The job site returned an error ({e.code}). " + PASTE_HINT)
    except Exception:
        raise AIError("Could not download the job page (no internet, or the site did not answer). "
                      + PASTE_HINT)
    text = html_to_text(html)
    if len(text) < MIN_JOB_CHARS:
        raise AIError("This job site loads its postings with JavaScript after the page opens, "
                      "so the app only sees an empty page. " + PASTE_HINT)
    return text


# ---------- what the model sees ----------

def _read(p: Path) -> str:
    try:
        return p.read_text(encoding="utf-8", errors="replace").strip()
    except OSError:
        return ""


def candidate_material() -> str:
    """The CV sections everyone gets (education, skills, experience), as LaTeX."""
    modules = paths.rpath("modules")
    parts = []
    for f in sorted(modules.glob("*.tex")) if modules.is_dir() else []:
        body = _read(f)
        if body:
            parts.append(f'<section name="{f.stem}">\n{body}\n</section>')
    return "\n\n".join(parts)


def project_material(projects: list[dict]) -> str:
    parts = []
    for i, p in enumerate(projects, 1):
        body = _read(Path(p["path"]))
        parts.append(f'<project id="P{i}" name="{p["name"]}">\n{body}\n</project>')
    return "\n\n".join(parts)


SYSTEM_PROMPT = """You help a job seeker tailor their CV and cover letter to one job posting.

You receive the candidate's CV sections, their library of project write-ups (LaTeX), and the job posting. Return:

1. projects: the 2 to 4 projects that best match the posting, most relevant first, each with its id and one short sentence on why it fits this job. If the library has fewer projects, return the ones that fit. Use only ids from the library.
2. summary: a CV summary for this application, 2 to 4 sentences, 40 to 80 words, written in the first person without "I" (the usual CV style, e.g. "Electronics engineer with..."). Plain text, no LaTeX, no markdown.
3. cover_letter: the body of a cover letter, 3 or 4 short paragraphs, 200 to 320 words in total, paragraphs separated by a blank line. Plain text, no LaTeX, no markdown. Do not include a greeting or a sign-off: the template already has "Dear Hiring Manager," and a closing paragraph with the signature. Mention the company and the role, and connect specific requirements in the posting to specific evidence from the candidate's material.

Rules:
- Use only facts found in the candidate's material. Never invent employers, degrees, dates, skills, metrics or results. If the material is thin or still contains template placeholders (such as "Role Title" or "X%"), write around the gap rather than filling it with made-up detail.
- Match the spelling convention of the posting (British or American English).
- Write plainly and specifically. Avoid cliches such as "I am writing to express my interest", "passionate", "dynamic", "leverage" and "synergy".
- Never use em dashes or en dashes. Use commas, full stops, colons or brackets instead.
- notes: one or two sentences for the candidate about anything they should check or add (for example a requirement the material does not cover). Empty if there is nothing to flag."""


CHAT_FORMAT = """Reply with only a JSON object in a ```json code block, with exactly these keys:
{"projects": [{"id": "P1", "reason": "..."}], "summary": "...", "cover_letter": "...", "notes": "..."}
Use \\n\\n inside cover_letter to separate paragraphs."""


class ProjectPick(BaseModel):
    id: str = Field(description="Project id from the library, e.g. P3")
    reason: str = Field(description="One short sentence on why it fits this job")


class Suggestion(BaseModel):
    projects: list[ProjectPick]
    summary: str
    cover_letter: str
    notes: str


@dataclass
class AIResult:
    project_paths: list[str]
    reasons: dict[str, str]          # project name -> reason
    summary: str
    cover_letter: str
    notes: str = ""
    warnings: list[str] = field(default_factory=list)


def build_user_message(company: str, role: str, job_text: str, projects: list[dict]) -> str:
    return (
        f"<candidate_cv_sections>\n{candidate_material()}\n</candidate_cv_sections>\n\n"
        f"<project_library>\n{project_material(projects)}\n</project_library>\n\n"
        f"<job company=\"{company}\" role=\"{role}\">\n{job_text}\n</job>"
    )


def _clean(text: str) -> str:
    """Belt and braces for the no-dash rule, and tidy whitespace."""
    text = text.replace("\u2014", ", ").replace("\u2013", "-")
    text = re.sub(r" +,", ",", text)
    text = re.sub(r"(?<=\S) {2,}", " ", text)
    return text.strip()


def _check_inputs(job_text: str, projects: list[dict]) -> tuple[str, list[str]]:
    if not job_text.strip():
        raise AIError("Paste the job description first (or add a job link the app can read).")
    if not projects:
        raise AIError("Your project list is empty. Add some .tex projects first.")
    warnings = []
    if len(job_text) > MAX_JOB_CHARS:
        job_text = job_text[:MAX_JOB_CHARS]
        warnings.append("The job description was very long, so only its first part was used.")
    return job_text, warnings


def _to_result(out: Suggestion, projects: list[dict], warnings: list[str]) -> AIResult:
    by_id = {f"P{i}": p for i, p in enumerate(projects, 1)}
    picked, reasons = [], {}
    for pick in out.projects:
        p = by_id.get(pick.id.strip().upper())
        if p is not None and p["path"] not in picked:
            picked.append(p["path"])
            reasons[p["name"]] = _clean(pick.reason)
    return AIResult(project_paths=picked, reasons=reasons, summary=_clean(out.summary),
                    cover_letter=_clean(out.cover_letter), notes=_clean(out.notes), warnings=warnings)


def chat_prompt(company: str, role: str, job_text: str, projects: list[dict]) -> str:
    """One self-contained prompt to paste into a Claude chat (the no-API-key route)."""
    job_text, _ = _check_inputs(job_text, projects)
    return (f"{SYSTEM_PROMPT}\n\n{CHAT_FORMAT}\n\n"
            f"{build_user_message(company, role, job_text, projects)}\n\n{CHAT_FORMAT}")


def parse_chat_reply(reply: str, projects: list[dict]) -> AIResult:
    """Read the JSON a Claude chat sent back for chat_prompt(). Raises AIError."""
    text = reply.strip()
    m = re.search(r"```(?:json)?\s*(\{.*?\})\s*```", text, re.S)
    if m:
        text = m.group(1)
    else:
        start, end = text.find("{"), text.rfind("}")
        if start == -1 or end <= start:
            raise AIError("The clipboard does not hold Claude's reply. In the Claude chat, "
                          "copy the whole answer (the copy button under it), then try again.")
        text = text[start:end + 1]
    try:
        data = json.loads(text)
        if isinstance(data, dict):
            data.setdefault("notes", "")
        out = Suggestion.model_validate(data)
    except (ValueError, TypeError) as e:
        raise AIError("Claude's reply is not in the expected format. Ask it to "
                      "\"reply with only the JSON code block\", copy that, and try again.") from e
    return _to_result(out, projects, [])


def suggest(company: str, role: str, job_text: str, projects: list[dict],
            api_key: str | None = None, model: str = DEFAULT_MODEL, client=None) -> AIResult:
    """Ask Claude for project picks, a summary and a cover letter. Raises AIError."""
    job_text, warnings = _check_inputs(job_text, projects)
    if model not in MODELS:
        model = DEFAULT_MODEL

    response = _parse(client, api_key, model=model, max_tokens=16000, system=SYSTEM_PROMPT,
                      messages=[{"role": "user", "content": build_user_message(company, role, job_text, projects)}],
                      output_format=Suggestion)
    if response.stop_reason == "max_tokens":
        raise AIError("Claude's answer was cut off. Try again, or shorten the job description.")
    out = response.parsed_output
    if out is None:
        raise AIError("Claude's answer could not be read. Try again.")
    return _to_result(out, projects, warnings)


def _parse(client, api_key, **request):
    """Run one structured-output request, turning every API failure into a plain AIError."""
    import anthropic
    if client is None:
        key = api_key if api_key is not None else get_api_key()
        if not key:
            raise AIError("No Claude API key yet. Add one in Settings, Claude API key.")
        client = anthropic.Anthropic(api_key=key, timeout=REQUEST_TIMEOUT)
    try:
        response = client.beta.messages.parse(
            **request,
            output_config={"effort": "medium"},
            # If a safety classifier declines, the API retries on a fallback model.
            betas=["server-side-fallback-2026-07-01"],
            fallbacks="default",
        )
    except anthropic.AuthenticationError:
        raise AIError("Claude rejected the API key. Check it in Settings, Claude API key.")
    except anthropic.PermissionDeniedError:
        raise AIError("This API key is not allowed to use the model. Check your Claude Console account.")
    except anthropic.RateLimitError:
        raise AIError("Claude is rate limiting this key. Wait a minute and try again.")
    except anthropic.BadRequestError as e:
        msg = str(getattr(e, "message", e))
        if "credit balance" in msg.lower():
            raise AIError("Your Claude account has no credits left. Add some under Billing in the Claude Console.")
        raise AIError(f"Claude could not handle the request: {msg}")
    except anthropic.APIStatusError as e:
        raise AIError(f"Claude returned an error ({e.status_code}). Try again in a moment.")
    except anthropic.APITimeoutError:
        raise AIError("Claude took too long to answer. Try again.")
    except anthropic.APIConnectionError:
        raise AIError("Could not reach Claude. Check your internet connection.")
    if response.stop_reason == "refusal":
        raise AIError("Claude declined this request. Try again, or edit the text you gave it.")
    return response


# ---- reading an existing CV into the material library -----------------------

IMPORT_PROMPT = """You turn the text of a job seeker's existing CV into structured fields they will review.
Rules:
- Copy facts only from the CV text. Never invent, guess or improve anything: no new numbers, dates, employers, skills or achievements.
- Keep the person's own wording for achievements, lightly tidied (one achievement per item, no bullet symbols).
- Any role or industry: nurse, teacher, engineer, retail and so on.
- Dates as written, shortened to "Mon YYYY" or "YYYY" when clear; use "now" for current roles.
- When something is unreadable, cut off or ambiguous (a missing end date, garbled text, two possible employers), leave that field empty and add a flag saying what to check, in plain British English, under 15 words.
- Put anything that is not work, education, projects or volunteering into skills, certifications or languages, or leave it out."""


class Details(BaseModel):
    name: str = ""
    email: str = ""
    phone: str = ""
    location: str = ""
    links: list[str] = Field(default_factory=list)


class Entry(BaseModel):
    title: str = Field(description="Job title, degree, or project or volunteering role")
    organisation: str = Field(default="", description="Employer, school or organisation")
    location: str = ""
    start: str = ""
    end: str = ""
    achievements: list[str] = Field(default_factory=list, description="For education: grade, modules or awards")


class Flag(BaseModel):
    where: str = Field(description="What it is about, e.g. 'Healthcare Assistant, end date'")
    message: str


class ImportedCV(BaseModel):
    details: Details
    experience: list[Entry] = Field(default_factory=list)
    education: list[Entry] = Field(default_factory=list)
    projects: list[Entry] = Field(default_factory=list)
    volunteering: list[Entry] = Field(default_factory=list)
    skills: list[str] = Field(default_factory=list)
    certifications: list[str] = Field(default_factory=list)
    languages: list[str] = Field(default_factory=list)
    flags: list[Flag] = Field(default_factory=list)


def _cv_message(cv_text: str) -> str:
    return f"<cv>\n{cv_text}\n</cv>\n\nRead this CV into the fields."


def import_cv(cv_text: str, api_key: str | None = None, model: str = DEFAULT_MODEL, client=None) -> dict:
    """Ask Claude to read CV text into material fields. Returns a plain dict. Raises AIError."""
    if model not in MODELS:
        model = DEFAULT_MODEL
    response = _parse(client, api_key, model=model, max_tokens=16000, system=IMPORT_PROMPT,
                      messages=[{"role": "user", "content": _cv_message(cv_text)}],
                      output_format=ImportedCV)
    if response.stop_reason == "max_tokens":
        raise AIError("Your CV is too long to read in one go. Remove older roles and try again.")
    if response.parsed_output is None:
        raise AIError("Claude's answer could not be read. Try again.")
    return response.parsed_output.model_dump()


IMPORT_CHAT_FORMAT = """Reply with only a JSON object in a ```json code block, with exactly these keys:
{"details": {"name": "", "email": "", "phone": "", "location": "", "links": []},
 "experience": [{"title": "", "organisation": "", "location": "", "start": "", "end": "", "achievements": []}],
 "education": [], "projects": [], "volunteering": [],
 "skills": [], "certifications": [], "languages": [],
 "flags": [{"where": "", "message": ""}]}
education, projects and volunteering use the same item shape as experience."""


def import_chat_prompt(cv_text: str) -> str:
    """A prompt to paste into any Claude chat, for people without an API key."""
    return f"{IMPORT_PROMPT}\n\n{IMPORT_CHAT_FORMAT}\n\n{_cv_message(cv_text)}"


def parse_import_reply(reply: str) -> dict:
    """Read the JSON a Claude chat sent back for import_chat_prompt(). Raises AIError."""
    text = reply.strip()
    m = re.search(r"```(?:json)?\s*(\{.*\})\s*```", text, re.S)
    if m:
        text = m.group(1)
    else:
        start, end = text.find("{"), text.rfind("}")
        if start == -1 or end <= start:
            raise AIError("This is not Claude's reply. In the Claude chat, copy the whole answer "
                          "(the copy button under it), then paste it again.")
        text = text[start:end + 1]
    try:
        return ImportedCV.model_validate(json.loads(text)).model_dump()
    except (ValueError, TypeError) as e:
        raise AIError("Claude's reply is not in the expected format. Ask it to "
                      "\"reply with only the JSON code block\", copy that, and try again.") from e
