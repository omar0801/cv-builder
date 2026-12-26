"use strict";
/* CV Builder window.
   Two modes: "setup" (first run: Import, Review, Add more, Template) and "app" (sidebar with
   New application, Applications and My material). The Rust back end (src-tauri/src) does the work through api(). */

// ---- bridge -----------------------------------------------------------------
async function api(cmd, args = {}) {
  let res;
  if (window.__TAURI__) {
    res = await window.__TAURI__.core.invoke("call", { cmd, args });
  } else {
    const r = await fetch("/api", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ cmd, args }) });
    res = await r.json();
  }
  if (!res.ok) throw new Error(res.error || "Something went wrong.");
  return res.data;
}

// ---- state ------------------------------------------------------------------
const IS_MAC = /Mac/.test(navigator.platform);
const MOD_KEY = IS_MAC ? "\u2318 Return" : "Ctrl Enter";
const SETUP_STEPS = [["import", "Import"], ["review", "Review"], ["more", "Add more"], ["template", "Template"]];
const APP_STEPS = [["job", "Job"], ["match", "Match"], ["docs", "Documents"]];

const S = {
  mode: "setup", screen: "new", step: "import", status: null, busy: null, error: null,
  // setup
  file: null, route: "key", prompt: null, reply: "", material: null, counts: null, keyDraft: "", scratch: false,
  // app
  apps: [], dirty: false, A: null, drafts: {}, // drafts: typed in a list's box, not added yet
};
const newApp = () => ({ step: "job", company: "", role: "", link: "", job: "", route: S.route, prompt: null, reply: "",
                        t: null, folder: null, files: null, pages: null, ats: null, tab: "cv", created: null, stale: false,
                        missing: [], old: null, // PDFs gone from the folder; "old" (made before 2.0) or "damaged": it has its PDFs, but no match
                        onePage: localStorage.getItem("cvb.onePage") === "1", leftOut: [], compact: false,
                        hide: JSON.parse(localStorage.getItem("cvb.hide") || "[]"), order: JSON.parse(localStorage.getItem("cvb.order") || "null") });

const SECTION = {
  experience: { one: "role", hint: "Paid jobs, placements and internships.", title: "Work experience", add: "Add a role", what: "Job title", org: "Employer", ach: "achievement", achAdd: "Add an achievement" },
  education: { one: "qualification", hint: "Degrees, college, school, apprenticeships and training.", title: "Education", add: "Add a qualification", what: "Qualification", org: "School or university", ach: "detail", achAdd: "Add a grade, module or award" },
  projects: { one: "project", hint: "Things you built, organised or led, at work, study or home.", title: "Projects", add: "Add a project", what: "Project", org: "Organisation (optional)", ach: "result", achAdd: "Add what you did or achieved" },
  volunteering: { one: "volunteering role", hint: "Charity, community, clubs and caring roles.", title: "Volunteering", add: "Add a volunteering role", what: "Role", org: "Organisation", ach: "achievement", achAdd: "Add what you did" },
};
// Layout choices carry over to the next application, except those made on an old one opened again.
const remember = (k, v) => { if (!S.A.reopened) v === null ? localStorage.removeItem(k) : localStorage.setItem(k, v); };
const LISTS = {
  skills: { title: "Skills", hint: "Tools, methods and abilities employers search for. To group some, type the group first, such as \u201cSoftware: Excel, Sage\u201d.", ph: "Add a skill" },
  certifications: { one: "certification", title: "Certifications", hint: "Licences, registrations and memberships too, such as Qualified Teacher Status, a driving licence or first aid.", ph: "Add a certification" },
  languages: { one: "language", title: "Languages", hint: "Include your level, for example \u201cSpanish (conversational)\u201d.", ph: "Add a language" },
  awards: { one: "award", title: "Awards", hint: "Prizes, honours, scholarships and recognition at work, with the year.", ph: "Add an award" },
  publications: { one: "publication", title: "Publications", hint: "Books, articles, papers and talks, with where and when.", ph: "Add a publication" },
  interests: { title: "Interests", hint: "Worth adding when you have little paid work, or when one says something about you.", ph: "Add an interest" },
};

