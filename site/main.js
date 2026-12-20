// T-50 Control site: light-bar effects demo, mouse button tester, latest-release link.
"use strict";

const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

// ---------------------------------------------------------------- light bar
// The bar in img/t50-mouse.svg: a cubic from (132,180) to (147,388) in a view box
// of 36,14 256x428. LEDs are spaced along it; the canvas covers the drawing.
const VIEW = { x: 36, y: 14, w: 256, h: 428 };
const BAR = [[132, 180], [134, 262], [140, 330], [147, 388]];
const LEDS = 22;

function bezier(t) {
  const u = 1 - t;
  const k = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
  return [0, 1].map((i) => k.reduce((s, c, j) => s + c * BAR[j][i], 0));
}

function hsv(h, s, v) {
  const f = (n) => {
    const k = (n + h * 6) % 6;
    return v - v * s * Math.max(0, Math.min(k, 4 - k, 1));
  };
  return [f(5), f(3), f(1)].map((x) => Math.round(x * 255));
}

function hexRgb(hex) {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

// One colour per LED for effect `fx` at time `t` (seconds), in the spirit of the app's
// effects (t50-proto effects.rs), with a simulated load for "CPU load".
function frame(fx, t, speed, colour, state) {
  const out = [];
  const rate = 0.05 + speed * 0.06;          // turns per second
  for (let i = 0; i < LEDS; i++) {
    const p = i / (LEDS - 1);                // 0 = top, 1 = bottom
    let c = [0, 0, 0];
    switch (fx) {
      case "rainbow": c = hsv((p * 0.85 + t * rate) % 1, 1, 1); break;
      case "breathe": { const k = 0.5 - 0.5 * Math.cos(t * rate * Math.PI * 2); c = colour.map((x) => x * (0.08 + 0.92 * k)); break; }
      case "cycle": c = hsv((t * rate * 0.6) % 1, 1, 1); break;
      case "strobe": c = (t * rate * 6) % 1 < 0.3 ? colour : [0, 0, 0]; break;
      case "chase": {
        const head = (t * rate * 1.6) % 1.4 - 0.2;
        const d = head - p;
        const k = d >= 0 && d < 0.35 ? 1 - d / 0.35 : 0;
        c = colour.map((x) => x * k * k);
        break;
      }
      case "cpu": {
        const lit = 1 - p <= state.load;
        c = lit ? hsv(0.33 * (1 - (1 - p)), 1, 1) : [10, 12, 14];
        break;
      }
    }
    out.push(c);
  }
  return out;
}

function lightBar() {
  const canvas = document.getElementById("bar");
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  const fxGroup = document.getElementById("fx");
  const speed = document.getElementById("speed");
  const bright = document.getElementById("bright");
  const colour = document.getElementById("colour");
  const colourCtl = document.getElementById("colourCtl");
  const state = { fx: "rainbow", load: 0.4, target: 0.4, nextLoad: 0 };
  let raf = 0;
  const start = performance.now();

  function draw(now) {
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (!w || !h) return;
    if (canvas.width !== Math.round(w * dpr)) { canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr); }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const sx = w / VIEW.w, sy = h / VIEW.h;
    const at = (x, y) => [(x - VIEW.x) * sx, (y - VIEW.y) * sy];
    const t = reduceMotion.matches ? 1.2 : (now - start) / 1000;

    if (state.fx === "cpu" && now > state.nextLoad) {
      state.target = Math.min(0.95, Math.max(0.08, state.target + (Math.random() - 0.45) * 0.4));
      state.nextLoad = now + 600;
    }
    state.load += (state.target - state.load) * 0.08;

    const k = Number(bright.value) / 7;
    const cols = frame(state.fx, t, Number(speed.value), hexRgb(colour.value), state).map((c) => c.map((x) => Math.round(x * k)));

    // Cover the drawing's static rainbow, then draw each LED with a glow.
    ctx.lineCap = "round";
    ctx.strokeStyle = "#0b0c0e";
    ctx.lineWidth = 7 * sx;
    ctx.beginPath();
    const p0 = at(...BAR[0]); ctx.moveTo(...p0);
    ctx.bezierCurveTo(...at(...BAR[1]), ...at(...BAR[2]), ...at(...BAR[3]));
    ctx.stroke();
    for (let i = 0; i < LEDS; i++) {
      const [x0, y0] = at(...bezier(i / LEDS));
      const [x1, y1] = at(...bezier((i + 0.78) / LEDS));
      const [r, g, b] = cols[i];
      ctx.strokeStyle = `rgb(${r},${g},${b})`;
      ctx.shadowColor = `rgba(${r},${g},${b},0.9)`;
      ctx.shadowBlur = 10 * sx;
      ctx.lineWidth = 5 * sx;
      ctx.beginPath(); ctx.moveTo(x0, y0); ctx.lineTo(x1, y1); ctx.stroke();
    }
    ctx.shadowBlur = 0;
    if (!reduceMotion.matches) raf = requestAnimationFrame(draw);
  }

  function restart() {
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(draw);
  }

  fxGroup.addEventListener("click", (e) => {
    const b = e.target.closest("button[data-fx]");
    if (!b) return;
    state.fx = b.dataset.fx;
    fxGroup.querySelectorAll("button").forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
    const usesColour = ["breathe", "strobe", "chase"].includes(state.fx);
    colourCtl.classList.toggle("off", !usesColour);
    colour.disabled = !usesColour;
    restart();
  });
  const labels = () => {
    document.getElementById("speedOut").textContent = speed.value;
    document.getElementById("brightOut").textContent = bright.value;
    restart();
  };
  [speed, bright, colour].forEach((el) => el.addEventListener("input", labels));
  colourCtl.classList.add("off");
  colour.disabled = true;
  reduceMotion.addEventListener("change", restart);
  window.addEventListener("resize", restart);
  const img = canvas.previousElementSibling;
  if (img && !img.complete) img.addEventListener("load", restart);
  labels();
}

