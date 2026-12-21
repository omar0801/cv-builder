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
  apps: [], dirty: false, A: null,
};
const newApp = () => ({ step: "job", company: "", role: "", link: "", job: "", route: S.route, prompt: null, reply: "",
                        t: null, folder: null, files: null, pages: null, ats: null, tab: "cv", created: null, stale: false,
                        onePage: localStorage.getItem("cvb.onePage") === "1", leftOut: [], compact: false,
                        hide: JSON.parse(localStorage.getItem("cvb.hide") || "[]") });

const SECTION = {
  experience: { hint: "Paid jobs, placements and internships.", title: "Work experience", add: "Add a role", what: "Job title", org: "Employer", ach: "achievement", achAdd: "Add an achievement" },
  education: { hint: "Degrees, college, school, apprenticeships and training.", title: "Education", add: "Add a qualification", what: "Qualification", org: "School or university", ach: "detail", achAdd: "Add a grade, module or award" },
  projects: { hint: "Things you built, organised or led, at work, study or home.", title: "Projects", add: "Add a project", what: "Project", org: "Organisation (optional)", ach: "result", achAdd: "Add what you did or achieved" },
  volunteering: { hint: "Charity, community, clubs and caring roles.", title: "Volunteering", add: "Add a volunteering role", what: "Role", org: "Organisation", ach: "achievement", achAdd: "Add what you did" },
};
const LISTS = {
  skills: { title: "Skills", hint: "Tools, methods and abilities employers search for.", ph: "Add a skill" },
  certifications: { title: "Certifications and licences", hint: "For example a driving licence, first aid or a professional registration.", ph: "Add a certification" },
  languages: { title: "Languages", hint: "Include your level, for example \u201cSpanish (conversational)\u201d.", ph: "Add a language" },
};

