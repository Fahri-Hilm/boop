(() => {
  const $ = (s) => document.querySelector(s);
  const $$ = (s) => [...document.querySelectorAll(s)];

  const KEYS = ["w", "a", "s", "d", "space", "shift", "left", "right"];
  const LAYERS = [
    "body", "eyes_open", "eyes_half", "eyes_closed", "mouth_0", "mouth_1", "mouth_2", "mouth_3", "sleep",
    "desk", "keyboard", "mouse", "hand_keyboard", "hand_keyboard_press", "hand_mouse",
    "finger_a", "finger_a_press", "finger_ws", "finger_ws_press", "finger_s_press", "finger_d", "finger_d_press",
    "finger_space", "finger_space_press", "finger_shift", "finger_shift_press",
    "finger_left", "finger_left_press", "finger_right", "finger_right_press",
    "key_w_lit", "key_a_lit", "key_s_lit", "key_d_lit", "key_space_lit", "key_shift_lit",
    "mouse_left_lit", "mouse_right_lit",
  ];
  const img = {};
  const load = (n) => new Promise((res) => {
    const i = new Image();
    i.onload = i.onerror = () => res();
    i.src = `layers/${n}.png`;
    img[n] = i;
  });

  const lit = (k) => (k === "left" || k === "right" ? `mouse_${k}_lit` : `key_${k}_lit`);

  function drawCharacter(ctx, p) {
    const d = (n, x = 0, y = 0) => ctx.drawImage(img[n], x, y);
    const on = (k) => !!p.keys[k];
    const pick = (n, down) => (down ? `${n}_press` : n);
    if (p.sleep) d("sleep", 0, p.breath);
    else {
      d("body", 0, p.breath);
      d(`eyes_${p.eyes}`, 0, p.breath);
      d(`mouth_${p.mouth}`, 0, p.breath);
    }
    d("desk");
    d("keyboard");
    d("mouse", p.mx, p.my);
    for (const k of KEYS) {
      const g = p.glow[k] || 0;
      if (g <= 0) continue;
      ctx.globalAlpha = Math.min(1, g * 1.6);
      const m = k === "left" || k === "right";
      d(lit(k), m ? p.mx : 0, m ? p.my : 0);
      ctx.globalAlpha = 1;
    }
    d(pick("hand_keyboard", p.typing));
    d(pick("finger_a", p.typing || on("a")));
    d(on("w") ? "finger_ws_press" : on("s") || p.typing ? "finger_s_press" : "finger_ws");
    d(pick("finger_d", p.typing || on("d")));
    d(pick("finger_space", on("space")));
    d(pick("finger_shift", p.typing || on("shift")));
    d("hand_mouse", p.mx, p.my);
    d(pick("finger_left", on("left")), p.mx, p.my);
    d(pick("finger_right", on("right")), p.mx, p.my);
  }

  // ------------------------------------------------------------ live demo
  const canvas = $("#character");
  const ctx = canvas.getContext("2d");
  const held = {};
  const minUntil = {};
  const glow = {};
  const s = {
    last: performance.now(), typingUntil: 0, tx: 0, ty: 0, mx: 0, my: 0,
    blinkAt: performance.now() + 2000, sleep: false, talk: false, auto: false, level: 0, mic: null,
  };
  const wake = () => {
    s.last = performance.now();
    if (s.sleep) setSleep(false);
  };
  let sleepGrace = 0;
  const press = (k) => {
    wake();
    held[k] = true;
    minUntil[k] = performance.now() + 120;
    glow[k] = 1;
  };
  const release = (k) => { held[k] = false; };

  const padButtons = $$("[data-key]");
  for (const b of padButtons) {
    const k = b.dataset.key;
    b.addEventListener("pointerdown", (e) => { e.preventDefault(); b.setPointerCapture(e.pointerId); press(k); });
    b.addEventListener("pointerup", () => release(k));
    b.addEventListener("pointercancel", () => release(k));
    b.addEventListener("keydown", (e) => { if (e.key === "Enter" && !e.repeat) press(k); });
    b.addEventListener("keyup", (e) => { if (e.key === "Enter") release(k); });
  }

  const codeMap = { KeyW: "w", KeyA: "a", KeyS: "s", KeyD: "d", Space: "space", ShiftLeft: "shift", ShiftRight: "shift" };
  const demoVisible = () => $("#stage").getBoundingClientRect().bottom > 120;
  addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const k = codeMap[e.code];
    if (k) {
      if (k === "space" && demoVisible() && !e.target.closest("input, summary, a")) e.preventDefault();
      if (!e.repeat) press(k);
    } else if (e.key.length === 1 || e.key === "Enter" || e.key === "Backspace") {
      wake();
      s.typingUntil = performance.now() + 110;
    }
  });
  addEventListener("keyup", (e) => { const k = codeMap[e.code]; if (k) release(k); });
  addEventListener("blur", () => KEYS.forEach(release));

  addEventListener("pointermove", (e) => {
    if (!e.movementX && !e.movementY) return;
    s.tx = Math.max(-12, Math.min(12, s.tx + e.movementX * 0.6));
    s.ty = Math.max(-12, Math.min(12, s.ty + e.movementY * 0.6));
    if (Math.abs(e.movementX) + Math.abs(e.movementY) > 3 && performance.now() > sleepGrace) {
      if (!s.sleep || e.target === canvas) wake();
    }
  });
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener("pointerdown", (e) => press(e.button === 2 ? "right" : "left"));
  addEventListener("pointerup", (e) => release(e.button === 2 ? "right" : "left"));

  for (const b of $$(".bgs button")) {
    b.addEventListener("click", () => {
      $("#stage").dataset.bg = b.dataset.bg;
      $$(".bgs button").forEach((o) => o.classList.toggle("on", o === b));
    });
  }

  const toggle = (id, fn) => $(id).addEventListener("click", fn);
  function setSleep(v) {
    s.sleep = v;
    $("#sleep").classList.toggle("on", v);
    $("#sleep").textContent = v ? "Wake up" : "Put to sleep";
    if (v) sleepGrace = performance.now() + 800;
    else s.last = performance.now();
  }
  toggle("#sleep", () => setSleep(!s.sleep));
  toggle("#talk", () => {
    s.talk = !s.talk;
    $("#talk").classList.toggle("on", s.talk);
    if (s.talk) wake();
  });
  toggle("#auto", () => {
    s.auto = !s.auto;
    $("#auto").classList.toggle("on", s.auto);
    if (s.auto) wake(); else KEYS.forEach(release);
  });
  toggle("#mic", async () => {
    const note = $("#mic-note");
    if (s.mic) {
      s.mic.stream.getTracks().forEach((t) => t.stop());
      s.mic.ac.close();
      s.mic = null;
      $("#mic").classList.remove("on");
      note.textContent = "The microphone is only used in this browser to move the mouth.";
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const ac = new AudioContext();
      const an = ac.createAnalyser();
      an.fftSize = 512;
      ac.createMediaStreamSource(stream).connect(an);
      s.mic = { stream, ac, an, buf: new Float32Array(an.fftSize) };
      $("#mic").classList.add("on");
      note.textContent = "Listening. Say something to move the mouth.";
      wake();
    } catch {
      note.textContent = "Microphone access was blocked. Try the talk demo instead.";
    }
  });

  const autoSeq = [["w"], ["w", "shift"], ["w", "a"], ["left"], ["d"], ["space"], ["s", "right"], []];
  let autoStep = -1;
  let prev = performance.now();
  let stateText = "";
  let onScreen = true;
  new IntersectionObserver(([e]) => { onScreen = e.isIntersecting; }).observe(canvas);

  function frame(now) {
    const dt = Math.min(0.05, (now - prev) / 1000);
    prev = now;
    const t = now / 1000;

    if (s.auto) {
      const step = Math.floor(t * 2.5);
      if (step !== autoStep) {
        autoStep = step;
        KEYS.forEach(release);
        autoSeq[step % autoSeq.length].forEach(press);
      }
      s.tx = Math.sin(t * 2) * 10;
      s.ty = Math.cos(t * 1.4) * 5;
    }

    let target = 0;
    if (s.mic) {
      s.mic.an.getFloatTimeDomainData(s.mic.buf);
      let sum = 0;
      for (const v of s.mic.buf) sum += v * v;
      const rms = Math.sqrt(sum / s.mic.buf.length);
      target = Math.max(0, Math.min(1, (rms - 0.015) * 8));
      if (target > 0.1) wake();
    } else if (s.talk) {
      target = Math.max(0, Math.min(1, 0.5 + 0.35 * Math.sin(t * 11) + 0.25 * Math.sin(t * 4.3)));
      s.last = now;
    }
    s.level += (target - s.level) * Math.min(1, dt * 18);
    $("#meter").style.width = `${s.level * 100}%`;

    const keys = {};
    let any = false;
    for (const k of KEYS) {
      keys[k] = held[k] || now < (minUntil[k] || 0);
      if (keys[k]) any = true;
      glow[k] = keys[k] ? Math.max(0.6, (glow[k] || 0) - dt * 3) : Math.max(0, (glow[k] || 0) - dt * 3.5);
    }
    for (const b of padButtons) b.classList.toggle("on", keys[b.dataset.key]);

    s.tx *= Math.exp(-dt * 3);
    s.ty *= Math.exp(-dt * 3);
    s.mx += (s.tx - s.mx) * Math.min(1, dt * 14);
    s.my += (s.ty - s.my) * Math.min(1, dt * 14);

    const idle = (now - s.last) / 1000;
    if (!s.sleep && idle > 20) setSleep(true);
    let eyes = idle > 12 ? "half" : "open";
    if (now > s.blinkAt) {
      eyes = "closed";
      if (now > s.blinkAt + 130) s.blinkAt = now + 2000 + Math.random() * 3500;
    }
    const mouth = s.level < 0.08 ? 0 : s.level < 0.35 ? 1 : s.level < 0.7 ? 2 : 3;
    const typing = now < s.typingUntil;

    const state = s.sleep ? "Sleeping" : eyes === "half" ? "Drowsy" : mouth ? "Talking"
      : keys.left || keys.right ? "Clicking" : any || typing ? "Typing"
      : Math.abs(s.mx) + Math.abs(s.my) > 2 ? "Moving mouse" : "Idle";
    if (state !== stateText) { stateText = state; $("#state").textContent = state; }

    if (onScreen) {
      ctx.clearRect(0, 0, 1024, 1024);
      drawCharacter(ctx, { keys, glow, typing, sleep: s.sleep, eyes, mouth, mx: s.mx, my: s.my, breath: Math.sin(t * 1.8) * 3 });
    }
    requestAnimationFrame(frame);
  }

  // ------------------------------------------------------------ finger zoom
  const zc = $("#zoom").getContext("2d");
  const off = document.createElement("canvas");
  off.width = off.height = 1024;
  const oc = off.getContext("2d");
  const cards = $$("[data-show]");
  let shown = 0;
  let pinned = false;
  function showFinger(i) {
    shown = i;
    const k = cards[i].dataset.show;
    cards.forEach((c, j) => c.classList.toggle("on", j === i));
    oc.clearRect(0, 0, 1024, 1024);
    drawCharacter(oc, { keys: { [k]: true }, glow: { [k]: 1 }, typing: false, sleep: false, eyes: "open", mouth: 0, mx: 0, my: 0, breath: 0 });
    zc.clearRect(0, 0, 800, 290);
    zc.drawImage(off, 110, 720, 800, 290, 0, 0, 800, 290);
  }
  cards.forEach((c, i) => {
    const pickCard = () => { pinned = true; showFinger(i); };
    c.addEventListener("pointerenter", pickCard);
    c.addEventListener("focus", pickCard);
    c.addEventListener("click", () => { locked = true; pickCard(); });
  });
  let locked = false;
  $("#fingers").addEventListener("pointerleave", () => { pinned = locked; });
  setInterval(() => { if (!pinned && ready) showFinger((shown + 1) % cards.length); }, 1400);

  // ------------------------------------------------------------ layer stack
  const groups = [
    ["Body", ["body"]], ["Eyes", ["eyes_open"]], ["Mouth", ["mouth_2"]], ["Desk", ["desk"]],
    ["Keyboard", ["keyboard"]], ["Mouse", ["mouse"]],
    ["Keyboard hand", ["hand_keyboard", "finger_a", "finger_ws", "finger_d", "finger_space", "finger_shift"]],
    ["Mouse hand", ["hand_mouse", "finger_left", "finger_right"]],
  ];
  const stack = $("#stack");
  const planes = [];
  function buildStack() {
    for (const [name, parts] of groups) {
      const c = document.createElement("canvas");
      c.width = c.height = 512;
      const g = c.getContext("2d");
      parts.forEach((p) => g.drawImage(img[p], 0, 0, 512, 512));
      stack.appendChild(c);
      planes.push(c);
      const b = document.createElement("button");
      b.className = "chip on";
      b.textContent = name;
      b.addEventListener("click", () => { b.classList.toggle("on"); c.classList.toggle("off"); });
      $("#layer-list").appendChild(b);
    }
    layoutStack();
  }
  function layoutStack() {
    const gap = $("#explode").value * 0.6;
    planes.forEach((p, i) => { p.style.transform = `translateZ(${(i - planes.length / 2) * gap}px)`; });
  }
  $("#explode").addEventListener("input", layoutStack);
  $(".stack-view").addEventListener("pointermove", (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    stack.style.setProperty("--rz", `${-35 + ((e.clientX - r.left) / r.width - 0.5) * 40}deg`);
    stack.style.setProperty("--rx", `${55 + ((e.clientY - r.top) / r.height - 0.5) * -20}deg`);
  });

  // ------------------------------------------------------------ storyboard
  const story = [
    ["idle", "Idle", "The character sits at the desk, breathes slowly, and blinks at random."],
    ["typing", "Typing", "Every keystroke presses the keyboard. WASD, Space, and Shift each move their own finger and light up their key."],
    ["mouse", "Mouse", "The hand and mouse slide with your pointer. Left and right clicks press separate fingers."],
    ["talking", "Talking", "Four mouth levels follow your microphone volume, while a noise gate filters background noise."],
    ["sleep", "Sleeping", "After a while of inactivity the eyes grow heavy and the character dozes off."],
    ["wake", "Waking", "Any keystroke, mouse movement, or sound wakes the character up right away."],
  ];
  const tabs = story.map(([id, title], i) => {
    const b = document.createElement("button");
    b.innerHTML = `<b>0${i + 1}</b>${title}`;
    b.addEventListener("click", () => showStory(i));
    $("#story-tabs").appendChild(b);
    return b;
  });
  function showStory(i) {
    const [id, title, text] = story[i];
    tabs.forEach((b, j) => b.classList.toggle("on", i === j));
    const im = $("#story-img");
    im.src = `images/story_${id}.png`;
    im.alt = title;
    im.style.animation = "none";
    void im.offsetWidth;
    im.style.animation = "";
    $("#story-title").textContent = title;
    $("#story-text").textContent = text;
  }
  showStory(0);

  for (const b of $$("#ui-tabs button")) {
    b.addEventListener("click", () => {
      $$("#ui-tabs button").forEach((o) => o.classList.toggle("on", o === b));
      $("#ui-shot").src = `images/ui_${b.dataset.ui}.png`;
    });
  }

  // ------------------------------------------------------------ roadmap
  const roadmap = [
    ["Released", "New in 0.4.0", [
      ["Characters and skins", "Nine characters, outfit skins, and custom character packs."],
      ["Livelier behavior", "Focus and sweat during intense play, plus yawns, stretches, and glances while idle."],
      ["Frames and backgrounds", "Branded borders and image, video, or live animated backgrounds."],
      ["Installer and updates", "An installer, start with Windows, in-app updates, and a new icon."],
    ]],
    ["Stage 1", "A livelier character", [
      ["Expressions and emotes", "Focused, surprised, happy, and annoyed faces, triggered by hotkeys or when you shout."],
      ["Eyes and head follow", "Eyes glance toward the mouse and the head tilts while typing or talking."],
      ["Extra game keys", "Ctrl, E, R, F, Q, and 1–4, with custom finger mapping."],
      ["Driving and gamepad", "Locked and in development. A steering wheel and a controller mode are planned."],
    ]],
    ["Stage 2", "Streaming", [
      ["Automatic game mode", "Recognize the running game by its window title and switch poses or settings."],
      ["Per-game profiles", "Position, size, and key mapping saved for each game."],
      ["OBS integration", "A local browser source for your scenes."],
      ["Live event reactions", "React to gifts, follows, and specific chat messages."],
    ]],
  ];
  $("#roadmap-list").innerHTML = roadmap.map(([stage, title, items]) =>
    `<article><small>${stage}</small><h3>${title}</h3>${items.map(([h, p], i) =>
      `<details${i === 0 ? " open" : ""}><summary>${h}</summary><p>${p}</p></details>`).join("")}</article>`).join("");

  // ------------------------------------------------------------ ambience
  for (const a of $$(".grid article")) {
    a.addEventListener("pointermove", (e) => {
      const r = a.getBoundingClientRect();
      a.style.setProperty("--x", `${e.clientX - r.left}px`);
      a.style.setProperty("--y", `${e.clientY - r.top}px`);
    });
  }
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      e.target.classList.add("in");
      io.unobserve(e.target);
      e.target.querySelectorAll("[data-count]").forEach((n) => {
        const end = +n.dataset.count, dec = +(n.dataset.dec || 0), t0 = performance.now();
        const tick = (now) => {
          const p = Math.min(1, (now - t0) / 1200);
          n.textContent = (end * (1 - Math.pow(1 - p, 3))).toFixed(dec);
          if (p < 1) requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
      });
    }
  }, { threshold: 0.12 });
  $$(".stats, .section, .cta").forEach((el) => { el.classList.add("reveal"); io.observe(el); });

  const dust = $("#dust");
  const dc = dust.getContext("2d");
  const motes = Array.from({ length: 60 }, () => ({ x: Math.random(), y: Math.random(), r: Math.random() * 1.8 + 0.4, v: Math.random() * 0.0004 + 0.0001 }));
  const size = () => { dust.width = innerWidth; dust.height = innerHeight; };
  size();
  addEventListener("resize", size);
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
    (function drift() {
      dc.clearRect(0, 0, dust.width, dust.height);
      dc.fillStyle = "rgba(255, 214, 96, .35)";
      for (const m of motes) {
        m.y -= m.v;
        if (m.y < 0) m.y = 1;
        dc.beginPath();
        dc.arc(m.x * dust.width, m.y * dust.height, m.r, 0, Math.PI * 2);
        dc.fill();
      }
      requestAnimationFrame(drift);
    })();
  }

  let ready = false;
  Promise.all(LAYERS.map(load)).then(() => {
    ready = true;
    $("#loading").hidden = true;
    showFinger(0);
    buildStack();
    requestAnimationFrame(frame);
  });
})();
