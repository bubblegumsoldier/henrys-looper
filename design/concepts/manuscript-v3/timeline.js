// Henrys Looper — Manuscript v3: die Song-Zeitleiste (Skizze).
// Füllt jedes <div class="tl" data-zoom="0.5" data-now="30.25"> mit Kopf, Ansicht und Zoom.
// Verhalten: sichtbar ist zoom × Songlänge; das Fenster beginnt bei now − Fenster/2, begrenzt auf
// [0, Länge − Fenster]. Bis zur Mitte des Fensters wandert also die Marke, danach steht sie in der
// Mitte und der Song scrollt unter ihr; am Ende wandert sie wieder bis zum rechten Rand.
// Ein Teil, der bis Release loopt, zählt hier mit einem Durchgang.

const SONG = {
  title: "Evening Song",
  total: 56,
  sections: [
    { l: "A", n: "Intro", s: 0, b: 4 },
    { l: "B", n: "Verse 1", s: 4, b: 8 },
    { l: "C", n: "Chorus", s: 12, b: 8 },
    { l: "D", n: "Verse 2", s: 20, b: 8 },
    { l: "E", n: "Chorus 2", s: 28, b: 8, rel: true },
    { l: "F", n: "Bridge", s: 36, b: 8 },
    { l: "G", n: "Chorus 3", s: 44, b: 8 },
    { l: "H", n: "Outro", s: 52, b: 4 },
  ],
  nowSection: 4, // E
  nextSection: 5, // F, per Release armiert
};

function renderTimeline(el) {
  const zoom = parseFloat(el.dataset.zoom || "1");
  const now = parseFloat(el.dataset.now || "30.25");
  const total = SONG.total;
  const win = total * zoom;
  const start = Math.min(Math.max(now - win / 2, 0), total - win);
  const x = (bar) => ((bar - start) / win) * 100;
  const pxPerBar = (el.dataset.w ? parseFloat(el.dataset.w) : 1080) / win;

  let secs = "";
  SONG.sections.forEach((s, i) => {
    const l0 = x(s.s), r0 = x(s.s + s.b);
    if (r0 <= 0 || l0 >= 100) return;
    const left = Math.max(l0, 0), width = Math.min(r0, 100) - left;
    const cls = i < SONG.nowSection ? "past" : i === SONG.nowSection ? "now" : i === SONG.nextSection ? "next" : "";
    const w = (width / 100) * win * pxPerBar;
    let inner = `<span class="l">${s.l}</span>`;
    if (w > 56) inner += `<span class="n">${s.n}</span>`;
    if (cls === "now" && w > 150) inner += `<span class="tl-tag now">Now</span>`;
    if (cls === "next" && w > 150) inner += `<span class="tl-tag next">Up next</span>`;
    let sub = w > 70 ? `${s.b} bars` : "";
    if (s.rel && w > 120) sub += ` · <span class="rel">until Release</span>`;
    let align = "";
    if (cls === "now") {
      // Die Beschriftung der laufenden Sektion steht auf der Seite der Marke, die mehr Platz hat.
      const m = x(now);
      align = m - left < (left + width - m) ? " right" : "";
      sub = !s.rel ? `${s.b} bars` : w > 200 ? `<span class="rel">until Release</span> · pass 1` : `pass 1`;
    }
    if (sub) inner += `<span class="b">${sub}</span>`;
    secs += `<div class="tl-sec ${cls}${align}" style="left:${left}%;width:${width}%">${inner}</div>`;
  });

  let ticks = "";
  const every = pxPerBar > 60 ? 1 : pxPerBar > 14 ? 4 : 8;
  for (let b = Math.floor(start); b <= Math.ceil(start + win); b++) {
    const p = x(b);
    if (p < -1 || p > 101) continue;
    const major = b % every === 0;
    ticks += `<i class="${major ? "m" : ""}" style="left:${p}%"></i>`;
    if (major && b < total && p >= 0 && p < 97) ticks += `<span style="left:${p}%">${b + 1}</span>`;
    if (pxPerBar > 60) for (let k = 1; k < 4; k++) ticks += `<i class="bt" style="left:${x(b + k / 4)}%"></i>`;
  }

  const barNo = Math.floor(now) + 1;
  const beat = Math.round((now % 1) * 4) + 1;
  const pct = Math.round(zoom * 100);
  const mini = SONG.sections.map((s) => `<i style="left:${(s.s / total) * 100}%"></i>`).join("");
  el.innerHTML = `
    <div class="tl-head">
      <span class="k">Song · ${SONG.title}</span>
      <span class="t">${SONG.sections[SONG.nowSection].n}</span>
      <span class="p">Bar ${barNo}.${beat} of ${total}</span>
    </div>
    <div class="tl-view">
      ${secs}
      <div class="tl-ticks">${ticks}</div>
      <div class="tl-wash" style="width:${Math.max(0, x(now))}%"></div>
      <div class="tl-past" style="width:${Math.max(0, x(now))}%"></div>
      <div class="tl-mark" style="left:${x(now)}%"></div>
    </div>
    <div class="tl-side">
      <div class="zoom">${[10, 50, 100].map((z) => `<span class="${z === pct ? "on" : ""}">${z} %</span>`).join("")}</div>
      <div class="mini">${mini}<span class="win" style="left:${(start / total) * 100}%;width:${zoom * 100}%"></span><span class="dot" style="left:${(now / total) * 100}%"></span></div>
      <span class="hint">+ / − zoom · click a section</span>
    </div>`;
}

document.querySelectorAll(".tl").forEach(renderTimeline);