// ---- helpers ----------------------------------------------------------------
const $ = (s, el = document) => el.querySelector(s);
const esc = (v) => String(v ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const plural = (n, one, many = one + "s") => `${n} ${n === 1 ? one : many}`;
const say = (msg) => { $("#live").textContent = msg; };
function toast(msg) {
  document.querySelectorAll(".toast").forEach((t) => t.remove());
  const t = Object.assign(document.createElement("div"), { className: "toast", textContent: msg, role: "status" });
  document.body.append(t);
  setTimeout(() => t.remove(), 3200);
}
function setPath(obj, path, val) { const ks = path.split("."); const last = ks.pop(); ks.reduce((o, k) => o[k], obj)[last] = val; }
function emptyMaterial() {
  return { details: { name: "", email: "", phone: "", location: "", links: [] }, experience: [], education: [], projects: [],
           volunteering: [], skills: [], certifications: [], languages: [], flags: [] };
}
const newEntry = () => ({ title: "", organisation: "", location: "", start: "", end: "", achievements: [""] });
const findEntry = (sec, id) => (S.material[sec] || []).find((e) => e.id === id);
const when = (iso) => { try { return new Date(iso).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" }); } catch { return ""; } };

// ---- render -----------------------------------------------------------------
let shown = null;
function render(focusSel) {
  const root = $("#root");
  const scroller = $("#main");
  const keep = scroller ? scroller.scrollTop : 0;
  root.innerHTML = S.mode === "setup" ? setupFrame() : appFrame();
  const key = `${S.mode}:${S.screen}:${S.mode === "setup" ? S.step : S.A?.step}`;
  const main = $("#main");
  if (shown !== key) main.firstElementChild?.classList.add("enter"); else main.scrollTop = keep;
  shown = key;
  if (focusSel) { const el = $(focusSel); if (el) el.focus(); }
}

// Finished steps are buttons back to that step; the current and later steps are plain text
// (and part of the window's drag area).
function stepsBar(steps, at, act) {
  return `<ol class="steps" aria-label="Steps" data-tauri-drag-region>${steps.map(([key, label], i) => {
    const inner = (drag) => `<span class="n"${drag}><b${drag}>${i + 1}</b></span><span class="t"${drag}>${label}</span>`;
    if (i < at) return `<li class="done"><button class="step" data-act="${act}" data-to="${key}" title="Back to ${label}">${inner("")}<span class="sr">, done</span></button></li>`;
    return `<li class="${i === at ? "cur" : ""}"${i === at ? ' aria-current="step"' : ""} data-tauri-drag-region>${inner(' data-tauri-drag-region')}</li>`;
  }).join("")}</ol>`;
}

function errorNote() { return S.error ? `<div class="note bad" role="alert"><div>${esc(S.error)}</div></div>` : ""; }

function primary(label, act, { disabled = false, busyLabel = "Working", extra = "" } = {}) {
  return S.busy ? `<button class="btn primary lg busy" disabled><span class="spin"></span>${esc(busyLabel)}</button>`
                : `<button class="btn primary lg" data-act="${act}" ${extra} data-primary ${disabled ? "disabled" : ""}>${label}<kbd>${MOD_KEY}</kbd></button>`;
}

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
    <header class="head" data-tauri-drag-region><div class="brand" data-tauri-drag-region><h1 data-tauri-drag-region>Set up CV Builder</h1></div>${stepsBar(SETUP_STEPS, at, "setup-step")}${S.step === "done" ? "" : `<button class="btn quiet sm" data-act="skip-setup">Skip for now</button>`}${themeSwitch()}</header>
    <main class="body" id="main" tabindex="-1">${SETUP[S.step]()}</main></div>`;
}

function routeCard(r, title, extra = "") {
  const st = S.status || {};
  const keyBox = r.route === "key" && !st.has_key ? `
    <div class="row"><label class="field"><span>Claude API key</span>
      <input class="input" type="password" id="keyInput" placeholder="sk-ant-..." autocomplete="off" value="${esc(S.keyDraft)}"></label>
      <button class="btn secondary" style="align-self:flex-end" data-act="save-key">Save key</button></div>` : "";
  return `<section class="card">
    <header><h3>${title}</h3></header>
    <label class="choice"><input type="radio" name="route" value="key" ${r.route === "key" ? "checked" : ""}>
      <div><b>With your Claude API key</b><small>${st.has_key ? "Your key is saved. One click, about 30 seconds." : "Paste a key from the Claude Console. It is stored in your system keychain."}</small></div></label>
    ${keyBox}
    <label class="choice"><input type="radio" name="route" value="chat" ${r.route === "chat" ? "checked" : ""}>
      <div><b>Free, through a Claude chat</b><small>Copy a prompt into claude.ai, then paste the reply back. Takes a minute longer.</small></div></label>
    ${extra}
  </section>`;
}

function chatSteps(what, act, copyAct) {
  const r = S.mode === "setup" ? S : S.A;
  return `<ol class="steps-list">
    <li><div><b>Copy the prompt.</b> It holds ${what} and the instructions.<div style="margin-top:8px"><button class="btn secondary" data-act="${copyAct}">Copy prompt</button></div></div></li>
    <li><div><b>Paste it into a new chat at claude.ai</b> and send it. Any plan works, including free.</div></li>
    <li><div><b>Copy Claude's whole reply and paste it here.</b>
      <textarea class="textarea" id="replyInput" style="margin-top:8px;min-height:110px" placeholder="Paste Claude's reply">${esc(r.reply)}</textarea></div></li>
  </ol>
  <div class="bar"><span></span><div class="right">${primary("Read the reply", act, { busyLabel: "Reading" })}</div></div>`;
}

const SETUP = {
  import() {
    const st = S.status || {};
    const fileCard = S.file ? `
      <section class="card"><div class="file">
        <div class="grow"><b>${esc(S.file.name)}</b><span class="muted">${S.file.pages.length ? `${plural(S.file.pages.length, "page")}, ` : ""}${S.file.chars.toLocaleString("en-GB")} characters of text found</span></div>
        <button class="btn secondary" data-act="pick">Choose another</button></div></section>` : `
      <label class="drop" id="drop">
        <h3>Drop your current CV here</h3>
        <p>PDF or Word (.docx). Any layout works.</p>
        <span class="btn secondary" style="margin-top:6px">Choose file</span>
        <input type="file" id="fileInput" accept=".pdf,.docx" class="sr">
      </label>`;
    let action = "";
    if (S.file && S.route === "key") {
      action = S.busy ? `<div class="working"><span class="spin"></span><div><b>Claude is reading your CV</b><div class="muted">This usually takes under a minute. Nothing is saved until you check it.</div></div></div>`
                      : `<div class="bar"><span class="muted">${st.has_key ? "" : "Save a key first, or use the free route."}</span><div class="right">${primary("Read my CV", "read-key", { disabled: !st.has_key })}</div></div>`;
    } else if (S.file) {
      action = chatSteps("your CV text", "read-reply", "copy-prompt");
    }
    return `<div class="wrap">
      <div class="col">
        <div class="intro"><h2>Start with the CV you already have</h2>
          <p>Claude reads it into fields you can check and edit, so you never retype your work history. You can add more than fits on one CV afterwards.</p></div>
        ${errorNote()}${fileCard}
        ${routeCard(S, "How should Claude read it?", action)}
        <div><button class="btn quiet" data-act="scratch">No CV yet? Start from scratch</button></div>
      </div>
      <aside class="aside"><section class="card">
        <header><h3>What happens to your CV</h3></header>
        <ul class="facts">
          <li>The file is read on this computer. Only its text is sent to Claude, just to read it.</li>
          <li>Claude copies facts from your CV. It does not add or improve anything at this step.</li>
          <li>You check every field next to your original before anything is saved.</li>
          <li>Everything stays in your CV Builder folder on this computer.</li>
        </ul></section></aside>
    </div>`;
  },

  review() {
    const n = (S.material.flags || []).length;
    return `<div class="wrap">
      <div class="col">
        <div class="intro"><h2>${S.scratch ? "Tell us about your work so far" : "Check what Claude read from your CV"}</h2>
          <p>${S.scratch ? "Fill in what you can. You can add more at any time." : `From ${esc(S.file?.name || "your CV")}. Compare it with your original and fix anything wrong.`}${n ? ` <b>${plural(n, "thing")} to check</b> ${n > 1 ? "are" : "is"} marked in amber.` : ""}</p></div>
        ${errorNote()}${looseFlags()}${detailsCard()}${sectionCard("experience")}${sectionCard("education")}${listCard("skills")}
        ${navBar("import", "Back", "more", "Looks right, continue")}
      </div>
      ${originalPanel()}
    </div>`;
  },

  more() {
    return `<div class="wrap">
      <div class="col">
        <div class="intro"><h2>Add what never fitted on one CV</h2>
          <p>The more you add, the better each tailored CV gets: for every job, Claude picks the strongest pieces and leaves the rest out. Everything here is optional.</p></div>
        ${errorNote()}
        <div class="note info"><div><b>Good achievements are specific.</b> Numbers, results, praise you received, a problem you fixed, something you set up or improved. Add them to your roles on the previous step, or below.</div></div>
        ${sectionCard("projects")}${sectionCard("volunteering")}${listCard("certifications")}${listCard("languages")}
        ${navBar("review", "Back", "template", "Continue")}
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
          <header><h3>Every template is built for ATS</h3></header>
          <ul class="facts">
            <li>One column, no tables or text boxes</li><li>Standard headings ATS look for</li>
            <li>Text copies out exactly as written</li><li>Fits on one or two pages</li>
          </ul>
        </section>
        <p class="muted credits">${list.map((t) => `${esc(t.name)}: ${esc(t.credit)}`).join(" ")}</p>
        ${navBar("more", "Back", "finish", "Finish setup")}
      </div>
      <aside class="aside"><section class="prev big tpl-prev">
        <header><div class="seg" role="tablist">
          <button role="tab" aria-selected="${tab === "cv"}" class="${tab === "cv" ? "on" : ""}" data-act="tpl-tab" data-to="cv">CV</button>
          <button role="tab" aria-selected="${tab === "letter"}" class="${tab === "letter" ? "on" : ""}" data-act="tpl-tab" data-to="letter">Cover letter</button></div>
          <span class="muted">${esc(name)}, with sample details</span></header>
        <div class="pages"><img alt="${esc(name)} ${tab === "cv" ? "CV" : "cover letter"} with sample details" src="tpl/${esc(cur)}-${tab}.png"></div>
      </section></aside>
    </div>`;
  },

  done() {
    const c = S.counts || {};
    return `<div class="wrap single"><div class="col"><section class="card">
      <div class="done-hero"><div class="intro"><h2>Your material is ready</h2><p>Saved on this computer. Next, paste a job ad and CV Builder makes a CV and cover letter for it from this material.</p></div></div>
      ${statsRow([[c.roles, "roles"], [c.achievements, "achievements"], [c.skills, "skills"], [c.flags, "left to check"]])}
      <div class="bar"><button class="btn secondary" data-act="setup-goto" data-to="review">Edit my material</button>
        <div class="right">${primary("Start my first application", "enter-app")}</div></div>
    </section></div></div>`;
  },
};

function statsRow(items, cols = 4) {
  return `<div class="stats" style="grid-template-columns:repeat(${cols},1fr)">${items.map(([n, l]) => `<div><b>${n ?? 0}</b><span>${l}</span></div>`).join("")}</div>`;
}

function navBar(back, backLabel, next, nextLabel) {
  return `<div class="bar"><button class="btn secondary" data-act="setup-goto" data-to="${back}">${backLabel}</button>
    <div class="right">${primary(nextLabel, "setup-goto", { busyLabel: "Saving", extra: `data-to="${next}"` })}</div></div>`;
}

// ---- material editors (setup and My material) -------------------------------------
function detailsCard() {
  const f = (key, label, auto) => `<label class="field"><span>${label}</span><input class="input" data-path="details.${key}" autocomplete="${auto}" value="${esc(S.material.details[key])}"></label>`;
  return `<section class="card"><header><h3>Your details</h3></header>
    <div class="row wrap-sm">${f("name", "Full name", "name")}${f("email", "Email", "email")}</div>
    <div class="row wrap-sm">${f("phone", "Phone", "tel")}${f("location", "Town or city", "address-level2")}</div>
    <label class="field"><span>Links (optional)</span><input class="input" data-links aria-describedby="links-hint" placeholder="linkedin.com/in/your-name  github.com/your-name" value="${esc((S.material.details.links || []).join("  "))}"></label>
    <p class="hint" id="links-hint">LinkedIn, GitHub or a portfolio, separated by spaces. <span data-links-shown>${linksShown(S.material.details.links)}</span></p></section>`;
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
    <header><h3>${cfg.title}</h3>${items.length ? `<span class="badge">${sec === "experience" ? plural(items.length, "role") : `${items.length} added`}${nAch ? `, ${plural(nAch, cfg.ach)}` : ""}</span>` : ""}</header>
    ${items.length ? "" : `<div class="empty-row"><p class="hint">${cfg.hint}</p><button class="btn secondary" data-act="add-entry" data-sec="${sec}">${cfg.add}</button></div>`}
    ${items.map((e, i) => {
      const flags = flagsFor(i);
      const flagged = (k) => flags.some((f) => (f.where || "").toLowerCase().includes(k));
      return `<div class="entry">
        <div class="row wrap-sm">
          <label class="field"><span>${cfg.what}</span><input class="input" data-path="${sec}.${i}.title" value="${esc(e.title)}"></label>
          <label class="field"><span>${cfg.org}</span><input class="input" data-path="${sec}.${i}.organisation" value="${esc(e.organisation)}"></label>
          <label class="field date"><span>From</span><input class="input${flagged("start") ? " flagged" : ""}" data-path="${sec}.${i}.start" placeholder="Mar 2021" value="${esc(e.start)}"></label>
          <label class="field date"><span>To</span><input class="input${flagged("end") ? " flagged" : ""}" data-path="${sec}.${i}.end" placeholder="${flagged("end") ? "" : "now"}" value="${esc(e.end)}"></label>
        </div>
        ${flags.map((f) => `<div class="note warn"><div><b>Check this:</b> ${esc(f.message)} <button class="btn quiet" data-act="dismiss-flag" data-i="${f.fi}">Done</button></div></div>`).join("")}
        <ul class="ach" aria-label="${cfg.ach}s">
          ${e.achievements.map((a, j) => `<li><input class="input" data-path="${sec}.${i}.achievements.${j}" aria-label="${cfg.ach} ${j + 1}" value="${esc(a)}" placeholder="${cfg.achAdd}">
            <button class="btn text-del" data-act="del-ach" data-sec="${sec}" data-i="${i}" data-j="${j}" aria-label="Remove this ${cfg.ach}">Remove</button></li>`).join("")}
        </ul>
        <div class="entry-foot"><button class="btn quiet" data-act="add-ach" data-sec="${sec}" data-i="${i}">${cfg.achAdd}</button>
          <button class="btn quiet subtle" data-act="del-entry" data-sec="${sec}" data-i="${i}">Remove ${esc(e.title || "this entry")}</button></div>
      </div>`;
    }).join("")}
    ${items.length ? `<div><button class="btn secondary" data-act="add-entry" data-sec="${sec}">${cfg.add}</button></div>` : ""}
  </section>`;
}

function listCard(key) {
  const cfg = LISTS[key]; const items = S.material[key] || [];
  return `<section class="card" id="list-${key}">
    <header><h3>${cfg.title}</h3>${items.length ? `<span class="badge">${items.length}</span>` : ""}</header>
    <p class="hint">${cfg.hint} Press Enter to add each one.</p>
    <div class="chips">
      ${items.map((s, i) => `<span class="chip">${esc(s)}<button data-act="del-chip" data-key="${key}" data-i="${i}" aria-label="Remove ${esc(s)}">Remove</button></span>`).join("")}
      <input class="input chip-add" data-chip="${key}" placeholder="${cfg.ph}" aria-label="${cfg.ph}, then press Enter">
    </div>
  </section>`;
}

function originalPanel() {
  if (!S.file) return summaryPanel();
  const body = S.file.pages.length ? S.file.pages.map((p, i) => `<img alt="Page ${i + 1} of your original CV" src="data:image/png;base64,${p}">`).join("")
                                   : `<pre>${esc(S.file.text)}</pre>`;
  return `<aside class="aside"><section class="prev"><header><h3>Your original CV</h3><span class="muted">${esc(S.file.name)}</span></header>
    <div class="pages">${body}</div></section></aside>`;
}

function materialCounts(m = S.material) {
  const ach = ["experience", "education", "projects", "volunteering"].reduce((n, s) => n + m[s].reduce((k, e) => k + e.achievements.filter(Boolean).length, 0), 0);
  return { roles: m.experience.filter((e) => e.title).length, ach, skills: m.skills.length, other: m.projects.length + m.volunteering.length };
}

function summaryPanel() {
  const c = materialCounts();
  return `<aside class="aside"><section class="card">
    <header><h3>Your material so far</h3></header>
    ${statsRow([[c.roles, "roles"], [c.ach, "achievements"], [c.skills, "skills"], [c.other, "projects and volunteering"]], 2)}
    <p class="muted" style="margin:0">A one-page CV holds about 12 to 16 achievements. Having 25 or more to choose from lets Claude match each job closely.</p>
  </section></aside>`;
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

async function checkForUpdate() {
  try {
    const u = await api("update_check");
    if (u) { S.update = u; render(focusedSelector()); }
  } catch (e) { console.warn(e); } // offline, or GitHub not answering: try again next start
}

// ---- app mode ---------------------------------------------------------------
function appFrame() {
  const recent = S.apps.slice(0, 6);
  const nav = (screen, label, extra = "") => `<button class="nav${S.screen === screen ? " on" : ""}" data-act="screen" data-to="${screen}">${label}${extra}</button>`;
  return `<div class="shell">
    <nav class="side" aria-label="Main">
      <div class="brand" data-tauri-drag-region><b data-tauri-drag-region>CV Builder</b></div>
      ${nav("new", "New application")}
      ${nav("history", "Applications", S.apps.length ? `<span class="cnt">${S.apps.length}</span>` : "")}
      ${nav("material", "My material", S.dirty ? `<span class="cnt">Unsaved</span>` : "")}
      ${recent.length ? `<div class="side-h">Recent</div>${recent.map((a) => `<button class="nav sub" data-act="open-app" data-folder="${esc(a.folder)}"><span>${esc(a.company)}</span><small>${esc(a.role)}</small></button>`).join("")}` : ""}
      <div class="side-foot">${updateNote()}${themeSwitch()}</div>
    </nav>
    <div class="main-col">${SCREENS[S.screen]()}</div>
  </div>`;
}

const SCREENS = {
  new() {
    const A = S.A;
    const at = APP_STEPS.findIndex(([k]) => k === A.step);
    const actions = {
      job: A.route === "key" ? primary("Match to my material", "match", { disabled: !S.status?.has_key, busyLabel: "Matching" }) : "",
      match: primary("Make CV and letter", "build", { busyLabel: "Typesetting" }),
      docs: `<button class="btn secondary" data-act="app-step" data-to="match">Edit picks</button><button class="btn secondary" data-act="screen" data-to="new">New application</button>`,
    }[A.step];
    return `<header class="head app-head" data-tauri-drag-region>
        <div class="title" data-tauri-drag-region><h1 data-tauri-drag-region title="${esc([A.company, A.role].filter(Boolean).join(", "))}">${esc(A.company || "New application")}</h1>${A.role ? `<span data-tauri-drag-region>${esc(A.role)}</span>` : ""}</div>
        ${stepsBar(APP_STEPS, at, "app-step")}
        <div class="acts">${actions}</div>
      </header>
      <main class="body" id="main" tabindex="-1">${APP[A.step]()}</main>`;
  },
  history() {
    return `<header class="head app-head" data-tauri-drag-region><div class="title" data-tauri-drag-region><h1 data-tauri-drag-region>Applications</h1></div></header>
      <main class="body" id="main" tabindex="-1"><div class="wrap single wide"><div class="col">
        ${errorNote()}
        ${S.apps.length ? `<section class="card flush"><table class="table">
          <thead><tr><th>Company</th><th>Role</th><th>Made</th><th><span class="sr">Open</span></th></tr></thead>
          <tbody>${S.apps.map((a) => `<tr><td><b>${esc(a.company)}</b></td><td>${esc(a.role)}</td><td class="num">${when(a.created)}</td>
            <td class="end"><button class="btn secondary sm" data-act="open-app" data-folder="${esc(a.folder)}">Open</button></td></tr>`).join("")}</tbody>
        </table></section>` : `<section class="card"><p class="muted" style="margin:0">No applications yet. Your first one appears here once you make its CV.</p><div><button class="btn primary" data-act="screen" data-to="new">New application</button></div></section>`}
      </div></div></main>`;
  },
  material() {
    return `<header class="head app-head" data-tauri-drag-region><div class="title" data-tauri-drag-region><h1 data-tauri-drag-region>My material</h1><span data-tauri-drag-region>${S.dirty ? "Unsaved changes" : "Saved"}</span></div>
        <div class="acts">${primary("Save changes", "save-material", { disabled: !S.dirty, busyLabel: "Saving" })}</div></header>
      <main class="body" id="main" tabindex="-1"><div class="wrap">
        <div class="col">
          <div class="intro"><h2>Everything Claude can pick from</h2><p>Claude only uses what is here, for every application. Add anything that might help: the more it can choose from, the closer each CV fits.</p></div>
          ${errorNote()}${looseFlags()}${detailsCard()}${sectionCard("experience")}${sectionCard("education")}${listCard("skills")}
          ${sectionCard("projects")}${sectionCard("volunteering")}${listCard("certifications")}${listCard("languages")}
        </div>
        ${summaryPanel()}
      </div></main>`;
  },
};

const STATUS = { met: ["Met", "ok"], partial: ["Partly", "part"], missing: ["Missing", "miss"] };

function evidenceText(ev) {
  if (LISTS[ev.section]) return S.material[ev.section][ev.index] || "";
  const e = findEntry(ev.section, ev.entry);
  if (!e) return "";
  return ev.index == null ? e.title : e.achievements[ev.index] || e.title;
}

const APP = {
  job() {
    const A = S.A;
    const extra = A.route === "chat" ? chatSteps("the job ad and your material", "read-match", "copy-match") : "";
    const c = materialCounts();
    const words = A.job.trim() ? A.job.trim().split(/\s+/).length : 0;
    return `<div class="wrap">
      <div class="col">
        ${errorNote()}
        <section class="card">
          <header><h3>The job</h3>${words ? `<span class="muted">${plural(words, "word")}</span>` : ""}</header>
          <div class="row wrap-sm">
            <label class="field"><span>Company</span><input class="input" data-app="company" value="${esc(A.company)}" placeholder="For example Leeds Teaching Hospitals"></label>
            <label class="field"><span>Role</span><input class="input" data-app="role" value="${esc(A.role)}" placeholder="For example Staff Nurse"></label>
          </div>
          <div class="row">
            <label class="field"><span>Link to the ad (optional)</span><input class="input" data-app="link" value="${esc(A.link)}" placeholder="https://..."></label>
            <button class="btn secondary" style="align-self:flex-end" data-act="fetch-job" ${A.link.trim() ? "" : "disabled"}>Get the ad from the link</button>
          </div>
          <label class="field"><span>Job ad</span><textarea class="textarea job" data-app="job" placeholder="Paste the whole ad: duties, requirements and anything about the employer.">${esc(A.job)}</textarea></label>
        </section>
        ${routeCard(A, "How Claude matches it", extra)}
      </div>
      <aside class="aside"><section class="card">
        <header><h3>Claude picks from your material</h3><button class="btn quiet" data-act="screen" data-to="material">Edit</button></header>
        ${statsRow([[c.roles, "roles"], [c.ach, "achievements"], [c.skills, "skills"], [c.other, "projects and volunteering"]], 2)}
        <p class="muted" style="margin:0">It chooses and orders what fits this job. It never adds facts, and anything the ad asks for that you do not have is shown as missing.</p>
      </section></aside>
    </div>`;
  },

  match() {
    const A = S.A; const t = A.t;
    const reqs = t.requirements || [];
    const n = (s) => reqs.filter((r) => r.status === s).length;
    const sel = t.selection;
    const roleCard = (sec, title) => {
      const items = S.material[sec] || [];
      if (!items.length) return "";
      return `<section class="card"><header><h3>${title}</h3><span class="muted">Ticked items go on the CV, in this order</span></header>
        ${items.map((e) => {
          const picked = sel[sec][e.id];
          const on = picked !== undefined;
          const order = on ? [...picked, ...e.achievements.map((_, i) => i).filter((i) => !picked.includes(i))] : [];
          const head = sec === "experience" ? `<div class="pick-head"><b>${esc(e.title)}</b><span class="muted">${esc(e.organisation)}</span></div>`
            : `<label class="pick-head check"><input type="checkbox" data-act-change="toggle-entry" data-sec="${sec}" data-id="${e.id}" ${on ? "checked" : ""}><b>${esc(e.title)}</b><span class="muted">${esc(e.organisation)}</span></label>`;
          return `<div class="pick">${head}
            ${order.length ? `<ul class="picks">${order.map((i) => `<li><label class="check"><input type="checkbox" data-act-change="toggle-ach" data-sec="${sec}" data-id="${e.id}" data-i="${i}" ${picked.includes(i) ? "checked" : ""}><span>${esc(e.achievements[i])}</span></label></li>`).join("")}</ul>` : ""}
          </div>`;
        }).join("")}</section>`;
    };
    return `<div class="wrap">
      <div class="col">
        ${errorNote()}
        ${A.stale ? `<div class="note warn"><div><b>Your material changed since this match.</b> Check the picks, or go back to the job and match again.</div></div>` : ""}
        <section class="card">
          <header><h3>What the ad asks for</h3><span class="muted">${n("met")} met, ${n("partial")} partly, ${n("missing")} missing</span></header>
          <ul class="reqs">${reqs.map((r) => {
            const [label, cls] = STATUS[r.status] || STATUS.missing;
            const ev = (r.evidence || []).map(evidenceText).filter(Boolean)[0];
            return `<li><span class="pill ${cls}">${label}</span><div><b>${esc(r.text)}</b>${ev ? `<small>${esc(ev)}</small>` : r.status === "missing" ? `<small>Not in your material, so the CV leaves it out.</small>` : ""}</div></li>`;
          }).join("")}</ul>
          ${t.notes ? `<div class="note warn"><div><b>Worth knowing:</b> ${esc(t.notes)}</div></div>` : ""}
        </section>
        <section class="card"><header><h3>Summary</h3><span class="muted">Top of the CV</span></header>
          <textarea class="textarea" data-t="summary" style="min-height:96px">${esc(t.summary)}</textarea></section>
        ${roleCard("experience", "Experience")}
        ${roleCard("projects", "Projects")}
        ${roleCard("volunteering", "Volunteering")}
        <section class="card"><header><h3>Skills</h3><span class="muted">${plural(t.skills.length, "skill")} on the CV</span></header>
          <div class="chips">${S.material.skills.map((s) => `<button class="chip toggle${t.skills.includes(s) ? " on" : ""}" data-act="toggle-skill" data-skill="${esc(s)}" aria-pressed="${t.skills.includes(s)}">${esc(s)}</button>`).join("")}</div></section>
        <section class="card"><header><h3>Cover letter</h3><span class="muted">Between \u201cDear Hiring Manager,\u201d and \u201cKind regards\u201d</span></header>
          <textarea class="textarea letter" data-t="cover_letter">${esc(t.cover_letter)}</textarea></section>
        <div class="bar"><button class="btn secondary" data-act="app-step" data-to="job">Back to the job</button><div class="right">${primary("Make CV and letter", "build", { busyLabel: "Typesetting" })}</div></div>
      </div>
      <aside class="aside">${coverage()}</aside>
    </div>`;
  },

  docs() {
    const A = S.A;
    const pages = (A.pages || {})[A.tab] || [];
    const ats = A.ats || { checks: [], terms: [] };
    const found = ats.terms.filter((x) => x.found).length;
    return `<div class="wrap docs">
      <section class="prev big ${S.busy ? "updating" : ""}" aria-busy="${!!S.busy}">
        <header><div class="seg" role="tablist">
          <button role="tab" aria-selected="${A.tab === "cv"}" class="${A.tab === "cv" ? "on" : ""}" data-act="tab" data-to="cv">CV</button>
          <button role="tab" aria-selected="${A.tab === "letter"}" class="${A.tab === "letter" ? "on" : ""}" data-act="tab" data-to="letter" ${A.files?.letter ? "" : "disabled"}>Cover letter</button></div>
          <span class="muted">${S.busy ? `<span class="spin"></span>Updating` : pages.length ? plural(pages.length, "page") : ""}</span></header>
        <div class="pages">${pages.map((p, i) => `<img alt="Page ${i + 1}" src="data:image/png;base64,${p}">`).join("") || `<p class="muted">No preview.</p>`}</div>
      </section>
      <aside class="aside">
        ${errorNote()}
        <section class="card">
          <header><h3>Files</h3></header>
          <div class="file-actions">
            <button class="btn primary" data-act="open-file" data-path="${esc(A.files?.cv || "")}">Open CV (PDF)</button>
            <button class="btn secondary" data-act="open-file" data-path="${esc(A.files?.letter || "")}" ${A.files?.letter ? "" : "disabled"}>Open cover letter</button>
            <button class="btn quiet" data-act="open-file" data-path="${esc(A.folder || "")}">Show in folder</button>
          </div>
        </section>
        <section class="card">
          <header><h3>Layout</h3></header>
          <p class="muted" style="margin:0 0 10px">Changes here make this CV and cover letter again.</p>
          <label class="field"><span class="sr">Template</span>
            <select class="input" data-act-change="doc-tpl">${(S.status?.templates || []).map((t) => `<option value="${esc(t.id)}" ${t.id === (A.template || S.status.template) ? "selected" : ""}>${esc(t.name)}</option>`).join("")}</select></label>
          ${sectionChecks()}
          ${onePageCheck()}
          ${leftOutNote()}
        </section>
        <section class="card">
          <header><h3>ATS check</h3><span class="muted">How a machine reads your CV</span></header>
          <ul class="ats">${ats.checks.map((c) => `<li><span class="pill ${c.ok ? "ok" : "part"}">${c.ok ? "Pass" : "Check"}</span><div><b>${esc(c.label)}</b>${c.detail ? `<small>${esc(c.detail)}</small>` : ""}</div></li>`).join("")}</ul>
        </section>
        <section class="card">
          <header><h3>Words from the ad</h3><span class="muted">${found} of ${ats.terms.length} on your CV</span></header>
          <div class="chips">${ats.terms.map((x) => `<span class="chip term${x.found ? " on" : ""}">${esc(x.term)}</span>`).join("")}</div>
          <p class="muted" style="margin:0">Missing words are not added for you: they only belong on your CV if they are true. Add real experience of them in My material.</p>
        </section>
      </aside>
    </div>`;
  },
};

// "Fit on one page": one setting per application, the last choice remembered for the next.
function onePageCheck() {
  return `<div class="one-page"><label class="check"><input type="checkbox" data-act-change="one-page" aria-describedby="one-page-hint" ${S.A.onePage ? "checked" : ""}>
    <span><b>Fit the CV on one page</b></span></label>
    <p class="hint" id="one-page-hint">If it runs over, the margins narrow first, then the picks that match this job least are left out.</p></div>`;
}

// Optional sections the user has material for; Experience, Education and Skills always stay.
const OPTIONAL = [["projects", "Projects"], ["volunteering", "Volunteering"], ["certifications", "Certifications"], ["languages", "Languages"]];
function sectionChecks() {
  const have = OPTIONAL.filter(([k]) => (S.material?.[k] || []).length);
  if (!have.length) return "";
  return `<fieldset class="sections"><legend>Sections to include</legend>
    ${have.map(([k, label]) => `<label class="check"><input type="checkbox" data-act-change="section" value="${k}" ${(S.A.hide || []).includes(k) ? "" : "checked"}><span>${label}</span></label>`).join("")}
    <p class="muted">Experience, education and skills are always included: applicant tracking systems look for them. Your choice here is also used for your next application.</p></fieldset>`;
}

// What fitting on one page left out. Items are {kind, text}; applications made before kinds
// existed stored plain text.
function leftOutNote() {
  const A = S.A;
  if (!A.onePage || !A.pages) return "";
  const items = (A.leftOut || []).map((x) => (typeof x === "string" ? { kind: "achievement", text: x } : x));
  const count = (kind, one, many) => { const k = items.filter((x) => x.kind === kind).length; return k ? `${k} ${k === 1 ? one : many}` : ""; };
  const parts = [count("project", "project", "projects"), count("volunteering", "volunteering role", "volunteering roles"),
                 count("achievement", "achievement", "achievements")].filter(Boolean);
  const what = parts.join(parts.length > 2 ? ", " : " and ").replace(/, ([^,]*)$/, " and $1");
  const list = items.length ? `<details class="left-out" ${A.leftOutOpen ? "open" : ""}><summary>Show what was left out</summary><ul>${items.map((x) => `<li>${esc(x.text)}${x.kind === "achievement" ? "" : ` <span class="muted">(whole ${x.kind === "project" ? "project" : "volunteering role"})</span>`}</li>`).join("")}</ul></details>` : "";
  const pages = A.pages.cv.length;
  if (pages > 1) {
    const hideable = OPTIONAL.filter(([k]) => (S.material?.[k] || []).length && !(A.hide || []).includes(k)).map(([, l]) => l);
    const sections = hideable.length ? `, untick ${hideable.join(" or ")} above,` : "";
    return `<div class="note warn"><p>Still ${pages} pages${what ? ` after leaving out ${what}` : ""}. Shorten your summary or education in My material${sections} or untick more on Edit picks.</p>${list}</div>`;
  }
  if (!items.length) return `<p class="note ok">Fits on one page with everything you picked${A.compact ? ", using narrower margins" : ""}.</p>`;
  return `<div class="note neutral"><p>Narrowed the margins and left out ${what} to fit one page. Your picks are unchanged.</p>${list}</div>`;
}

function coverage() {
  const t = S.A.t; const reqs = t.requirements || [];
  const n = (s) => reqs.filter((r) => r.status === s).length;
  const roles = Object.keys(t.selection.experience).length;
  const ach = Object.values(t.selection).reduce((k, sec) => k + Object.values(sec).reduce((a, l) => a + l.length, 0), 0);
  return `<section class="card"><header><h3>This application</h3></header>
    ${statsRow([[n("met"), "requirements met"], [n("partial") + n("missing"), "partly or missing"], [roles, "roles"], [ach, "achievements picked"]], 2)}
    <p class="muted" style="margin:0">Untick anything you would rather leave out. A one-page CV holds about 12 to 16 achievements.</p>
    ${onePageCheck()}
    ${S.A.onePage && ach > 16 ? `<p class="note neutral"><span>With ${ach} picked, some that match this job least may be left out to fit.</span></p>` : ""}
  </section>`;
}

// ---- actions ----------------------------------------------------------------
// The focused control as a selector, so a re-render can put keyboard focus back on it.
function focusedSelector() {
  const el = document.activeElement;
  if (!el || el === document.body) return null;
  for (const k of ["actChange", "act", "app", "path", "chip"]) {
    if (!el.dataset?.[k]) continue;
    const attr = k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
    const value = el.type === "checkbox" && el.value && el.value !== "on" ? `[value="${el.value}"]` : "";
    return `[data-${attr}="${el.dataset[k]}"]${value}`;
  }
  return null;
}

async function run(label, fn) {
  if (S.busy) return; // one job at a time: a double click must not ask Claude twice
  const focus = focusedSelector();
  S.busy = label; S.error = null; render(focus); say(label);
  try { await fn(); } catch (e) { S.error = e.message; say(e.message); }
  S.busy = null; render(focusedSelector() || focus); // where the user is now, if they moved on
  // A layout change made while the CV was being made: make it again with the latest settings.
  if (S.pendingBuild) { S.pendingBuild = false; ACTIONS.build(); }
}

async function loadFile(file) {
  if (!file) return;
  if (!/\.(pdf|docx)$/i.test(file.name)) { S.error = file.name.toLowerCase().endsWith(".doc") ? "Old .doc files cannot be read. Open it in Word and save as .docx or PDF." : "Use a PDF or Word (.docx) file."; render(); return; }
  if (file.size > 15 * 1024 * 1024) { S.error = "That file is over 15 MB. Export your CV as a smaller PDF and try again."; render(); return; }
  const data = await new Promise((ok, bad) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(",")[1]); r.onerror = bad; r.readAsDataURL(file); });
  await run("Opening your CV", async () => {
    S.file = { name: file.name, ...(await api("read_cv", { name: file.name, data })) }; S.prompt = null; S.reply = "";
  });
}

function accept(material) {
  S.material = material; S.scratch = false;
  if (!S.material.experience.length) S.material.experience.push(newEntry());
  setupGo("review");
}

function setupGo(step) {
  if (step === "finish") return run("Saving your material", async () => {
    const out = await api("save_material", { material: S.material });
    S.material = out.material; S.counts = out.counts; S.dirty = false;
    const tpl = S.template || S.status?.template;
    if (tpl && S.status) S.status.template = (await api("save_template", { template: tpl })).template;
    S.step = "done";
  });
  S.step = step; S.error = null; render(); $("#main").scrollTop = 0;
  say(`Step: ${SETUP_STEPS.find(([k]) => k === step)?.[1] || "Done"}`);
}

function appStep(step) { if (step !== "job" && !S.A.t) step = "job"; S.A.step = step; S.error = null; render(); $("#main").scrollTop = 0; say(`Step: ${APP_STEPS.find(([k]) => k === step)[1]}`); }

function hasContent(m) {
  return ["experience", "education", "projects", "volunteering"].some((k) => (m?.[k] || []).some((e) => e.title || e.organisation))
    || ["skills", "certifications", "languages"].some((k) => (m?.[k] || []).length);
}

async function refreshApps() { try { S.apps = await api("list_applications"); } catch { S.apps = []; } }

function editedMaterial() {
  S.dirty = true;
  if (S.A?.t) S.A.stale = true;
}

function jobReady() {
  const A = S.A;
  if (!A.company.trim()) { S.error = "Add the company name."; render("[data-app=company]"); return false; }
  if (A.job.trim().split(/\s+/).length < 40) { S.error = "Paste the full job ad: Claude needs the duties and requirements, not just the title."; render("[data-app=job]"); return false; }
  return true;
}
const appArgs = () => ({ company: S.A.company, role: S.A.role, job_text: S.A.job });

async function copyPrompt(get, holder) {
  try {
    if (!holder.prompt) holder.prompt = await get();
    await navigator.clipboard.writeText(holder.prompt);
    toast("Prompt copied. Paste it into a new Claude chat.");
  } catch (e) { S.error = e.message || "Could not copy. Try again."; render(); }
}

const ACTIONS = {
  theme: (el) => { window.cvbTheme.set(el.dataset.to); render(); },
  // setup
  pick: () => { S.file = null; render(); $("#fileInput")?.click(); },
  "save-key": async () => {
    const key = $("#keyInput").value.trim();
    if (!key) { S.error = "Paste your API key first."; render("#keyInput"); return; }
    await run("Saving your key", async () => { await api("save_api_key", { key }); S.status = await api("status"); S.keyDraft = ""; toast("Key saved in your system keychain"); });
  },
  "read-key": () => run("Claude is reading your CV", async () => accept(await api("import_with_key", { text: S.file.text }))),
  "copy-prompt": () => copyPrompt(async () => (await api("import_prompt", { text: S.file.text })).prompt, S),
  "read-reply": () => {
    const reply = $("#replyInput").value.trim();
    if (!reply) { S.error = "Paste Claude's reply into the box first."; render("#replyInput"); return; }
    S.reply = reply;
    return run("Reading Claude's reply", async () => accept(await api("parse_import_reply", { reply })));
  },
  scratch: () => { S.material = emptyMaterial(); S.material.experience.push(newEntry()); S.file = null; S.scratch = true; setupGo("review"); },
  "setup-goto": (el) => setupGo(el.dataset.to),
  "enter-app": async () => { S.mode = "app"; S.screen = "new"; S.A = newApp(); await refreshApps(); render("[data-app=company]"); },
  // material editing
  "add-ach": (el) => { const { sec, i } = el.dataset; S.material[sec][i].achievements.push(""); editedMaterial(); render(`[data-path="${sec}.${i}.achievements.${S.material[sec][i].achievements.length - 1}"]`); },
  "del-ach": (el) => { const { sec, i, j } = el.dataset; S.material[sec][i].achievements.splice(+j, 1); editedMaterial(); render(); },
  "add-entry": (el) => { const { sec } = el.dataset; S.material[sec].push(newEntry()); editedMaterial(); render(`[data-path="${sec}.${S.material[sec].length - 1}.title"]`); },
  "del-entry": (el) => { const { sec, i } = el.dataset; const gone = S.material[sec].splice(+i, 1)[0]; editedMaterial(); render(); toast(`Removed ${gone.title || "the entry"}`); },
  "del-chip": (el) => { S.material[el.dataset.key].splice(+el.dataset.i, 1); editedMaterial(); render(`[data-chip="${el.dataset.key}"]`); },
  "dismiss-flag": (el) => { S.material.flags.splice(+el.dataset.i, 1); editedMaterial(); render(); },
  "save-material": () => run("Saving your material", async () => {
    const out = await api("save_material", { material: S.material });
    S.material = out.material; S.dirty = false; toast("Material saved");
  }),
  // app
  screen: (el) => {
    S.screen = el.dataset.to; S.error = null;
    if (S.screen === "new" && (!S.A || S.A.step === "docs")) S.A = newApp();
    render(); $("#main").scrollTop = 0;
  },
  "app-step": (el) => appStep(el.dataset.to),
  "setup-step": (el) => setupGo(el.dataset.to),
  "skip-setup": async () => {
    // Leave setup without saving: the app opens with whatever was imported, and My material
    // can be filled in later. Setup shows again next time until material is saved.
    if (!S.material) S.material = (await api("load_material")).material;
    S.dirty = hasContent(S.material);
    ACTIONS["enter-app"]();
  },
  "fetch-job": () => run("Getting the ad", async () => { S.A.job = (await api("fetch_job", { url: S.A.link })).text; toast("Ad copied in. Check it is the right job."); }),
  match: () => {
    if (!jobReady()) return;
    return run("Claude is matching the ad to your material", async () => { S.A.t = await api("tailor_with_key", appArgs()); S.A.stale = false; appStep("match"); });
  },
  "copy-match": () => { if (jobReady()) copyPrompt(async () => (await api("tailor_prompt", appArgs())).prompt, S.A); },
  "read-match": () => {
    const reply = $("#replyInput").value.trim();
    if (!reply) { S.error = "Paste Claude's reply into the box first."; render("#replyInput"); return; }
    S.A.reply = reply;
    return run("Reading Claude's reply", async () => { S.A.t = await api("parse_tailor_reply", { reply }); S.A.stale = false; appStep("match"); });
  },
  "toggle-skill": (el) => {
    const s = el.dataset.skill; const list = S.A.t.skills; const i = list.indexOf(s);
    if (i >= 0) list.splice(i, 1); else list.push(s);
    render();
  },
  build: () => {
    if (S.busy) { S.pendingBuild = true; return; }
    if (!S.A.company.trim()) { S.error = "Add the company name on the Job step first."; render(); return; }
    return run(S.A.onePage ? "Typesetting and fitting your CV on one page" : "Typesetting your CV and cover letter", async () => {
      const out = await api("build_documents", { ...appArgs(), job_link: S.A.link, tailored: S.A.t, folder: S.A.folder, created: S.A.created,
                                                   template: S.A.template || S.status?.template, one_page: !!S.A.onePage,
                                                   hide: S.A.hide || [] });
      Object.assign(S.A, { folder: out.folder, files: out.files, ats: out.ats, pages: out.pages, created: out.created, tab: "cv",
                           leftOut: out.left_out || [], compact: !!out.compact });
      say(`Done: ${plural(out.pages.cv.length, "page")}`);
      await refreshApps();
      appStep("docs");
    });
  },
  tab: (el) => { S.A.tab = el.dataset.to; render(); },
  "tpl-tab": (el) => { S.tplTab = el.dataset.to; render(`[data-act=tpl-tab][data-to=${el.dataset.to}]`); },
  "update-install": async () => {
    if (S.busy || !S.update || S.update.installing) return;
    if (S.dirty) { toast("Save My material first, then restart to update."); return; }
    S.update.installing = true; render("[data-act=update-install]");
    try { await api("update_install"); } // the app restarts on success
    catch (e) { S.update.installing = false; render(); toast(e.message); }
  },
  "open-file": (el) => { if (el.dataset.path) api("open_path", { path: el.dataset.path }).catch((e) => toast(e.message)); },
  "open-app": (el) => run("Opening the application", async () => {
    const rec = await api("load_application", { folder: el.dataset.folder });
    S.screen = "new";
    if (rec.version === 2 && rec.tailored) {
      S.A = { ...newApp(), company: rec.company, role: rec.role, link: rec.job_link || "", job: rec.job_description || "", t: rec.tailored,
              folder: rec.folder, files: rec.files, ats: rec.ats, pages: rec.pages, created: rec.created, template: rec.template || "classic", step: "docs",
              onePage: !!rec.one_page, leftOut: rec.left_out || [], compact: !!rec.compact, hide: rec.hide || [] };
    } else {
      S.A = { ...newApp(), company: rec.company || "", role: rec.role || "", link: rec.job_link || "", job: rec.job_description || "" };
      toast("Made with the old version: match it again to make new documents.");
    }
  }),
};

// ---- events -----------------------------------------------------------------
document.addEventListener("click", (ev) => {
  const el = ev.target.closest("[data-act]");
  if (el && !el.disabled) { ev.preventDefault(); ACTIONS[el.dataset.act]?.(el); }
});
function refreshHead() {
  // First edit in My material: show "Unsaved" and enable Save without re-rendering under the caret.
  const b = $("[data-act=save-material]"); if (b) b.disabled = false;
  const sub = $(".app-head .title span"); if (sub && S.screen === "material") sub.textContent = "Unsaved changes";
}
document.addEventListener("input", (ev) => {
  const el = ev.target;
  if ("links" in el.dataset) {
    S.material.details.links = parseLinks(el.value);
    const shown = $("[data-links-shown]"), links = S.material.details.links;
    if (shown) shown.textContent = links.length ? `On your CV: ${links.join(", ")}` : "";
    if (S.mode === "app") { editedMaterial(); refreshHead(); }
  }
  if (el.dataset.path) { setPath(S.material, el.dataset.path, el.value); if (S.mode === "app") { editedMaterial(); refreshHead(); } }
  if (el.dataset.app) {
    const k = el.dataset.app; S.A[k] = el.value; S.A.prompt = null;
    if (k === "link") { const b = $("[data-act=fetch-job]"); if (b) b.disabled = !el.value.trim(); }
    if (k === "company" || k === "role") { const h = $(".app-head .title"); if (h) h.innerHTML = `<h1>${esc(S.A.company || "New application")}</h1>${S.A.role ? `<span>${esc(S.A.role)}</span>` : ""}`; }
  }
  if (el.dataset.t) S.A.t[el.dataset.t] = el.value;
  if (el.id === "keyInput") S.keyDraft = el.value;
  if (el.id === "replyInput") (S.mode === "setup" ? S : S.A).reply = el.value;
});
document.addEventListener("change", (ev) => {
  const el = ev.target;
  if (el.name === "tpl") { S.template = el.value; render(`input[name=tpl][value="${el.value}"]`); }
  if (el.dataset.actChange === "doc-tpl") { S.A.template = el.value; return ACTIONS.build(); }
  if (el.dataset.actChange === "section") {
    const hide = new Set(S.A.hide || []); el.checked ? hide.delete(el.value) : hide.add(el.value);
    S.A.hide = [...hide]; localStorage.setItem("cvb.hide", JSON.stringify(S.A.hide));
    return ACTIONS.build();
  }
  if (el.dataset.actChange === "one-page") {
    S.A.onePage = el.checked; localStorage.setItem("cvb.onePage", el.checked ? "1" : "0");
    return S.A.step === "docs" ? ACTIONS.build() : undefined;
  }
  if (el.name === "route") { (S.mode === "setup" ? S : S.A).route = el.value; S.route = el.value; S.error = null; render(); }
  if (el.id === "fileInput") loadFile(el.files[0]);
  const act = el.dataset.actChange;
  if (act === "toggle-ach") {
    const list = S.A.t.selection[el.dataset.sec][el.dataset.id]; const i = +el.dataset.i;
    const at = list.indexOf(i);
    if (el.checked && at < 0) list.push(i); else if (!el.checked && at >= 0) list.splice(at, 1);
    render();
  }
  if (act === "toggle-entry") {
    const sec = S.A.t.selection[el.dataset.sec];
    if (el.checked) sec[el.dataset.id] = findEntry(el.dataset.sec, el.dataset.id).achievements.map((_, i) => i).slice(0, 2);
    else delete sec[el.dataset.id];
    render();
  }
});
// Keep "Show what was left out" open across re-renders once the user opens it.
document.addEventListener("toggle", (ev) => {
  if (ev.target.classList?.contains("left-out") && S.A) S.A.leftOutOpen = ev.target.open;
}, true);
document.addEventListener("keydown", (ev) => {
  const el = ev.target;
  if ((ev.ctrlKey || ev.metaKey) && ev.key === "Enter") {
    const p = $("[data-primary]:not([disabled])"); if (p) { ev.preventDefault(); p.click(); } return;
  }
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "s" && S.mode === "app" && S.dirty) { ev.preventDefault(); ACTIONS["save-material"](); return; }
  if (ev.key === "Enter" && el.dataset.chip) {
    ev.preventDefault();
    const key = el.dataset.chip; const v = el.value.trim();
    if (v && !S.material[key].some((s) => s.toLowerCase() === v.toLowerCase())) { S.material[key].push(v); editedMaterial(); }
    render(`[data-chip="${key}"]`);
  }
  if (ev.key === "Enter" && /\.achievements\.\d+$/.test(el.dataset.path || "")) {
    ev.preventDefault();
    const [sec, i] = el.dataset.path.split(".");
    ACTIONS["add-ach"]({ dataset: { sec, i } });
  }
});
for (const t of ["dragenter", "dragover"]) document.addEventListener(t, (ev) => { ev.preventDefault(); $("#drop")?.classList.add("over"); });
document.addEventListener("dragleave", (ev) => { if (!ev.relatedTarget) $("#drop")?.classList.remove("over"); });
document.addEventListener("drop", (ev) => {
  ev.preventDefault(); $("#drop")?.classList.remove("over");
  if (S.mode === "setup" && S.step === "import" && ev.dataTransfer.files.length) loadFile(ev.dataTransfer.files[0]);
});

