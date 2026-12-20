"""Drive the real CV Builder window (Windows, dev build) and check the window frame works.

Start the app with WebView2's debugging port open, then run this script with the Windows Python:
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
    Start-Process target\\debug\\cv-builder.exe
    python scripts/window_test.py [--snap] [--save]

It talks to the page over the Chrome DevTools Protocol (standard library only) and uses Win32 for
what only the system can do: a real close message (as Alt+F4 sends) and the mouse hover for Snap
Layouts. Screenshots are of the app window only. --snap briefly moves the mouse and puts it back.
--save tests "Save and close", which writes material.json in the data folder; the script deletes
it again unless it already existed.
"""
import base64
import ctypes
import ctypes.wintypes as wt
import json
import os
import socket
import struct
import sys
import time
import urllib.request
from pathlib import Path

PORT = 9222
OUT = Path(os.environ.get("TEMP", ".")) / "cvb_wintest"
OUT.mkdir(exist_ok=True)
user32 = ctypes.windll.user32
results = []


def check(name, ok, detail=""):
    results.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + (f"  ({detail})" if detail else ""), flush=True)


# ---- a minimal websocket client, enough for CDP ----
class CDP:
    def __init__(self, ws_url):
        host, rest = ws_url[len("ws://"):].split("/", 1)
        h, p = host.split(":")
        self.s = socket.create_connection((h, int(p)), timeout=15)
        key = base64.b64encode(os.urandom(16)).decode()
        self.s.sendall((f"GET /{rest} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                        f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
        head = b""
        while b"\r\n\r\n" not in head:
            head += self.s.recv(1)
        if b" 101 " not in head.split(b"\r\n")[0]:
            raise RuntimeError(head.decode(errors="replace"))
        self.n = 0

    def _send(self, text):
        data = text.encode()
        mask = os.urandom(4)
        n = len(data)
        hdr = bytes([0x81]) + (bytes([0x80 | n]) if n < 126 else bytes([0x80 | 126]) + struct.pack(">H", n) if n < 65536
                               else bytes([0x80 | 127]) + struct.pack(">Q", n))
        self.s.sendall(hdr + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def _exact(self, n):
        buf = b""
        while len(buf) < n:
            chunk = self.s.recv(n - len(buf))
            if not chunk:
                raise ConnectionError("closed")
            buf += chunk
        return buf

    def _recv(self):
        msg = b""
        while True:
            b1, b2 = self._exact(2)
            n = b2 & 0x7F
            if n == 126:
                n = struct.unpack(">H", self._exact(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", self._exact(8))[0]
            msg += self._exact(n)
            if b1 & 0x80:
                return msg.decode()

    def call(self, method, **params):
        self.n += 1
        my = self.n
        self._send(json.dumps({"id": my, "method": method, "params": params}))
        while True:
            m = json.loads(self._recv())
            if m.get("id") == my:
                if "error" in m:
                    raise RuntimeError(m["error"])
                return m.get("result", {})

    def js(self, expr):
        r = self.call("Runtime.evaluate", expression=expr, awaitPromise=True, returnByValue=True)
        if "exceptionDetails" in r:
            raise RuntimeError(r["exceptionDetails"].get("exception", {}).get("description", r["exceptionDetails"]))
        return r["result"].get("value")

    def shot(self, name):
        data = self.call("Page.captureScreenshot", format="png")["data"]
        (OUT / f"{name}.png").write_bytes(base64.b64decode(data))


def connect():
    for _ in range(40):
        try:
            pages = json.load(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json"))
            page = next(p for p in pages if p.get("type") == "page")
            return CDP(page["webSocketDebuggerUrl"])
        except Exception:
            time.sleep(0.5)
    sys.exit("No debugging port: start the app with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222")


# ---- Win32 helpers ----
def app_window():
    found = []
    cb_t = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

    def cb(hwnd, _):
        buf = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, buf, 256)
        if buf.value == "CV Builder" and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True
    user32.EnumWindows(cb_t(cb), 0)
    return found[0] if found else None


def alive(hwnd):
    return bool(user32.IsWindow(hwnd))


def rect(hwnd):
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def wait(c, expr, timeout=5.0):
    end = time.time() + timeout
    while time.time() < end:
        try:
            if c.js(expr):
                return True
        except Exception:
            pass
        time.sleep(0.15)
    return False


def main():
    args = set(sys.argv[1:])
    c = connect()
    c.call("Page.enable")
    hwnd = app_window()
    check("window found", hwnd, hex(hwnd or 0))
    assert wait(c, "typeof S === 'object' && !!document.querySelector('#root').firstElementChild"), "page did not render"

    # 1. Window buttons exist (Windows) and maximise carries the snap overlay id
    check("window buttons drawn", c.js("document.querySelectorAll('.winctl button').length === 3"))
    check("maximise has snap id", c.js("!!document.getElementById('win-max')"))

    # 2. Theme switch: Light, Dark, Auto, remembered
    before = c.js("localStorage.getItem('cvb-theme')")
    for choice, want in (("dark", "dark"), ("light", "light")):
        c.js(f"document.querySelector('[data-act=theme][data-to={choice}]').click()")
        check(f"theme {choice}", wait(c, f"document.documentElement.dataset.theme === '{want}'"))
        bg = c.js("getComputedStyle(document.documentElement).backgroundColor")
        check(f"theme {choice} background", (bg == "rgb(11, 20, 34)") == (choice == "dark"), bg)
        c.shot(f"theme-{choice}")
    c.js("document.querySelector('[data-act=theme][data-to=auto]').click()")
    sysdark = c.js("matchMedia('(prefers-color-scheme: dark)').matches")
    check("theme auto follows system", wait(c, f"document.documentElement.dataset.theme === '{'dark' if sysdark else 'light'}'"),
          "system is " + ("dark" if sysdark else "light"))
    check("theme choice remembered", c.js("localStorage.getItem('cvb-theme') === 'auto'"))
    if before and before != "auto":
        c.js(f"cvbTheme.set({json.dumps(before)})")

    # 3. Setup: clickable finished steps and Skip for now
    if c.js("S.mode") == "setup":
        c.js("S.material = S.material || {details:{name:''},experience:[],education:[],projects:[],volunteering:[],skills:[],certifications:[],languages:[]}; setupGo('more')")
        check("setup earlier steps are buttons", c.js("document.querySelectorAll('.head .steps button.step').length === 2"))
        c.js("document.querySelector('.head .steps button.step[data-to=import]').click()")
        check("setup step click goes back", wait(c, "S.step === 'import'"))
        c.js("document.querySelector('[data-act=skip-setup]').click()")
        check("skip for now opens the app", wait(c, "S.mode === 'app' && S.screen === 'new'"))

    # 4. App steps: finished steps go back
    c.js("S.A.company = 'Kestrel Valley Hospital'; S.A.role = 'Staff Nurse'; S.A.step = 'docs'; S.A.docs = S.A.docs || null; render()")
    n_done = c.js("document.querySelectorAll('.app-head .steps button.step').length")
    check("app finished steps are buttons", n_done == 2, f"{n_done} buttons")
    check("current step is not a button", c.js("!document.querySelector('.app-head .steps li.cur button')"))
    check("done step announced", c.js("document.querySelector('.app-head .steps button.step').textContent.includes('done')"))
    c.js("document.querySelector('.app-head .steps button.step[data-to=job]').click()")
    check("app step click goes back to Job", wait(c, "S.A.step === 'job'"))
    check("no errors shown", not c.js("!!document.querySelector('.toast')"), c.js("document.querySelector('.toast')?.textContent || ''"))

    # 5. Header geometry: sidebar brand on the header's centre line, one height
    geo = c.js("""(() => { const r = (s) => document.querySelector(s).getBoundingClientRect();
        const b = r('.side .brand b'), h = r('.app-head'), t = r('.app-head .title h1');
        return {head: h.height, brand: b.top + b.height / 2, title: t.top + t.height / 2}; })()""")
    check("app header 72px", abs(geo["head"] - 72) < 1.5, geo)
    check("brand on header centre line", abs(geo["brand"] - geo["title"]) <= 1.5, geo)

    # 6. Close guard. Nothing unsaved: a real WM_CLOSE would close, so only test with edits.
    c.js("S.screen = 'material'; render()")
    c.js("""(() => { const el = document.querySelector('[data-path]'); el.value = (el.value || '') + ' test';
        el.dispatchEvent(new Event('input', {bubbles: true})); })()""")
    check("edit marks material unsaved", wait(c, "S.dirty === true"))
    WM_CLOSE = 0x0010
    user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)          # what Alt+F4 and the taskbar send
    check("close asks first", wait(c, "!!document.querySelector('.dialog')"))
    check("window still open while asking", alive(hwnd))
    c.shot("close-dialog")
    check("dialog focus starts on Save", c.js("document.activeElement?.dataset.r === 'save'"))
    c.js("document.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true}))")
    check("Escape cancels", wait(c, "!document.querySelector('.dialog')"))
    time.sleep(0.5)
    check("window stays open after cancel", alive(hwnd))
    c.js("document.querySelector('.winctl [data-w=close]').click()")   # our own close button
    check("close button asks too", wait(c, "!!document.querySelector('.dialog')"))
    c.js("document.querySelector('.dialog [data-r=cancel]').click()")
    check("Cancel keeps the window", wait(c, "!document.querySelector('.dialog')") and alive(hwnd))

    # 7. Snap Layouts: hover the real maximise button, then put the mouse back
    if "--snap" in args:
        user32.ShowWindow(hwnd, 9)
        user32.SetWindowPos(hwnd, -1, 0, 0, 0, 0, 0x0001 | 0x0002)          # topmost while we look
        user32.SetForegroundWindow(hwnd)
        b = c.js("(() => { const r = document.getElementById('win-max').getBoundingClientRect(); return [r.left, r.top, r.width, r.height, devicePixelRatio]; })()")
        L, T, R, B = rect(hwnd)
        dpr = b[4]
        cx, cy = int(L + (b[0] + b[2] / 2) * dpr), int(T + (b[1] + b[3] / 2) * dpr)
        old = wt.POINT(); user32.GetCursorPos(ctypes.byref(old))
        try:
            user32.SetCursorPos(cx - 40, cy + 40); time.sleep(0.2)
            user32.SetCursorPos(cx, cy)
            hovered = wait(c, "document.getElementById('win-max').classList.contains('is-hovered')", 3)
            check("maximise hover reaches the page", hovered)
            time.sleep(1.6)                                              # Windows waits before showing the flyout
            from PIL import ImageGrab
            ImageGrab.grab(bbox=(L, T, R, T + int(420 * dpr)), all_screens=True).save(OUT / "snap.png")
        finally:
            user32.SetCursorPos(old.x, old.y)
            user32.SetWindowPos(hwnd, -2, 0, 0, 0, 0, 0x0001 | 0x0002)
        print("snap capture:", OUT / "snap.png")

    # 8. Save and close, or close without saving (this ends the app)
    mat = Path(c.js("S.status && S.status.data_folder || ''") or "")
    if "--save" in args:
        existed = (mat / "material.json").exists() if str(mat) else True
        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        wait(c, "!!document.querySelector('.dialog')")
        try:
            c.js("document.querySelector('.dialog [data-r=save]').click()")
        except Exception:
            pass
        time.sleep(2.5)
        check("Save and close closes the window", not alive(hwnd))
        if str(mat):
            saved = (mat / "material.json").exists()
            check("material was saved", saved, str(mat / "material.json"))
            if saved and not existed:
                (mat / "material.json").unlink()
                print("removed the test material.json")
    else:
        user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        wait(c, "!!document.querySelector('.dialog')")
        try:
            c.js("document.querySelector('.dialog [data-r=discard]').click()")
        except Exception:
            pass
        time.sleep(2.5)
        check("Close without saving closes the window", not alive(hwnd))

    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)} of {len(results)} passed" + (f"; failed: {', '.join(failed)}" if failed else ""))
    print("screenshots:", OUT)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
