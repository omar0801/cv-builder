"""Shared UI constants and reusable widgets: the scrolling form area and the PDF preview.

Main thread only. Nothing here talks to the build worker.
"""
import os
import tkinter as tk
from tkinter import ttk

from src import paths

try:
    import fitz  # PyMuPDF
    from PIL import Image, ImageTk
except Exception:
    fitz = None
    Image = ImageTk = None

if paths.IS_MAC:
    UI_FONT, FONT_SIZE, FONT_SIZE_LG = "Helvetica Neue", 12, 13
    MOD_KEY, MOD_LABEL, MOD_MASK = "Command", "Cmd", 0x0008
    RETURN_LABEL = "Return"
else:
    UI_FONT, FONT_SIZE, FONT_SIZE_LG = "Segoe UI", 10, 11
    MOD_KEY, MOD_LABEL, MOD_MASK = "Control", "Ctrl", 0x0004
    RETURN_LABEL = "Enter"
SHIFT_MASK = 0x0001

# Readable on the sv_ttk dark background (about #1c1c1c).
ERROR_FG = "#ff7b72"
WARN_FG = "#e3b341"
HINT_FG = "#a8a8a8"
DROP_FG = "#5cb85c"


def theme_background() -> str:
    """Background of ttk frames in the current theme (for plain Tk canvases)."""
    try:
        bg = ttk.Style().lookup("TFrame", "background")
    except tk.TclError:
        bg = ""
    return bg or "#1c1c1c"


def is_descendant(widget, ancestor) -> bool:
    """True if widget is ancestor or inside it (compares Tk path names)."""
    if widget is None or ancestor is None:
        return False
    w, a = str(widget), str(ancestor)
    return w == a or w.startswith(a + ".")


def widget_under_pointer(root):
    try:
        x, y = root.winfo_pointerxy()
        return root.winfo_containing(x, y)
    except (KeyError, tk.TclError):
        return None


def wheel_steps(event) -> float:
    """Signed wheel amount: positive means up / away from the user."""
    num = getattr(event, "num", None)
    if num == 4:
        return 1.0
    if num == 5:
        return -1.0
    delta = getattr(event, "delta", 0) or 0
    if paths.IS_MAC:
        return float(delta)
    return delta / 120.0


def event_state(event) -> int:
    st = getattr(event, "state", 0)
    return st if isinstance(st, int) else 0


def scroll_units(steps: float, per_step: int = 2) -> int:
    units = int(round(-steps * per_step))
    if units == 0 and steps:
        units = -1 if steps > 0 else 1
    return units


def make_tab_move_focus(text: tk.Text) -> None:
    """Tab / Shift+Tab move focus out of a Text instead of inserting a tab."""
    def _next(e):
        nxt = e.widget.tk_focusNext()
        if nxt is not None:
            nxt.focus_set()
        return "break"

    def _prev(e):
        prv = e.widget.tk_focusPrev()
        if prv is not None:
            prv.focus_set()
        return "break"

    text.bind("<Tab>", _next)
    text.bind("<Shift-Tab>", _prev)
    try:
        text.bind("<ISO_Left_Tab>", _prev)  # Shift+Tab on X11
    except tk.TclError:
        pass


def parse_dnd_file_list(data: str) -> list[str]:
    """Parse a DND_FILES payload into a list of paths (handles braces)."""
    if not data:
        return []
    parts, buf, in_brace = [], '', False
    for ch in data:
        if ch == '{':
            in_brace = True
            buf = ''
        elif ch == '}':
            in_brace = False
            parts.append(buf)
            buf = ''
        elif ch == ' ' and not in_brace:
            if buf:
                parts.append(buf)
                buf = ''
        else:
            buf += ch
    if buf:
        parts.append(buf)
    return parts


# =========================
# Scrolling form area
# =========================

