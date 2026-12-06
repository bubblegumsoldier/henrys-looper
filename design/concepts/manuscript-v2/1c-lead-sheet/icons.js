// Henrys Looper — Variante 1c "Lead Sheet": Icon-Sprite der Mockups (Strich 1.7, runde Enden).
// Jedes Icon wird als <svg class="i"><use href="#i-name"/></svg> benutzt.
(function () {
  const s = (id, body, fill) =>
    `<symbol id="i-${id}" viewBox="0 0 24 24" fill="${fill ? "currentColor" : "none"}" stroke="${fill ? "none" : "currentColor"}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${body}</symbol>`;
  const sprite = [
    s("rec", '<circle cx="12" cy="12" r="7"/>', true),
    s("dub", '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3.2" fill="currentColor"/>'),
    s("play", '<path d="M7 4.5v15l12.5-7.5z"/>', true),
    s("stop", '<rect x="6" y="6" width="12" height="12" rx="1"/>', true),
    s("pend", '<path d="M7 3.5h10M7 20.5h10M8 3.5c0 5 8 5.5 8 8.5s-8 3.5-8 8.5M16 3.5c0 5-8 5.5-8 8.5s8 3.5 8 8.5"/>'),
    s("hear", '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>'),
    s("undo", '<path d="M9 7 4.5 11.5 9 16"/><path d="M4.5 11.5H15a4.5 4.5 0 0 1 0 9h-3"/>'),
    s("mute", '<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path d="m15.5 9.5 5 5M20.5 9.5l-5 5"/>'),
    s("trash", '<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 13h9l1-13"/>'),
    s("more", '<circle cx="5.5" cy="12" r="1.6" fill="currentColor"/><circle cx="12" cy="12" r="1.6" fill="currentColor"/><circle cx="18.5" cy="12" r="1.6" fill="currentColor"/>'),
    s("gear", '<circle cx="12" cy="12" r="3.2"/><path d="M12 2.8v2.6M12 18.6v2.6M2.8 12h2.6M18.6 12h2.6M5.5 5.5l1.9 1.9M16.6 16.6l1.9 1.9M5.5 18.5l1.9-1.9M16.6 7.4l1.9-1.9"/>'),
    s("tap", '<path d="M9 11V5.5a1.5 1.5 0 0 1 3 0V11M12 10V8.5a1.5 1.5 0 0 1 3 0V11M15 10.5a1.5 1.5 0 0 1 3 0v3.5a6.5 6.5 0 0 1-6.5 6.5h-.5a6 6 0 0 1-5-2.8L4 14.5a1.6 1.6 0 0 1 2.5-2L9 15"/>'),
    s("click", '<path d="M9 3.5h6l3.5 17h-13z"/><path d="M12 15 16.5 6"/>'),
    s("bar", '<path d="M5 4v16M5 12h12M13 8l4 4-4 4M19.5 4v16"/>'),
    s("learn", '<rect x="3.5" y="6" width="17" height="12" rx="2"/><path d="M7.5 10v4M10.5 10v4M13.5 10v4M16.5 10v4"/>'),
    s("lock", '<rect x="5" y="10.5" width="14" height="10" rx="1.5"/><path d="M8 10.5V7.5a4 4 0 0 1 8 0v3"/>'),
    s("clear", '<path d="M5 5l14 14M19 5 5 19"/>'),
    s("stack", '<path d="M4 8h16M4 12h16M4 16h16"/>'),
    s("arr", '<path d="M5 12h14M14 7l5 5-5 5"/>'),
    s("midi", '<circle cx="12" cy="12" r="8.5"/><circle cx="8" cy="11" r="1" fill="currentColor"/><circle cx="16" cy="11" r="1" fill="currentColor"/><circle cx="10" cy="15" r="1" fill="currentColor"/><circle cx="14" cy="15" r="1" fill="currentColor"/><circle cx="12" cy="8" r="1" fill="currentColor"/>'),
  ].join("");
  const holder = document.createElement("div");
  holder.style.display = "none";
  holder.innerHTML = `<svg xmlns="http://www.w3.org/2000/svg">${sprite}</svg>`;
  document.body.prepend(holder);
})();