// ---- helpers ----------------------------------------------------------------
const $ = (s, el = document) => el.querySelector(s);
const esc = (v) => String(v ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
// The marks a user may type: **bold**, _italic_ and [words](https://address), as on the CV (compose.rs).
const MARKS = /\*\*([^\s*](?:.*?[^\s*])?)\*\*|\[([^\[\]]+)\]\((https?:\/\/[^\s()]+)\)|(^|[\s(])_([^\s_](?:[^_]*[^\s_])?)_(?=$|[\s.,;:)!?])/;
const marked = (v, wrap) => { let t = String(v ?? ""), out = ""; for (let m; (m = MARKS.exec(t)); t = t.slice(m.index + m[0].length)) out += wrap("", t.slice(0, m.index) + (m[4] || "")) + wrap(m[1] ? "b" : m[2] ? "u" : "i", marked(m[1] || m[2] || m[5], wrap)); return out + wrap("", t); };
const unmarked = (v) => marked(v, (tag, t) => t);
const rich = (v) => marked(v, (tag, t) => (tag ? `<${tag}>${t}</${tag}>` : esc(t)));
const plural = (n, one, many = one + "s") => `${n} ${n === 1 ? one : many}`;
const say = (msg) => { $("#live").textContent = msg; };
const sayPlace = (name, at, n) => say(`${name}, ${at + 1} of ${n}`); // after a move, for a screen reader
// A short message at the foot of the window. With `undo`, it carries an Undo button and stays longer.
const clearToast = () => document.querySelectorAll(".toast").forEach(leave); // also when the user moves on
function toast(msg, undo) {
  document.querySelectorAll(".toast").forEach((t) => t.remove()); // the new one takes its place
  const t = Object.assign(document.createElement("div"), { className: "toast", role: "status" });
  t.append(Object.assign(document.createElement("span"), { textContent: msg }));
  if (undo) {
    const b = Object.assign(document.createElement("button"), { textContent: "Undo", className: "toast-undo" });
    b.addEventListener("click", () => { leave(t); undo(); });
    t.append(b);
  }
  document.body.append(t);
  setTimeout(() => leave(t), undo ? 8000 : Math.max(3200, msg.length * 75)); // time to read it
}
function setPath(obj, path, val) { const ks = path.split("."); const last = ks.pop(); ks.reduce((o, k) => o[k], obj)[last] = val; }
function emptyMaterial() {
  return { details: { name: "", email: "", phone: "", location: "", links: [] }, experience: [], education: [], projects: [],
           volunteering: [], ...Object.fromEntries(Object.keys(LISTS).map((k) => [k, []])), flags: [] };
}
const newEntry = () => ({ id: Math.random().toString(16).slice(2, 10).padEnd(8, "0"), title: "", organisation: "", location: "", start: "", end: "", achievements: [""] });
const findEntry = (sec, id) => (S.material[sec] || []).find((e) => e.id === id);
const when = (iso) => { try { return new Date(iso).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" }); } catch { return ""; } };

// ---- render -----------------------------------------------------------------
let shown = null;
// Focus goes to `focusSel` when given, else stays on the control that had it, without scrolling.
function render(focusSel, stay = focusedSelector()) {
  if (drag?.on) { drag.redraw = true; return; } // not under the pointer: once the row is let go
  drag = null;
  const root = $("#root");
  const scroller = $("#main");
  const keep = scroller ? scroller.scrollTop : 0, keepPages = $(".pages")?.scrollTop || 0;
  const was = document.activeElement, caret = was?.matches?.("textarea, input:not([type]), input[type=search]") ? [was.selectionStart, was.selectionEnd] : null;
  const slid = switches(root);
  root.innerHTML = S.mode === "setup" ? setupFrame() : appFrame();
  const key = `${S.mode}:${S.screen}:${S.mode === "setup" ? S.step : S.A?.step}`;
  const main = $("#main");
  if (shown !== key) main.firstElementChild?.classList.add("enter"); else { main.scrollTop = keep; const p = $(".pages"); if (p) p.scrollTop = keepPages; }
  shown = key;
  afterRender(); slid();
  const sel = focusSel || stay;
  let el = sel && $(sel);
  if (el?.disabled) el = el.closest(".moves")?.querySelector("button:not([disabled])"); // Up at the top of a list: Down
  if (!el) return;
  el.focus({ preventScroll: !focusSel });
  if (!focusSel && caret && el.setSelectionRange) el.setSelectionRange(...caret);
}

// Achievement boxes grow to show the whole sentence; the header shows a line once the page scrolls.
const fitHeight = (t) => { t.style.height = "auto"; t.style.height = `${t.scrollHeight}px`; };
const fitAll = () => document.querySelectorAll("textarea.ach-in").forEach(fitHeight);
function afterRender() {
  fitAll();
  const main = $("#main"), head = $(".head");
  // The header lines up with the page, which is narrower by the scroll bar.
  if (main) document.documentElement.style.setProperty("--sb", `${main.offsetWidth - main.clientWidth}px`);
  syncUnsaved(); syncGlass();
  if (main && head) { const f = () => head.classList.toggle("scrolled", main.scrollTop > 0); main.onscroll = f; f(); }
}

// Steps already reached are buttons, back and forward; the current one and those not reached yet are plain text
// (and part of the window's drag area).
function stepsBar(steps, at, act, reached = (i) => i < at) {
  return `<ol class="steps" aria-label="Steps" data-tauri-drag-region>${steps.map(([key, label], i) =>
    i !== at && reached(i) ? `<li class="done"><button class="step" data-act="${act}" data-to="${key}" title="${i < at ? "Back" : "On"} to ${label}">${label}${i < at ? `<span class="sr">, done</span>` : ""}</button></li>`
           : `<li class="${i === at ? "cur" : ""}"${i === at ? ' aria-current="step"' : ""} data-tauri-drag-region>${label}</li>`).join("")}</ol>`;
}

// S.errorAct = {msg, act, label, path}: the button that belongs with that message.
function errorNote() {
  const footHasIt = S.errorAct?.act === "build" && S.A?.step === "docs" && S.A.edited; // Make it again is already the main button
  const b = S.errorAct?.msg === S.error && !footHasIt ? S.errorAct : null;
  return S.error ? `<div class="note bad" role="alert"><div>${esc(S.error)}${b ? `<div class="note-acts"><button class="btn secondary sm" data-act="${b.act}" data-path="${esc(b.path || "")}">${b.label}</button></div>` : ""}</div></div>` : "";
}

// A problem with one field, shown under it: S.fieldError = {k, msg}, k naming the field.
const fieldErr = (k) => S.fieldError?.k === k ? `<p class="field-err" id="err-${k}" role="alert">${esc(S.fieldError.msg)}</p>` : "";
const errAttr = (k) => S.fieldError?.k === k ? ` aria-invalid="true" aria-describedby="err-${k}"` : "";
function fieldProblem(k, msg, focusSel) { S.error = null; S.fieldError = { k, msg }; render(focusSel); }

// The step's main action, in the footer. Its keyboard shortcut is in the tooltip.
function primary(label, act, { disabled = false, busyLabel = "Working", extra = "" } = {}) {
  return S.busy ? `<button class="btn primary lg busy" disabled><span class="spin"></span>${esc(busyLabel)}</button>`
                : `<button class="btn primary lg" data-act="${act}" ${extra} data-primary title="${MOD_KEY}" ${disabled ? "disabled" : ""}>${label}</button>`;
}

// The free route's main action reads the reply, once there is one. Copying the prompt is in the steps, beside where it goes.
const chatPrimary = (r, readAct) => primary("Read the reply", readAct, { busyLabel: "Reading", disabled: !(r.reply || "").trim() });
const copyLabel = (r) => r.copied ? "Copy again" : "Copy prompt";
// Redraw only the footer, so the caret stays where the user is typing.
function refreshFoot() { const f = $(".foot"); if (f) f.outerHTML = S.mode === "setup" ? SETUP_FOOT[S.step]() : appFoot(); }

// The footer under every step: going back on the left, the step's main action on the right.
function foot(left, right) {
  return `<footer class="foot"><div class="foot-in">${left}<div class="right">${right}</div></div></footer>`;
}

// While the AI works (up to a minute): what it is doing, how long so far, and a way out.
const elapsed = () => `${Math.max(0, Math.round((Date.now() - (S.busyStart || Date.now())) / 1000))} seconds so far`;
function workingPanel(what) {
  if (!S.busy || !S.canCancel) return "";
  return `<section class="card working" role="status"><span class="spin"></span>
    <div class="grow"><b>${esc(S.busy)}</b><div class="muted">${what} <span data-elapsed>${elapsed()}</span>.</div></div>
    <button class="btn secondary sm" data-act="cancel-run">Cancel</button></section>`;
}
setInterval(() => { const e = $("[data-elapsed]"); if (e) e.textContent = elapsed(); }, 1000);

// ---- appearance ---------------------------------------------------------------
function themeSwitch() {
  const cur = window.cvbTheme?.get() || "auto";
  const b = (v, label) => `<button data-act="theme" data-to="${v}" aria-pressed="${cur === v}">${label}</button>`;
  return `<div class="theme" role="group" aria-label="Appearance">${b("light", "Light")}${b("dark", "Dark")}${b("auto", "Auto")}</div>`;
}

// ---- setup mode ---------------------------------------------------------------
function setupFrame() {
  const at = S.step === "done" ? SETUP_STEPS.length : SETUP_STEPS.findIndex(([k]) => k === S.step);
  return `<div class="frame">
    <header class="head" data-tauri-drag-region><div class="brand" data-tauri-drag-region><h1 data-tauri-drag-region>Getting started</h1></div>${stepsBar(SETUP_STEPS, at, "setup-step", (i) => i < at || (!!S.material && i <= (S.maxStep || 0)))}</header>
    <main class="body" id="main" tabindex="-1">${SETUP[S.step]()}</main>
    ${SETUP_FOOT[S.step]()}</div>`;
}

// How to get a key, for someone who has never used the Claude Console.
function keyHelp() {
  return `<details class="how"><summary>How do I get a key?</summary><ol>
    <li>Sign in, or make an account, at platform.claude.com. This is separate from claude.ai. <button type="button" class="btn secondary sm" data-act="open-site" data-to="console">Open platform.claude.com</button></li>
    <li>Add some credit under Billing. Each read or match uses a little of it.</li>
    <li>Under API keys, make a key, copy it and paste it here.</li></ol></details>`;
}

// The paid or free choice. Once a key is saved, the app shows only the choice in use and a
// way to switch, instead of asking again for every application.
function routeCard(r, title, extra = "") {
  const st = S.status || {};
  if (S.mode === "app" && st.has_key) {
    const key = r.route === "key";
    return `<section class="card"><header><h2>${title}</h2></header>
      <p class="route-line">${key ? `With your Claude API key${modelNow() ? ` and Claude ${esc(modelNow().name)}` : ""}. One click, about 30 seconds.` : "Free, through an AI chat."}
        <button class="btn quiet" data-act="route-switch" data-to="${key ? "chat" : "key"}">${key ? "Use a free AI chat instead" : "Use my API key instead"}</button></p>
      ${extra}</section>`;
  }
  const keyBox = r.route === "key" && !st.has_key ? `
    <div class="key-box"><div class="row"><label class="field"><span>Claude API key</span>
      <input class="input" type="password" id="keyInput" placeholder="sk-ant-..." autocomplete="off" value="${esc(S.keyDraft)}"${errAttr("key")}></label>
      <button class="btn secondary" style="align-self:flex-end" data-act="save-key">Save key</button></div>${fieldErr("key")}${keyHelp()}</div>` : "";
  return `<section class="card">
    <header><h2>${title}</h2></header>
    <label class="choice"><input type="radio" name="route" value="chat" ${r.route === "chat" ? "checked" : ""}>
      <div><b>Free, through an AI chat</b><small>Copy a prompt into Claude, ChatGPT, Gemini or another AI, then paste the reply back. Free accounts work. Takes a minute longer.</small></div></label>
    <label class="choice"><input type="radio" name="route" value="key" ${r.route === "key" ? "checked" : ""}>
      <div><b>With your own Claude API key</b><small>${st.has_key ? "Your key is saved. One click, about 30 seconds." : "Paid: each use takes a little credit from your Claude Console account. One click, about 30 seconds."}</small></div></label>
    ${keyBox}
    ${extra}
  </section>`;
}

// The AI chat chosen for the free route, from settings.rs. "Another" has no site to open.
const chatNow = () => (S.status?.chats || []).find((c) => c.id === S.status.chat) || { id: "claude", name: "Claude", site: "claude.ai" };

function chatSteps(what, copyAct) {
  const r = S.mode === "setup" ? S : S.A;
  const c = chatNow();
  const other = c.id === "other";
  return `<div class="chat-pick"><span id="chatT">Your AI</span><div class="seg" role="group" aria-labelledby="chatT">${(S.status?.chats || [c]).map((x) =>
      `<button type="button" class="${x.id === c.id ? "on" : ""}" data-act="chat" data-to="${x.id}" aria-pressed="${x.id === c.id}">${esc(x.name)}</button>`).join("")}</div></div>
  <ol class="steps-list">
    <li><div><b>Copy the prompt, paste it into a new chat${other ? " with your AI" : ` at ${esc(c.site)}`}</b> and send it. It holds ${what} and the instructions. ${
      other ? "Your AI must accept long messages: free Copilot, for example, may not." : "A free account works."}${
      c.id === "chatgpt" ? ` If it turns into an attachment, type <q>Follow the attached instructions</q> before you send it.` : ""}
      <div class="note-acts"><button class="btn secondary" data-act="${copyAct}" data-copy>${copyLabel(r)}</button>${
      other ? "" : `<button class="btn secondary" data-act="open-site" data-to="${c.id}">Open ${esc(c.name)}</button>`}</div></div></li>
    <li><div><b>Copy the whole reply and paste it here,</b> then press Read the reply below.
      <textarea class="textarea" id="replyInput" aria-label="The AI’s reply" style="margin-top:8px;min-height:110px" placeholder="Paste the reply"${errAttr("reply")}>${esc(r.reply)}</textarea>${fieldErr("reply")}</div></li>
  </ol>`;
}

const SETUP = {
  import() {
    const st = S.status || {};
    const fileCard = S.file ? `
      <section class="card"><div class="file">
        <div class="grow"><b>${esc(S.file.name)}</b><span class="muted">${S.file.pages.length ? `${plural(S.file.pages.length, "page")}, ` : ""}${plural(S.file.text.trim().split(/\s+/).length, "word")} found</span></div>
        <button class="btn secondary" data-act="pick">Choose another</button></div></section>` : `
      <label class="drop" id="drop">
        <h2>Drop your current CV here</h2>
        <p>PDF or Word (.docx). Any layout works.</p>
        <span class="btn secondary" style="margin-top:6px">Choose file</span>
        <input type="file" id="fileInput" accept=".pdf,.docx" aria-label="Choose your current CV, PDF or Word" title="Choose your current CV">
      </label>`;
    let action = "";
    if (S.material && S.read) action = S.file ? `<p class="muted" style="margin:0">This CV has been read. Press Continue, or choose another file to start again.</p>` : "";
    else if (S.file && S.route === "key" && !st.has_key) action = `<p class="muted" style="margin:0">Save a key first, or use the free route.</p>`;
    else if (S.file && S.route === "chat") action = chatSteps("your CV text", "copy-prompt");
    return `<div class="wrap">
      <div class="col">
        <div class="intro"><h2>Start with the CV you already have</h2>
          <p>An AI reads it into fields you can check and edit, so you never retype your work history. You can add more than fits on one CV afterwards.</p></div>
        ${errorNote()}${st.material_damaged ? `<div class="note bad" role="alert"><div><b>Your saved material could not be read.</b> Your applications are safe. Try again first. If that does not work, set up again below: the old file is kept.
          <div class="note-acts"><button class="btn secondary sm" data-act="reload">Try again</button><button class="btn secondary sm" data-act="open-file" data-path="${esc(st.data_folder)}">Show folder</button></div></div></div>` : ""}${workingPanel("Nothing is saved until you check it. This usually takes under a minute:")}${fileCard}
        ${routeCard(S, "How should the AI read it?", action)}
        ${S.scratch ? "" : `<div><button class="btn quiet" data-act="scratch">No CV yet? Start from scratch</button></div>`}
      </div>
      <aside class="aside"><section class="card">
        <header><h2>What happens to your CV</h2></header>
        <ul class="facts">
          <li>The file is read on this computer. Only its text goes to the AI you choose, just to read it.</li>
          <li>The AI is told to copy facts only, and not to add or improve anything at this step.</li>
          <li>You check every field next to your original before anything is saved.</li>
          <li>Your CV and material are saved only on this computer.</li>
        </ul></section></aside>
    </div>`;
  },

  review() {
    const n = (S.material.flags || []).length;
    return `<div class="wrap beside">
      <div class="col">
        <div class="intro"><h2>${S.scratch ? "Tell us about yourself" : "Check what was read from your CV"}</h2>
          <p>${S.scratch ? "Fill in what you can. No paid work yet? Skip that part: projects and volunteering come next." : `From ${esc(S.file?.name || "your CV")}. Compare it with your original and fix anything wrong.`}${n ? ` <b>${plural(n, "thing")} to check</b> ${n > 1 ? "are" : "is"} marked in amber.` : ""}</p></div>
        ${errorNote()}${looseFlags()}${detailsCard()}${sectionCard("experience")}${sectionCard("education")}${listCard("skills")}
      </div>
      ${originalPanel()}
    </div>`;
  },

  more() {
    return `<div class="wrap">
      <div class="col">
        <div class="intro"><h2>Add what never fitted on one CV</h2>
          <p>The more you add, the better each tailored CV gets: for every job, the AI picks the strongest pieces and leaves the rest out. Everything here is optional.</p></div>
        ${errorNote()}
        <div class="note info"><div><b>Good achievements are specific.</b> Numbers, results, praise you received, a problem you fixed, something you set up or improved. Add them to your roles on the previous step, or below.</div></div>
        ${sectionCard("projects")}${sectionCard("volunteering")}${Object.keys(LISTS).slice(1).map(listCard).join("")}
      </div>
      ${summaryPanel()}
    </div>`;
  },

  template() {
    const list = S.status?.templates || [];
    const cur = S.template || S.status?.template || "classic";
    const tab = S.tplTab || "cv";
    const name = list.find((t) => t.id === cur)?.name || "";
    return `<div class="wrap tpl-wrap">
      <div class="col">
        <div class="intro"><h2>Choose how your CV looks</h2>
          <p>Your cover letter uses the same look. You can change it for any application on the Documents screen.</p></div>
        ${errorNote()}
        <div class="tpl-list" role="radiogroup" aria-label="CV template">
          ${list.map((t) => `<label class="choice"><input type="radio" name="tpl" value="${esc(t.id)}" ${t.id === cur ? "checked" : ""}>
            <span><b>${esc(t.name)}</b><small>${esc(t.blurb)}</small></span></label>`).join("")}
        </div>
        <section class="card">
          <header><h2>Employers’ systems can read them all</h2></header>
          <ul class="facts">
            <li>One column, no tables or text boxes</li><li>The standard headings those systems look for</li>
            <li>Text copies out exactly as written</li><li>Fits on one or two pages</li>
          </ul>
        </section>
      </div>
      <aside class="aside"><section class="prev big tpl-prev">
        <header><div class="seg" role="tablist">
          <button role="tab" aria-selected="${tab === "cv"}" class="${tab === "cv" ? "on" : ""}" data-act="tpl-tab" data-to="cv">CV</button>
          <button role="tab" aria-selected="${tab === "letter"}" class="${tab === "letter" ? "on" : ""}" data-act="tpl-tab" data-to="letter">Cover letter</button></div>
          <span class="muted">${esc(name)}, with sample details</span></header>
        <div class="pages fit"><img alt="${esc(name)} ${tab === "cv" ? "CV" : "cover letter"} with sample details" src="tpl/${esc(cur)}-${tab}.png"></div>
      </section></aside>
    </div>`;
  },

  done() {
    const m = S.material, flags = S.counts?.flags;
    const row = (label, value) => `<li><span>${label}</span><span class="val">${value}</span></li>`;
    const rows = ["experience", "education", "skills", "projects", "volunteering", ...Object.keys(LISTS).slice(1)].filter((k) => m[k].length)
      .map((k) => row((SECTION[k] || LISTS[k]).title, k === "experience" ? plural(m[k].length, "role") : m[k].length));
    return `<div class="wrap single done"><div class="col">
      <div class="intro"><h2>Your material is ready</h2><p>Saved on this computer. Next, paste a job ad and get a CV and cover letter made from this material.</p></div>
      <section class="card"><ul class="tally">
        ${flags ? `<li class="tally-todo"><span>${plural(flags, "thing")} left to check</span><button class="btn secondary sm" data-act="setup-goto" data-to="review">Check now</button></li>` : ""}
        ${rows.join("") || row("Nothing added yet", "")}</ul></section></div></div>`;
  },
};

// Setup footers: Back and "Skip for now" on the left, the next step on the right.
function setupFoot(back, right) {
  const skip = `<button class="btn quiet" data-act="skip-setup" title="You can finish this later in My material">Skip for now</button>`;
  return foot(`<div class="left">${back ? `<button class="btn secondary" data-act="setup-goto" data-to="${back}">Back</button>` : ""}${skip}</div>`, right);
}
const nextStep = (next, label) => primary(label, "setup-goto", { busyLabel: "Saving", extra: `data-to="${next}"` });
const SETUP_FOOT = {
  import() {
    if (S.material && S.read) return setupFoot(null, nextStep("review", "Continue"));
    if (!S.file) return setupFoot(null, "");
    return setupFoot(null, S.route === "key" ? primary("Read my CV", "read-key", { disabled: !S.status?.has_key, busyLabel: "Reading" })
                                            : chatPrimary(S, "read-reply"));
  },
  review: () => setupFoot("import", nextStep("more", S.scratch ? "Continue" : "Looks right, continue")),
  more: () => setupFoot("review", nextStep("template", "Continue")),
  template: () => setupFoot("more", nextStep("finish", "Finish setup")),
  done: () => foot(`<button class="btn secondary" data-act="setup-goto" data-to="review">Edit my material</button>`, primary("Start my first application", "enter-app")),
};

// ---- material editors (setup and My material) -------------------------------------
function detailsCard() {
  const f = (key, label, auto) => `<label class="field"><span>${label}</span><input class="input" data-path="details.${key}" autocomplete="${auto}" value="${esc(S.material.details[key])}"></label>`;
  return `<section class="card" id="sec-details"><header><h2>Your details</h2></header>
    <div class="row wrap-sm">${f("name", "Full name", "name")}${f("email", "Email", "email")}</div>
    <div class="row wrap-sm">${f("phone", "Phone", "tel")}${f("location", "Town or city", "address-level2")}</div>
    <label class="check relocate"><input type="checkbox" data-act-change="relocate" ${S.material.details.relocate ? "checked" : ""}><span>Say after my town that I am open to relocation</span></label>
    <label class="field"><span>Links (optional)</span><input class="input" data-links aria-describedby="links-hint" placeholder="linkedin.com/in/your-name  your-website.com" value="${esc((S.material.details.links || []).join("  "))}"></label>
    <p class="hint" id="links-hint">LinkedIn, your own website or a portfolio, separated by spaces. <span data-links-shown>${linksShown(S.material.details.links)}</span></p></section>`;
}

// Links from what was typed: words with a dot in them, without "https://" or "www.", so
// "LinkedIn: linkedin.com/in/x" gives just the address.
function parseLinks(text) {
  return text.split(/[\s,]+/).map((w) => w.replace(/^https?:\/\//i, "").replace(/^www\./i, "").replace(/[.,;:)]+$/, ""))
    .filter((w) => /^[^@\s]+\.[a-z]{2,}(\/\S*)?$/i.test(w));
}
function linksShown(links) {
  return links?.length ? `On your CV: ${links.map(esc).join(", ")}` : "";
}

function flagOwner(f) {
  const where = (f.where || "").toLowerCase();
  if (!where) return null;
  for (const sec of Object.keys(SECTION)) {
    const i = (S.material[sec] || []).findIndex((e) => e.title && where.includes(e.title.toLowerCase()));
    if (i >= 0) return `${sec}.${i}`;
  }
  return null;
}

function looseFlags() {
  const loose = (S.material.flags || []).map((f, i) => ({ ...f, i })).filter((f) => !flagOwner(f));
  return loose.length ? `<div class="note warn"><div><b>Check these:</b><ul>${loose.map((f) => `<li>${esc(f.where ? `${f.where}: ` : "")}${esc(f.message)} <button class="btn quiet" data-act="dismiss-flag" data-i="${f.i}">Done</button></li>`).join("")}</ul></div></div>` : "";
}

function sectionCard(sec) {
  const cfg = SECTION[sec]; const items = S.material[sec] || [];
  const nAch = items.reduce((n, e) => n + e.achievements.filter(Boolean).length, 0);
  const flagsFor = (i) => (S.material.flags || []).map((f, fi) => ({ ...f, fi })).filter((f) => flagOwner(f) === `${sec}.${i}`);
  return `<section class="card" id="sec-${sec}">
    <header><h2>${cfg.title}</h2>${items.length ? `<span class="muted">${sec === "experience" ? plural(items.length, "role") : `${items.length} added`}${nAch ? `, ${plural(nAch, cfg.ach)}` : ""}</span>` : ""}</header>
    ${items.length ? "" : `<div class="empty-row"><p class="hint">${cfg.hint}</p><button class="btn secondary" data-act="add-entry" data-sec="${sec}">${cfg.add}</button></div>`}
    ${items.length > 1 ? `<p class="hint">The CV lists them in this order${sec === "projects" ? "" : ", so put the newest first"}, with Up and Down.</p>` : ""}
    ${sec === "experience" && items.length && S.mode === "app" ? `<details class="more hint"><summary>Bold words and links</summary><p>For bold, put ** on each side, as in **90%**. For a link, type [words](https://address).</p></details>` : ""}
    ${items.map((e, i) => {
      const flags = flagsFor(i);
      const flagged = (k) => flags.some((f) => (f.where || "").toLowerCase().includes(k));
      return `<div class="entry">
        <div class="entry-grid">
          <label class="field"><span>${cfg.what}</span><input class="input" data-path="${sec}.${i}.title" value="${esc(e.title)}"></label>
          <label class="field"><span>${cfg.org}</span><input class="input" data-path="${sec}.${i}.organisation" value="${esc(e.organisation)}"></label>
          <label class="field"><span>From</span><input class="input${flagged("start") ? " flagged" : ""}" data-path="${sec}.${i}.start" placeholder="Mar 2021" value="${esc(e.start)}"></label>
          <label class="field"><span>To</span><input class="input${flagged("end") ? " flagged" : ""}" data-path="${sec}.${i}.end" placeholder="${flagged("end") ? "" : "now"}" value="${esc(e.end)}"></label>
        </div>
        ${flags.map((f) => `<div class="note warn"><div><b>Check this:</b> ${esc(f.message)} <button class="btn quiet" data-act="dismiss-flag" data-i="${f.fi}">Done</button></div></div>`).join("")}
        <ul class="ach" aria-label="${cfg.ach}s">
          ${e.achievements.map((a, j) => `<li><textarea class="input ach-in" rows="1" data-path="${sec}.${i}.achievements.${j}" aria-label="${cfg.ach} ${j + 1}" placeholder="${cfg.achAdd}">${esc(a)}</textarea>
            <button class="btn text-del" data-act="del-ach" data-sec="${sec}" data-i="${i}" data-j="${j}" aria-label="Remove ${cfg.ach} ${j + 1}">Remove</button></li>`).join("")}
        </ul>
        <div class="entry-foot"><button class="btn quiet" data-act="add-ach" data-sec="${sec}" data-i="${i}">${cfg.achAdd}</button>
          <span class="row-tools">${items.length > 1 ? moves(e.title || `this ${cfg.one}`, i, items.length, `data-act="move-entry" data-sec="${sec}" data-i="${i}"`) : ""}<button class="btn quiet subtle" data-act="del-entry" data-sec="${sec}" data-i="${i}" aria-label="Remove ${esc(e.title || `this ${cfg.one}`)}">Remove ${cfg.one}</button></span></div>
      </div>`;
    }).join("")}
    ${items.length ? `<div><button class="btn secondary" data-act="add-entry" data-sec="${sec}">${cfg.add}</button></div>` : ""}
  </section>`;
}

// Lists of longer entries, whose order shows on the CV: a row each, to edit, move or remove.
const ROW_LISTS = ["certifications", "languages", "awards", "publications"];
function rowList(key) {
  const cfg = LISTS[key]; const items = S.material[key] || [];
  return `<section class="card" id="list-${key}">
    <header><h2>${cfg.title}</h2>${items.length ? `<span class="muted">${items.length}</span>` : ""}</header>
    <p class="hint">${cfg.hint}${items.length > 1 ? " Put the most important first, with Up and Down." : ""} Press Enter to add each one.</p>
    ${items.length ? `<ul class="ach rows sort" data-sortable="items" data-key="${key}">${items.map((s, i) => `<li${items.length > 1 ? ` data-sort="${i}"` : ""}><textarea class="input ach-in" rows="1" data-path="${key}.${i}" data-item="${key}" data-i="${i}" aria-label="${cfg.one} ${i + 1}">${esc(s)}</textarea>
      <span class="row-tools">${items.length > 1 ? moves(s, i, items.length, `data-act="move-item" data-key="${key}" data-i="${i}"`) : ""}<button class="btn text-del" data-act="del-chip" data-key="${key}" data-i="${i}" aria-label="Remove ${esc(s)}">Remove</button></span></li>`).join("")}</ul>` : ""}
    <input class="input" data-chip="${key}" placeholder="${cfg.ph}" aria-label="${cfg.ph}, then press Enter" value="${esc(S.drafts[key] || "")}">
  </section>`;
}

// Skills under their groups, in the order they were added; those in no group come last.
function skillRows(chip) {
  const { skills, skill_groups: of = {} } = S.material, names = [...new Set(skills.map((s) => of[s] || ""))].sort((a, b) => !a - !b);
  const row = (g) => skills.map((s, i) => ((of[s] || "") === g ? chip(s, i) : "")).join("");
  return names.some(Boolean) ? names.map((g) => `<div class="chip-row"><b>${esc(g || "Other")}</b><div class="chips">${row(g)}</div></div>`).join("") : `<div class="chips">${row("")}</div>`;
}

function listCard(key) {
  if (ROW_LISTS.includes(key)) return rowList(key);
  const cfg = LISTS[key]; const items = S.material[key] || [];
  const chip = (s, i) => `<span class="chip">${esc(s)}<button data-act="del-chip" data-key="${key}" data-i="${i}" aria-label="Remove ${esc(s)}">Remove</button></span>`;
  const rows = key === "skills" && items.some((s) => S.material.skill_groups?.[s]) ? skillRows(chip) : "";
  return `<section class="card" id="list-${key}">
    <header><h2>${cfg.title}</h2>${items.length ? `<span class="muted">${items.length}</span>` : ""}</header>
    <p class="hint">${cfg.hint} Press Enter to add each one.</p>
    ${rows}<div class="chips">
      ${rows ? "" : items.map(chip).join("")}
      <input class="input chip-add" data-chip="${key}" placeholder="${cfg.ph}" aria-label="${cfg.ph}, then press Enter" value="${esc(S.drafts[key] || "")}">
    </div>
  </section>`;
}

function originalPanel() {
  if (!S.file) return summaryPanel();
  const body = S.file.pages.length ? S.file.pages.map((p, i) => `<img alt="Page ${i + 1} of your original CV" src="data:image/png;base64,${p}">`).join("")
                                   : `<pre>${esc(S.file.text)}</pre>`;
  return `<aside class="aside"><section class="prev"><header><h2>Your original CV</h2><span class="muted">${esc(S.file.name)}</span></header>
    <div class="pages">${body}</div></section></aside>`;
}

function materialCounts(m = S.material) {
  const ach = ["experience", "projects", "volunteering"].reduce((n, s) => n + m[s].reduce((k, e) => k + e.achievements.filter(Boolean).length, 0), 0);
  return { roles: m.experience.filter((e) => e.title).length, ach, education: m.education.length, ...Object.fromEntries(Object.keys(LISTS).map((k) => [k, m[k].length])), projects: m.projects.length, volunteering: m.volunteering.length };
}

const COUNTED = [["roles", "role"], ["ach", "achievement"], ["education", "qualification"], ["projects", "project"], ["volunteering", "volunteering role"], ["skills", "skill"], ["certifications", "certification"], ["languages", "language"], ["awards", "award"], ["publications", "publication"], ["interests", "interest"]];
function countsLine(c) {
  const parts = COUNTED.filter(([k]) => c[k]).map(([k, one]) => plural(c[k], one));
  return parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}` : parts[0] || "Nothing added yet";
}
const DEPTH_HINT = "The more there is to choose from, the closer each CV can match its job. One page is plenty when you are starting out, and two are fine for a long career.";

function summaryPanel() {
  return `<aside class="aside"><section class="card">
    <header><h2>Your material so far</h2></header>
    <p class="lead"><span data-counts>${countsLine(materialCounts())}</span>.</p>
    <p class="muted" style="margin:0">${DEPTH_HINT}</p>
  </section></aside>`;
}

// My material's side panel: every section with its size, a mark where something needs
// checking, and a jump to it.
function materialIndex() {
  const m = S.material;
  const flags = (sec) => (m.flags || []).filter((f) => (flagOwner(f) || "").startsWith(sec + ".")).length;
  const rows = [["sec-details", "Your details", null, (m.flags || []).filter((f) => !flagOwner(f)).length],
    ...["experience", "education"].map((k) => [`sec-${k}`, SECTION[k].title, m[k].length, flags(k)]),
    ["list-skills", LISTS.skills.title, m.skills.length, 0],
    ...["projects", "volunteering"].map((k) => [`sec-${k}`, SECTION[k].title, m[k].length, flags(k)]),
    ...Object.keys(LISTS).slice(1).map((k) => [`list-${k}`, LISTS[k].title, m[k].length, 0])];
  return `<aside class="aside"><nav class="card index" aria-label="Sections of My material">
    <header><h2>Sections</h2></header>
    <ul>${rows.map(([id, label, n, f]) => `<li><a href="#${id}" data-act="jump" data-to="${id}"><span>${label}</span>${f ? `<span class="to-check"><span class="sr">, </span>${f} to check</span>` : ""}${n == null ? "" : `<span class="cnt">${n}</span>`}</a></li>`).join("")}</ul>
    <p class="muted" style="margin:0">${DEPTH_HINT}</p>
  </nav></aside>`;
}

// ---- updates ----------------------------------------------------------------
// The app asks GitHub for a newer release when it starts. Nothing changes until the user
// chooses to restart; the update is checked against the app's public key before it installs.
function updateNote() {
  const u = S.update;
  if (!u) return "";
  return `<div class="update" role="status">
    <p><b>Version ${esc(u.version)}</b> is ready.</p>
    <button class="btn secondary sm" data-act="update-install"${u.installing ? " disabled" : ""}>${u.installing ? "Updating\u2026" : "Restart to update"}</button>
  </div>`;
}

// Redraw only the sidebar's note: an update can turn up while the user is typing elsewhere.
function refreshUpdate() {
  const side = $(".side-foot"); if (!side) return;
  const had = side.contains(document.activeElement) && document.activeElement.dataset.act === "update-install";
  side.querySelector(".update")?.remove(); side.insertAdjacentHTML("afterbegin", updateNote());
  if (had) side.querySelector("[data-act=update-install]")?.focus();
  syncGlass();
}

async function checkForUpdate() {
  try {
    const u = await api("update_check");
    if (u) { S.update = u; refreshUpdate(); }
    return u;
  } catch (e) { console.warn(e); return undefined; } // offline, or GitHub not answering: try again next start
}

// Settings' own check: says what it found, also when that is nothing.
function updateLine() {
  const u = S.update;
  if (u) return `<div><h3>Updates</h3><p role="status">Version ${esc(u.version)} is ready.</p></div>
    <div><button class="btn secondary sm" data-act="update-install"${u.installing ? " disabled" : ""}>${u.installing ? "Updating\u2026" : "Restart to update"}</button></div>`;
  const said = { checking: "Checking\u2026", latest: "You have the latest version.", failed: "Could not check. Look at your internet connection and try again.",
    refused: "The update could not be installed, and nothing has changed. Check again to retry." }[S.updateSaid] || "";
  return `<div><h3>Updates</h3><p role="status">Version ${esc(S.status?.version || "")}. ${said}</p></div>
    <div><button class="btn secondary sm" data-act="update-check"${S.updateSaid === "checking" ? " disabled" : ""}>Check for updates</button></div>`;
}

// ---- app mode ---------------------------------------------------------------
const same = (a, b) => (a || "").trim().toLowerCase() === (b || "").trim().toLowerCase();
// Another saved application for the same company and role, other than the one open.
const twin = (a) => S.apps.find((x) => x.folder !== a.folder && same(x.company, a.company) && same(x.role, a.role));
// When it was made: the day, with the time where two for the same job share a day.
const madeOn = (a) => when(a.created) + (S.apps.some((x) => x.folder !== a.folder && same(x.company, a.company) && same(x.role, a.role) && when(x.created) === when(a.created)) ? `, ${(a.created || "").slice(11, 16)}` : "");

function appFrame() {
  const recent = S.apps.slice(0, 6);
  // A saved application that is open is marked in Recent (or under Applications), not as a new one.
  const open = S.screen === "new" && S.A?.folder ? S.A.folder : null;
  const at = open ? (recent.some((a) => a.folder === open) ? "recent" : "history") : S.screen;
  const cur = (on) => on ? ` on" aria-current="page` : "";
  const nav = (screen, label, extra = "") => `<button class="nav${cur(at === screen)}" data-act="screen" data-to="${screen}">${label}${extra}</button>`;
  const sub = (a) => `${esc(a.role)}${twin(a) ? `${a.role ? ", " : ""}${madeOn(a)}` : ""}`;
  return `<div class="shell">
    <nav class="side" aria-label="Main">
      <div class="brand" data-tauri-drag-region></div>
      ${nav("new", "New application", S.A && !S.A.folder && S.A.company.trim() ? `<small>${esc(S.A.company)}</small>` : "")}
      ${nav("history", "Applications", S.apps.length ? `<span class="cnt">${S.apps.length}</span>` : "")}
      ${nav("material", "My material", S.dirty ? `<span class="cnt">Unsaved</span>` : "")}
      ${recent.length ? `<div class="side-h">Recent</div>${recent.map((a) => `<button class="nav sub${cur(a.folder === open)}" data-act="open-app" data-folder="${esc(a.folder)}"><span>${esc(a.company)}</span><small>${sub(a)}</small></button>`).join("")}` : ""}
      <div class="side-foot">${updateNote()}<button class="nav" data-act="settings" title="${IS_MAC ? "\u2318," : "Ctrl+,"}">Settings</button></div>
    </nav>
    <div class="main-col">${SCREENS[S.screen]()}</div>
  </div>`;
}

// Documents: open the PDF, unless it is gone or behind the changes, when a new one comes first.
function docsPrimary() {
  const A = S.A, open = A.tab === "letter" ? "Open cover letter (PDF)" : "Open CV (PDF)";
  const path = `data-path="${esc((A.tab === "letter" ? A.files?.letter : A.files?.cv) || "")}"`;
  const again = () => primary("Make it again", "build", { busyLabel: "Making it again" });
  if (A.missing.includes(A.tab)) return A.t ? again() : primary("Go to the job", "app-step", { extra: `data-to="job"` });
  return A.edited ? `<button class="btn secondary" data-act="open-file" ${path}>${open}</button>${again()}` : primary(open, "open-file", { extra: path });
}

function appFoot() {
  const A = S.A;
  const back = (to, label) => `<button class="btn secondary" data-act="app-step" data-to="${to}">${label}</button>`;
  if (A.step === "match") return foot(back("job", "Back to the job"), primary("Make CV and letter", "build", { busyLabel: "Making your CV" }));
  if (A.step === "docs") return foot(A.t ? back("match", "Back to the match") : A.missing.includes(A.tab) ? "" : back("job", "Back to the job"), `<button class="btn secondary" data-act="open-file" data-path="${esc(A.folder || "")}">Show in folder</button>` + docsPrimary());
  return foot("", A.route === "key" ? primary("Match to my material", "match", { disabled: !S.status?.has_key, busyLabel: "Matching" })
                                    : chatPrimary(A, "read-match"));
}

const SCREENS = {
  new() {
    const A = S.A;
    const at = APP_STEPS.findIndex(([k]) => k === A.step);
    return `<header class="head app-head" data-tauri-drag-region>
        <div class="title" data-tauri-drag-region><h1 data-tauri-drag-region title="${esc([A.company, A.role].filter(Boolean).join(", "))}">${esc(A.company || "New application")}</h1>${A.role ? `<span data-tauri-drag-region>${esc(A.role)}</span>` : ""}</div>
        ${stepsBar(APP_STEPS, at, "app-step", (i) => [true, !!A.t, hasDocs(A)][i])}
      </header>
      <main class="body" id="main" tabindex="-1">${APP[A.step]()}</main>
      ${appFoot()}`;
  },
  history() {
    const q = (S.appFilter || "").trim().toLowerCase();
    const shown = S.apps.filter((a) => !q || `${a.company} ${a.role}`.toLowerCase().includes(q));
    const row = (a) => `<tr data-act="open-app" data-folder="${esc(a.folder)}"><td><b>${esc(a.company)}</b></td><td>${esc(a.role)}</td><td class="num">${madeOn(a)}</td>
      <td class="end"><div class="row-acts"><span class="row-more">
        <button class="btn quiet sm" data-act="open-file" data-path="${esc(a.folder)}" aria-label="Show ${esc(a.company)}, ${esc(a.role)} in its folder">Show in folder</button>
        <button class="btn quiet sm" data-act="rename-app" data-folder="${esc(a.folder)}" aria-label="Rename ${esc(a.company)}, ${esc(a.role)}">Rename</button>
        <button class="btn quiet sm subtle" data-act="delete-app" data-folder="${esc(a.folder)}" aria-label="Delete ${esc(a.company)}, ${esc(a.role)}">Delete</button></span>
        <button class="btn secondary sm" data-act="open-app" data-folder="${esc(a.folder)}" aria-label="Open ${esc(a.company)}, ${esc(a.role)}">Open</button></div></td></tr>`;
    return `<header class="head app-head" data-tauri-drag-region><div class="title" data-tauri-drag-region><h1 data-tauri-drag-region>Applications</h1></div></header>
      <main class="body" id="main" tabindex="-1"><div class="wrap single wide"><div class="col">
        ${errorNote()}
        ${S.apps.length > 8 || S.appFilter ? `<input class="input search" type="search" data-filter placeholder="Search by company or role" aria-label="Search applications" value="${esc(S.appFilter || "")}">` : ""}
        ${S.apps.length ? `<section class="card flush"><table class="table">
          <thead><tr><th>Company</th><th>Role</th><th>Made</th><th><span class="sr">Actions</span></th></tr></thead>
          <tbody>${shown.map(row).join("")}</tbody>
        </table>${shown.length ? "" : `<p class="muted pad">No application matches \u201c${esc(S.appFilter)}\u201d.</p>`}</section>` : `<section class="card"><p class="muted" style="margin:0">No applications yet. Your first one appears here once you make its CV.</p><div><button class="btn primary" data-act="screen" data-to="new">New application</button></div></section>`}
      </div></div></main>`;
  },
  material() {
    return `<header class="head app-head" data-tauri-drag-region><div class="title" data-tauri-drag-region><h1 data-tauri-drag-region>My material</h1></div></header>
      <main class="body" id="main" tabindex="-1"><div class="wrap beside has-index">
        <div class="col">
          <div class="intro"><h2>Everything your CVs can use</h2><p>Every application is made from what is here, and only that. Add anything that might help: the more it can choose from, the closer each CV fits.</p></div>
          ${errorNote()}${looseFlags()}${detailsCard()}${sectionCard("experience")}${sectionCard("education")}${listCard("skills")}
          ${sectionCard("projects")}${sectionCard("volunteering")}${Object.keys(LISTS).slice(1).map(listCard).join("")}
        </div>
        ${materialIndex()}
      </div></main>
      ${foot(`<span class="muted" data-save-state>${S.dirty ? "Unsaved changes" : "All changes saved"}</span>`, primary("Save changes", "save-material", { disabled: !S.dirty, busyLabel: "Saving" }))}`;
  },
};

const STATUS = { met: ["Met", "ok"], partial: ["Partly", "part"], missing: ["Missing", "miss"] };

function evidenceText(ev, m) {
  if (LISTS[ev.section]) return unmarked(m[ev.section][ev.index]);
  const e = (m[ev.section] || []).find((x) => x.id === ev.entry);
  if (!e) return "";
  return unmarked(ev.index == null ? e.title : e.achievements[ev.index] || e.title);
}

// Keep each requirement's evidence as words: material can be reordered or removed later, and
// evidence names its place in it.
function keepEvidence(t, m = S.material) {
  for (const r of t?.requirements || []) r.shown ??= (r.evidence || []).map((ev) => evidenceText(ev, m)).filter(Boolean)[0] || "";
  return t;
}

// A new match, made from the material `m`. My material may have been edited since, so the picks
// are carried over to it as it is now.
function useMatch(t, m) {
  t.words = wordsOf(t, m);
  Object.assign(S.A, { t: keepEvidence(t, m), stale: markOf(m) !== markOf(S.material), adChanged: false, edited: true, unticked: null, skillOrder: null });
  syncPicks(S.A, false); fillRows(S.A); appStep("match");
}

// Picks are places in a role's achievements. When those are edited, moved or removed, each pick
// follows its words (t.words, as they were), and one whose words are gone is dropped.
const wordsOf = (t, m) => Object.fromEntries(Object.keys(t.selection).flatMap((sec) => (m[sec] || []).filter((e) => e.id).map((e) => [e.id, [...e.achievements]])));
function syncPicks(A = S.A, live = true) {
  const t = A?.t; if (!t?.selection || !S.material) return;
  const now = wordsOf(t, S.material);
  for (const sel of [...Object.values(t.selection), A.unticked || {}]) for (const id of Object.keys(sel)) {
    if (!now[id]) { delete sel[id]; continue; }
    const at = newPlaces(t.words?.[id] || now[id], now[id], live);
    sel[id] = sel[id].map((i) => at[i] ?? -1).filter((i, k, all) => i >= 0 && all.indexOf(i) === k);
  }
  t.words = now;
  t.skills = (t.skills || []).filter((x) => S.material.skills.includes(x));
}
// Most of the longer line's words are in the other: a line reworded, not another one.
function alike(a, b) {
  const [x, y] = [a, b].map((s) => new Set(s.toLowerCase().match(/[\p{L}\p{N}]+/gu) || []));
  return [...x].filter((w) => y.has(w)).length * 2 >= Math.max(x.size, y.size, 1);
}
// Where each old line is now (-1: gone): the same words, else the same place, else what is left over in order.
// Unless `live` (each edit is followed as it is made), those last two only for a line that reads alike:
// an application opened later must not gain an achievement that was never picked for it.
function newPlaces(old, cur, live) {
  const tidy = (l) => l.map((x) => x.trim().replace(/\s+/g, " "));
  old = tidy(old); cur = tidy(cur);
  const at = old.map(() => -1), used = new Set();
  const put = (i, j) => { at[i] = j; used.add(j); };
  old.forEach((w, i) => { if (w && cur[i] === w) put(i, i); });
  old.forEach((w, i) => { if (w && at[i] < 0) { const j = cur.findIndex((x, k) => x === w && !used.has(k)); if (j >= 0) put(i, j); } });
  if (old.length === cur.length) old.forEach((w, i) => { if (at[i] < 0 && !used.has(i) && (live || alike(w, cur[i]))) put(i, i); });
  const gone = old.map((w, i) => i).filter((i) => at[i] < 0 && old[i]), free = cur.map((x, j) => j).filter((j) => cur[j] && !used.has(j));
  if (!live) gone.forEach((i) => { const j = free.find((k) => !used.has(k) && alike(old[i], cur[k])); if (j !== undefined) put(i, j); });
  else if (gone.length <= free.length) gone.forEach((i, k) => put(i, free[k]));
  return at;
}
// For Undo: puts the current match's picks back as they are now, along with the material.
function picksNow() {
  const A = S.A; if (!A?.t) return () => {};
  const was = JSON.stringify([A.t.selection, A.t.skills, A.t.words, A.unticked || null]);
  return () => { if (S.A === A && A.t) [A.t.selection, A.t.skills, A.t.words, A.unticked] = JSON.parse(was); };
}
// A short mark of the material a CV was made from, to tell later whether it has changed.
function markOf(m) {
  let h = 5381;
  for (const c of JSON.stringify([m.details, ...Object.keys(SECTION).map((k) => m[k]), ...Object.keys(LISTS).map((k) => m[k])])) h = (h * 33 + c.codePointAt(0)) >>> 0;
  return h.toString(36);
}
async function saveMaterial() {
  addDrafts();
  const out = await api("save_material", { material: S.material });
  S.material = out.material; S.dirty = false; if (S.status) S.status.material_damaged = false; syncPicks();
  return out;
}
// Matching and making a CV work from the saved material, so edits not saved yet are saved first,
// and so is all of it when its file has gone (the folder moved or deleted while the app was open).
async function savedFirst() {
  if (!hasContent(S.material)) throw new Error("My material is empty. Add your work, education or skills there first: a CV can only be made from what is in it.");
  if (S.dirty) { await saveMaterial(); toast("My material was saved too"); return; }
  if ((await api("load_material")).material) return;
  await saveMaterial(); toast("My material was missing from its folder, so it was saved again");
}

const APP = {
  job() {
    const A = S.A;
    const extra = A.route === "chat" ? chatSteps("the job ad, your material", "copy-match") : "";
    const c = materialCounts();
    const words = A.job.trim() ? A.job.trim().split(/\s+/).length : 0;
    return `<div class="wrap">
      <div class="col">
        ${errorNote()}${workingPanel(`Claude reads the ad, then picks from your ${plural(c.ach, "achievement")}. This usually takes under a minute:`)}
        ${oldNote()}<div data-dup>${dupNote()}</div>
        <section class="card">
          <header><h2>The job</h2>${words ? `<span class="muted">${plural(words, "word")}</span>` : ""}</header>
          <div class="row wrap-sm">
            <label class="field"><span>Company</span><input class="input" data-app="company" value="${esc(A.company)}" placeholder="For example Leeds NHS Trust"${errAttr("company")}>${fieldErr("company")}</label>
            <label class="field"><span>Role</span><input class="input" data-app="role" value="${esc(A.role)}" placeholder="For example Staff Nurse"></label>
          </div>
          <div class="row">
            <label class="field"><span>Link to the ad (optional)</span><input class="input" data-app="link" value="${esc(A.link)}" placeholder="https://..."></label>
            <button class="btn secondary" style="align-self:flex-end; height:30px" data-act="fetch-job" ${A.link.trim() ? "" : "disabled"}>Get the ad from the link</button>
          </div>
          <label class="field"><span>Job ad</span><textarea class="textarea job" data-app="job" placeholder="Paste the whole ad: duties, requirements and anything about the employer."${errAttr("job")}>${esc(A.job)}</textarea>${fieldErr("job")}</label>
        </section>
        ${routeCard(A, "How to match it", extra)}
      </div>
      <aside class="aside"><section class="card">
        <header><h2>Picked from your material</h2><button class="btn quiet" data-act="screen" data-to="material">Edit</button></header>
        <p class="lead">${countsLine(c)}.</p>
        <p class="muted" style="margin:0">The AI chooses and orders what fits this job. It is told never to add facts, and anything the ad asks for that you do not have is shown as missing.</p>
      </section></aside>
    </div>`;
  },

  match() {
    const A = S.A; const t = A.t;
    const reqs = t.requirements || [];
    const n = (s) => reqs.filter((r) => r.status === s).length;
    const sel = t.selection;
    const off = (key) => (A.hide || []).includes(key);
    const offCard = (key) => `<section class="card"><header><h2>${CV_SECTIONS[key]}</h2><span class="muted">Left off this CV <button class="btn quiet" data-act="put-back" data-key="${key}" aria-label="Put ${CV_SECTIONS[key]} back">Put back</button></span></header></section>`;
    const roleCard = (sec, title) => {
      const items = S.material[sec] || [];
      if (!items.length) return "";
      if (off(sec)) return offCard(sec);
      return `<section class="card"><header><h2>${title}</h2><span class="muted">Ticked items go on the CV</span></header>
        ${items.some((e) => sel[sec][e.id]?.length > 1) ? `<p class="hint">Drag, or use Up and Down, to put the best first.</p>` : ""}
        ${items.map((e) => {
          const picked = sel[sec][e.id];
          const on = picked !== undefined;
          const order = on ? [...picked, ...e.achievements.map((_, i) => i).filter((i) => !picked.includes(i))] : [];
          const head = `<label class="pick-head check"><input type="checkbox" data-act-change="toggle-entry" data-sec="${sec}" data-id="${e.id}" ${on ? "checked" : ""}><b>${rich(e.title)}</b><span class="muted">${esc(unmarked(e.organisation))}</span></label>`;
          return `<div class="pick">${head}
            ${order.length ? `<ul class="picks sort" data-sortable="picks" data-sec="${sec}" data-id="${e.id}">${order.map((i, at) => `<li${at < picked.length && picked.length > 1 ? ` data-sort="${i}"` : ""}><label class="check"><input type="checkbox" data-act-change="toggle-ach" data-sec="${sec}" data-id="${e.id}" data-i="${i}" ${at < picked.length ? "checked" : ""}><span>${rich(e.achievements[i])}</span></label>${at < picked.length && picked.length > 1 ? moves(`\u201c${unmarked(e.achievements[i]).slice(0, 40)}\u201d`, at, picked.length, `data-act="move-ach" data-sec="${sec}" data-id="${e.id}" data-i="${i}"`) : ""}</li>`).join("")}</ul>` : ""}
          </div>`;
        }).join("")}</section>`;
    };
    return `<div class="wrap">
      <div class="col">
        ${errorNote()}
        ${A.adChanged ? `<div class="note warn"><div><b>The ad changed since this match.</b> Go back to the job and match again.</div></div>` : ""}
        ${A.stale ? `<div class="note warn"><div><b>Your material changed since this match.</b> Check the picks, or go back to the job and match again.</div></div>` : ""}
        <section class="card">
          <header><h2>What the ad asks for</h2><span class="muted">${[["met", "met"], ["partial", "partly"], ["missing", "missing"]].filter(([k]) => n(k)).map(([k, w]) => `${n(k)} ${w}`).join(", ")}</span></header>
          <ul class="reqs">${reqs.map((r) => {
            const [label, cls] = STATUS[r.status] || STATUS.missing;
            const why = r.status === "missing" ? "Not in your material, so the CV leaves it out." : r.shown && !same(r.shown, r.text) ? r.shown
              : r.status === "partial" ? "Only part of this is in your material." : "Listed in your material.";
            return `<li><span class="pill ${cls}">${label}</span><div><b>${esc(r.text)}</b><small>${esc(why)}</small></div></li>`;
          }).join("")}</ul>
        </section>
        ${t.notes ? `<div class="note warn"><div><b>Worth knowing:</b> ${esc(t.notes)}<div class="note-acts"><button class="btn secondary sm" data-act="screen" data-to="material">Open My material</button></div></div></div>` : ""}
        ${off("summary") ? offCard("summary") : `<section class="card"><header><h2>Summary</h2></header>
          <textarea class="textarea" data-t="summary" style="min-height:96px" aria-label="Summary">${esc(t.summary)}</textarea></section>`}
        ${roleCard("experience", "Experience")}
        ${roleCard("projects", "Projects")}
        ${roleCard("volunteering", "Volunteering")}
        ${off("skills") ? offCard("skills") : !S.material.skills.length ? "" : `<section class="card"><header><h2>Skills</h2><span class="muted">${plural(t.skills.length, "skill")} on the CV</span></header>
          <p class="hint">Filled skills go on the CV. Press one to add it or leave it off.</p>
          ${skillRows((s) => `<button class="chip toggle${t.skills.includes(s) ? " on" : ""}" data-act="toggle-skill" data-skill="${esc(s)}" aria-pressed="${t.skills.includes(s)}">${esc(s)}</button>`)}</section>`}
        <section class="card"><header><h2>Cover letter</h2><span class="muted">Between \u201cDear Hiring Manager,\u201d and \u201cKind regards\u201d</span></header>
          <textarea class="textarea letter" data-t="cover_letter" aria-label="Cover letter">${esc(t.cover_letter)}</textarea></section>
      </div>
      <aside class="aside">${coverage()}</aside>
    </div>`;
  },

  docs() {
    const A = S.A;
    const pages = (A.pages || {})[A.tab] || [];
    const ats = A.ats || { checks: [], terms: [] };
    const found = ats.terms.filter((x) => x.found).length;
    const z = S.zoom || 1;
    const base = (path) => (path || "").split(/[\\/]/).pop();
    const gone = A.missing.includes(A.tab), what = A.tab === "letter" ? "cover letter" : "CV", both = A.t?.cover_letter?.trim() ? "CV and cover letter" : "CV";
    const none = gone ? `<b>The ${what} is no longer in its folder</b><p>It may have been moved, renamed or deleted. ${A.t ? `You can make a new ${both} from your picks for this job.${A.tab === "letter" && A.files?.cv ? " This replaces the CV too." : A.tab === "cv" && A.files?.letter ? " This replaces the letter too." : ""}` : "To make a new one, match the job again."}</p>`
      : `<b>The ${what} cannot be shown here</b><p>${A.t ? "Open the PDF to look at it, or make it again." : "Open the PDF to look at it."}</p>`;
    const again = `<button class="btn quiet sm" data-act="build">Make it again</button>`;
    const changed = (A.edited || A.stale) && !gone;
    const file = (key, label) => A.missing.includes(key) ? `<li><span>${label}</span><span class="muted">Not in the folder</span></li>`
      : A.files?.[key] ? `<li title="${esc(base(A.files[key]))}"><span>${label}</span><button class="btn quiet sm" data-act="open-file" data-path="${esc(A.files[key])}" aria-label="Open the ${key === "cv" ? "CV" : "cover letter"}">Open</button></li>` : "";
    return `<div class="wrap docs">
      <section class="prev big ${S.busy ? "updating" : ""}" aria-busy="${!!S.busy}">
        <header><div class="seg" role="tablist">
          <button role="tab" aria-selected="${A.tab === "cv"}" class="${A.tab === "cv" ? "on" : ""}" data-act="tab" data-to="cv">CV</button>
          <button role="tab" aria-selected="${A.tab === "letter"}" class="${A.tab === "letter" ? "on" : ""}" data-act="tab" data-to="letter" ${A.files?.letter || A.missing.includes("letter") ? "" : `disabled title="No cover letter was made"`}>Cover letter</button></div>
          <span class="muted">${S.busy ? `<span class="spin"></span>Updating` : pages.length ? plural(pages.length, "page") : ""}</span>
          ${pages.length ? `<div class="zoom${z === 1 ? "" : " zoomed"}" role="group" aria-label="Zoom">
            <button data-act="zoom" data-to="out" ${z <= ZOOMS[0] ? "disabled" : ""} title="${IS_MAC ? "\u2318" : "Ctrl"} minus">Smaller</button>
            <button data-act="zoom" data-to="fit" aria-label="${Math.round(z * 100)}%, fit to width" title="${IS_MAC ? "\u2318" : "Ctrl"} 0"><span class="tnum">${Math.round(z * 100)}%</span></button>
            <button data-act="zoom" data-to="in" ${z >= ZOOMS[ZOOMS.length - 1] ? "disabled" : ""} title="${IS_MAC ? "\u2318" : "Ctrl"} plus">Larger</button></div>` : ""}</header>
        <div class="pages${z === 1 ? " fit" : ""}" style="--zoom:${z}" role="region" aria-label="${A.tab === "cv" ? "CV" : "Cover letter"} preview">${pages.map((p, i) => `<img alt="Page ${i + 1}" src="data:image/png;base64,${p}">`).join("") || (S.busy ? "" : `<div class="no-page">${none}</div>`)}</div>
      </section>
      <aside class="aside">
        ${errorNote()}
        ${oldNote()}
        ${changed && !S.busy && !(S.errorAct?.act === "build" && S.errorAct.msg === S.error) ? `<div class="note warn"><div>${A.edited && A.adChanged ? "The job ad changed since this CV was made. Match it again for picks that suit it, or keep these picks and make it again." : A.edited ? `You changed this application since this CV was made.${A.reopened ? " Making it again replaces it." : ""}` : `Your material changed since this CV was made. If you have sent it, you may want to keep it: making it again replaces it.<div class="note-acts"><button class="btn secondary sm" data-act="build">Make it again</button></div>`}</div></div>` : ""}
        ${A.t ? `<section class="card">
          <header><h2>Layout</h2></header>
          <p class="hint">${A.reopened ? `Any change here replaces the ${both} in this folder. Copy ${both === "CV" ? "it" : "them"} first if you have sent ${both === "CV" ? "it" : "them"}.` : `Any change here remakes your ${both}.`}</p>
          <label class="pick-row"><span>Template</span>
            <select class="input" data-act-change="doc-tpl">${(S.status?.templates || []).map((t) => `<option value="${esc(t.id)}" ${t.id === (A.template || S.status.template) ? "selected" : ""}>${esc(t.name)}</option>`).join("")}</select></label>
          ${onePageCheck()}
          ${leftOutNote()}
          ${sectionList()}
        </section>` : ""}
        ${A.t ? `<section class="card">
          <header><h2>Can employers’ systems read it?</h2></header>
          <p class="hint">How applicant tracking systems (ATS), which many employers use, read your CV.</p>
          <ul class="ats">${ats.checks.map((c) => `<li><span class="pill ${c.ok ? "ok" : "part"}">${c.ok ? "Pass" : "Check"}</span><div><b>${esc(c.label)}</b>${c.detail ? `<small>${esc(c.detail)}</small>` : ""}</div></li>`).join("")}</ul>
        </section>
        <section class="card">
          <header><h2>Words from the ad</h2><span class="muted">${found} of ${ats.terms.length} on your CV</span></header>
          <div class="chips">${ats.terms.map((x) => `<span class="chip term${x.found ? " on" : ""}">${esc(x.term)}</span>`).join("")}</div>
          <p class="muted" style="margin:0">Missing words are not added for you: they only belong on your CV if they are true. Add real experience of them in My material.</p>
        </section>` : ""}
        <section class="card">
          <header><h2>Files</h2><span class="muted">In your CV Builder folder</span></header>
          <ul class="files">
            ${file("cv", "CV")}${file("letter", "Cover letter")}
          </ul>
          ${A.t && !gone && !changed ? `<p class="hint">Lost or changed a PDF? This makes a new ${both} from your picks. ${again}</p>` : ""}
        </section>
      </aside>
    </div>`;
  },
};

// An application without its match: made before 2.0, or its record cannot be read. Its PDFs still
// open; new ones need the job matched again.
function oldNote() {
  const A = S.A;
  if (!A.old || A.t) return "";
  const why = A.old === "damaged" ? "Some of this application\u2019s details could not be read." : "This application was made with an older version of CV Builder.";
  const left = [["cv", "CV"], ["letter", "cover letter"]].filter(([k]) => A.files?.[k]).map(([, w]) => w);
  const has = left.length ? `You can still open its ${left.join(" and ")}.` : "Its CV and cover letter are not in its folder any more.";
  return `<div class="note info"><div><b>${why}</b> ${has} ${A.step !== "docs" ? `To make new ones, ${A.job ? "match it again here." : "paste the job ad and match it here."}` : A.missing.includes(A.tab) ? ""
    : `To make new ones, match the job again.<div class="note-acts"><button class="btn secondary sm" data-act="app-step" data-to="job">Go to the job</button></div>`}</div></div>`;
}

// "Fit on one page": one setting per application, the last choice remembered for the next.
function onePageCheck() {
  return `<div class="one-page"><label class="check"><input type="checkbox" data-act-change="one-page" aria-describedby="one-page-hint" ${S.A.onePage ? "checked" : ""}>
    <span><b>Fit the CV on one page</b></span></label>
    <p class="hint" id="one-page-hint">If it runs over, ${templateNow() === "technical" ? "" : "the margins narrow first, then "}the picks that match this job least are left out.</p></div>`;
}

// ---- the CV's sections: their order, and which to leave off ----
// Every section in the usual order (compose.rs HEADINGS). Experience is always on: its roles are
// picked one by one on the Match step.
const CV_SECTIONS = { summary: "Summary", experience: "Experience", education: "Education", skills: "Skills", projects: "Projects", volunteering: "Volunteering",
  certifications: "Certifications", languages: "Languages", awards: "Awards", publications: "Publications", interests: "Interests" };
const USUAL = Object.keys(CV_SECTIONS);
const fullOrder = (keys) => [...new Set([...(keys || []).filter((k) => CV_SECTIONS[k]), ...USUAL])]; // as section_order in compose.rs
// The template's own order (Technical has one), else the AI's for this person and job, else the usual.
const suggestedOrder = (A = S.A) => { const own = S.status?.templates?.find((t) => t.id === (A.template || S.status.template))?.order; return fullOrder(own?.length ? own : A.t?.section_order); };
// Technical prints skills in whole rows, as its original did: a group with a skill picked gets the rest of its
// skills, but never one the user turned off (t.off). Once: after that, each press on Match stands. Another template goes back
// to the picks. Returns what it added.
const templateNow = () => S.A?.template || S.status?.template || "classic";
function fillRows(A) {
  const t = A?.t, of = S.material?.skill_groups || {};
  if (!t) return [];
  if (templateNow() !== "technical") {
    if (t.filled?.length) { t.skills = t.skills.filter((s) => !t.filled.includes(s)); A.skillOrder = null; }
    t.filled = []; t.rows = false; return [];
  }
  if (t.rows || !Object.keys(of).length) return [];
  t.rows = true;
  const groups = new Set(t.skills.map((s) => of[s]).filter(Boolean));
  const added = S.material.skills.filter((s) => groups.has(of[s]) && !t.skills.includes(s) && !t.off?.includes(s));
  if (added.length) { t.skills = [...t.skills, ...added]; t.filled = [...(t.filled || []), ...added]; A.skillOrder = null; }
  return added;
}
// The user's own order for this application, else the one they last chose, else the suggested one.
const sectionOrder = () => S.A.order ? fullOrder(S.A.order) : suggestedOrder();
function onCv(key) { // whether the section has anything in it for this application
  const t = S.A.t;
  if (key === "summary") return !!t.summary.trim();
  if (key === "skills") return t.skills.length > 0;
  if (t.selection[key]) return Object.keys(t.selection[key]).length > 0;
  return (S.material?.[key] || []).length > 0;
}
function sectionList() {
  const hide = S.A.hide || [], rows = sectionOrder().filter(onCv);
  const moved = String(sectionOrder().filter(onCv)) !== String(suggestedOrder().filter(onCv)) || rows.some((k) => hide.includes(k));
  const lost = ["education", "skills"].filter((k) => hide.includes(k) && rows.includes(k)).map((k) => CV_SECTIONS[k].toLowerCase());
  return `<div class="sections" role="group" aria-labelledby="sections-h">
    <div class="sections-top"><b id="sections-h">Sections</b>${moved ? `<button class="btn quiet sm" data-act="reset-sections">Reset to suggested</button>` : ""}</div>
    <p class="muted">Drag to reorder, or use Up and Down. Untick a section to leave it off.${S.A.reopened ? "" : " Your order and what you leave off are kept for your next application."}</p>
    <ul class="sort" data-sortable="sections">${rows.map((k, i) => `<li data-sort="${k}">
      <label class="check"><input type="checkbox" data-act-change="section" value="${k}" ${k === "experience" ? "checked disabled" : hide.includes(k) ? "" : "checked"}><span>${CV_SECTIONS[k]}${k === "experience" ? ` <span class="muted">Always on</span>` : ""}</span></label>
      ${moves(CV_SECTIONS[k], i, rows.length, `data-act="move-section" data-key="${k}"`)}</li>`).join("")}</ul>
    ${lost.length ? `<p class="note warn"><span>Many employers’ systems look for ${lost.join(" and ")}. Leave ${lost.length > 1 ? "them" : "it"} off only if you are sure.</span></p>` : ""}</div>`;
}
// Up and Down for one row of a list that can also be dragged.
function moves(name, i, n, attrs) {
  const b = (dir, label, off) => `<button class="btn quiet sm" ${attrs} data-dir="${dir}" aria-label="Move ${esc(name)} ${label.toLowerCase()}" ${off ? "disabled" : ""}>${label}</button>`;
  return `<span class="moves">${b(-1, "Up", i === 0)}${b(1, "Down", i === n - 1)}</span>`;
}
// Put the shown rows in this order; sections not on this CV keep their places around them.
function setSections(rows) {
  const left = [...rows];
  S.A.order = sectionOrder().map((k) => rows.includes(k) ? left.shift() : k);
  remember("cvb.order", JSON.stringify(S.A.order)); S.A.tab = "cv"; S.A.edited = true;
  render(); return ACTIONS.build();
}
function moveIn(list, item, dir) {
  const at = list.indexOf(item), to = at + dir, out = [...list];
  if (at < 0 || to < 0 || to >= out.length) return null;
  [out[at], out[to]] = [out[to], out[at]]; return out;
}

let pressed = false, pendingTidy = null;
document.addEventListener("pointerdown", () => { pressed = true; }, true);
for (const t of ["pointerup", "pointercancel"]) document.addEventListener(t, () => { pressed = false; }, true);

// ---- dragging rows ----
// Any [data-sortable] list: the row stays under the pointer, the others slide out of its way, and
// letting go keeps the order.
let drag = null;
document.addEventListener("pointerdown", (ev) => {
  // By touch, a swipe scrolls the page as usual, and Up and Down show on every row instead.
  document.documentElement.classList.toggle("touch", ev.pointerType === "touch");
  if (ev.pointerType === "touch") return;
  if (ev.button || ev.target.closest("button, input, a, select, textarea")) return;
  const li = ev.target.closest("[data-sort]");
  if (li) drag = { li, list: li.parentElement, y: ev.clientY, grab: ev.clientY - li.getBoundingClientRect().top, by: 0, on: false };
});
document.addEventListener("pointermove", (ev) => {
  if (!drag) return;
  if (!drag.on) {
    if (Math.abs(ev.clientY - drag.y) < 5) return;
    drag.on = true; drag.li.getAnimations().forEach((a) => a.cancel()); drag.li.classList.remove("moving");
    drag.li.classList.add("dragging"); document.body.classList.add("sorting"); requestAnimationFrame(edgeScroll);
  }
  ev.preventDefault(); drag.at = ev.clientY; dragTo();
});
document.addEventListener("scroll", () => { if (drag?.on) dragTo(); }, true);
const rowsOf = (list) => [...list?.querySelectorAll(":scope > [data-sort]") || []];
function dragTo() {
  const { li, list } = drag, rows = rowsOf(list), others = rows.filter((x) => x !== li), h = li.offsetHeight;
  let home = li.getBoundingClientRect().top - drag.by; // where the row belongs, without the drag
  const off = (x) => home + x.offsetTop - li.offsetTop;
  const first = off(rows[0]), last = off(rows.at(-1)) + rows.at(-1).offsetHeight - h;
  let to = drag.at - drag.grab;
  // Past either end it follows less and less: there is nowhere further to go.
  const soft = (over) => (over * h * .55) / (h + .55 * over);
  drag.past = to < first ? -1 : to > last ? 1 : 0;
  if (to < first) to = first - soft(first - to); else if (to > last) to = last + soft(to - last);
  for (;;) {
    const near = (x) => (x?.matches("[data-sort]") ? x : null), next = near(li.nextElementSibling), prev = near(li.previousElementSibling);
    if (next && to + h > off(next) + next.offsetHeight / 2) slide(others, () => { li.before(next); });
    else if (prev && to < off(prev) + prev.offsetHeight / 2) slide(others, () => { li.after(prev); });
    else break;
    home = li.getBoundingClientRect().top - drag.by;
  }
  drag.by = to - home; li.style.transform = `translateY(${drag.by}px)`;
}
// Held near an edge, the page scrolls on, but only the way the row is going (it may have been
// picked up there) and only while the list goes on.
function edgeScroll(now, before = now) {
  if (!drag?.on) return;
  const m = $("#main"), box = m.getBoundingClientRect(), down = drag.at > drag.y, was = m.scrollTop, step = Math.min(now - before, 50) * .7;
  if (!down && drag.past >= 0 && drag.at < box.top + 40) m.scrollTop -= step;
  else if (down && drag.past <= 0 && drag.at > box.bottom - 40) m.scrollTop += step;
  if (m.scrollTop !== was) dragTo();
  requestAnimationFrame((t) => edgeScroll(t, now));
}
function endDrag(keep) {
  const d = drag; drag = null; document.body.classList.remove("sorting");
  if (!d?.on) return;
  // The same press must not also tick the row it was over.
  const eat = (e) => { e.preventDefault(); e.stopPropagation(); };
  document.addEventListener("click", eat, { capture: true, once: true }); setTimeout(() => document.removeEventListener("click", eat, true));
  // The row settles into its place, found again by its position; put back, by its name.
  const { sortable, key, sec, id } = d.list.dataset;
  const same = [["sortable", sortable], ["key", key], ["sec", sec], ["id", id]].filter(([, v]) => v !== undefined).map(([k, v]) => `[data-${k}="${CSS.escape(v)}"]`).join("");
  const rows = rowsOf(d.list), lead = rows.indexOf(d.li), names = rows.map((x) => x.dataset.sort);
  const leadFirst = (l) => [l[lead], ...l.filter((_, i) => i !== lead)];
  slide(leadFirst(rows), () => {
    d.li.classList.remove("dragging"); d.li.style.transform = "";
    drop(d, keep, names);
    const now = rowsOf(d.list.isConnected ? d.list : $(same));
    const found = keep ? now.slice(0, rows.length) : names.map((x) => now.find((y) => y.dataset.sort === x));
    return leadFirst(found);
  });
}
function drop(d, keep, order) {
  if (!keep) return render();
  const list = d.list.dataset;
  if (list.sortable === "sections") { if (String(order) !== String(sectionOrder().filter(onCv))) setSections(order); }
  // An item typed just before the drag is not among the rows yet: it goes last.
  else if (list.sortable === "items") { const was = S.material[list.key]; if (order.some((x, i) => +x !== i)) { S.material[list.key] = [...order.map((i) => was[i]), ...was.slice(order.length)]; editedMaterial(); d.redraw = true; } }
  else setPicks(list.sec, list.id, order.map(Number));
  if (d.redraw) render();
}
document.addEventListener("pointerup", () => endDrag(true));
document.addEventListener("pointercancel", () => endDrag(false));
document.addEventListener("keydown", (ev) => { if (ev.key === "Escape" && drag?.on) { ev.preventDefault(); endDrag(false); } }, true);
function setPicks(sec, id, order) {
  const was = S.A.t.selection[sec][id];
  if (String(was) === String(order)) return;
  S.A.t.selection[sec][id] = order; S.A.edited = true; render();
}

// What fitting on one page left out. Items are {kind, text}; applications made before kinds
// existed stored plain text.
function leftOutNote() {
  const A = S.A;
  if (!A.onePage || !A.pages || A.edited) return ""; // edited: it is about a CV made before the change
  const items = (A.leftOut || []).map((x) => (typeof x === "string" ? { kind: "achievement", text: x } : x));
  const count = (kind, one, many) => { const k = items.filter((x) => x.kind === kind).length; return k ? `${k} ${k === 1 ? one : many}` : ""; };
  const parts = [count("project", "project", "projects"), count("volunteering", "volunteering role", "volunteering roles"),
                 count("achievement", "achievement", "achievements")].filter(Boolean);
  const what = parts.join(parts.length > 2 ? ", " : " and ").replace(/, ([^,]*)$/, " and $1");
  const list = items.length ? `<details class="left-out" ${A.leftOutOpen ? "open" : ""}><summary>Show what was left out</summary><ul>${items.map((x) => `<li>${esc(x.text)}${x.kind === "achievement" ? "" : ` <span class="muted">(whole ${x.kind === "project" ? "project" : "volunteering role"})</span>`}</li>`).join("")}</ul></details>` : "";
  const pages = A.pages.cv.length;
  if (pages > 1) {
    const hideable = USUAL.slice(4).some((k) => onCv(k) && !(A.hide || []).includes(k));
    const sections = hideable ? ", untick a section below," : "";
    return `<div class="note warn"><p>Still ${pages} pages${what ? ` after leaving out ${what}` : ""}. Shorten your summary on Match or your education in My material${sections} or untick more on Match.</p>${list}</div>`;
  }
  if (!items.length) return `<p class="note ok">Fits on one page with everything you picked${A.compact ? ", using narrower margins" : ""}.</p>`;
  return `<div class="note neutral"><p>${A.compact ? "Narrowed the margins and left" : "Left"} out ${what} to fit one page. Your picks are unchanged.</p>${list}</div>`;
}

function coverage() {
  const t = S.A.t;
  const off = (sec) => (S.A.hide || []).includes(sec);
  const has = (sec) => off(sec) ? 0 : Object.keys(t.selection[sec]).length;
  const picked = [has("experience") ? plural(has("experience"), "role") : "", has("projects") ? plural(has("projects"), "project") : "", has("volunteering") ? plural(has("volunteering"), "volunteering role") : ""].filter(Boolean);
  const also = ["education", "certifications", "languages", "awards", "publications", "interests"].filter((k) => onCv(k) && !(S.A.hide || []).includes(k)).map((k) => CV_SECTIONS[k].toLowerCase());
  const ach = Object.entries(t.selection).reduce((k, [name, sec]) => off(name) ? k : k + Object.values(sec).reduce((a, l) => a + l.length, 0), 0);
  const long = ach + has("experience") + has("projects") + has("volunteering") > 20; // about a page and a half or more
  return `<section class="card"><header><h2>This application</h2></header>
    <dl class="sum">
      <div><dt>On the CV</dt><dd>${[...picked, plural(ach, "achievement")].join(", ")}</dd></div>
      ${also.length ? `<div><dt>Also on it, in full</dt><dd class="list">${also.join(", ")}</dd></div>` : ""}
      ${S.A.pages?.cv ? `<div><dt>When last made</dt><dd>${plural(S.A.pages.cv.length, "page")}</dd></div>` : ""}
    </dl>
    <p class="muted" style="margin:0">${also.length ? "Whole sections can be left off on Documents. " : ""}${long && !S.A.onePage ? "This may run to two pages, which is fine for a long career." : ""}</p>
    ${onePageCheck()}
  </section>`;
}

// On the Job step: the same company and role was applied for before.
function dupNote() {
  const A = S.A;
  if (A.folder || !A.company.trim()) return "";
  const prev = S.apps.find((a) => same(a.company, A.company) && same(a.role, A.role));
  if (!prev) return "";
  return `<div class="note info"><div>You made an application for ${esc(prev.company)}${prev.role ? `, ${esc(prev.role)}` : ""} on ${when(prev.created)}.
    <button class="btn quiet sm" data-act="open-app" data-folder="${esc(prev.folder)}">Open it</button></div></div>`;
}

const ZOOMS = [0.6, 0.8, 1, 1.25, 1.5, 2];

// ---- actions ----------------------------------------------------------------
// The focused control as a selector, so a re-render can put keyboard focus back on it.
function focusedSelector(el = document.activeElement) {
  if (!el || el === document.body || !$("#root").contains(el)) return null;
  if (el.id) return `#${el.id}`;
  if ("links" in el.dataset) return "[data-links]";
  if (el.type === "radio") return `input[name="${el.name}"][value="${el.value}"]`;
  for (const k of ["actChange", "act", "app", "path", "chip", "t"]) {
    if (!el.dataset?.[k]) continue;
    const attr = k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
    const value = el.type === "checkbox" && el.value && el.value !== "on" ? `[value="${el.value}"]` : "";
    const which = ["key", "sec", "id", "i", "j", "dir", "to", "skill", "folder"].filter((d) => el.dataset[d] !== undefined).map((d) => `[data-${d}="${CSS.escape(el.dataset[d])}"]`).join("");
    return `[data-${attr}="${el.dataset[k]}"]${value}${which}`;
  }
  return null;
}

// One job at a time: a double click must not ask the AI twice. `fn` gets `alive()`, false once
// the user has pressed Cancel, so a late answer is dropped instead of changing the screen.
let runSeq = 0;
async function run(label, fn, { cancel = false, field = null, retry = null } = {}) {
  if (S.busy) return;
  const focus = focusedSelector();
  const tok = ++runSeq; const alive = () => tok === runSeq;
  S.busy = label; S.canCancel = cancel; S.busyStart = Date.now(); S.error = null; S.fieldError = null; render(); say(label);
  try { await fn(alive); } catch (e) { if (alive()) { if (field) S.fieldError = { k: field, msg: e.message }; else { S.error = e.message; if (retry) S.errorAct = { msg: e.message, ...retry }; } say(e.message); } }
  if (!alive()) return;
  S.busy = null; S.canCancel = false; render(S.fieldError ? FIELD_OF[S.fieldError.k] : null, focusedSelector() || focus); // where the user is now, if they moved on
  if (S.error) document.querySelector(".note.bad")?.scrollIntoView({ block: "nearest" }); // it may be above what is on show
  // A layout change made while the CV was being made: make it again with the latest settings.
  if (S.pendingBuild) { S.pendingBuild = false; ACTIONS.build(); }
}

async function loadFile(file) {
  if (!file) return;
  if (!/\.(pdf|docx)$/i.test(file.name)) { S.error = file.name.toLowerCase().endsWith(".doc") ? "Old .doc files cannot be read. Open it in Word and save as .docx or PDF." : "Use a PDF or Word (.docx) file."; render(); return; }
  if (file.size > 15 * 1024 * 1024) { S.error = "That file is over 15 MB. Export your CV as a smaller PDF and try again."; render(); return; }
  const data = await new Promise((ok, bad) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(",")[1]); r.onerror = bad; r.readAsDataURL(file); });
  await run("Opening your CV", async () => {
    S.file = { name: file.name, ...(await api("read_cv", { name: file.name, data })) }; S.prompt = null; S.copied = false; S.reply = ""; S.read = false;
  });
}

// In setup: reading a CV, or starting from scratch, replaces what is there already.
async function mayReplace(by) {
  if (!S.material || !(hasContent(S.material) || S.material.details.name)) return true;
  return (await ask({ title: "Replace what you have so far?", text: `Your details, and anything you corrected or added, would be ${by}.`,
    buttons: [["cancel", "Cancel", "secondary"], ["replace", "Replace", "danger"]], focus: "cancel" })) === "replace";
}

function accept(material) {
  S.material = material; S.scratch = false; S.read = true;
  setupGo("review");
}

function setupGo(step) {
  if (S.material) addDrafts();
  if (step === "finish") return run("Saving your material", async () => {
    S.counts = (await saveMaterial()).counts;
    const tpl = S.template || S.status?.template;
    if (tpl && S.status) S.status.template = (await api("save_template", { template: tpl })).template;
    S.step = "done";
  });
  S.maxStep = Math.max(S.maxStep || 0, SETUP_STEPS.findIndex(([k]) => k === step));
  S.step = step; S.error = null; S.fieldError = null; render(); $("#main").scrollTop = 0;
  say(`Step: ${SETUP_STEPS.find(([k]) => k === step)?.[1] || "Done"}`);
}

const hasDocs = (A) => !!(A.files?.cv || A.files?.letter || A.missing.length);
function appStep(step) { if (step !== "job" && !S.A.t && !(step === "docs" && hasDocs(S.A))) step = "job"; S.A.step = step; S.error = null; S.fieldError = null; render(); $("#main").scrollTop = 0; say(`Step: ${APP_STEPS.find(([k]) => k === step)[1]}`); }

function hasContent(m) {
  return ["experience", "education", "projects", "volunteering"].some((k) => (m?.[k] || []).some((e) => e.title || e.organisation))
    || Object.keys(LISTS).some((k) => (m?.[k] || []).length);
}

async function refreshApps() { try { S.apps = await api("list_applications"); } catch { S.apps = []; } }

// Add what is typed in the lists' boxes. Enter does it, and so does leaving the box or the step.
// "Python", or a whole group at once: "Languages: Python, SQL". One already there moves to the group.
function addSkills(v) {
  const [, group = "", list = v] = v.match(/^([^:,]{2,40}):\s+(.+)$/) || [];
  const M = S.material, of = (M.skill_groups ||= {}); let added = false;
  for (const x of (group ? list.split(",") : [list]).map((s) => s.trim()).filter(Boolean)) {
    const there = M.skills.find((s) => same(s, x));
    if (!there) { M.skills.push(x); delete of[x]; added = true; }
    if (group && of[there || x] !== group.trim()) { of[there || x] = group.trim(); added = true; }
  }
  return added;
}

function addDrafts() {
  let added = false;
  for (const [key, text] of Object.entries(S.drafts)) {
    const v = text.trim();
    if (key === "skills") { added = addSkills(v) || added; continue; }
    if (v && !S.material[key].some((s) => same(s, v))) { S.material[key].push(v); added = true; }
  }
  S.drafts = {};
  if (added) editedMaterial();
  return added;
}

function editedMaterial() {
  S.dirty = true;
  if (!S.A) return;
  S.A.prompt = null; S.A.copied = false; // a copied prompt holds the material as it was
  if (S.A.t) { S.A.stale = true; syncPicks(); }
}

function jobReady() {
  const A = S.A;
  if (!A.company.trim()) { fieldProblem("company", "Add the company name.", "[data-app=company]"); return false; }
  if (A.job.trim().split(/\s+/).length < 40) { fieldProblem("job", "Paste the full job ad: it needs the duties and requirements, not just the title.", "[data-app=job]"); return false; }
  return true;
}

// A match whose picks and edits are not in a CV yet: leaving it loses work, and a paid call.
const matchUnsaved = () => !!(S.A?.t && (!S.A.files || S.A.edited || S.A.making));
// Windows: tell the glass window behind the sidebar where the sidebar is (src/backdrop.rs).
let glassOn = false, glassAt = "";
function syncGlass() {
  if (!glassOn) return;
  const r = $(".side")?.getBoundingClientRect(), f = devicePixelRatio;
  const args = { x: (r?.left || 0) * f, y: (r?.top || 0) * f, w: (r?.width || 0) * f, below: (r?.top || 0) * f, /* the same gap as above; heights can lag here while the window resizes */ dark: document.documentElement.dataset.theme === "dark" };
  const at = JSON.stringify(args);
  if (at !== glassAt) { glassAt = at; api("glass", args).catch(() => {}); }
}
addEventListener("resize", () => { syncGlass(); fitAll(); });
document.fonts?.ready.then(() => fitAll());
// Tell the app when there is unsaved work, so quitting on a Mac asks first too.
let toldUnsaved = false;
function syncUnsaved() {
  const on = S.dirty || matchUnsaved();
  if (on === toldUnsaved || !window.__TAURI__) return;
  toldUnsaved = on; api("unsaved", { on }).catch(() => {});
}
async function leaveMatch() {
  if (!matchUnsaved()) return true;
  const r = await ask({ title: "Leave without making the CV?",
    text: `Your picks and edits for ${S.A.company || "this job"} are not in a CV yet, so they would be lost.`,
    buttons: [["cancel", "Cancel", "secondary"], ["leave", "Leave anyway", "secondary"], ["build", "Make CV and letter", "primary"]] });
  if (r === "build") { S.screen = "new"; ACTIONS.build(); }
  return r === "leave";
}

// The Applications row's folder, and its listing.
const appFor = (folder) => S.apps.find((a) => a.folder === folder);
const appArgs = () => ({ company: S.A.company, role: S.A.role, job_text: S.A.job });

async function copyPrompt(get, holder) {
  try {
    if (!holder.prompt) holder.prompt = await get();
    await navigator.clipboard.writeText(holder.prompt);
    holder.copied = true; render(chatNow().id === "other" ? "#replyInput" : ".steps-list [data-act=open-site]"); // the next thing to do
    toast(`Prompt copied. Paste it into a new ${chatNow().id === "other" ? "" : `${chatNow().name} `}chat.`);
  } catch (e) { S.error = e.message || "Could not copy. Try again."; render(); }
}

const ACTIONS = {
  theme: (el) => { window.cvbTheme.set(el.dataset.to); render(); refreshSettings(`[data-act=theme][data-to=${el.dataset.to}]`); },
  // setup
  pick: () => { S.file = null; render(); $("#fileInput")?.click(); },
  "save-key": async (el) => {
    const input = (el.closest(".dialog") || document).querySelector("#keyInput");
    const key = input.value.trim();
    if (!key) { fieldProblem("key", "Paste your API key first.", "#keyInput"); refreshSettings("#keyInput"); return; }
    try {
      await api("save_api_key", { key }); S.status = await api("status"); S.keyDraft = ""; S.fieldError = null;
      toast("Key saved securely on this computer");
    } catch (e) { S.fieldError = { k: "key", msg: e.message }; }
    render(); refreshSettings("#keyInput");
  },
  "remove-key": async () => {
    try { await api("save_api_key", { key: "" }); S.status = await api("status"); } catch (e) { toast(e.message); return; }
    S.route = "chat"; if (S.A) S.A.route = "chat";
    toast("Key removed. CV Builder uses the free AI chat route."); render(); refreshSettings("[data-act=settings-close]");
  },
  "read-key": async () => (await mayReplace("replaced with what Claude reads")) && run("Claude is reading your CV", async (alive) => { const m = await api("import_with_key", { text: S.file.text }); if (alive()) accept(m); }, { cancel: true }),
  "cancel-run": () => { runSeq++; S.busy = null; S.canCancel = false; render(); say("Stopped"); },
  "copy-prompt": () => copyPrompt(async () => (await api("import_prompt", { text: S.file.text })).prompt, S),
  "read-reply": async () => {
    const reply = $("#replyInput").value.trim();
    if (!reply) { fieldProblem("reply", "Paste the AI's reply into the box first.", "#replyInput"); return; }
    S.reply = reply;
    if (!(await mayReplace("replaced with what the AI read"))) return;
    return run("Reading the reply", async () => accept(await api("parse_import_reply", { reply })), { field: "reply" });
  },
  scratch: async () => {
    if (!(await mayReplace("cleared"))) return;
    S.material = emptyMaterial(); S.file = null; S.scratch = true; S.read = true; setupGo("review");
  },
  "setup-goto": (el) => setupGo(el.dataset.to),
  "enter-app": async () => { S.mode = "app"; S.screen = "new"; S.A = newApp(); await refreshApps(); render("[data-app=company]"); },
  // material editing
  chat: async (el) => {
    try { S.status.chat = (await api("save_chat", { chat: el.dataset.to })).chat; } catch (e) { toast(e.message); return; }
    render(`[data-act=chat][data-to=${el.dataset.to}]`);
  },
  "route-switch": (el) => { const r = S.mode === "setup" ? S : S.A; r.route = S.route = el.dataset.to; S.error = null; render(`[data-act=route-switch]`); },
  "add-ach": (el) => { // at the end, or below line `at`
    const { sec, i, at } = el.dataset, list = S.material[sec][i].achievements, j = at === undefined ? list.length : +at + 1;
    list.splice(j, 0, ""); editedMaterial(); render(`[data-path="${sec}.${i}.achievements.${j}"]`);
  },
  // Removals can be undone from the toast; nothing is final until Save in any case.
  "del-ach": (el) => {
    const { sec, i, j } = el.dataset; const list = S.material[sec][i].achievements; const picks = picksNow(); const gone = list.splice(+j, 1)[0];
    editedMaterial(); render();
    if (gone.trim()) toast(`Removed the ${SECTION[sec].ach}`, () => { list.splice(+j, 0, gone); picks(); editedMaterial(); render(`[data-path="${sec}.${i}.achievements.${j}"]`); });
  },
  "add-entry": (el) => { const { sec } = el.dataset; S.material[sec].push(newEntry()); editedMaterial(); render(`[data-path="${sec}.${S.material[sec].length - 1}.title"]`); },
  "del-entry": (el) => {
    const { sec, i } = el.dataset; const picks = picksNow(); const gone = S.material[sec].splice(+i, 1)[0]; editedMaterial(); render();
    toast(`Removed ${gone.title || `the ${SECTION[sec].one}`}`, () => { S.material[sec].splice(+i, 0, gone); picks(); editedMaterial(); render(`[data-path="${sec}.${i}.title"]`); });
  },
  "del-chip": (el) => {
    const { key, i } = el.dataset; const picks = picksNow(); const gone = S.material[key].splice(+i, 1)[0]; editedMaterial(); render(`[data-chip="${key}"]`);
    if (gone.trim()) toast(`Removed ${gone}`, () => { S.material[key].splice(+i, 0, gone); picks(); editedMaterial(); render(`[data-chip="${key}"]`); });
  },
  "move-item": (el) => {
    const { key, i, dir } = el.dataset; const list = S.material[key], to = +i + +dir;
    if (to < 0 || to >= list.length) return;
    [list[+i], list[to]] = [list[to], list[+i]]; editedMaterial();
    render(`[data-act="move-item"][data-key="${key}"][data-i="${to}"][data-dir="${dir}"]`);
    sayPlace(list[to], to, list.length);
  },
  "move-entry": (el) => {
    const { sec, i, dir } = el.dataset; const list = S.material[sec], to = +i + +dir;
    if (to < 0 || to >= list.length) return;
    [list[+i], list[to]] = [list[to], list[+i]]; editedMaterial();
    render(`[data-act="move-entry"][data-sec="${sec}"][data-i="${to}"][data-dir="${dir}"]`);
    sayPlace(list[to].title || SECTION[sec].one, to, list.length);
  },
  jump: (el) => {
    pendingTidy?.(); // first, or its redraw would stop the scroll
    const t = $(`#${el.dataset.to}`); if (!t) return;
    t.scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    t.setAttribute("tabindex", "-1"); t.focus({ preventScroll: true });
  },
  "dismiss-flag": (el) => { S.material.flags.splice(+el.dataset.i, 1); editedMaterial(); render(); },
  "save-material": () => run("Saving your material", async () => {
    await saveMaterial(); toast("Material saved");
  }),
  // app
  screen: async (el) => {
    clearToast();
    // A saved application has its own place in the sidebar, so New application starts another;
    // one not made yet stays as it is.
    if (el.dataset.to === "new" && S.A?.folder) {
      if (S.busy) { toast("Wait for this to finish first."); return; }
      if (!(await leaveMatch())) return;
      S.A = newApp();
    }
    S.screen = el.dataset.to; S.error = null;
    if (S.screen === "history") await refreshApps(); // folders can be moved or deleted outside the app
    if (!S.A) S.A = newApp();
    render(); $("#main").scrollTop = 0;
  },
  "app-step": (el) => { clearToast(); appStep(el.dataset.to); },
  "setup-step": (el) => setupGo(el.dataset.to),
  "skip-setup": async () => {
    // Leave setup without saving: the app opens with whatever was imported, and My material
    // can be filled in later. Setup shows again next time until material is saved.
    if (!S.material) S.material = (await api("load_material")).material || emptyMaterial();
    S.dirty = hasContent(S.material);
    ACTIONS["enter-app"]();
  },
  "fetch-job": () => run("Getting the ad", async () => { S.A.job = (await api("fetch_job", { url: S.A.link })).text; S.A.prompt = null; S.A.copied = false; if (S.A.t) S.A.adChanged = S.A.edited = true; toast("Ad copied in. Check it is the right job."); }),
  match: () => {
    if (!jobReady()) return;
    return run("Claude is matching the ad to your material", async (alive) => {
      await savedFirst(); const m = JSON.parse(JSON.stringify(S.material));
      const t = await api("tailor_with_key", appArgs()); if (alive()) useMatch(t, m);
    }, { cancel: true });
  },
  "copy-match": () => { if (jobReady()) copyPrompt(async () => { await savedFirst(); S.A.sent = JSON.parse(JSON.stringify(S.material)); return (await api("tailor_prompt", appArgs())).prompt; }, S.A); },
  "read-match": () => {
    if (!jobReady()) return;
    const reply = $("#replyInput").value.trim();
    if (!reply) { fieldProblem("reply", "Paste the AI's reply into the box first.", "#replyInput"); return; }
    S.A.reply = reply;
    return run("Reading the reply", async () => { const m = S.A.sent || (await api("load_material")).material || S.material; useMatch(await api("parse_tailor_reply", { reply, material: m }), m); }, { field: "reply" });
  },
  "toggle-skill": (el) => {
    const s = el.dataset.skill; const list = S.A.t.skills; const i = list.indexOf(s);
    const all = (S.A.skillOrder ||= [...list]); // so one turned off and on again goes back to its place
    if (i >= 0) list.splice(i, 1);
    else {
      if (!all.includes(s)) all.push(s);
      const before = all.slice(0, all.indexOf(s)).reverse().find((x) => list.includes(x));
      list.splice(before === undefined ? 0 : list.indexOf(before) + 1, 0, s);
    }
    const T = S.A.t; // the user's own choice, which whole rows (fillRows) leave alone
    T.off = (T.off || []).filter((x) => x !== s); if (i >= 0) T.off.push(s);
    T.filled = (T.filled || []).filter((x) => x !== s);
    S.A.edited = true; render();
  },
  build: () => {
    if (S.busy) { S.pendingBuild = true; return; }
    if (!S.A.t) return appStep("job"); // from before 2.0: it needs a match first
    if (!S.A.company.trim()) { S.error = "Add the company name on the Job step first."; render(); return; }
    const A = S.A, added = fillRows(A);
    const made = run(S.A.onePage ? "Making your CV and fitting it on one page" : "Making your CV and cover letter", async () => {
      await savedFirst(); S.A.t.made = markOf(S.material);
      const was = { edited: S.A.edited, stale: S.A.stale };
      S.A.making = was.edited; // not in a saved CV until this is done: closing now must still ask
      S.A.edited = S.A.stale = false; // from here on, a change is one this CV does not have
      const out = await api("build_documents", { ...appArgs(), job_link: S.A.link, tailored: S.A.t, folder: S.A.old ? null : S.A.folder, created: S.A.old ? null : S.A.created, // one without its match keeps the documents it has
                                                   template: S.A.template || S.status?.template, one_page: !!S.A.onePage,
                                                   hide: S.A.hide || [], order: sectionOrder() })
        .catch((e) => { S.A.edited ||= was.edited; S.A.stale ||= was.stale; throw e; })
        .finally(() => { S.A.making = false; });
      Object.assign(S.A, { folder: out.folder, files: out.files, ats: out.ats, pages: out.pages, created: out.created,
                           leftOut: out.left_out || [], compact: !!out.compact, missing: [], old: null });
      if (!out.files.letter) S.A.tab = "cv"; // made without one this time
      say(`Done: ${plural(out.pages.cv.length, "page")}`);
      await refreshApps();
      if (S.A.step !== "docs") { S.A.tab = "cv"; appStep("docs"); } // else a layout change: stay where the user is
    }, { retry: { act: "build", label: S.A.files ? "Make it again" : "Try again" } });
    if (added.length) toast(`Added ${added.length > 3 ? `${added.length} skills` : added.join(", ")} to complete ${added.length > 1 ? "your rows" : "its row"} of skills`, () => {
      if (S.A !== A) return;
      A.t.skills = A.t.skills.filter((s) => !added.includes(s)); A.t.filled = []; A.t.off = [...(A.t.off || []), ...added]; A.edited = true;
      render(); return ACTIONS.build();
    });
    return made;
  },
  "put-back": (el) => {
    S.A.hide = S.A.hide.filter((k) => k !== el.dataset.key); remember("cvb.hide", JSON.stringify(S.A.hide));
    S.A.edited = true; render();
  },
  "move-section": (el) => {
    const rows = moveIn(sectionOrder().filter(onCv), el.dataset.key, +el.dataset.dir);
    if (!rows) return;
    const made = setSections(rows);
    sayPlace(CV_SECTIONS[el.dataset.key], rows.indexOf(el.dataset.key), rows.length); // after "Making your CV", so it is heard
    return made;
  },
  "reset-sections": () => {
    const A = S.A;
    const set = (order, hide) => {
      Object.assign(A, { order, hide, tab: "cv", edited: true });
      remember("cvb.order", order && JSON.stringify(order)); remember("cvb.hide", hide.length ? JSON.stringify(hide) : null);
      render("[data-act-change=section]:not([disabled])"); return ACTIONS.build();
    };
    const was = [A.order, A.hide || []];
    const made = set(null, []);
    toast("Sections are as suggested again", () => { if (S.A === A) set(...was); });
    return made;
  },
  "move-ach": (el) => {
    const { sec, id, i, dir } = el.dataset; const order = moveIn(S.A.t.selection[sec][id], +i, +dir);
    if (!order) return;
    setPicks(sec, id, order); sayPlace(findEntry(sec, id).achievements[+i], order.indexOf(+i), order.length);
  },
  tab: (el) => { S.A.tab = el.dataset.to; render(); $(".pages").scrollTop = 0; },
  "tpl-tab": (el) => { S.tplTab = el.dataset.to; render(`[data-act=tpl-tab][data-to=${el.dataset.to}]`); },
  "update-check": async () => {
    if (S.updateSaid === "checking") return;
    S.updateSaid = "checking"; refreshSettings();
    const u = await checkForUpdate();
    S.updateSaid = u === undefined ? "failed" : "latest";
    refreshSettings(u ? "[data-act=update-install]" : "[data-act=update-check]");
  },
  "update-install": async () => {
    if (S.busy || !S.update || S.update.installing) return;
    if (S.dirty) { toast("Save My material first, then restart to update."); return; }
    if (matchUnsaved()) { settingsDlg?.close(); if (!(await leaveMatch())) return; }
    const u = S.update, show = () => { refreshUpdate(); refreshSettings("[data-act=update-install]"); };
    u.installing = true; show();
    try {
      if (!u.ready) { await api("update_download"); u.ready = true; }
      if (S.dirty || matchUnsaved() || S.busy) { // work begun while it downloaded
        u.installing = false; show();
        toast(`Version ${u.version} is downloaded. Finish or save your work, then restart to update.`); return;
      }
      await api("update_install"); // the app restarts on success
    } catch (e) {
      console.warn(e);
      S.update = null; S.updateSaid = "refused"; refreshUpdate(); // the app must fetch it again
      if (settingsDlg) refreshSettings("[data-act=update-check]"); else toast("The update could not be installed. Nothing has changed. Check for updates in Settings to try again.");
    }
  },
  "open-file": (el) => { if (el.dataset.path) api("open_path", { path: el.dataset.path }).catch(async (e) => {
    const A = S.A, key = ["cv", "letter"].find((k) => A?.files?.[k] === el.dataset.path);
    toast(key ? `The ${key === "cv" ? "CV" : "cover letter"} is no longer in its folder.` : e.message);
    if (key) { A.files[key] = null; A.pages = { ...A.pages, [key]: [] }; A.missing = [...A.missing, key]; } // deleted while it was on show
    else await refreshApps();
    render(); // the list, or the screen, says what is there now
  }); },
  zoom: (el) => {
    const i = ZOOMS.indexOf(S.zoom || 1);
    S.zoom = el.dataset.to === "fit" ? 1 : ZOOMS[Math.max(0, Math.min(ZOOMS.length - 1, i + (el.dataset.to === "in" ? 1 : -1)))];
    render(el.closest ? `[data-act=zoom][data-to=${el.dataset.to}]` : undefined); // by shortcut, focus stays where it was
  },
  "open-site": (el) => api("open_site", { site: el.dataset.to }).catch((e) => toast(e.message)),
  reload: async () => { // My material was damaged: is it back?
    if (!(await api("status")).has_material) { toast("It still cannot be read."); return; }
    if (await mayReplace("replaced by your saved material")) location.reload();
  },
  settings: () => openSettings(),
  "settings-close": () => settingsDlg?.close(),
  "rename-app": (el) => renameApp(el.dataset.folder),
  "delete-app": async (el) => {
    const a = appFor(el.dataset.folder); if (!a) return;
    const r = await ask({ title: `Delete ${a.company}${a.role ? `, ${a.role}` : ""}?`,
      text: "This deletes its CV, cover letter and match from this computer. It cannot be undone.",
      buttons: [["cancel", "Cancel", "secondary"], ["delete", "Delete", "danger"]], focus: "cancel" });
    if (r !== "delete") return;
    await run("Deleting the application", async () => {
      await api("delete_application", { folder: a.folder });
      if (S.A?.folder === a.folder) S.A = newApp();
      await refreshApps(); toast(`Deleted ${a.company}`);
    });
  },
  "open-app": async (el) => {
    clearToast();
    if (S.A?.folder === el.dataset.folder && (S.screen === "new" || matchUnsaved())) { S.screen = "new"; render(); return; } // back to it, edits and all
    if (S.busy) { toast("Wait for this to finish first."); return; }
    if (!(await leaveMatch())) return;
    return openApp(el.dataset.folder);
  },
};

const openApp = (folder) => run("Opening the application", async () => {
    const was = appFor(folder), name = was && `The application for ${was.company}${was.role ? ` (${was.role})` : ""}`;
    const rec = await api("load_application", { folder }).catch(async (e) => {
      await refreshApps(); S.screen = "history"; // the list shows what is there
      const msg = name ? e.message.replace("This application", name) : e.message;
      S.errorAct = { msg, act: "open-file", label: "Show folder", path: S.status?.data_folder };
      throw new Error(msg);
    });
    S.screen = "new";
    if (rec.version === 2 && rec.tailored) {
      S.A = { ...newApp(), company: rec.company, role: rec.role, link: rec.job_link || "", job: rec.job_description || "", t: keepEvidence(rec.tailored),
              folder: rec.folder, files: rec.files, missing: rec.missing || [], ats: rec.ats, pages: rec.pages, created: rec.created, template: rec.template || "classic", step: "docs",
              onePage: !!rec.one_page, leftOut: rec.left_out || [], compact: !!rec.compact, hide: rec.hide || [], order: rec.order || USUAL,
              reopened: true, stale: !!rec.tailored.made && rec.tailored.made !== markOf(S.material) };
      if (String(fullOrder(S.A.order)) === String(suggestedOrder())) S.A.order = null; // not moved by hand, so another template may bring its own
      syncPicks(S.A, false);
    } else {
      S.A = { ...newApp(), company: rec.company || "", role: rec.role || "", link: rec.job_link || "", job: rec.job_description || "",
              folder: rec.folder, files: rec.files, pages: rec.pages, created: rec.created, old: rec.damaged ? "damaged" : "old" };
      // Its record does not list its files: a CV was always made unless it says not, a letter only if it says so.
      if (hasDocs(S.A)) S.A.missing = [!rec.files.cv && rec.make_cv !== false && "cv", !rec.files.letter && rec.make_cover && "letter"].filter(Boolean);
      if (hasDocs(S.A)) { S.A.step = "docs"; S.A.tab = rec.files.cv ? "cv" : "letter"; }
    }
  });

// ---- events -----------------------------------------------------------------
document.addEventListener("click", (ev) => {
  const el = ev.target.closest("[data-act]");
  if (el && !el.disabled) { ev.preventDefault(); if (S.material) addDrafts(); (/^move-/.test(el.dataset.act) ? moveClick(ev, el) : ACTIONS[el.dataset.act]?.(el)); }
});
// Up or Down: the page scrolls with the row, so it stays under the pointer. Where it cannot, a
// second press on the same spot still moves the same row, not the one now lying there.
let lastMove = null;
function moveClick(ev, el) {
  const again = ev.detail && lastMove && ev.timeStamp - lastMove.time < 1500 && Math.hypot(ev.clientX - lastMove.x, ev.clientY - lastMove.y) < 4;
  if (again) { lastMove.time = ev.timeStamp; el = lastMove.sel && $(lastMove.sel); }
  if (!el || el.disabled) return;
  // The two that change places: the row and the one it passes.
  const row = (b) => b?.closest("[data-sort], .entry"), past = (r, dir) => (dir < 0 ? r?.previousElementSibling : r?.nextElementSibling);
  // Found again by what it moves, not by focus: a click does not focus a button on a Mac.
  const d = el.dataset, y = el.getBoundingClientRect().top;
  const sel = /^move-(item|entry)$/.test(d.act) ? `[data-act="${d.act}"][data-${d.key ? "key" : "sec"}="${d.key || d.sec}"][data-i="${+d.i + +d.dir}"][data-dir="${d.dir}"]` : focusedSelector(el);
  slide([row(el), past(row(el), +d.dir)], () => {
    ACTIONS[d.act](el);
    const now = $(sel);
    if (now && ev.detail) $("#main").scrollTop += now.getBoundingClientRect().top - y;
    return [row(now), past(row(now), -d.dir)];
  });
  lastMove = { time: ev.timeStamp, x: ev.clientX, y: ev.clientY, sel };
}
function refreshHead() {
  // First edit in My material: show "Unsaved" and enable Save without re-rendering under the caret.
  const b = $("[data-act=save-material]"); if (b) b.disabled = false;
  const st = $("[data-save-state]"); if (st) st.textContent = "Unsaved changes";
}
const FIELD_OF = { company: "[data-app=company]", job: "[data-app=job]", reply: "#replyInput", key: "#keyInput" };
document.addEventListener("input", (ev) => {
  const el = ev.target;
  // Typing in a field with a problem clears its message.
  if (S.fieldError && el.matches(FIELD_OF[S.fieldError.k] || "-")) {
    document.querySelectorAll(`#err-${S.fieldError.k}`).forEach((n) => n.remove());
    el.removeAttribute("aria-invalid"); el.removeAttribute("aria-describedby"); S.fieldError = null;
  }
  if (el.dataset.item && /[\r\n]/.test(el.value)) el.value = el.value.replace(/\s*[\r\n]+\s*/g, " "); // pasted lines: still one item
  if (el.classList.contains("ach-in")) fitHeight(el);
  if ("filter" in el.dataset) {
    S.appFilter = el.value;
    const pos = el.selectionStart; render("[data-filter]"); const f = $("[data-filter]"); f?.setSelectionRange(pos, pos);
    return;
  }
  if ("links" in el.dataset) {
    S.material.details.links = parseLinks(el.value);
    const shown = $("[data-links-shown]"), links = S.material.details.links;
    if (shown) shown.textContent = links.length ? `On your CV: ${links.join(", ")}` : "";
    if (S.mode === "app") { editedMaterial(); refreshHead(); }
  }
  if (el.dataset.path) { setPath(S.material, el.dataset.path, el.value); if (S.mode === "app") { editedMaterial(); refreshHead(); } }
  if (el.dataset.chip) {
    S.drafts[el.dataset.chip] = el.value;
    if (el.value.trim() && S.mode === "app") { S.dirty = true; refreshHead(); }
  }
  if (el.dataset.app) {
    const k = el.dataset.app; S.A[k] = el.value; S.A.prompt = null;
    if (S.A.t) { S.A.edited = true; if (k === "job") S.A.adChanged = true; } // the letter names the company, and the record keeps them all
    if (S.A.copied) { S.A.copied = false; const b = $("[data-copy]"); if (b) b.textContent = copyLabel(S.A); } // the copied prompt no longer matches
    if (k === "link") { const b = $("[data-act=fetch-job]"); if (b) b.disabled = !el.value.trim(); }
    if (k === "company" || k === "role") {
      const h = $(".app-head .title"); if (h) h.innerHTML = `<h1 data-tauri-drag-region>${esc(S.A.company || "New application")}</h1>${S.A.role ? `<span data-tauri-drag-region>${esc(S.A.role)}</span>` : ""}`;
      const d = $("[data-dup]"); if (d) d.innerHTML = dupNote();
    }
  }
  if (el.dataset.t) { S.A.t[el.dataset.t] = el.value; S.A.edited = true; }
  if (el.id === "keyInput") S.keyDraft = el.value;
  if (el.id === "replyInput") { (S.mode === "setup" ? S : S.A).reply = el.value; refreshFoot(); }
});
document.addEventListener("input", (ev) => {
  syncUnsaved();
  if (ev.target.dataset.path) document.querySelectorAll("[data-counts]").forEach((n) => { n.textContent = countsLine(materialCounts()); });
});
document.addEventListener("change", (ev) => {
  const el = ev.target;
  // Leaving a list's box adds what is in it, and leaving an emptied row removes it. The list is
  // drawn again only once the press that moved the focus is over, so that press still lands.
  if (el.dataset.chip || el.dataset.item) {
    const added = addDrafts(), key = el.dataset.item;
    const tidy = () => {
      if (pendingTidy !== tidy) return;
      pendingTidy = null;
      const blank = ROW_LISTS.filter((k) => S.material[k].some((s) => !s.trim()));
      if (!added && !blank.length) return;
      for (const k of blank) S.material[k] = S.material[k].filter((s) => s.trim());
      render(); if (document.activeElement === document.body && key) $(`[data-chip="${key}"]`)?.focus();
    };
    pendingTidy = tidy;
    if (pressed) document.addEventListener("pointerup", () => setTimeout(tidy), { once: true }); else setTimeout(tidy);
  }
  if (el.name === "tpl") { S.template = el.value; render(`input[name=tpl][value="${el.value}"]`); }
  if (el.dataset.actChange === "relocate") {
    S.material.details.relocate = el.checked;
    if (S.mode === "app") { editedMaterial(); refreshHead(); }
    return syncUnsaved();
  }
  if (el.dataset.actChange === "model") {
    api("save_model", { model: el.value }).then((r) => { S.status.model = r.model; render(); })
      .catch((e) => toast(e.message)).finally(() => { el.value = S.status.model; $("#modelP").textContent = modelNow()?.about || ""; });
    return;
  }
  if (el.dataset.actChange === "doc-tpl") {
    S.A.template = el.value; S.A.edited = true;
    // Kept for the next application, as the other layout choices are (see remember).
    if (!S.A.reopened) api("save_template", { template: el.value }).then((r) => { S.status.template = r.template; }).catch(() => {});
    return ACTIONS.build();
  }
  if (el.dataset.actChange === "section") {
    const hide = new Set(S.A.hide || []); el.checked ? hide.delete(el.value) : hide.add(el.value);
    S.A.hide = [...hide]; remember("cvb.hide", JSON.stringify(S.A.hide)); S.A.tab = "cv"; S.A.edited = true;
    return ACTIONS.build();
  }
  if (el.dataset.actChange === "one-page") {
    S.A.onePage = el.checked; S.A.edited = true; remember("cvb.onePage", el.checked ? "1" : "0");
    return S.A.step === "docs" ? ACTIONS.build() : syncUnsaved();
  }
  if (el.name === "route") { (S.mode === "setup" ? S : S.A).route = el.value; S.route = el.value; S.error = null; if (S.mode === "setup" && S.file) S.read = false; render(); }
  if (el.id === "fileInput") loadFile(el.files[0]);
  const act = el.dataset.actChange;
  if (act === "toggle-ach") {
    const list = S.A.t.selection[el.dataset.sec][el.dataset.id]; const i = +el.dataset.i;
    const at = list.indexOf(i);
    if (el.checked && at < 0) list.push(i); else if (!el.checked && at >= 0) list.splice(at, 1);
    S.A.edited = true; render();
  }
  if (act === "toggle-entry") {
    const sec = S.A.t.selection[el.dataset.sec];
    const kept = (S.A.unticked ||= {}); // its picks, for when it is ticked again
    if (el.checked) sec[el.dataset.id] = kept[el.dataset.id] || findEntry(el.dataset.sec, el.dataset.id).achievements.map((_, i) => i).slice(0, 2);
    else { kept[el.dataset.id] = sec[el.dataset.id]; delete sec[el.dataset.id]; }
    S.A.edited = true; render();
  }
});
// Keep "Show what was left out" open across re-renders once the user opens it.
document.addEventListener("toggle", (ev) => {
  if (ev.target.classList?.contains("left-out") && S.A) S.A.leftOutOpen = ev.target.open;
}, true);
document.addEventListener("keydown", (ev) => {
  const el = ev.target;
  if ($(".dialog-back:not(.leaving)")) return; // a dialog is open: its own keys only
  const mod = ev.ctrlKey || ev.metaKey;
  if (mod && ev.key === "," && S.mode === "app") { ev.preventDefault(); openSettings(); return; }
  if (mod && S.mode === "app" && S.screen === "new" && S.A?.step === "docs" && ["=", "+", "-", "0"].includes(ev.key)) {
    ev.preventDefault(); ACTIONS.zoom({ dataset: { to: ev.key === "0" ? "fit" : ev.key === "-" ? "out" : "in" } }); return;
  }
  if (mod && ev.key === "Enter") {
    const p = $("[data-primary]:not([disabled])"); if (p) { ev.preventDefault(); p.click(); } return;
  }
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "s" && S.mode === "app" && S.dirty) { ev.preventDefault(); ACTIONS["save-material"](); return; }
  if (ev.key === "Enter" && el.dataset.chip) {
    ev.preventDefault();
    addDrafts(); render(`[data-chip="${el.dataset.chip}"]`);
  }
  if (ev.key === "Enter" && el.dataset.item) { ev.preventDefault(); $(`[data-chip="${el.dataset.item}"]`)?.focus(); return; }
  if (ev.key === "Enter" && /\.achievements\.\d+$/.test(el.dataset.path || "")) {
    ev.preventDefault();
    const [sec, i, , at] = el.dataset.path.split(".");
    ACTIONS["add-ach"]({ dataset: { sec, i, at } });
  }
});
for (const t of ["dragenter", "dragover"]) document.addEventListener(t, (ev) => { ev.preventDefault(); $("#drop")?.classList.add("over"); });
document.addEventListener("dragleave", (ev) => { if (!ev.relatedTarget) $("#drop")?.classList.remove("over"); });
document.addEventListener("drop", (ev) => {
  ev.preventDefault(); $("#drop")?.classList.remove("over");
  if (S.mode === "setup" && S.step === "import" && ev.dataTransfer.files.length) loadFile(ev.dataTransfer.files[0]);
});

// Anything unexpected: say so instead of leaving a blank screen.
const OOPS = "Something went wrong. Try again, and if it keeps happening, restart CV Builder.";
window.addEventListener("error", (ev) => { console.error(ev.error); toast(OOPS); });
window.addEventListener("unhandledrejection", (ev) => { console.error(ev.reason); toast(OOPS); });

// ---- window frame -----------------------------------------------------------
// The window has no system title bar: the header is the drag area. Windows gets its own
// minimise, maximise and close buttons (drawn with Windows' icon font); a Mac keeps its traffic lights.
function windowFrame() {
  if (!window.__TAURI__) return;
  const mac = IS_MAC;
  document.documentElement.classList.add(mac ? "os-mac" : "os-win");
  // A Mac window is transparent behind the sidebar, which shows the system's sidebar material.
  if (mac) document.documentElement.classList.add("vibrant");
  const win = window.__TAURI__.window.getCurrentWindow();
  // Every way of closing (our button, Alt+F4, the Mac red light, the taskbar) asks first
  // when My material has unsaved changes, or a match is not made into a CV yet.
  let closing = false, asking = false;
  win.onCloseRequested(async (ev) => {
    if (closing || (!S.dirty && !matchUnsaved())) return;
    ev.preventDefault();
    if (asking) return;
    asking = true;
    win.unminimize().then(() => win.setFocus()).catch(() => {}); // closed from the taskbar while minimised: the question must be seen
    try { if (!(await mayClose())) return; } finally { asking = false; }
    closing = true; S.dirty = false; await api("unsaved", { on: false }).catch(() => {}); win.close();
  });
  async function mayClose() {
    if (S.dirty) {
      const choice = await ask({ title: "Save your changes first?", text: "You have edits in My material that are not saved yet.",
        buttons: [["cancel", "Cancel", "secondary"], ["discard", "Close without saving", "secondary"], ["save", "Save and close", "primary"]] });
      if (choice === "cancel") return false;
      if (choice === "save") {
        try { await saveMaterial(); render(); }
        catch (e) { toast(`Could not save: ${e.message}`); return false; }
      }
    }
    if (matchUnsaved()) {
      const choice = await ask({ title: "Close without making the CV?", text: `Your picks and edits for ${S.A.company || "this job"} are not in a CV yet, so they would be lost.`,
        buttons: [["cancel", "Cancel", "secondary"], ["close", "Close anyway", "secondary"], ["build", "Make CV and letter", "primary"]] });
      if (choice === "build") { S.screen = "new"; ACTIONS.build(); }
      if (choice !== "close") return false;
    }
    return true;
  }
  if (mac) return;
  const box = document.createElement("div");
  box.className = "winctl";
  box.innerHTML = `<button data-w="min" aria-label="Minimise">\uE921</button><button data-w="max" id="win-max" aria-label="Maximise">\uE922</button><button data-w="close" class="close" aria-label="Close">\uE8BB</button>`;
  document.body.append(box);
  box.addEventListener("click", (ev) => {
    const w = ev.target.closest("button")?.dataset.w;
    if (w === "min") win.minimize(); else if (w === "max") win.toggleMaximize(); else if (w === "close") win.close();
  });
  const sync = async () => {
    const max = await win.isMaximized();
    // Snapped windows are square too; the page can tell from the window being as tall as the screen.
    document.documentElement.classList.toggle("square", max || outerHeight >= screen.availHeight);
    const b = box.querySelector("[data-w=max]");
    b.textContent = max ? "\uE923" : "\uE922"; b.setAttribute("aria-label", max ? "Restore" : "Maximise");
  };
  win.onResized(sync); sync();
  // The sidebar is see-through only where Windows has the glass to put behind it (11, 22H2 on).
  api("glass", {}).then((there) => { if (there) { glassOn = true; document.documentElement.classList.add("vibrant"); syncGlass(); } }).catch(() => {});
  new MutationObserver(syncGlass).observe(document.documentElement, { attributeFilter: ["data-theme"] });
}

// ---- dialogs ------------------------------------------------------------------
// A dialog over the window: Escape closes it and Tab stays inside it.
function modal(inner, { onClose, role = "dialog" } = {}) {
  const back = document.createElement("div");
  back.className = "dialog-back"; back.setAttribute("data-tauri-drag-region", ""); // it covers the header, which moves the window
  back.innerHTML = `<div class="dialog" role="${role}" aria-modal="true" aria-labelledby="dlgT">${inner}</div>`;
  const prev = document.activeElement;
  let open = true;
  const close = () => { if (!open) return; open = false; leave(back); document.removeEventListener("keydown", key, true); prev?.focus?.(); onClose?.(); };
  const key = (e) => {
    if ([...document.querySelectorAll(".dialog-back:not(.leaving)")].at(-1) !== back) return; // a question on top of this one
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
    if (e.key === "Tab") {
      const f = [...back.querySelectorAll("button:not([disabled]), input, select, textarea, summary")];
      const i = f.indexOf(document.activeElement);
      e.preventDefault(); f[(i + (e.shiftKey ? -1 : 1) + f.length) % f.length]?.focus();
    }
  };
  document.addEventListener("keydown", key, true);
  document.body.append(back);
  return { back, close };
}

// A question with fixed answers: resolves to the chosen button's value, "cancel" on Escape.
function ask({ title, text, buttons, focus }) {
  return new Promise((resolve) => {
    let answer = "cancel";
    const m = modal(`<h2 id="dlgT">${esc(title)}</h2><p>${esc(text)}</p>
      <div class="dialog-acts">${buttons.map(([v, label, cls]) => `<button class="btn ${cls}" data-r="${v}">${esc(label)}</button>`).join("")}</div>`,
      { role: "alertdialog", onClose: () => resolve(answer) });
    m.back.addEventListener("click", (e) => { const r = e.target.closest("[data-r]")?.dataset.r; if (r) { e.stopPropagation(); answer = r; m.close(); } });
    (focus ? m.back.querySelector(`[data-r=${focus}]`) : m.back.querySelector(".dialog-acts .btn:last-child")).focus();
  });
}

function renameApp(folder) {
  const a = appFor(folder); if (!a) return;
  const m = modal(`<h2 id="dlgT">Rename application</h2><p>Changes the name it is listed under. Its files keep their names.</p>
    <div class="row wrap-sm"><label class="field"><span>Company</span><input class="input" id="rnC" value="${esc(a.company)}"></label>
      <label class="field"><span>Role</span><input class="input" id="rnR" value="${esc(a.role)}"></label></div>
    <p class="field-err" id="rnE" role="alert" hidden></p>
    <div class="dialog-acts"><button class="btn secondary" data-r="cancel">Cancel</button><button class="btn primary" data-r="save">Save</button></div>`);
  const save = async () => {
    const company = m.back.querySelector("#rnC").value.trim(), role = m.back.querySelector("#rnR").value.trim();
    try { await api("rename_application", { folder, company, role }); }
    catch (e) { const err = m.back.querySelector("#rnE"); err.textContent = e.message; err.hidden = false; return; }
    if (S.A?.folder === folder) Object.assign(S.A, { company, role });
    m.close(); await refreshApps(); render(); toast("Renamed");
  };
  m.back.addEventListener("click", (e) => { const r = e.target.closest("[data-r]")?.dataset.r; if (r === "cancel") m.close(); if (r === "save") save(); });
  m.back.addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.matches("input")) { e.preventDefault(); save(); } });
  m.back.querySelector("#rnC").select();
}