// Anything unexpected: say so instead of leaving a blank screen.
window.addEventListener("error", (ev) => { console.error(ev.error); toast(`Something went wrong: ${ev.message}`); });
window.addEventListener("unhandledrejection", (ev) => { console.error(ev.reason); toast(`Something went wrong: ${ev.reason?.message || ev.reason}`); });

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
  // when My material has unsaved changes.
  let closing = false;
  win.onCloseRequested(async (ev) => {
    if (closing || !S.dirty) return;
    ev.preventDefault();
    const choice = await askClose();
    if (choice === "cancel") return;
    if (choice === "save") {
      try { const out = await api("save_material", { material: S.material }); S.material = out.material; S.dirty = false; }
      catch (e) { toast(`Could not save: ${e.message}`); return; }
    }
    closing = true; S.dirty = false; win.close();
  });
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
    const b = box.querySelector("[data-w=max]");
    b.textContent = max ? "\uE923" : "\uE922"; b.setAttribute("aria-label", max ? "Restore" : "Maximise");
  };
  win.onResized(sync); sync();
}

// A small dialog that blocks the window until answered: "save", "discard" or "cancel".
function askClose() {
  return new Promise((resolve) => {
    const back = document.createElement("div");
    back.className = "dialog-back";
    back.innerHTML = `<div class="dialog" role="alertdialog" aria-modal="true" aria-labelledby="dlgT" aria-describedby="dlgD">
      <h2 id="dlgT">Save your changes first?</h2>
      <p id="dlgD">You have edits in My material that are not saved yet.</p>
      <div class="dialog-acts"><button class="btn quiet" data-r="cancel">Cancel</button><button class="btn secondary" data-r="discard">Close without saving</button><button class="btn primary" data-r="save">Save and close</button></div></div>`;
    const prev = document.activeElement;
    const done = (r) => { back.remove(); document.removeEventListener("keydown", key, true); prev?.focus?.(); resolve(r); };
    const key = (e) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); done("cancel"); }
      if (e.key === "Tab") { // keep focus inside the dialog
        const b = [...back.querySelectorAll("button")]; const i = b.indexOf(document.activeElement);
        e.preventDefault(); b[(i + (e.shiftKey ? b.length - 1 : 1)) % b.length].focus();
      }
    };
    back.addEventListener("click", (e) => { const r = e.target.closest("[data-r]")?.dataset.r; if (r) { e.stopPropagation(); done(r); } });
    document.addEventListener("keydown", key, true);
    document.body.append(back);
    back.querySelector("[data-r=save]").focus();
  });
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
