"""User settings stored in settings.json next to jobs/ (see paths.data_root).

Replaces editing CANDIDATE_NAME in the source, so one build works for anyone.
"""
import json
from pathlib import Path

from src import paths

# AI model choices (see src/ai.py), best first, with a rough cost per application.
AI_MODELS = {
    "claude-opus-5-5": "Claude Opus 5.5 (best writing, about $0.10 per application)",
    "claude-sonnet-5-5": "Claude Sonnet 5.5 (about $0.05 per application)",
    "claude-haiku-5-5": "Claude Haiku 5.5 (cheapest, under $0.01 per application)",
}

DEFAULTS = {
    "candidate_name": "",
    "ai_model": "claude-opus-5-5",  # see ai.MODELS; the API key lives in the system keychain
}


def settings_file() -> Path:
    return paths.data_root() / "settings.json"


def load_settings() -> dict:
    data = dict(DEFAULTS)
    try:
        stored = json.loads(settings_file().read_text(encoding="utf-8"))
        if isinstance(stored, dict):
            data.update({k: v for k, v in stored.items() if k in DEFAULTS})
    except (OSError, ValueError):
        pass
    return data


def save_settings(data: dict) -> None:
    merged = load_settings()
    merged.update({k: v for k, v in data.items() if k in DEFAULTS})
    f = settings_file()
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text(json.dumps(merged, indent=2, ensure_ascii=False), encoding="utf-8")