// The model a saved key uses, from settings.rs.
const modelNow = () => (S.status?.models || []).find((m) => m.id === S.status.model);

// Settings: appearance, the Claude key and its model, where the files are, updates, and template credits.
let settingsDlg = null;
function settingsHtml() {
  const st = S.status || {};
  const list = st.templates || [];
  const key = st.has_key
    ? `<p>Saved securely on this computer. Matching with it uses credit from your Claude Console account.</p>
       <div><button class="btn secondary sm" data-act="remove-key">Remove key</button></div>`
    : `<p>No key saved, so CV Builder uses the free AI chat route.</p>
       <div class="row"><input class="input" type="password" id="keyInput" placeholder="sk-ant-..." autocomplete="off" value="${esc(S.keyDraft)}" aria-label="Claude API key"${errAttr("key")}>
         <button class="btn secondary" data-act="save-key">Save key</button></div>${fieldErr("key")}${keyHelp()}`;
  return `<h2 id="dlgT">Settings</h2><div class="dialog-body">
    <section class="set side-by"><div><h3>Appearance</h3><p>Auto follows your ${IS_MAC ? "Mac" : "Windows"} setting.</p></div>${themeSwitch()}</section>
    <section class="set"><h3>Claude API key</h3>${key}</section>
    ${st.has_key && st.models ? `<section class="set side-by"><div><h3 id="modelT">Claude model</h3><p id="modelP" aria-live="polite">${esc(modelNow()?.about)}</p></div>
      <select class="input" data-act-change="model" aria-labelledby="modelT" aria-describedby="modelP">${st.models.map((m) => `<option value="${m.id}" ${m.id === st.model ? "selected" : ""}>${esc(m.name)}</option>`).join("")}</select></section>` : ""}
    <section class="set side-by"><div><h3>Your files</h3><p class="path">${esc(st.data_folder || "")}</p></div>
      <div><button class="btn secondary sm" data-act="open-file" data-path="${esc(st.data_folder || "")}">Show folder</button></div></section>
    <section class="set side-by">${updateLine()}</section>
    <section class="set"><h3>Template credits</h3><p class="credits">${list.map((t) => `${esc(t.name)}: ${esc(t.credit)}`).join(" ")}</p></section></div>
    <div class="dialog-acts"><button class="btn secondary" data-act="settings-close">Done</button></div>`;
}
function openSettings() {
  if (settingsDlg) return;
  S.fieldError = null;
  if (S.updateSaid !== "checking") S.updateSaid = "";
  settingsDlg = modal(settingsHtml(), { onClose: () => { settingsDlg = null; S.fieldError = null; } });
  settingsDlg.back.querySelector(".dialog").classList.add("wide");
  settingsDlg.back.querySelector("[aria-pressed=true]")?.focus();
}
function refreshSettings(focusSel) {
  if (!settingsDlg) return;
  const at = settingsDlg.back.querySelector(".dialog-body").scrollTop;
  const slid = switches(settingsDlg.back);
  settingsDlg.back.querySelector(".dialog").innerHTML = settingsHtml();
  settingsDlg.back.querySelector(".dialog-body").scrollTop = at; // where it was
  slid();
  if (focusSel) settingsDlg.back.querySelector(focusSel)?.focus();
}

// ---- start ------------------------------------------------------------------
(async function start() {
  try { windowFrame(); } catch (e) { console.error(e); }
  try {
    S.status = await api("status");
    if (!S.status.has_key) S.route = "chat";
    const demo = new URLSearchParams(location.search).get("demo");
    if (demo) {
      Object.assign(S, await api("demo_state", { step: demo }));
      if (S.A) S.A = { ...newApp(), ...S.A };
      if (S.mode === "app") await refreshApps();
    } else if (S.status.has_material) {
      S.material = (await api("load_material")).material;
      S.mode = "app"; S.A = newApp(); await refreshApps();
    }
  } catch (e) {
    S.error = "CV Builder could not start its helper. Restart the app. " + e.message;
  }
  try { render(); } catch (e) { toast(`Something went wrong: ${e.message}`); throw e; }
  if (window.__TAURI__ && !new URLSearchParams(location.search).get("demo")) checkForUpdate();
})();