class ScrollableFrame(ttk.Frame):
    """Vertical scrolling container. Put children in .body (use grid there).

    When the window is tall enough, .body is stretched to the visible height so
    rows with grid weight still grow; when it is too short, the content scrolls.
    """

    def __init__(self, master, **kw):
        super().__init__(master, **kw)
        self.canvas = tk.Canvas(self, highlightthickness=0, borderwidth=0,
                                background=theme_background(), yscrollincrement=20)
        self.vsb = ttk.Scrollbar(self, orient="vertical", command=self.canvas.yview)
        self.canvas.configure(yscrollcommand=self._on_yscroll)
        self.columnconfigure(0, weight=1)
        self.rowconfigure(0, weight=1)
        self.canvas.grid(row=0, column=0, sticky="nsew")
        self.vsb.grid(row=0, column=1, sticky="ns", padx=(4, 0))

        self.body = ttk.Frame(self.canvas)
        self._win = self.canvas.create_window((0, 0), window=self.body, anchor="nw")
        self.canvas.bind("<Configure>", lambda _e: self.refresh())
        self.body.bind("<Configure>", lambda _e: self._update_region())

    def refresh(self) -> None:
        """Re-fit the body to the canvas. Call after showing or hiding content."""
        w, h = self.canvas.winfo_width(), self.canvas.winfo_height()
        if w <= 1 or h <= 1:
            return
        req = self.body.winfo_reqheight()
        self.canvas.itemconfigure(self._win, width=w, height=max(h, req))
        self._update_region()

    def refresh_later(self) -> None:
        self.after_idle(self.refresh)

    def _update_region(self) -> None:
        bbox = self.canvas.bbox("all")
        if bbox:
            self.canvas.configure(scrollregion=bbox)

    def _on_yscroll(self, first, last) -> None:
        if float(first) <= 0.0 and float(last) >= 1.0:
            self.vsb.grid_remove()
        else:
            self.vsb.grid()
        self.vsb.set(first, last)

    def contains(self, widget) -> bool:
        return is_descendant(widget, self)

    def on_wheel(self, event) -> None:
        first, last = self.canvas.yview()
        if first <= 0.0 and last >= 1.0:
            return
        self.canvas.yview_scroll(scroll_units(wheel_steps(event), 3), "units")

    def ensure_visible(self, widget) -> None:
        """Scroll so a focused widget inside the body is on screen."""
        if not is_descendant(widget, self.body) or widget is self.body:
            return
        total = self.body.winfo_height()
        view_h = self.canvas.winfo_height()
        if total <= view_h or total <= 1:
            return
        try:
            top = widget.winfo_rooty() - self.body.winfo_rooty()
            bottom = top + widget.winfo_height()
        except tk.TclError:
            return
        view_top = self.canvas.canvasy(0)
        margin = 12
        if top < view_top:
            self.canvas.yview_moveto(max(0.0, (top - margin) / total))
        elif bottom > view_top + view_h:
            self.canvas.yview_moveto(min(1.0, (bottom - view_h + margin) / total))


# =========================
# PDF preview
# =========================

