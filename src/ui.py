"""Main Tkinter window. All Tk calls happen on the main thread.

The build runs on a worker thread via jobs.build_application(); results and
progress come back through a queue that the Tk loop polls (see _pump_events).

Layout:
    menu: File | Settings | Help
    [ Application | History ] tabs  ||  Preview (CV / Cover letter, Open PDF)
    action row + status line under the tabs
"""
import os
import queue
import threading
import tkinter as tk
from dataclasses import asdict
from datetime import datetime
from pathlib import Path
from tkinter import ttk, messagebox, filedialog

import sv_ttk

from src import paths, latex, jobs, settings
from src.ui_dialogs import (show_log_excerpt, explain_missing_pdflatex, ask_candidate_name,
                            ask_api_key, show_help)
from src.ui_widgets import (
    UI_FONT, FONT_SIZE, FONT_SIZE_LG, MOD_KEY, MOD_LABEL, RETURN_LABEL,
    ERROR_FG, WARN_FG, HINT_FG, DROP_FG,
    ScrollableFrame, PreviewPanel, make_tab_move_focus, parse_dnd_file_list,
    widget_under_pointer, is_descendant,
)

try:
    from tkinterdnd2 import TkinterDnD, DND_FILES  # type: ignore
except Exception:
    TkinterDnD = None
    DND_FILES = None

APP_NAME = "CV and Cover Letter Builder"
AI_MODELS = settings.AI_MODELS
LEFT_MIN, PREVIEW_MIN = 440, 320
GROUP_GAP = 12      # space between groups
ROW_GAP = 4         # space between rows inside a group
GROUP_PAD = (12, 8, 12, 12)


def _norm(p) -> str:
    return os.path.normcase(str(Path(p).resolve()))


def _rel_to_data_root(folder: str) -> str:
    try:
        return Path(folder).resolve().relative_to(paths.data_root().resolve()).as_posix()
    except ValueError:
        return str(folder)


def _format_created(created: str) -> str:
    try:
        return datetime.fromisoformat(created).strftime("%Y-%m-%d %H:%M")
    except (TypeError, ValueError):
        return created or ""


def _setup_styles(root) -> None:
    sv_ttk.set_theme("dark")
    style = ttk.Style()
    style.configure(".", font=(UI_FONT, FONT_SIZE))
    for k in ("TCombobox", "TLabel", "TEntry", "TCheckbutton", "TRadiobutton"):
        style.configure(k, font=(UI_FONT, FONT_SIZE_LG))
    root.option_add('*TCombobox*Listbox.font', (UI_FONT, FONT_SIZE_LG))
    style.configure("TLabelframe.Label", font=(UI_FONT, FONT_SIZE_LG, "bold"))
    style.configure("Section.TCheckbutton", font=(UI_FONT, FONT_SIZE_LG, "bold"))
    style.configure("Heading.TLabel", font=(UI_FONT, FONT_SIZE_LG, "bold"))
    style.configure("Hint.TLabel", font=(UI_FONT, FONT_SIZE), foreground=HINT_FG)
    style.configure("Error.TLabel", foreground=ERROR_FG)
    style.configure("Status.TLabel", font=(UI_FONT, FONT_SIZE_LG))
    style.configure("StatusError.TLabel", font=(UI_FONT, FONT_SIZE_LG), foreground=ERROR_FG)
    style.configure("StatusWarn.TLabel", font=(UI_FONT, FONT_SIZE_LG), foreground=WARN_FG)


