// Downbeat — Icons als SVG-Symbole: gerade Linien, 2-px-Strich, quadratische Enden (Raster 20 × 20).
document.body.insertAdjacentHTML("afterbegin", `<svg width="0" height="0" style="position:absolute">
<symbol id="rec" viewBox="0 0 20 20"><circle cx="10" cy="10" r="7" fill="currentColor" stroke="none"/></symbol>
<symbol id="dub" viewBox="0 0 20 20"><circle cx="10" cy="10" r="7" fill="none" stroke="currentColor" stroke-width="2.4"/><circle cx="10" cy="10" r="3" fill="currentColor" stroke="none"/></symbol>
<symbol id="play" viewBox="0 0 20 20"><path d="M5 3 L17 10 L5 17 Z" fill="currentColor" stroke="none"/></symbol>
<symbol id="stop" viewBox="0 0 20 20"><rect x="4" y="4" width="12" height="12" fill="currentColor" stroke="none"/></symbol>
<symbol id="armed" viewBox="0 0 20 20"><path d="M5 2.5 H15 M5 17.5 H15 M6 3 L14 17 M14 3 L6 17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square"/></symbol>
<symbol id="hear" viewBox="0 0 20 20"><rect x="7" y="2" width="6" height="10" fill="currentColor" stroke="none"/><path d="M4 9 V10 A6 6 0 0 0 16 10 V9 M10 16 V18.5 M6.5 18.5 H13.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square"/></symbol>
<symbol id="undo" viewBox="0 0 20 20"><path d="M7 4 L3 8 L7 12 M3 8 H12 A5 5 0 0 1 12 18 H8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square"/></symbol>
<symbol id="mute" viewBox="0 0 20 20"><path d="M2 7 H6 L11 3 V17 L6 13 H2 Z" fill="currentColor" stroke="none"/><path d="M13.5 7.5 L18.5 12.5 M18.5 7.5 L13.5 12.5" stroke="currentColor" stroke-width="2" stroke-linecap="square"/></symbol>
<symbol id="trash" viewBox="0 0 20 20"><path d="M3 5 H17 M8 5 V2.5 H12 V5 M5 5 L6 18 H14 L15 5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="square"/></symbol>
<symbol id="more" viewBox="0 0 20 20"><rect x="2" y="9" width="3" height="3" fill="currentColor"/><rect x="8.5" y="9" width="3" height="3" fill="currentColor"/><rect x="15" y="9" width="3" height="3" fill="currentColor"/></symbol>
<symbol id="gear" viewBox="0 0 20 20"><rect x="6" y="6" width="8" height="8" fill="none" stroke="currentColor" stroke-width="2"/><path d="M10 1.5 V5 M10 15 V18.5 M1.5 10 H5 M15 10 H18.5 M4 4 L6 6 M14 14 L16 16 M16 4 L14 6 M6 14 L4 16" stroke="currentColor" stroke-width="2"/></symbol>
<symbol id="click" viewBox="0 0 20 20"><path d="M7 2 H13 L17 18 H3 Z M10 14 L15 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="miter"/></symbol>
<symbol id="loop" viewBox="0 0 20 20"><path d="M3 9 V5 H15 M12 2 L15 5 L12 8 M17 11 V15 H5 M8 18 L5 15 L8 12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square"/></symbol>
<symbol id="midi" viewBox="0 0 20 20"><rect x="2" y="4" width="16" height="12" fill="none" stroke="currentColor" stroke-width="2"/><path d="M6 4 V11 M10 4 V11 M14 4 V11" stroke="currentColor" stroke-width="2"/></symbol>
<symbol id="learn" viewBox="0 0 20 20"><path d="M3 17 V3 L10 11 L17 3 V17" fill="none" stroke="currentColor" stroke-width="2"/></symbol>
<symbol id="solo" viewBox="0 0 20 20"><path d="M15 5 H7 A3 3 0 0 0 7 11 H13 A3 3 0 0 1 13 17 H5" fill="none" stroke="currentColor" stroke-width="2.2"/></symbol>
</svg>`);
window.ic = (n, cls = "") => `<svg class="i ${cls}"><use href="#${n}"/></svg>`;
