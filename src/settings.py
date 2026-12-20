"""User settings stored in settings.json next to jobs/ (see paths.data_root).

Replaces editing CANDIDATE_NAME in the source, so one build works for anyone.
"""
import json
from pathlib import Path

from src import paths

DEFAULTS = {
    "candidate_name": "",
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
