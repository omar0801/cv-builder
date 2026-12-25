// Movement. Everything starts from where it is on screen now, so it can be interrupted, and settles
// without a bounce. With "reduce motion" on, things simply change place.
const MOVE = { duration: 350, easing: "cubic-bezier(.2, .9, .25, 1)" };
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const STICKY = ".aside, .wrap.docs > .prev";

// Do a change that moves rows, then let each glide from its old place to its new one. `change` may
// return the rows as they are after a redraw, in the same order as `rows`; the first is on top.
// Where the page scrolls as part of it, the page glides too, so a row kept in place looks still.
function slide(rows, change) {
  if (still()) { change(); return; }
  const frame = () => [document.querySelector("#main")?.firstElementChild, ...document.querySelectorAll(STICKY)];
  const top = (e) => e?.getBoundingClientRect().top;
  const n = frame().length, was = [...frame(), ...rows].map(top);
  for (const a of document.getAnimations()) if (a.id === "slide") { a.effect.target.classList.remove("moving"); a.cancel(); }
  const after = change() || rows, all = [...frame(), ...after];
  if (frame().length !== n) return; // another screen
  const by = [];
  all.forEach((e, i) => {
    by[i] = e && was[i] !== undefined ? was[i] - top(e) : 0;
    for (let j = 0; j < i; j++) if (by[j] && all[j].contains(e)) by[i] -= by[j]; // carried by what it is in
  });
  all.forEach((e, i) => {
    if (Math.abs(by[i]) < .5) return;
    const a = e.animate([{ transform: `translateY(${by[i]}px)` }, { transform: "none" }], { ...MOVE, id: "slide" });
    if (i === n) { e.classList.add("moving"); a.onfinish = () => e.classList.remove("moving"); }
  });
}

// The raised part of a switch slides to the new choice, also when the switch is drawn again.
// Call before the change; it gives back what to call after.
function switches(root) {
  if (still()) return () => {};
  const each = (f) => root.querySelectorAll(".seg, .theme").forEach((sw) => {
    const on = sw.querySelector(":scope > .on, :scope > [aria-pressed=true]"); if (!on) return;
    const box = sw.getBoundingClientRect(), r = on.getBoundingClientRect(), s = getComputedStyle(on, "::before");
    if (r.width) f(sw.textContent.replace(/\s+/g, ""), on, r.left - box.left + (parseFloat(s.left) || 0), r.right - box.left - (parseFloat(s.right) || 0));
  });
  const was = new Map();
  each((key, on, l, r) => was.set(key, [l, r]));
  return () => each((key, on, l, r) => {
    const w = was.get(key); if (!w || Math.abs(w[0] - l) + Math.abs(w[1] - r) < 1) return;
    on.animate([{ left: `${w[0] - l}px`, right: `${r - w[1]}px` }, { left: 0, right: 0 }], { ...MOVE, pseudoElement: "::before" });
  });
}

// A pop-up or message fades out the way it came in. It is out of use at once: only its picture stays.
function leave(el) {
  if (!el || el.classList.contains("leaving")) return;
  if (still()) { el.remove(); return; }
  el.classList.add("leaving"); el.inert = true; el.setAttribute("aria-hidden", "true");
  el.querySelectorAll("[id]").forEach((x) => x.removeAttribute("id"));
  const go = { duration: 160, easing: "ease-out", fill: "forwards" }, box = el.querySelector(".dialog") || el;
  box.animate([{ transform: getComputedStyle(box).transform }, { transform: "translateY(6px)" }], go);
  el.animate([{ opacity: getComputedStyle(el).opacity }, { opacity: 0 }], go).onfinish = () => el.remove();
}
