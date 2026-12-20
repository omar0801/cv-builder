"""Small windows: LaTeX log viewer, missing engine, name and API key prompts, help. Main thread only."""
import tkinter as tk
from tkinter import ttk, messagebox
from pathlib import Path

from src import paths, latex
from src.ui_widgets import ERROR_FG, MOD_LABEL, RETURN_LABEL


def _center_on(win, root) -> None:
    win.update_idletasks()
    w, h = win.winfo_reqwidth(), win.winfo_reqheight()
    x = root.winfo_rootx() + max(0, (root.winfo_width() - w) // 2)
    y = root.winfo_rooty() + max(0, (root.winfo_height() - h) // 3)
    win.geometry(f"+{x}+{y}")


def show_log_excerpt(log_path: str, parent) -> None:
    try:
        txt = Path(log_path).read_text(encoding="utf-8", errors="ignore")
        head = latex.first_tex_error_line(txt)
        tail = "\n".join(txt.splitlines()[-150:])
    except Exception as e:
        head = None
        tail = f"Could not read the log: {e}"
    win = tk.Toplevel(parent)
    win.title("LaTeX log")
    win.geometry("900x600")
    frm = ttk.Frame(win, padding=12)
    frm.pack(fill="both", expand=True)
    frm.columnconfigure(0, weight=1)
    frm.rowconfigure(1, weight=1)
    if head:
        ttk.Label(frm, text=f"First error: {head}", foreground=ERROR_FG, anchor="w",
                  wraplength=860, justify="left").grid(row=0, column=0, columnspan=2, sticky="we", pady=(0, 8))
    t = tk.Text(frm, wrap="none", font="TkFixedFont")
    vsb = ttk.Scrollbar(frm, orient="vertical", command=t.yview)
    hsb = ttk.Scrollbar(frm, orient="horizontal", command=t.xview)
    t.configure(yscrollcommand=vsb.set, xscrollcommand=hsb.set)
    t.grid(row=1, column=0, sticky="nsew")
    vsb.grid(row=1, column=1, sticky="ns")
    hsb.grid(row=2, column=0, sticky="ew")
    t.insert("1.0", tail)
    t.see("end")
    t.configure(state="disabled")
    btns = ttk.Frame(frm)
    btns.grid(row=3, column=0, columnspan=2, sticky="e", pady=(12, 0))
    ttk.Button(btns, text="Open full log", command=lambda: paths.open_path(log_path)).pack(side="right")
    win.bind("<Escape>", lambda _e: win.destroy())


def explain_missing_pdflatex(root) -> None:
    """Shown when no LaTeX engine is available (only possible when running from source:
    installed apps bundle Tectonic)."""
    msg = (
        "No LaTeX engine was found, so the PDFs cannot be made.\n\n"
        "Fix (pick one):\n"
        "1) Get the bundled engine: in the project folder run\n"
        "   python scripts/fetch_tectonic.py\n"
        "2) Or install a TeX distribution: MiKTeX (Windows), MacTeX or BasicTeX (Mac),\n"
        "   then reopen this app.\n\n"
        "Or untick the 'Compile ... to PDF' options to make only the .tex files."
    )
    messagebox.showerror("No LaTeX engine", msg, parent=root)


def ask_candidate_name(root, current: str = "", first_run: bool = False):
    """Modal name prompt. Returns the stripped name, or None if cancelled."""
    win = tk.Toplevel(root)
    win.title("Your name")
    win.transient(root)
    win.resizable(False, False)
    frm = ttk.Frame(win, padding=16)
    frm.pack(fill="both", expand=True)
    frm.columnconfigure(0, weight=1)

    intro = ("What name should appear on your CV and cover letters? "
             "You can change it later in Settings." if first_run
             else "The name that appears on your CV and cover letters, and in their file names.")
    ttk.Label(frm, text=intro, wraplength=380, justify="left").grid(row=0, column=0, sticky="w")
    var = tk.StringVar(value=current)
    entry = ttk.Entry(frm, textvariable=var, width=42)
    entry.grid(row=1, column=0, sticky="we", pady=(10, 16))

    result = {"value": None}

    def save(_e=None):
        result["value"] = var.get().strip()
        win.destroy()

    def cancel(_e=None):
        win.destroy()

    btns = ttk.Frame(frm)
    btns.grid(row=2, column=0, sticky="e")
    save_btn = ttk.Button(btns, text="Save", style="Accent.TButton", command=save)
    cancel_btn = ttk.Button(btns, text="Later" if first_run else "Cancel", command=cancel)
    if paths.IS_MAC:  # macOS: Cancel on the left, default action on the right
        save_btn.pack(side="right")
        cancel_btn.pack(side="right", padx=(0, 8))
    else:
        cancel_btn.pack(side="right")
        save_btn.pack(side="right", padx=(0, 8))

    win.bind("<Return>", save)
    win.bind("<KP_Enter>", save)
    win.bind("<Escape>", cancel)
    win.protocol("WM_DELETE_WINDOW", cancel)
    _center_on(win, root)
    entry.focus_set()
    entry.icursor("end")
    try:
        win.wait_visibility()
        win.grab_set()
    except tk.TclError:
        pass
    root.wait_window(win)
    return result["value"]


def ask_api_key(root, has_key: bool):
    """Modal Claude API key prompt. Returns ("save", key), ("remove", None) or None."""
    win = tk.Toplevel(root)
    win.title("Claude API key")
    win.transient(root)
    win.resizable(False, False)
    frm = ttk.Frame(win, padding=16)
    frm.pack(fill="both", expand=True)
    frm.columnconfigure(0, weight=1)

    intro = ("Suggest with AI sends the job description, your CV sections and your projects "
             "to Claude using your own API key. Each suggestion costs a few cents, billed to "
             "your Claude Console account (Max, Ultra and Team plans include monthly API credits).\n\n"
             "Create a key at platform.claude.com, under API keys. It is stored in "
             + ("the macOS Keychain" if paths.IS_MAC else "Windows Credential Manager" if paths.IS_WINDOWS
                else "your system keychain") + ", not in a file.\n\n"
             "No key? Use Copy prompt and Paste reply instead: they work with any Claude chat, free plan included.")
    ttk.Label(frm, text=intro, wraplength=420, justify="left").grid(row=0, column=0, sticky="w")
    status = "A key is saved. Paste a new one to replace it." if has_key else "No key saved yet."
    ttk.Label(frm, text=status, style="Hint.TLabel").grid(row=1, column=0, sticky="w", pady=(12, 4))
    var = tk.StringVar()
    entry = ttk.Entry(frm, textvariable=var, width=52, show="\u2022")
    entry.grid(row=2, column=0, sticky="we", pady=(0, 16))

    result = {"value": None}

    def save(_e=None):
        key = var.get().strip()
        if key:
            result["value"] = ("save", key)
            win.destroy()

    def remove():
        result["value"] = ("remove", None)
        win.destroy()

    def cancel(_e=None):
        win.destroy()

    btns = ttk.Frame(frm)
    btns.grid(row=3, column=0, sticky="we")
    if has_key:
        ttk.Button(btns, text="Remove saved key", command=remove).pack(side="left")
    save_btn = ttk.Button(btns, text="Save", style="Accent.TButton", command=save)
    cancel_btn = ttk.Button(btns, text="Cancel", command=cancel)
    if paths.IS_MAC:
        save_btn.pack(side="right")
        cancel_btn.pack(side="right", padx=(0, 8))
    else:
        cancel_btn.pack(side="right")
        save_btn.pack(side="right", padx=(0, 8))

    win.bind("<Return>", save)
    win.bind("<KP_Enter>", save)
    win.bind("<Escape>", cancel)
    win.protocol("WM_DELETE_WINDOW", cancel)
    _center_on(win, root)
    entry.focus_set()
    try:
        win.wait_visibility()
        win.grab_set()
    except tk.TclError:
        pass
    root.wait_window(win)
    return result["value"]


def show_help(root) -> None:
    existing = getattr(root, "_help_window", None)
    if existing is not None and existing.winfo_exists():
        existing.deiconify()
        existing.lift()
        return
    win = tk.Toplevel(root)
    root._help_window = win
    win.title("How to use")
    win.transient(root)
    frm = ttk.Frame(win, padding=16)
    frm.pack(fill="both", expand=True)

    sections = [
        ("How it works", (
            "1. Type the company and the role. The job link is optional: it is saved in the "
            "application's notes and the posting page is downloaded if possible.\n"
            "2. In CV, write a summary for this job and click the projects to include.\n"
            "3. Tick Cover letter if you want one, and write its text.\n"
            "4. Press Generate. Every Generate makes a new folder in jobs/<company>/<role> with "
            "the .tex files and PDFs, and the preview on the right shows the result.\n"
            "The form is kept after Generate, so you can fix something and generate again. "
            "Use New application to start from an empty form. History lists past "
            "applications: open their folder, load them back into the form, or duplicate "
            "one as the starting point for a similar job."
        )),
        ("AI suggestions", (
            "Paste the job description into the Job section (or give a job link the app can read). "
            "Claude then picks the best projects, writes the summary and drafts the cover letter "
            "from your own CV sections and projects. Always review and edit the result before Generate.\n"
            "Suggest with AI: one click, needs your Claude API key (Settings, Claude API key). "
            "Costs a few cents per application; pick a cheaper model in Settings, AI model.\n"
            "No API key: press Copy prompt, paste it into a Claude chat (claude.ai or the Claude app, "
            "any plan), copy Claude's whole reply, then press Paste reply."
        )),
        ("Your templates", (
            "The CV is built from base/cv.tex. Your summary is put where that file has the line "
            "\"% PASTE SUMMARY HERE\", and the chosen projects where it has \"% PROJECT PATHS HERE\". "
            "The cover letter text goes where base/cover_letter.tex has \"% PASTE HERE\". "
            "Keep those lines in the templates.\n"
            "Characters such as & % $ # _ are handled for you. Tick \"Summary is raw LaTeX\" only "
            "if you type LaTeX commands yourself. Projects are .tex snippets in the projects "
            "folder; add your own with Add .tex files."
        )),
        ("Keyboard and mouse", (
            f"{MOD_LABEL}+{RETURN_LABEL}: Generate\n"
            "Tab and Shift+Tab: move between fields (also out of the text boxes)\n"
            f"{MOD_LABEL}+mouse wheel over the preview, or {MOD_LABEL}+plus and {MOD_LABEL}+minus: zoom\n"
            f"{MOD_LABEL}+0: reset the preview zoom to 100%; Fit width fills the preview\n"
            "Shift+mouse wheel over the preview: scroll sideways"
        )),
    ]
    row = 0
    for title, body in sections:
        ttk.Label(frm, text=title, style="Heading.TLabel").grid(
            row=row, column=0, sticky="w", pady=(0 if row == 0 else 16, 4))
        ttk.Label(frm, text=body, wraplength=560, justify="left").grid(row=row + 1, column=0, sticky="w")
        row += 2

    btns = ttk.Frame(frm)
    btns.grid(row=row, column=0, sticky="we", pady=(16, 0))
    ttk.Button(btns, text="Open templates folder",
               command=lambda: paths.open_path(paths.rpath("base"))).pack(side="left")
    ttk.Button(btns, text="Close", command=win.destroy).pack(side="right")
    win.bind("<Escape>", lambda _e: win.destroy())
    _center_on(win, root)