// ---------------------------------------------------------------- button tester
function buttonTester(isActive) {
  const pad = document.getElementById("pad");
  if (!pad) return;
  const counts = {};
  const clicks = [];
  const light = (key, on) => {
    const li = document.querySelector(`.btns li[data-b="${key}"]`);
    if (li) li.classList.toggle("on", on);
  };
  const bump = (key) => {
    counts[key] = (counts[key] || 0) + 1;
    const out = document.getElementById("b" + key);
    if (out) out.textContent = String(counts[key]);
  };
  const cps = () => {
    const now = performance.now();
    while (clicks.length && now - clicks[0] > 1000) clicks.shift();
    document.getElementById("bcps").textContent = String(clicks.length);
  };

  pad.addEventListener("pointerdown", (e) => {
    if (!isActive() || e.pointerType !== "mouse") return;
    e.preventDefault();
    pad.classList.add("hit");
    light(e.button, true);
    bump(e.button);
    clicks.push(performance.now());
    cps();
  });
  const up = (e) => {
    if (e.pointerType && e.pointerType !== "mouse") return;
    light(e.button, false);
    pad.classList.remove("hit");
    if (e.button === 3 || e.button === 4) e.preventDefault();   // keep Back / Forward from leaving the page
  };
  pad.addEventListener("pointerup", up);
  pad.addEventListener("mouseup", (e) => { if (e.button === 3 || e.button === 4) e.preventDefault(); });
  pad.addEventListener("auxclick", (e) => e.preventDefault());
  pad.addEventListener("contextmenu", (e) => e.preventDefault());
  pad.addEventListener("pointerleave", () => {
    document.querySelectorAll(".btns li.on").forEach((li) => li.classList.remove("on"));
    pad.classList.remove("hit");
  });
  let wheelOff = 0;
  pad.addEventListener("wheel", (e) => {
    if (!isActive()) return;
    e.preventDefault();
    const key = e.deltaY < 0 ? "up" : "down";
    bump(key);
    light(key, true);
    clearTimeout(wheelOff);
    wheelOff = setTimeout(() => { light("up", false); light("down", false); }, 140);
  }, { passive: false });
  setInterval(cps, 250);
}

// ---------------------------------------------------------------- tabs
function demoTabs() {
  const tabs = [...document.querySelectorAll('.tabs [role="tab"]')];
  if (!tabs.length) return;
  let testing = false;
  buttonTester(() => testing);
  const select = (tab) => {
    tabs.forEach((t) => {
      const on = t === tab;
      t.setAttribute("aria-selected", String(on));
      t.tabIndex = on ? 0 : -1;
      document.getElementById(t.getAttribute("aria-controls")).hidden = !on;
    });
    testing = tab.id === "tab-btn";
    if (!testing) window.dispatchEvent(new Event("resize"));   // redraw the light bar at its size
  };
  tabs.forEach((t, i) => {
    t.addEventListener("click", () => select(t));
    t.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      const next = tabs[(i + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length];
      select(next); next.focus(); e.preventDefault();
    });
  });
}

// ---------------------------------------------------------------- downloads
// Point every Download link at the newest release's zip and show its version and size.
async function latestRelease() {
  const links = document.querySelectorAll(".js-download");
  const meta = document.querySelector(".js-release-meta");
  try {
    const res = await fetch("https://api.github.com/repos/ripDZL/T-50-Control/releases/latest", {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!res.ok) return;
    const rel = await res.json();
    const zip = (rel.assets || []).find((a) => a.name.endsWith(".zip"));
    if (!zip) return;
    links.forEach((a) => { a.href = zip.browser_download_url; });
    const mb = (zip.size / (1024 * 1024)).toFixed(1);
    const version = String(rel.tag_name || "").replace(/^v/, "");
    if (meta) meta.textContent = "Version " + version + ", portable zip, " + mb + " MB. Windows 10 and 11.";
  } catch (_) {
    // Offline or rate-limited: links keep pointing at the releases page.
  }
}

lightBar();
demoTabs();
latestRelease();
