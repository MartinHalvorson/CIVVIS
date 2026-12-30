"use strict";
// What a mouse reads by pointing, for a finger. The pages explain their symbols
// and figures in hovers, and a phone has none: thirty buttons of a played game
// were a bare sign. Hold a button to read what it does, and let go without
// doing it; tap a figure that does nothing else. The viewer loads this file, and
// `beta/touch_words.py` writes it into every other page of the site.
(() => {
  const HOLD_MS = 450, SLOP_PX = 10;
  const ACTS = "a[href],button,input,select,textarea,summary,label,[role=button],[onclick]";
  const OWN_HOLD = "select,textarea,input:not([type=range]):not([type=checkbox]):not([type=radio])";
  let hold = 0, fade = 0, touch = null, box = null, held = false;
  function wordsAt(target) {
    for (let node = target; node && node.getAttribute && node !== document.body; node = node.parentNode) {
      const drawn = [...node.children].find(child => child.nodeName.toLowerCase() === "title");
      const words = node.getAttribute("title") || node.getAttribute("data-tip") || (drawn && drawn.textContent) ||
        (node.matches("button,[role=button],[role=img]") && !node.textContent.trim() && node.getAttribute("aria-label"));
      if (words && words.trim()) return {node, words: words.trim()};
      if (node.matches(ACTS)) return null;
    }
    return null;
  }
  function hide() {
    clearTimeout(fade);
    if (box) box.remove();
    box = null;
  }
  function show({node, words, x, y}) {
    hide();
    // A figure of Player stats has a box of its own (`showHudStat`).
    const figure = typeof window.showHudStat === "function" && node.closest("#playerhud .diplomacy-card [data-hud-col]");
    if (figure) return void window.showHudStat(figure);
    box = document.createElement("div");
    box.className = "touch-words";
    box.setAttribute("role", "status");
    box.textContent = words;
    box.style.cssText = "position:fixed;left:0;top:0;z-index:2147483647;box-sizing:border-box;max-width:min(320px,calc(100vw - 16px));" +
      "padding:9px 12px;border:1px solid #d7b66a;border-radius:9px;background:#0b1613;color:#f3efe2;font:500 14px/1.4 system-ui,sans-serif;" +
      "letter-spacing:0;text-align:left;text-transform:none;white-space:pre-line;box-shadow:0 6px 24px #000a;pointer-events:none";
    // A dialog and a full screen lie over everything outside them.
    (node.closest("dialog[open]") || document.fullscreenElement || document.body).append(box);
    const {width, height} = box.getBoundingClientRect();
    const left = Math.max(8, Math.min(x - width / 2, innerWidth - width - 8));
    const over = y - height - 26;
    box.style.transform = `translate(${Math.round(left)}px,${Math.round(over >= 8 ? over : Math.min(y + 30, innerHeight - height - 8))}px)`;
    fade = setTimeout(hide, Math.max(4000, words.length * 70));
  }
  function letGo() {
    clearTimeout(hold);
    touch = null;
  }
  addEventListener("pointerdown", event => {
    hide();
    letGo();
    held = false;
    if (event.pointerType !== "touch" || !event.isPrimary) return;
    const found = wordsAt(event.target);
    // A field to type in has the finger's hold for itself, and so does a link with words.
    if (!found || found.node.matches(OWN_HOLD) || (found.node.closest("a[href]") && found.node.textContent.trim())) return;
    touch = {...found, x: event.clientX, y: event.clientY,
      acts: !!found.node.closest(ACTS) || getComputedStyle(found.node).cursor === "pointer"};
    hold = setTimeout(() => {
      if (!touch) return;
      held = true;
      show(touch);
    }, HOLD_MS);
  }, true);
  addEventListener("pointermove", event => {
    if (touch && Math.hypot(event.clientX - touch.x, event.clientY - touch.y) > SLOP_PX) letGo();
  }, true);
  addEventListener("pointercancel", letGo, true);
  addEventListener("pointerup", () => {
    if (touch && !held && !touch.acts) show(touch);
    letGo();
  }, true);
  // Reading what a button does must not do it, and Player stats, the tracker
  // and the dossiers act on the press, which comes when the finger lets go.
  addEventListener("mousedown", event => {
    if (!held) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  }, true);
  addEventListener("click", event => {
    if (!held) return;
    held = false;
    event.preventDefault();
    event.stopImmediatePropagation();
  }, true);
  addEventListener("contextmenu", event => {
    if (held) event.preventDefault();
  }, true);
})();