class PreviewPanel:
    """PDF preview with a CV / Cover letter switch, Open PDF, zoom and scrolling."""

    MIN_ZOOM, MAX_ZOOM, DEFAULT_ZOOM = 0.25, 4.0, 1.0
    ZOOM_FACTOR = 1.25  # one wheel notch or button press: 25% bigger or smaller
    ZOOM_DELAY_MS = 80  # redraw once the wheel pauses, not on every tick

    def __init__(self, master):
        self.frame = ttk.Frame(master, padding=(12, 12, 12, 12))
        self.docs = {"cv": None, "cover": None}
        self.choice = tk.StringVar(value="cv")
        self.zoom = self.DEFAULT_ZOOM
        self._imgs = []
        self._page_labels = []      # one tk.Label per rendered page, reused when zooming
        self._shown_path = None
        self._pdf_cache = (None, None, None)  # (path, mtime, bytes): no reopening on every zoom
        self._zoom_job = None
        self._page_w = None         # first page width in points, for Fit width
        bg = theme_background()

        header = ttk.Frame(self.frame)
        header.pack(side="top", fill="x")
        ttk.Label(header, text="Preview", style="Heading.TLabel").pack(side="left", padx=(0, 16))
        self.rb_cv = ttk.Radiobutton(header, text="CV", value="cv",
                                     variable=self.choice, command=self.render)
        self.rb_cv.pack(side="left")
        self.rb_cover = ttk.Radiobutton(header, text="Cover letter", value="cover",
                                        variable=self.choice, command=self.render)
        self.rb_cover.pack(side="left", padx=(12, 0))
        self.open_btn = ttk.Button(header, text="Open PDF", command=self.open_current)
        self.open_btn.pack(side="right")
        self.fit_btn = ttk.Button(header, text="Fit width", command=self.fit_width)
        self.fit_btn.pack(side="right", padx=(0, 12))
        self.zoom_in_btn = ttk.Button(header, text="+", width=3, command=self.zoom_in)
        self.zoom_in_btn.pack(side="right", padx=(0, 8))
        self.zoom_var = tk.StringVar(value="")
        ttk.Label(header, textvariable=self.zoom_var, style="Hint.TLabel", width=5,
                  anchor="center").pack(side="right", padx=4)
        self.zoom_out_btn = ttk.Button(header, text="\u2212", width=3, command=self.zoom_out)
        self.zoom_out_btn.pack(side="right")

        outer = ttk.Frame(self.frame)
        outer.pack(side="top", fill="both", expand=True, pady=(8, 0))
        outer.columnconfigure(0, weight=1)
        outer.rowconfigure(0, weight=1)
        self.canvas = tk.Canvas(outer, highlightthickness=0, borderwidth=0, background=bg,
                                xscrollincrement=20, yscrollincrement=20)
        vsb = ttk.Scrollbar(outer, orient="vertical", command=self.canvas.yview)
        hsb = ttk.Scrollbar(outer, orient="horizontal", command=self.canvas.xview)
        self.canvas.configure(yscrollcommand=vsb.set, xscrollcommand=hsb.set)
        self.canvas.grid(row=0, column=0, sticky="nsew")
        vsb.grid(row=0, column=1, sticky="ns")
        hsb.grid(row=1, column=0, sticky="ew")

        self.inner = ttk.Frame(self.canvas)
        self.canvas.create_window((0, 0), window=self.inner, anchor="nw")
        self.inner.bind("<Configure>", lambda _e: self._update_region())
        self.set_documents(None, None)

    # ----- state -----

    def current_path(self):
        return self.docs.get(self.choice.get())

    def set_documents(self, cv_pdf, cover_pdf, prefer=None) -> None:
        self.docs["cv"] = cv_pdf if cv_pdf and os.path.exists(cv_pdf) else None
        self.docs["cover"] = cover_pdf if cover_pdf and os.path.exists(cover_pdf) else None
        self.rb_cv.state(["!disabled"] if self.docs["cv"] else ["disabled"])
        self.rb_cover.state(["!disabled"] if self.docs["cover"] else ["disabled"])
        if prefer in ("cv", "cover") and self.docs[prefer]:
            self.choice.set(prefer)
        elif self.docs["cv"]:
            self.choice.set("cv")
        elif self.docs["cover"]:
            self.choice.set("cover")
        self.render()

    def open_current(self) -> None:
        path = self.current_path()
        if path:
            paths.open_path(path)

    # ----- rendering -----

    def _update_region(self) -> None:
        bbox = self.canvas.bbox("all")
        if bbox:
            self.canvas.configure(scrollregion=bbox)

    def _message(self, text: str) -> None:
        ttk.Label(self.inner, text=text, style="Hint.TLabel", wraplength=420,
                  justify="left").pack(side="top", anchor="w", padx=8, pady=8)

    def render(self) -> None:
        if self._zoom_job is not None:
            self.frame.after_cancel(self._zoom_job)
            self._zoom_job = None
        path = self.current_path()
        if path and path == self._shown_path and self._page_labels:
            self._rezoom(path)  # same document: swap images in place, no blank frame
            return
        for w in self.inner.winfo_children():
            w.destroy()
        self._imgs.clear()
        self._page_labels.clear()
        new_doc = path != self._shown_path
        self._shown_path = path
        for b in (self.open_btn, self.fit_btn, self.zoom_in_btn, self.zoom_out_btn):
            b.state(["!disabled"] if path else ["disabled"])
        self.zoom_var.set(f"{round(self.zoom * 100)}%" if path else "")

        if not path:
            if not self.docs["cv"] and not self.docs["cover"]:
                self._message("Nothing to preview yet. Fill in the form and press Generate, "
                              "or load an application from History.")
            elif self.choice.get() == "cover":
                self._message("No cover letter PDF for this application.")
            else:
                self._message("No CV PDF for this application.")
        elif fitz is None or Image is None or ImageTk is None:
            self._message("In-app preview needs the 'pymupdf' and 'pillow' packages. "
                          "Use Open PDF to view the file.")
        else:
            self._render_pages(path)

        self.canvas.update_idletasks()
        self._update_region()
        if new_doc:
            self.canvas.xview_moveto(0)
            self.canvas.yview_moveto(0)

    def _open_pdf(self, path: str):
        """Open the PDF from an in-memory copy (read once per file version).

        Working from bytes keeps Windows from locking the file and avoids reading
        the disk on every zoom step.
        """
        mtime = os.path.getmtime(path)
        cached_path, cached_mtime, data = self._pdf_cache
        if cached_path != path or cached_mtime != mtime:
            with open(path, "rb") as f:
                data = f.read()
            self._pdf_cache = (path, mtime, data)
        return fitz.open(stream=data, filetype="pdf")

    def _page_images(self, doc) -> list:
        mat = fitz.Matrix(self.zoom, self.zoom)
        out = []
        for page in doc:
            pix = page.get_pixmap(matrix=mat, alpha=False)
            out.append(ImageTk.PhotoImage(Image.frombytes("RGB", [pix.width, pix.height], pix.samples)))
        return out

    def _render_pages(self, path: str) -> None:
        try:
            doc = self._open_pdf(path)
        except Exception as e:
            self._message(f"Could not open the PDF: {e}")
            return
        try:
            bg = theme_background()
            self._page_w = doc[0].rect.width if doc.page_count else None
            for i, tkimg in enumerate(self._page_images(doc)):
                self._imgs.append(tkimg)
                lbl = tk.Label(self.inner, image=tkimg, anchor="nw", borderwidth=0, background=bg)
                lbl.pack(padx=8, pady=(8 if i == 0 else 0, 8), anchor="nw")
                self._page_labels.append(lbl)
        except Exception as e:
            self._message(f"Could not render the PDF: {e}")
        finally:
            doc.close()

    def _rezoom(self, path: str) -> None:
        """Re-render the shown document at the new zoom, keeping the view centred."""
        (x0, x1), (y0, y1) = self.canvas.xview(), self.canvas.yview()
        cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
        try:
            doc = self._open_pdf(path)
            try:
                imgs = self._page_images(doc)
            finally:
                doc.close()
        except Exception:
            self._shown_path = None  # fall back to a full rebuild
            self._page_labels.clear()
            self.render()
            return
        if len(imgs) != len(self._page_labels):
            self._shown_path = None
            self._page_labels.clear()
            self.render()
            return
        for lbl, tkimg in zip(self._page_labels, imgs):
            lbl.configure(image=tkimg)
        self._imgs = imgs  # keep references, or Tk drops the images
        self.zoom_var.set(f"{round(self.zoom * 100)}%")
        self.canvas.update_idletasks()
        self._update_region()
        (nx0, nx1), (ny0, ny1) = self.canvas.xview(), self.canvas.yview()
        self.canvas.xview_moveto(max(0.0, cx - (nx1 - nx0) / 2))
        self.canvas.yview_moveto(max(0.0, cy - (ny1 - ny0) / 2))

    # ----- input -----

    def contains(self, widget) -> bool:
        return is_descendant(widget, self.frame)

    def set_zoom(self, zoom: float) -> None:
        zoom = max(self.MIN_ZOOM, min(self.MAX_ZOOM, round(zoom, 2)))
        if zoom != self.zoom:
            self.zoom = zoom
            if self.current_path():
                self.zoom_var.set(f"{round(zoom * 100)}%")  # instant feedback while scrolling
                if self._zoom_job is not None:
                    self.frame.after_cancel(self._zoom_job)
                self._zoom_job = self.frame.after(self.ZOOM_DELAY_MS, self.render)

    def reset_zoom(self) -> None:
        self.set_zoom(self.DEFAULT_ZOOM)

    def zoom_in(self) -> None:
        self.set_zoom(self.zoom * self.ZOOM_FACTOR)

    def zoom_out(self) -> None:
        self.set_zoom(self.zoom / self.ZOOM_FACTOR)

    def fit_width(self) -> None:
        """Zoom so the page fills the preview's width."""
        if not self.current_path() or not self._page_w:
            return
        avail = self.canvas.winfo_width() - 20  # page padding on both sides
        if avail > 50:
            self.set_zoom(avail / self._page_w)

    def on_wheel(self, event) -> None:
        steps = wheel_steps(event)
        if not steps:
            return
        state = event_state(event)
        if state & MOD_MASK:
            # Windows/Linux: steps are wheel notches (fractions on precision touchpads).
            # macOS: deltas are small and frequent, so scale them down.
            notches = max(-3.0, min(3.0, steps)) * 0.4 if paths.IS_MAC else max(-5.0, min(5.0, steps))
            self.set_zoom(self.zoom * self.ZOOM_FACTOR ** notches)
        elif state & SHIFT_MASK:
            self.canvas.xview_scroll(scroll_units(steps), "units")
        else:
            self.canvas.yview_scroll(scroll_units(steps), "units")