def _initial_geometry(root) -> None:
    sw, sh = root.winfo_screenwidth(), root.winfo_screenheight()
    w = min(1400, max(960, sw - 80))
    h = min(880, max(600, sh - 110))
    x = max(0, (sw - w) // 2)
    y = max(0, (sh - h) // 3)
    root.geometry(f"{w}x{h}+{x}+{y}")
    root.minsize(min(960, sw), min(600, sh))


class App:
    def __init__(self, root):
        self.root = root
        root.title(APP_NAME)
        _setup_styles(root)
        _initial_geometry(root)

        self.user_settings = settings.load_settings()
        self.projects: list[dict] = []
        self.projects_error = None
        try:
            self.projects = jobs.load_projects()
        except (OSError, ValueError) as e:
            self.projects_error = f"Could not read the project list: {e}"

        self.events: "queue.Queue[tuple]" = queue.Queue()
        self.busy = False
        self.job_folder = None          # folder that "Open job folder" opens
        self.apps: list[dict] = []      # History rows, same order as the tree
        self.invalid: set[str] = set()

        self._build_menu()
        self.paned = ttk.PanedWindow(root, orient="horizontal")
        self.paned.pack(fill="both", expand=True)

        left = ttk.Frame(self.paned, padding=(12, 12, 8, 12))
        left.columnconfigure(0, weight=1)
        left.rowconfigure(0, weight=1)
        self.notebook = ttk.Notebook(left)
        self.notebook.grid(row=0, column=0, sticky="nsew")

        self.scroller = ScrollableFrame(self.notebook, padding=(0, 0, 0, 0))
        self.app_tab = self.scroller
        self.notebook.add(self.scroller, text="Application")
        self._build_form(self.scroller.body)

        self.history_tab = ttk.Frame(self.notebook, padding=GROUP_GAP)
        self.notebook.add(self.history_tab, text="History")
        self._build_history(self.history_tab)
        self.notebook.bind("<<NotebookTabChanged>>", self._on_tab_changed)

        self._build_actions(left)

        self.preview = PreviewPanel(self.paned)
        self.paned.add(left, weight=0)
        self.paned.add(self.preview.frame, weight=1)
        self.paned.bind("<ButtonRelease-1>", self._clamp_sash, add="+")

        self._bind_keys()
        self.clear_form()
        self.blank_state = self.form_state()
        self.snapshot = self.blank_state

        if self.projects_error:
            self.set_status(self.projects_error, "error")
        else:
            self.set_status("Fill in the company and role, then press Generate.")
        self.company_entry.focus_set()
        root.after(80, self._place_sash, 0)
        root.after(100, self._pump_events)
        if not self.user_settings.get("candidate_name", "").strip():
            root.after(400, self._first_run_name)

    # =========================
    # Menu
    # =========================

    def _build_menu(self):
        root = self.root
        menubar = tk.Menu(root)
        file_menu = tk.Menu(menubar, tearoff=0)
        file_menu.add_command(label="New application", command=self.on_new_application)
        file_menu.add_command(label="Generate", accelerator=f"{MOD_LABEL}+{RETURN_LABEL}",
                              command=self.on_generate)
        file_menu.add_separator()
        file_menu.add_command(label="Open jobs folder", command=self._open_jobs_root)
        file_menu.add_command(label="Open projects folder",
                              command=lambda: self._open_dir(jobs.projects_dir()))
        file_menu.add_command(label="Open templates folder",
                              command=lambda: self._open_dir(paths.rpath("base")))
        if not paths.IS_MAC:
            file_menu.add_separator()
            file_menu.add_command(label="Quit", command=root.destroy)
        menubar.add_cascade(label="File", menu=file_menu)

        settings_menu = tk.Menu(menubar, tearoff=0)
        settings_menu.add_command(label="Your name...", command=self.on_edit_name)
        settings_menu.add_command(label="Claude API key...", command=self.on_edit_api_key)
        model_menu = tk.Menu(settings_menu, tearoff=0)
        self.ai_model_var = tk.StringVar(value=self.user_settings.get("ai_model", "claude-opus-5-5"))
        for model_id, label in AI_MODELS.items():
            model_menu.add_radiobutton(label=label, value=model_id, variable=self.ai_model_var,
                                       command=self._save_ai_model)
        settings_menu.add_cascade(label="AI model", menu=model_menu)
        menubar.add_cascade(label="Settings", menu=settings_menu)

        help_menu = tk.Menu(menubar, name="help", tearoff=0)
        help_menu.add_command(label="How to use", command=lambda: show_help(root))
        menubar.add_cascade(label="Help", menu=help_menu)
        root.config(menu=menubar)

        if paths.IS_MAC:
            try:
                root.createcommand("tk::mac::ShowPreferences", self.on_edit_name)
                root.createcommand("tk::mac::ShowHelp", lambda: show_help(root))
            except tk.TclError:
                pass

    def _open_dir(self, d: Path):
        try:
            Path(d).mkdir(parents=True, exist_ok=True)
        except OSError:
            pass
        paths.open_path(str(d))

    def _open_jobs_root(self):
        self._open_dir(paths.jobs_root())

    # =========================
    # Application form
    # =========================

    def _make_text(self, parent, height: int) -> tuple[ttk.Frame, tk.Text]:
        frame = ttk.Frame(parent)
        frame.columnconfigure(0, weight=1)
        frame.rowconfigure(0, weight=1)
        text = tk.Text(frame, width=48, height=height, wrap="word", undo=True,
                       font=(UI_FONT, FONT_SIZE_LG), exportselection=False)
        scroll = ttk.Scrollbar(frame, orient="vertical", command=text.yview)
        text.configure(yscrollcommand=scroll.set)
        text.grid(row=0, column=0, sticky="nsew")
        scroll.grid(row=0, column=1, sticky="ns")
        make_tab_move_focus(text)
        for seq in (f"<{MOD_KEY}-Return>", f"<{MOD_KEY}-KP_Enter>"):
            try:
                text.bind(seq, self.on_generate)  # on_generate returns "break": no newline
            except tk.TclError:
                pass
        return frame, text

    def _watch_text(self, text: tk.Text, counter: tk.StringVar, field: str):
        """Counter that follows every change (typing, paste, programmatic load)."""
        def on_modified(_e=None):
            counter.set(f"{len(text.get('1.0', 'end-1c'))} characters")
            if text.tk.getboolean(text.edit_modified()):
                self._clear_invalid(field)
                text.edit_modified(False)  # re-arm <<Modified>>
        text.bind("<<Modified>>", on_modified)
        on_modified()

    def _build_form(self, body):
        body.columnconfigure(0, weight=1)
        pad = {"padx": GROUP_GAP}

        # ---- Job ----
        job = ttk.Labelframe(body, text="Job", padding=GROUP_PAD)
        job.grid(row=0, column=0, sticky="nsew", pady=(GROUP_GAP, GROUP_GAP), **pad)
        job.columnconfigure(1, weight=1)
        self.company_var = tk.StringVar()
        self.role_var = tk.StringVar()
        self.link_var = tk.StringVar()
        self.company_label = ttk.Label(job, text="Company")
        self.company_label.grid(row=0, column=0, sticky="w", padx=(0, 12), pady=ROW_GAP)
        self.company_entry = ttk.Entry(job, textvariable=self.company_var, width=30)
        self.company_entry.grid(row=0, column=1, sticky="we", pady=ROW_GAP)
        self.role_label = ttk.Label(job, text="Role")
        self.role_label.grid(row=1, column=0, sticky="w", padx=(0, 12), pady=ROW_GAP)
        self.role_entry = ttk.Entry(job, textvariable=self.role_var, width=30)
        self.role_entry.grid(row=1, column=1, sticky="we", pady=ROW_GAP)
        ttk.Label(job, text="Job link").grid(row=2, column=0, sticky="w", padx=(0, 12), pady=ROW_GAP)
        self.link_entry = ttk.Entry(job, textvariable=self.link_var, width=30)
        self.link_entry.grid(row=2, column=1, sticky="we", pady=ROW_GAP)
        ttk.Label(job, text="Optional. Saved with the application; the posting page is downloaded if possible.",
                  style="Hint.TLabel", wraplength=380, justify="left").grid(row=3, column=1, sticky="w")

        dhead = ttk.Frame(job)
        dhead.grid(row=4, column=0, columnspan=2, sticky="we", pady=(GROUP_GAP, ROW_GAP))
        ttk.Label(dhead, text="Job description").pack(side="left")
        ttk.Label(dhead, text="Paste the posting. Used by the AI buttons.",
                  style="Hint.TLabel").pack(side="left", padx=(12, 0))
        self.desc_count = tk.StringVar()
        ttk.Label(dhead, textvariable=self.desc_count, style="Hint.TLabel").pack(side="right")
        dframe, self.desc_text = self._make_text(job, height=5)
        dframe.grid(row=5, column=0, columnspan=2, sticky="nsew")
        self._watch_text(self.desc_text, self.desc_count, "description")

        airow = ttk.Frame(job)
        airow.grid(row=6, column=0, columnspan=2, sticky="we", pady=(ROW_GAP + 2, 0))
        self.ai_btn = ttk.Button(airow, text="Suggest with AI", command=self.on_ai_suggest)
        self.ai_btn.pack(side="left")
        self.copy_prompt_btn = ttk.Button(airow, text="Copy prompt", command=self.on_ai_copy_prompt)
        self.copy_prompt_btn.pack(side="left", padx=(8, 0))
        self.paste_reply_btn = ttk.Button(airow, text="Paste reply", command=self.on_ai_paste_reply)
        self.paste_reply_btn.pack(side="left", padx=(8, 0))
        ttk.Label(job, text="Claude picks projects and writes the summary and cover letter for you to "
                            "review. Suggest with AI needs an API key (Settings). No key? Copy the prompt "
                            "into any Claude chat, copy its reply, then press Paste reply.",
                  style="Hint.TLabel", wraplength=420, justify="left").grid(
            row=7, column=0, columnspan=2, sticky="w", pady=(ROW_GAP, 0))

        # Why Claude picked what it picked; shown after a suggestion, hidden otherwise.
        self.ai_panel = ttk.Frame(job)
        self.ai_panel.grid(row=8, column=0, columnspan=2, sticky="we")
        self.ai_panel.columnconfigure(0, weight=1)
        ttk.Separator(self.ai_panel).grid(row=0, column=0, columnspan=2, sticky="we",
                                          pady=(GROUP_GAP, ROW_GAP))
        ttk.Label(self.ai_panel, text="Claude's suggestions", style="Heading.TLabel").grid(
            row=1, column=0, sticky="w")
        ttk.Button(self.ai_panel, text="Hide", command=self._hide_ai_panel).grid(row=1, column=1, sticky="e")
        self.ai_reasons_var = tk.StringVar()
        self.ai_reasons = ttk.Label(self.ai_panel, textvariable=self.ai_reasons_var,
                                    justify="left", wraplength=420)
        self.ai_reasons.grid(row=2, column=0, columnspan=2, sticky="we", pady=(ROW_GAP, 0))
        self.ai_note_var = tk.StringVar()
        self.ai_note = ttk.Label(self.ai_panel, textvariable=self.ai_note_var, style="StatusWarn.TLabel",
                                 justify="left", wraplength=420)
        self.ai_note.grid(row=3, column=0, columnspan=2, sticky="we", pady=(ROW_GAP, 0))
        for lbl in (self.ai_reasons, self.ai_note):
            lbl.bind("<Configure>", lambda e: e.widget.configure(wraplength=max(200, e.width - 4)))
        self.ai_panel.grid_remove()
        self.company_var.trace_add("write", lambda *_: self._clear_invalid("company"))
        self.role_var.trace_add("write", lambda *_: self._clear_invalid("role"))

        # ---- CV ----
        self.make_cv_var = tk.BooleanVar(value=True)
        self.raw_summary_var = tk.BooleanVar(value=False)
        self.compile_cv_var = tk.BooleanVar(value=True)
        self.cv_group = ttk.Labelframe(body, padding=GROUP_PAD)
        self.cv_group.grid(row=1, column=0, sticky="nsew", pady=(0, GROUP_GAP), **pad)
        cv_toggle = ttk.Checkbutton(self.cv_group, text="CV", style="Section.TCheckbutton",
                                    variable=self.make_cv_var, command=self._toggle_cv)
        self.cv_group.configure(labelwidget=cv_toggle)
        self.cv_group.columnconfigure(0, weight=1)
        self.cv_group.rowconfigure(0, weight=1)

        cv = ttk.Frame(self.cv_group)
        self.cv_body = cv
        cv.grid(row=0, column=0, sticky="nsew")
        cv.columnconfigure(0, weight=1)
        cv.rowconfigure(1, weight=1)
        cv.rowconfigure(4, weight=1)

        head = ttk.Frame(cv)
        head.grid(row=0, column=0, sticky="we", pady=(0, ROW_GAP))
        self.summary_label = ttk.Label(head, text="Summary")
        self.summary_label.pack(side="left")
        self.summary_count = tk.StringVar()
        ttk.Label(head, textvariable=self.summary_count, style="Hint.TLabel").pack(side="right")
        sframe, self.summary_text = self._make_text(cv, height=5)
        sframe.grid(row=1, column=0, sticky="nsew")
        self._watch_text(self.summary_text, self.summary_count, "summary")
        ttk.Checkbutton(cv, text="Summary is raw LaTeX (special characters are not escaped)",
                        variable=self.raw_summary_var).grid(row=2, column=0, sticky="w", pady=(ROW_GAP, 0))

        phead = ttk.Frame(cv)
        phead.grid(row=3, column=0, sticky="we", pady=(GROUP_GAP, ROW_GAP))
        self.projects_label = ttk.Label(phead, text="Projects")
        self.projects_label.pack(side="left")
        ttk.Label(phead, text="Click to select. You can pick several.",
                  style="Hint.TLabel").pack(side="left", padx=(12, 0))
        self.selected_count = tk.StringVar()
        ttk.Label(phead, textvariable=self.selected_count, style="Hint.TLabel").pack(side="right")

        lframe = ttk.Frame(cv)
        lframe.grid(row=4, column=0, sticky="nsew")
        lframe.columnconfigure(0, weight=1)
        lframe.rowconfigure(0, weight=1)
        self.project_list = tk.Listbox(lframe, selectmode=tk.MULTIPLE, height=5, width=40,
                                       exportselection=False, activestyle="none",
                                       font=(UI_FONT, FONT_SIZE_LG), highlightthickness=0)
        pscroll = ttk.Scrollbar(lframe, orient="vertical", command=self.project_list.yview)
        self.project_list.configure(yscrollcommand=pscroll.set)
        self.project_list.grid(row=0, column=0, sticky="nsew")
        pscroll.grid(row=0, column=1, sticky="ns")
        for p in self.projects:
            self.project_list.insert(tk.END, p["name"])
        self.project_list.bind("<<ListboxSelect>>", lambda _e: self._on_projects_changed())

        prow = ttk.Frame(cv)
        prow.grid(row=5, column=0, sticky="we", pady=(ROW_GAP + 2, 0))
        ttk.Button(prow, text="Add .tex files", command=self._add_files_dialog).pack(side="left")
        drop_hint = ("or drop .tex files on the list. They are copied into your projects folder."
                     if TkinterDnD else "They are copied into your projects folder.")
        if not self.projects:
            drop_hint = "No projects yet. " + drop_hint
        ttk.Label(prow, text=drop_hint, style="Hint.TLabel", wraplength=300,
                  justify="left").pack(side="left", padx=(8, 0))

        ttk.Checkbutton(cv, text="Compile CV to PDF", variable=self.compile_cv_var).grid(
            row=6, column=0, sticky="w", pady=(GROUP_GAP, 0))

        self.cv_off = ttk.Label(self.cv_group, text="No CV in this application. Tick CV to include one.",
                                style="Hint.TLabel")
        self.cv_off.grid(row=1, column=0, sticky="w")

        if TkinterDnD is not None and DND_FILES:
            self._enable_drop()

        # ---- Cover letter ----
        self.make_cover_var = tk.BooleanVar(value=False)
        self.compile_cover_var = tk.BooleanVar(value=True)
        self.cover_group = ttk.Labelframe(body, padding=GROUP_PAD)
        self.cover_group.grid(row=2, column=0, sticky="nsew", pady=(0, GROUP_GAP), **pad)
        cover_toggle = ttk.Checkbutton(self.cover_group, text="Cover letter", style="Section.TCheckbutton",
                                       variable=self.make_cover_var, command=self._toggle_cover)
        self.cover_group.configure(labelwidget=cover_toggle)
        self.cover_group.columnconfigure(0, weight=1)
        self.cover_group.rowconfigure(0, weight=1)

        cl = ttk.Frame(self.cover_group)
        self.cover_body = cl
        cl.grid(row=0, column=0, sticky="nsew")
        cl.columnconfigure(0, weight=1)
        cl.rowconfigure(1, weight=1)
        chead = ttk.Frame(cl)
        chead.grid(row=0, column=0, sticky="we", pady=(0, ROW_GAP))
        self.cover_label = ttk.Label(chead, text="Letter text")
        self.cover_label.pack(side="left")
        self.cover_count = tk.StringVar()
        ttk.Label(chead, textvariable=self.cover_count, style="Hint.TLabel").pack(side="right")
        cframe, self.cover_text = self._make_text(cl, height=10)
        cframe.grid(row=1, column=0, sticky="nsew")
        self._watch_text(self.cover_text, self.cover_count, "cover")
        ttk.Checkbutton(cl, text="Compile cover letter to PDF", variable=self.compile_cover_var).grid(
            row=2, column=0, sticky="w", pady=(GROUP_GAP, 0))

        self.cover_off = ttk.Label(self.cover_group,
                                   text="No cover letter in this application. Tick Cover letter to write one.",
                                   style="Hint.TLabel")
        self.cover_off.grid(row=1, column=0, sticky="w")

        # ---- shared option ----
        self.clean_var = tk.BooleanVar(value=True)
        ttk.Checkbutton(body, text="Clean up LaTeX temporary files after compiling",
                        variable=self.clean_var).grid(row=3, column=0, sticky="w",
                                                      pady=(0, GROUP_GAP), **pad)
        self.form_body = body

    def _toggle_cv(self):
        # The compile setting is never changed here, so ticking CV again restores it.
        on = self.make_cv_var.get()
        if on:
            self.cv_off.grid_remove()
            self.cv_body.grid()
        else:
            self.cv_body.grid_remove()
            self.cv_off.grid()
            self._clear_invalid("summary")
            self._clear_invalid("projects")
        self.form_body.rowconfigure(1, weight=3 if on else 0)
        self._clear_invalid("nothing")
        self.scroller.refresh_later()

    def _toggle_cover(self):
        on = self.make_cover_var.get()
        if on:
            self.cover_off.grid_remove()
            self.cover_body.grid()
        else:
            self.cover_body.grid_remove()
            self.cover_off.grid()
            self._clear_invalid("cover")
        self.form_body.rowconfigure(2, weight=2 if on else 0)
        self._clear_invalid("nothing")
        self.scroller.refresh_later()

    def _on_projects_changed(self):
        n = len(self.project_list.curselection())
        self.selected_count.set(f"{n} selected" if n else "")
        if n:
            self._clear_invalid("projects")

    # ----- projects -----

    def _enable_drop(self):
        lb = self.project_list

        def on_enter(_e):
            lb.configure(highlightthickness=2, highlightbackground=DROP_FG, highlightcolor=DROP_FG)

        def on_leave(_e):
            lb.configure(highlightthickness=0)

        def on_drop(e):
            lb.configure(highlightthickness=0)
            self.add_project_paths(parse_dnd_file_list(e.data))
            return "break"

        lb.drop_target_register(DND_FILES)
        lb.dnd_bind("<<DropEnter>>", on_enter)
        lb.dnd_bind("<<DropLeave>>", on_leave)
        lb.dnd_bind("<<Drop>>", on_drop)

    def _add_files_dialog(self):
        files = filedialog.askopenfilenames(parent=self.root, title="Select .tex project files",
                                            filetypes=[("TeX files", "*.tex")])
        if files:
            self.add_project_paths(list(files))

    def add_project_paths(self, paths_in: list[str]):
        known = {_norm(p["path"]): i for i, p in enumerate(self.projects)}
        added, skipped, errors = 0, 0, []
        for pth in paths_in:
            src = Path(pth)
            if src.suffix.lower() != ".tex" or not src.is_file():
                skipped += 1
                continue
            try:
                dest = jobs.copy_tex_into_projects(src.resolve())
            except OSError as e:
                errors.append(f"{src.name}: {e}")
                continue
            key = _norm(dest)
            idx = known.get(key)
            if idx is None:
                self.projects.append({"name": dest.stem.replace("_", " ").title(),
                                      "path": str(Path(dest).resolve())})
                self.project_list.insert(tk.END, self.projects[-1]["name"])
                idx = len(self.projects) - 1
                known[key] = idx
                added += 1
            self.project_list.selection_set(idx)
            self.project_list.see(idx)
        self._on_projects_changed()
        if errors:
            self.set_status("Could not copy " + "; ".join(errors), "error")
        elif added:
            msg = f"Added {added} project{'s' if added != 1 else ''} and selected {'them' if added != 1 else 'it'}."
            if skipped:
                msg += f" Skipped {skipped} file{'s' if skipped != 1 else ''} that {'are' if skipped != 1 else 'is'} not .tex."
            self.set_status(msg)
        elif skipped:
            self.set_status("Only .tex files can be added as projects.", "warn")
        elif paths_in:
            self.set_status("Those projects are already in the list; they are now selected.")

    # =========================
    # Form state
    # =========================

    @staticmethod
    def _set_text(text: tk.Text, value: str):
        text.delete("1.0", "end")
        if value:
            text.insert("1.0", value)
        text.edit_reset()

    def read_form(self) -> jobs.BuildRequest:
        selected = [self.projects[i]["path"] for i in self.project_list.curselection()]
        return jobs.BuildRequest(
            company=self.company_var.get().strip(),
            role=self.role_var.get().strip(),
            job_link=self.link_var.get().strip(),
            job_description=self.desc_text.get("1.0", "end-1c").strip(),
            candidate_name=self.user_settings.get("candidate_name", "").strip(),
            make_cv=self.make_cv_var.get(),
            summary=self.summary_text.get("1.0", "end-1c").strip(),
            raw_summary=self.raw_summary_var.get(),
            project_paths=selected,
            compile_cv=self.compile_cv_var.get(),
            make_cover=self.make_cover_var.get(),
            cover_body=self.cover_text.get("1.0", "end-1c").strip(),
            compile_cover=self.compile_cover_var.get(),
            clean_junk=self.clean_var.get(),
        )

    def form_state(self) -> tuple:
        d = asdict(self.read_form())
        d.pop("candidate_name", None)
        return tuple(sorted((k, tuple(v) if isinstance(v, list) else v) for k, v in d.items()))

    def fill_form(self, req: jobs.BuildRequest, keep_job: bool = True) -> list[str]:
        """Fill every field from a saved request. Returns names of projects not found."""
        self.company_var.set(req.company if keep_job else "")
        self.role_var.set(req.role if keep_job else "")
        self.link_var.set(req.job_link if keep_job else "")
        self._set_text(self.desc_text, (req.job_description or "") if keep_job else "")
        self._hide_ai_panel()
        self.make_cv_var.set(bool(req.make_cv))
        self._set_text(self.summary_text, req.summary or "")
        self.raw_summary_var.set(bool(req.raw_summary))
        self.compile_cv_var.set(bool(req.compile_cv))
        self.make_cover_var.set(bool(req.make_cover))
        self._set_text(self.cover_text, req.cover_body or "")
        self.compile_cover_var.set(bool(req.compile_cover))
        self.clean_var.set(bool(req.clean_junk))

        lookup = {_norm(p["path"]): i for i, p in enumerate(self.projects)}
        self.project_list.selection_clear(0, tk.END)
        missing = []
        for p in req.project_paths or []:
            idx = lookup.get(_norm(p))
            if idx is None:
                missing.append(Path(p).stem.replace("_", " "))
            else:
                self.project_list.selection_set(idx)
        sel = self.project_list.curselection()
        if sel:
            self.project_list.see(sel[0])
        self._on_projects_changed()
        self._toggle_cv()
        self._toggle_cover()
        self._clear_all_invalid()
        return missing

    def clear_form(self):
        self.company_var.set("")
        self.role_var.set("")
        self.link_var.set("")
        self._set_text(self.desc_text, "")
        self._hide_ai_panel()
        self.make_cv_var.set(True)
        self._set_text(self.summary_text, "")
        self.raw_summary_var.set(False)
        self.project_list.selection_clear(0, tk.END)
        self.compile_cv_var.set(True)
        self.make_cover_var.set(False)
        self._set_text(self.cover_text, "")
        self.compile_cover_var.set(True)
        self.clean_var.set(True)
        self._on_projects_changed()
        self._toggle_cv()
        self._toggle_cover()
        self._clear_all_invalid()

    def _confirm_discard(self, action: str) -> bool:
        state = self.form_state()
        if state == self.snapshot or state == self.blank_state:
            return True
        return messagebox.askyesno(
            "Discard changes?",
            f"The form has changes that have not been generated yet. {action} anyway?",
            icon="warning", parent=self.root)

    # =========================
    # Inline validation
    # =========================

    def _field_widgets(self, field: str):
        return {
            "company": (self.company_label, self.company_entry),
            "role": (self.role_label, self.role_entry),
            "summary": (self.summary_label, None),
            "projects": (self.projects_label, None),
            "cover": (self.cover_label, None),
            "nothing": (None, None),
        }[field]

    def _mark_invalid(self, field: str):
        self.invalid.add(field)
        label, entry = self._field_widgets(field)
        if label is not None:
            label.configure(style="Error.TLabel")
        if entry is not None:
            entry.state(["invalid"])

    def _clear_invalid(self, field: str):
        if field not in self.invalid:
            return
        self.invalid.discard(field)
        label, entry = self._field_widgets(field)
        if label is not None:
            label.configure(style="TLabel")
        if entry is not None:
            entry.state(["!invalid"])
        if not self.invalid and self.status_kind == "error" and self.status_is_validation:
            self.set_status("Ready. Press Generate when you are done.")

    def _clear_all_invalid(self):
        for f in list(self.invalid):
            self._clear_invalid(f)

    def validate(self, req: jobs.BuildRequest) -> bool:
        self._clear_all_invalid()
        missing, focus = [], None
        if not req.company:
            self._mark_invalid("company")
            missing.append("company")
            focus = focus or self.company_entry
        if not req.role:
            self._mark_invalid("role")
            missing.append("role")
            focus = focus or self.role_entry
        if req.make_cv and not req.summary:
            self._mark_invalid("summary")
            missing.append("CV summary")
            focus = focus or self.summary_text
        if req.make_cv and not req.project_paths:
            self._mark_invalid("projects")
            missing.append("at least one project")
            focus = focus or self.project_list
        if req.make_cover and not req.cover_body:
            self._mark_invalid("cover")
            missing.append("cover letter text")
            focus = focus or self.cover_text

        if missing:
            msg = "Missing: " + ", ".join(missing) + "."
            section_fields = {"CV summary", "at least one project", "cover letter text"}
            if section_fields.intersection(missing):
                msg += " Fill in the highlighted fields, or untick the section you do not need."
            self.set_status(msg, "error", validation=True)
        elif not req.make_cv and not req.make_cover:
            self.invalid.add("nothing")
            self.set_status("Nothing to generate: tick CV or Cover letter.", "error", validation=True)
        else:
            return True
        self.notebook.select(self.app_tab)
        if focus is not None:
            focus.focus_set()
        return False

    # =========================
    # History
    # =========================

    def _build_history(self, tab):
        tab.columnconfigure(0, weight=1)
        tab.rowconfigure(0, weight=1)
        tframe = ttk.Frame(tab)
        tframe.grid(row=0, column=0, sticky="nsew")
        tframe.columnconfigure(0, weight=1)
        tframe.rowconfigure(0, weight=1)
        self.tree = ttk.Treeview(tframe, columns=("company", "role", "created"),
                                 show="headings", selectmode="browse")
        for col, title, width in (("company", "Company", 140), ("role", "Role", 170), ("created", "Created", 130)):
            self.tree.heading(col, text=title, anchor="w")
            self.tree.column(col, width=width, minwidth=80, anchor="w", stretch=(col != "created"))
        tscroll = ttk.Scrollbar(tframe, orient="vertical", command=self.tree.yview)
        self.tree.configure(yscrollcommand=tscroll.set)
        self.tree.grid(row=0, column=0, sticky="nsew")
        tscroll.grid(row=0, column=1, sticky="ns")
        self.tree.bind("<<TreeviewSelect>>", lambda _e: self._update_history_buttons())
        self.tree.bind("<Double-1>", self._on_history_double)

        btns = ttk.Frame(tab)
        btns.grid(row=1, column=0, sticky="we", pady=(GROUP_GAP, 0))
        self.h_open = ttk.Button(btns, text="Open folder", command=self.history_open)
        self.h_open.pack(side="left")
        self.h_load = ttk.Button(btns, text="Load into form", command=self.history_load)
        self.h_load.pack(side="left", padx=(8, 0))
        self.h_dup = ttk.Button(btns, text="Duplicate as new", command=self.history_duplicate)
        self.h_dup.pack(side="left", padx=(8, 0))

        self.history_info = tk.StringVar()
        ttk.Label(tab, textvariable=self.history_info, style="Hint.TLabel", wraplength=440,
                  justify="left").grid(row=2, column=0, sticky="w", pady=(8, 0))
        self._update_history_buttons()

    def refresh_history(self, select_folder=None):
        prev = self._selected_app()
        keep = select_folder or (prev["folder"] if prev else None)
        try:
            self.apps = jobs.list_applications()
        except OSError as e:
            self.apps = []
            self.history_info.set(f"Could not read the jobs folder: {e}")
        self.tree.delete(*self.tree.get_children())
        for i, a in enumerate(self.apps):
            self.tree.insert("", "end", iid=str(i),
                             values=(a.get("company", ""), a.get("role", ""), _format_created(a.get("created", ""))))
            if keep and _norm(a["folder"]) == _norm(keep):
                self.tree.selection_set(str(i))
                self.tree.see(str(i))
        if not self.apps:
            self.history_info.set("No applications yet. Each time you press Generate, the application is listed here.")
        else:
            self.history_info.set(
                "Load into form fills every field, to fix and regenerate this application. "
                "Duplicate as new keeps the summary, projects and cover letter but clears the "
                "company, role and link, for a similar job. Generate always makes a new folder. "
                "Applications made with older versions can only be opened.")
        self._update_history_buttons()

    def _selected_app(self):
        sel = self.tree.selection() if hasattr(self, "tree") else ()
        if not sel:
            return None
        try:
            return self.apps[int(sel[0])]
        except (ValueError, IndexError):
            return None

    def _update_history_buttons(self):
        app = self._selected_app()
        self.h_open.state(["!disabled"] if app else ["disabled"])
        can_load = bool(app and app.get("request") is not None)
        for b in (self.h_load, self.h_dup):
            b.state(["!disabled"] if can_load else ["disabled"])

    def _on_tab_changed(self, _e=None):
        if self.notebook.select() == str(self.history_tab):
            self.refresh_history()

    def _on_history_double(self, _e=None):
        app = self._selected_app()
        if not app:
            return
        if app.get("request") is not None:
            self.history_load()
        else:
            self.history_open()
        return "break"

    def history_open(self):
        app = self._selected_app()
        if app:
            paths.open_path(app["folder"])

    @staticmethod
    def _find_pdfs(folder: str):
        f = Path(folder)
        cv = next(iter(sorted(f.glob("*_CV.pdf"))), None)
        cover = next(iter(sorted(f.glob("*_Cover_Letter.pdf"))), None)
        return (str(cv) if cv else None), (str(cover) if cover else None)

    def history_load(self):
        app = self._selected_app()
        if not app or app.get("request") is None:
            return
        if not self._confirm_discard("Load the application"):
            return
        missing = self.fill_form(app["request"], keep_job=True)
        self.snapshot = self.form_state()
        self._hide_log()
        self._set_job_folder(app["folder"])
        cv_pdf, cover_pdf = self._find_pdfs(app["folder"])
        self.preview.set_documents(cv_pdf, cover_pdf)
        self.notebook.select(self.app_tab)
        msg = (f"Loaded {app['company']}, {app['role']}. Generate makes a new folder; "
               f"the old one is kept.")
        self._report_missing_projects(msg, missing)
        self.company_entry.focus_set()

    def history_duplicate(self):
        app = self._selected_app()
        if not app or app.get("request") is None:
            return
        if not self._confirm_discard("Duplicate the application"):
            return
        missing = self.fill_form(app["request"], keep_job=False)
        self.snapshot = self.form_state()
        self._hide_log()
        self._set_job_folder(None)
        self.preview.set_documents(None, None)
        self.notebook.select(self.app_tab)
        msg = f"Copied from {app['company']}, {app['role']}. Add the new company and role, then press Generate."
        self._report_missing_projects(msg, missing)
        self.company_entry.focus_set()

    def _report_missing_projects(self, msg: str, missing: list[str]):
        if missing:
            self.set_status(msg + " Not found in your projects any more: " + ", ".join(missing) + ".", "warn")
        else:
            self.set_status(msg)

    # =========================
    # Actions and status
    # =========================

    def _build_actions(self, parent):
        row = ttk.Frame(parent)
        row.grid(row=1, column=0, sticky="we", pady=(GROUP_GAP, 0))
        self.generate_btn = ttk.Button(row, text=f"Generate ({MOD_LABEL}+{RETURN_LABEL})",
                                       style="Accent.TButton", command=self.on_generate)
        self.generate_btn.pack(side="left")
        self.open_folder_btn = ttk.Button(row, text="Open job folder", command=self._open_job_folder)
        self.open_folder_btn.pack(side="left", padx=(8, 0))
        self.open_folder_btn.state(["disabled"])
        self.new_btn = ttk.Button(row, text="New application", command=self.on_new_application)
        self.new_btn.pack(side="left", padx=(8, 0))

        srow = ttk.Frame(parent)
        srow.grid(row=2, column=0, sticky="we", pady=(8, 0))
        srow.columnconfigure(0, weight=1)
        self.status_var = tk.StringVar()
        self.status_label = ttk.Label(srow, textvariable=self.status_var, style="Status.TLabel",
                                      anchor="w", justify="left", wraplength=420)
        self.status_label.grid(row=0, column=0, sticky="we")
        self.status_label.bind("<Configure>", lambda e: self.status_label.configure(
            wraplength=max(200, e.width - 8)))
        self.log_btn = ttk.Button(srow, text="Show LaTeX log", command=self._show_log)
        self.log_btn.grid(row=0, column=1, sticky="ne", padx=(8, 0))
        self.log_btn.grid_remove()
        self.log_path = None
        self.status_kind = "info"
        self.status_is_validation = False

    def set_status(self, text: str, kind: str = "info", validation: bool = False):
        self.status_var.set(text)
        self.status_kind = kind
        self.status_is_validation = validation
        style = {"error": "StatusError.TLabel", "warn": "StatusWarn.TLabel"}.get(kind, "Status.TLabel")
        self.status_label.configure(style=style)

    def _set_job_folder(self, folder):
        self.job_folder = folder
        self.open_folder_btn.state(["!disabled"] if folder else ["disabled"])

    def _open_job_folder(self):
        if self.job_folder:
            paths.open_path(self.job_folder)

    def _show_log(self):
        if self.log_path:
            show_log_excerpt(self.log_path, self.root)

    def _hide_log(self):
        self.log_path = None
        self.log_btn.grid_remove()

    def on_new_application(self):
        if self.busy:
            return
        if not self._confirm_discard("Start a new application"):
            return
        self.clear_form()
        self.snapshot = self.blank_state
        self._set_job_folder(None)
        self._hide_log()
        self.preview.set_documents(None, None)
        self.notebook.select(self.app_tab)
        self.scroller.canvas.yview_moveto(0)
        self.set_status("New application. Fill in the company and role, then press Generate.")
        self.company_entry.focus_set()

    def on_edit_name(self):
        name = ask_candidate_name(self.root, self.user_settings.get("candidate_name", ""))
        if name is not None:
            self._save_name(name)

    def _first_run_name(self):
        name = ask_candidate_name(self.root, "", first_run=True)
        if name:
            self._save_name(name)
        else:
            self.set_status("Your name is not set yet, so it will not appear on your documents. "
                            "Set it in Settings, Your name.", "warn")

    def _save_name(self, name: str):
        self.user_settings["candidate_name"] = name
        try:
            settings.save_settings({"candidate_name": name})
        except OSError as e:
            self.set_status(f"Could not save your name: {e}", "error")
            return
        self.set_status(f"Saved your name: {name}." if name else "Your name was cleared.")

    # =========================
    # AI suggestions (src/ai.py)
    # =========================

    def on_edit_api_key(self):
        from src import ai
        answer = ask_api_key(self.root, bool(ai.get_api_key()))
        if answer is None:
            return
        action, key = answer
        try:
            ai.save_api_key(key if action == "save" else "")
        except ai.AIError as e:
            self.set_status(str(e), "error")
            return
        self.set_status("Saved your Claude API key." if action == "save" else "Removed the saved Claude API key.")

    def _save_ai_model(self):
        model = self.ai_model_var.get()
        self.user_settings["ai_model"] = model
        try:
            settings.save_settings({"ai_model": model})
        except OSError as e:
            self.set_status(f"Could not save the setting: {e}", "error")
            return
        self.set_status(f"AI model: {AI_MODELS.get(model, model)}.")

    def _ai_job_inputs(self):
        """(company, role, description text, job link) from the form."""
        return (self.company_var.get().strip(), self.role_var.get().strip(),
                self.desc_text.get("1.0", "end-1c").strip(), self.link_var.get().strip())

    def _ai_fill_description(self, fetched: str):
        """Show a description downloaded from the job link, so it is visible and saved."""
        if fetched and not self.desc_text.get("1.0", "end-1c").strip():
            self._set_text(self.desc_text, fetched)

    @staticmethod
    def _ai_error_text(err: Exception) -> str:
        from src import ai
        if isinstance(err, ai.AIError):
            return str(err)
        return f"AI suggestion failed: {' '.join(str(err).split()) or err.__class__.__name__}"

    def _ai_will_replace(self) -> bool:
        """Ask before replacing text the user already wrote."""
        has_text = (self.summary_text.get("1.0", "end-1c").strip()
                    or self.cover_text.get("1.0", "end-1c").strip())
        if not has_text:
            return True
        return messagebox.askyesno(
            "Replace your text?",
            "Claude's suggestions replace the current summary, cover letter and project selection. Continue?",
            parent=self.root)

    def _ai_start(self, status: str, job: callable):
        """Run job() -> (kind, value) on a worker thread; it may download the job link first."""
        company, role, desc, link = self._ai_job_inputs()
        if not desc and not link:
            self.set_status("Paste the job description first (or add a job link).", "warn")
            self.desc_text.focus_set()
            return
        if not self.projects:
            self.set_status("Your project list is empty. Add some .tex projects first.", "warn")
            return
        projects = [dict(p) for p in self.projects]
        events = self.events

        def work():
            fetched = ""
            try:
                text = desc
                if not text:
                    from src import ai
                    events.put(("progress", "Reading the job link..."))
                    fetched = text = ai.fetch_job_text(link)  # raises AIError saying why not
                events.put(("progress", status))
                kind, value = job(company, role, text, projects)
                events.put((kind, (value, fetched)))
            except Exception as e:
                events.put(("ai_error", (e, fetched)))

        self.set_busy(True)
        self.set_status(status)
        threading.Thread(target=work, daemon=True).start()

    def on_ai_suggest(self):
        if self.busy:
            return
        from src import ai
        if not ai.get_api_key():
            if messagebox.askyesno(
                    "Claude API key needed",
                    "Suggest with AI needs a Claude API key. Add one now?\n\n"
                    "No key? Use Copy prompt and Paste reply instead: they work with any Claude chat.",
                    parent=self.root):
                self.on_edit_api_key()
            if not ai.get_api_key():
                return
        if not self._ai_will_replace():
            return
        model = self.ai_model_var.get()

        def job(company, role, text, projects):
            return "ai_done", ai.suggest(company, role, text, projects, model=model)

        self._ai_start("Asking Claude for suggestions (usually 20 to 60 seconds)...", job)

    def on_ai_copy_prompt(self):
        if self.busy:
            return
        from src import ai

        def job(company, role, text, projects):
            return "ai_prompt", ai.chat_prompt(company, role, text, projects)

        self._ai_start("Preparing the prompt...", job)

    def _copy_prompt_text(self, prompt: str):
        self.root.clipboard_clear()
        self.root.clipboard_append(prompt)
        self.set_status("Prompt copied. Paste it into a Claude chat (claude.ai or the Claude app), "
                        "copy Claude's whole reply, then press Paste reply.")

    def on_ai_paste_reply(self):
        if self.busy:
            return
        from src import ai
        try:
            reply = self.root.clipboard_get()
        except tk.TclError:
            reply = ""
        try:
            result = ai.parse_chat_reply(reply, self.projects)
        except ai.AIError as e:
            self.set_status(str(e), "error")
            return
        if self._ai_will_replace():
            self._apply_ai(result)

    def _apply_ai(self, result):
        if not self.make_cv_var.get():
            self.make_cv_var.set(True)
            self._toggle_cv()
        self.raw_summary_var.set(False)
        self._set_text(self.summary_text, result.summary)
        lookup = {_norm(p["path"]): i for i, p in enumerate(self.projects)}
        self.project_list.selection_clear(0, tk.END)
        for pth in result.project_paths:
            idx = lookup.get(_norm(pth))
            if idx is not None:
                self.project_list.selection_set(idx)
        sel = self.project_list.curselection()
        if sel:
            self.project_list.see(sel[0])
        self._on_projects_changed()
        if result.cover_letter:
            if not self.make_cover_var.get():
                self.make_cover_var.set(True)
                self._toggle_cover()
            self._set_text(self.cover_text, result.cover_letter)
        self._clear_all_invalid()

        n = len(result.project_paths)
        self._show_ai_panel(result)
        self.set_status(f"Claude picked {n} project{'s' if n != 1 else ''} and wrote the summary and "
                        "cover letter. Review and edit them, then press Generate.")

    def _show_ai_panel(self, result):
        reasons = "\n".join(f"\u2022 {name}: {why}" for name, why in result.reasons.items())
        self.ai_reasons_var.set(reasons or "No projects matched this job.")
        notes = result.warnings + ([result.notes] if result.notes else [])
        self.ai_note_var.set("Check: " + " ".join(notes) if notes else "")
        if notes:
            self.ai_note.grid()
        else:
            self.ai_note.grid_remove()
        self.ai_panel.grid()
        self.scroller.refresh_later()

    def _hide_ai_panel(self):
        self.ai_panel.grid_remove()
        self.scroller.refresh_later()

    # =========================
    # Build: worker thread -> queue -> Tk thread
    # =========================

    def set_busy(self, value: bool):
        self.busy = value
        self.root.config(cursor="watch" if value else "")
        for b in (self.generate_btn, self.new_btn, self.ai_btn, self.copy_prompt_btn, self.paste_reply_btn):
            b.state(["disabled"] if value else ["!disabled"])

    def on_generate(self, _evt=None):
        if self.busy:
            return "break"
        req = self.read_form()
        if not self.validate(req):
            return "break"
        compile_needed = (req.make_cv and req.compile_cv) or (req.make_cover and req.compile_cover)
        if compile_needed and not latex.engine_available():
            explain_missing_pdflatex(self.root)
            return "break"

        self.snapshot = self.form_state()
        self._hide_log()
        self._set_job_folder(None)
        events = self.events

        def work():
            # Worker thread: no Tk calls here, only the queue.
            try:
                result = jobs.build_application(
                    req,
                    progress=lambda m: events.put(("progress", m)),
                    on_folder=lambda f: events.put(("folder", f)),
                )
                events.put(("done", result))
            except Exception as e:
                events.put(("error", e))

        self.set_busy(True)
        self.set_status("Starting...")
        threading.Thread(target=work, daemon=True).start()
        return "break"

    def _describe_result(self, result: jobs.BuildResult) -> str:
        parts = []
        if result.cv_tex:
            parts.append("CV" if result.cv_pdf else "CV (.tex only, not compiled)")
        if result.cover_tex:
            parts.append("cover letter" if result.cover_pdf else "cover letter (.tex only, not compiled)")
        what = " and ".join(parts) if parts else "the job folder"
        return f"Created {what} in {_rel_to_data_root(result.job_folder)}."

    def on_success(self, result: jobs.BuildResult):
        self._set_job_folder(result.job_folder)
        msg = self._describe_result(result)
        if result.warnings:
            self.set_status(msg + " Warning: " + " ".join(result.warnings), "warn")
        else:
            self.set_status(msg)
        self.preview.set_documents(result.cv_pdf, result.cover_pdf)
        self.refresh_history(select_folder=result.job_folder)

    def on_failure(self, err: Exception):
        message = " ".join(str(err).split()) or err.__class__.__name__
        if not isinstance(err, jobs.BuildError):
            message = f"Unexpected error: {message}"
        if message[-1] not in ".!?":
            message += "."
        log_path = getattr(err, "log_path", None)
        if log_path:
            self.log_path = log_path
            self.log_btn.grid()
            message += " See the LaTeX log for details."
        if self.job_folder:
            message += " The job folder was created; you can open it."
        self.set_status(f"Failed. {message}", "error")
        self.refresh_history()

    def _pump_events(self):
        try:
            while True:
                kind, payload = self.events.get_nowait()
                if kind == "progress":
                    self.set_status(payload)
                elif kind == "folder":
                    self._set_job_folder(payload)
                elif kind == "done":
                    self.set_busy(False)
                    self.on_success(payload)
                elif kind == "error":
                    self.set_busy(False)
                    self.on_failure(payload)
                elif kind == "ai_done":
                    self.set_busy(False)
                    self._ai_fill_description(payload[1])
                    self._apply_ai(payload[0])
                elif kind == "ai_prompt":
                    self.set_busy(False)
                    self._ai_fill_description(payload[1])
                    self._copy_prompt_text(payload[0])
                elif kind == "ai_error":
                    self.set_busy(False)
                    self._ai_fill_description(payload[1])
                    self.set_status(self._ai_error_text(payload[0]), "error")
        except queue.Empty:
            pass
        self.root.after(100, self._pump_events)

    # =========================
    # Window behaviour
    # =========================

    def _bind_keys(self):
        root = self.root
        for seq in (f"<{MOD_KEY}-Return>", f"<{MOD_KEY}-KP_Enter>"):
            try:
                root.bind(seq, self.on_generate)
            except tk.TclError:
                pass
        # One wheel handler for the whole window: preview zoom/scroll and form scrolling.
        for seq in ("<MouseWheel>", "<Button-4>", "<Button-5>"):
            root.bind_all(seq, self._on_wheel)
        root.bind_all(f"<{MOD_KEY}-Key-0>", lambda _e: self.preview.reset_zoom())
        for seq in ("equal", "plus", "KP_Add"):
            root.bind_all(f"<{MOD_KEY}-{seq}>", lambda _e: self.preview.zoom_in())
        for seq in ("minus", "KP_Subtract"):
            root.bind_all(f"<{MOD_KEY}-{seq}>", lambda _e: self.preview.zoom_out())
        root.bind_all("<FocusIn>", self._on_focus_in, add="+")

    def _on_wheel(self, event):
        w = widget_under_pointer(self.root)
        if w is None:
            return None
        if self.preview.contains(w):
            self.preview.on_wheel(event)
            return "break"
        if self.scroller.contains(w):
            # Text boxes and the project list scroll themselves (class bindings run first).
            if isinstance(w, (tk.Text, tk.Listbox)):
                return None
            self.scroller.on_wheel(event)
            return "break"
        return None

    def _on_focus_in(self, event):
        w = event.widget
        if isinstance(w, tk.Misc) and is_descendant(w, self.scroller.body):
            self.scroller.ensure_visible(w)

    def _place_sash(self, tries: int):
        total = self.paned.winfo_width()
        if total <= 1:
            if tries < 20:
                self.root.after(50, self._place_sash, tries + 1)
            return
        self.paned.sashpos(0, max(LEFT_MIN, min(600, int(total * 0.46))))

    def _clamp_sash(self, _e=None):
        total = self.paned.winfo_width()
        if total <= LEFT_MIN + PREVIEW_MIN:
            return
        pos = self.paned.sashpos(0)
        if pos < LEFT_MIN:
            self.paned.sashpos(0, LEFT_MIN)
        elif pos > total - PREVIEW_MIN:
            self.paned.sashpos(0, total - PREVIEW_MIN)


def set_window_icon(root):
    """Use the CV Builder icon for every window instead of Tk's default feather."""
    assets = paths.BUNDLE_ROOT / "assets"
    try:
        if paths.IS_WINDOWS:
            # The .ico has hand-drawn small sizes, so the title bar stays sharp.
            root.iconbitmap(default=str(assets / "CVBuilder.ico"))
        else:
            images = [tk.PhotoImage(file=str(assets / name)) for name in ("icon.png", "icon-32.png")]
            root.iconphoto(True, *images)
            root._icon_images = images  # keep a reference or Tk drops them
    except (tk.TclError, OSError):
        pass  # a missing icon is cosmetic; never stop the app over it


def run_app():
    if paths.IS_WINDOWS and not paths.IS_FROZEN:
        # Running from source, the taskbar would group the window under python.exe
        # and show its icon. The installed exe already has its own identity, and
        # setting one there would split it from its pinned shortcut.
        try:
            import ctypes
            ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("CVBuilder.App")
        except (AttributeError, OSError):
            pass
    root = TkinterDnD.Tk() if TkinterDnD is not None else tk.Tk()
    set_window_icon(root)
    App(root)
    root.mainloop()
