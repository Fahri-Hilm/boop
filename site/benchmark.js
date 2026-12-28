(() => {
  "use strict";

  const section = document.getElementById("benchmark");
  if (!section) return;
  const root = section.querySelector("[data-benchmark-root]");
  if (!root) return;
  const data = window.BOOP_BENCHMARK;
  if (!data || !Array.isArray(data.scenarios) || !data.scenarios.length) return;

  const motionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  const reduced = () => motionQuery.matches;

  const el = (tag, attrs = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs)) {
      if (value === null || value === undefined || value === false) continue;
      if (key === "class") node.className = value;
      else if (key === "text") node.textContent = value;
      else node.setAttribute(key, value === true ? "" : String(value));
    }
    for (const child of children.flat()) {
      if (child !== null && child !== undefined && child !== false) node.append(child);
    }
    return node;
  };

  const pct = (v) => {
    if (!v) return "0%";
    if (v >= 10) return `${v.toFixed(1)}%`;
    if (v >= 0.1) return `${v.toFixed(2)}%`;
    const digits = Math.min(6, Math.max(3, 1 - Math.floor(Math.log10(v))));
    return `${v.toFixed(digits)}%`;
  };
  const corePct = (v) => (v >= 0.01 || !v ? `${(v || 0).toFixed(2)}%` : pct(v));
  const totalPct = (v) => (v >= 0.001 || !v ? `${(v || 0).toFixed(3)}%` : pct(v));
  const mb = (v) => `${v.toFixed(1)} MB`;

  const scenarios = data.scenarios;
  const machine = data.machine;
  const baseline = scenarios.find((s) => s.id === data.baseline) || scenarios[0];

  const metrics = [
    {
      id: "cpuCore",
      label: "CPU core",
      title: "CPU use as a share of one core",
      help: "How much of a single processor thread boop uses. 100% would keep one thread fully busy.",
      format: corePct,
    },
    {
      id: "cpuTotal",
      label: "CPU total",
      title: `CPU use as a share of all ${machine.threads} threads`,
      help: "The same work spread across every thread of the test machine. This is close to what Task Manager shows.",
      format: totalPct,
    },
    {
      id: "ram",
      label: "RAM",
      title: "Memory in use (working set)",
      help: "The memory boop currently has loaded in RAM, including shared Windows libraries.",
      format: mb,
    },
  ];

  const state = { metric: metrics[0], scenario: baseline, ramGb: 16, threads: machine.threads, shown: false };

  // A single-choice group that follows the radio button keyboard pattern.
  const radioGroup = (group, buttons, onSelect) => {
    group.setAttribute("role", "radiogroup");
    const select = (index, focus) => {
      buttons.forEach((b, i) => {
        b.setAttribute("aria-checked", String(i === index));
        b.tabIndex = i === index ? 0 : -1;
      });
      if (focus) buttons[index].focus();
      onSelect(index);
    };
    buttons.forEach((b, i) => {
      b.type = "button";
      b.setAttribute("role", "radio");
      b.addEventListener("click", () => select(i, false));
      b.addEventListener("keydown", (e) => {
        const last = buttons.length - 1;
        const next = {
          ArrowRight: i === last ? 0 : i + 1,
          ArrowDown: i === last ? 0 : i + 1,
          ArrowLeft: i === 0 ? last : i - 1,
          ArrowUp: i === 0 ? last : i - 1,
          Home: 0,
          End: last,
        }[e.key];
        if (next === undefined) return;
        e.preventDefault();
        select(next, true);
      });
    });
    return select;
  };

  // Headline cards.
  const cards = [
    [corePct(baseline.cpuCore), "of one CPU core while idle"],
    [totalPct(baseline.cpuTotal), "of total CPU while idle"],
    [mb(baseline.ram), "of RAM while idle"],
    [mb(data.executable.sizeMb), "executable size"],
  ].map(([value, label]) =>
    el("li", { class: "bm-card" }, el("b", { text: value }), el("span", { text: label })));
  const cardList = el("ul", { class: "bm-cards", "aria-label": "Headline results" }, cards);

  // Metric switcher.
  const metricButtons = metrics.map((m) => el("button", { class: "bm-seg", text: m.label }));
  const metricGroup = el("div", { class: "bm-segs", "aria-labelledby": "bm-metric-label" }, metricButtons);
  const chartTitle = el("h3", { id: "bm-chart-title" });
  const chartHelp = el("p", { class: "bm-help", id: "bm-chart-help" });

  // Bars.
  const rows = scenarios.map((s) => {
    const fill = el("span", { class: "bm-fill" });
    const value = el("span", { class: "bm-value" });
    const button = el("button", { class: "bm-row", "data-scenario": s.id },
      el("span", { class: "bm-name", text: s.name }),
      el("span", { class: "bm-track", "aria-hidden": "true" }, fill),
      value);
    return { s, button, fill, value };
  });
  const rowButtons = rows.map((r) => r.button);
  const bars = el("div", { class: "bm-bars", "aria-labelledby": "bm-chart-title", "aria-describedby": "bm-chart-help bm-keys" }, rowButtons);

  const chartPanel = el("div", { class: "bm-panel bm-chart" },
    el("div", { class: "bm-toolbar" },
      el("span", { class: "bm-label", id: "bm-metric-label", text: "Show" }),
      metricGroup),
    chartTitle,
    chartHelp,
    bars,
    el("p", { class: "bm-hint", id: "bm-keys", text: "Select a scenario for details. Use the arrow keys to move between scenarios. Shorter bars are better." }));

  // Detail panel.
  const detailName = el("h3", { id: "bm-detail-title" });
  const detailText = el("p", { class: "bm-detail-text" });
  const detailCompare = el("p", { class: "bm-compare-note" });
  const statList = el("dl", { class: "bm-stats" });
  const stats = [
    ["cpuCore", "CPU, one core", corePct],
    ["cpuTotal", "CPU, total", totalPct],
    ["ram", "Working set", mb],
    ["privateRam", "Private memory", mb],
  ].map(([key, label, format]) => {
    const dd = el("dd");
    const wrap = el("div", { "data-key": key }, el("dt", { text: label }), dd);
    statList.append(wrap);
    return { key, format, dd, wrap };
  });
  const detail = el("div", { class: "bm-panel bm-detail", role: "region", "aria-labelledby": "bm-detail-title" },
    el("p", { class: "bm-label", text: "Selected scenario" }),
    el("div", { "aria-live": "polite", "aria-atomic": "true" }, detailName, detailText, detailCompare),
    statList,
    el("p", { class: "bm-hint", text: "Working set is the memory loaded in RAM right now. Private memory is the part reserved for boop alone." }));

  // Hardware comparison.
  const options = (values, current) => [...new Set([...values, current])].sort((a, b) => a - b);
  const ramDefault = machine.ramGb || 16;
  state.ramGb = ramDefault;
  const makeSelect = (id, label, values, current, unit) => {
    const select = el("select", { id }, values.map((v) =>
      el("option", { value: v, selected: v === current, text: `${v} ${unit}${v === current ? " (test machine)" : ""}` })));
    return { select, field: el("div", { class: "bm-field" }, el("label", { for: id, text: label }), select) };
  };
  const ramPick = makeSelect("bm-ram", "Your RAM", options([4, 8, 16, 32, 64], ramDefault), ramDefault, "GB");
  const cpuPick = makeSelect("bm-threads", "Your CPU threads", options([2, 4, 6, 8, 12, 16, 24, 32], machine.threads), machine.threads, "threads");

  const shareBlock = (title) => {
    const value = el("b", { class: "bm-share-value" });
    const fill = el("span", { class: "bm-share-fill" });
    const note = el("p", { class: "bm-share-note" });
    const block = el("div", { class: "bm-share" },
      el("span", { class: "bm-label", text: title }),
      value,
      el("span", { class: "bm-share-track", "aria-hidden": "true" }, fill),
      note);
    return { block, value, fill, note };
  };
  const ramShare = shareBlock("Share of your RAM");
  const cpuShare = shareBlock("Share of your total CPU");
  const compareFor = el("p", { class: "bm-help" });
  const compare = el("div", { class: "bm-panel bm-compare", role: "region", "aria-labelledby": "bm-compare-title" },
    el("div", { class: "bm-compare-head" },
      el("div", {}, el("h3", { id: "bm-compare-title", text: "On your PC" }), compareFor),
      el("div", { class: "bm-fields" }, ramPick.field, cpuPick.field)),
    el("div", { class: "bm-shares", "aria-live": "polite", "aria-atomic": "true" }, ramShare.block, cpuShare.block),
    el("p", { class: "bm-hint", text: "Each bar represents 100% of that resource. The CPU estimate assumes each thread is about as fast as one on the test machine." }));

  const meta = el("p", { class: "bm-meta" },
    `Measured ${data.dateLabel || data.date} on ${machine.cpu} with ${machine.threads} threads and ${machine.ramGb} GB RAM, ` +
    `running ${machine.os}. Overlay size ${data.overlaySize} px, ${data.durationSeconds} seconds per scenario. `,
    data.reportUrl ? el("a", { href: data.reportUrl, text: "Read the full report" }) : null);

  const niceMax = (v) => {
    if (v <= 0) return 1;
    const exp = 10 ** Math.floor(Math.log10(v));
    const step = [1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10].find((n) => v <= n * exp) || 10;
    return step * exp;
  };

  const renderBars = () => {
    const m = state.metric;
    const max = niceMax(Math.max(...scenarios.map((s) => s[m.id])));
    chartTitle.textContent = m.title;
    chartHelp.textContent = m.help;
    chartPanel.dataset.metric = m.id;
    for (const r of rows) {
      const v = r.s[m.id];
      r.value.textContent = m.format(v);
      r.button.setAttribute("aria-label", `${r.s.name}: ${m.format(v)}`);
      const width = state.shown ? Math.max(v > 0 ? 1.5 : 0, (v / max) * 100) : 0;
      r.fill.style.width = `${width}%`;
    }
    for (const st of stats) st.wrap.classList.toggle("bm-active", st.key === m.id);
  };

  const describeChange = (s) => {
    const m = state.metric;
    const v = s[m.id];
    const base = baseline[m.id];
    const lead = m.id === "ram"
      ? `It uses ${mb(v)} of RAM.`
      : m.id === "cpuCore"
        ? `It keeps one CPU core busy for about ${(v * 10).toFixed(1)} milliseconds of every second.`
        : `It uses ${totalPct(v)} of the test machine's total CPU.`;
    if (s === baseline) return `${lead} This is the baseline the other scenarios are compared with.`;
    if (!base) return lead;
    const change = (v - base) / base;
    if (Math.abs(change) < 0.05) return `${lead} That is about the same as ${baseline.name.toLowerCase()}.`;
    if (change > 0) return `${lead} That is ${(v / base).toFixed(1)}× the ${baseline.name.toLowerCase()} value.`;
    return `${lead} That is ${Math.round(-change * 100)}% less than ${baseline.name.toLowerCase()}.`;
  };

  const renderShare = (block, share, note, format = pct) => {
    block.value.textContent = format(share);
    block.fill.style.width = `${Math.min(100, share)}%`;
    block.note.textContent = note;
  };

  const renderCompare = () => {
    const s = state.scenario;
    compareFor.textContent = `See how much of your hardware the "${s.name}" scenario would use.`;
    const ramPct = (s.ram / (state.ramGb * 1024)) * 100;
    const copies = s.ram > 0 ? Math.floor((state.ramGb * 1024) / s.ram) : 0;
    renderShare(ramShare, ramPct, `${mb(s.ram)} out of ${state.ramGb} GB. About ${copies.toLocaleString("en-US")} copies would fit.`);
    const cpuPct = s.cpuCore / state.threads;
    renderShare(cpuShare, cpuPct, `${corePct(s.cpuCore)} of one core, spread across ${state.threads} threads.`, totalPct);
  };

  const renderDetail = () => {
    const s = state.scenario;
    detailName.textContent = s.name;
    detailText.textContent = s.detail || s.short;
    detailCompare.textContent = describeChange(s);
    for (const st of stats) st.dd.textContent = st.format(s[st.key]);
    renderCompare();
  };

  const selectMetric = radioGroup(metricGroup, metricButtons, (i) => {
    state.metric = metrics[i];
    renderBars();
    detailCompare.textContent = describeChange(state.scenario);
  });
  const selectScenario = radioGroup(bars, rowButtons, (i) => {
    state.scenario = scenarios[i];
    renderDetail();
  });

  ramPick.select.addEventListener("change", () => { state.ramGb = Number(ramPick.select.value); renderCompare(); });
  cpuPick.select.addEventListener("change", () => { state.threads = Number(cpuPick.select.value); renderCompare(); });

  // Keep keyboard use inside the explorer from driving the character demo.
  section.addEventListener("keydown", (e) => {
    if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key !== "Tab") e.stopPropagation();
  });

  root.replaceChildren(cardList, el("div", { class: "bm-layout" }, chartPanel, detail), compare, meta);
  selectScenario(scenarios.indexOf(baseline), false);
  selectMetric(0, false);

  const reveal = () => {
    if (state.shown) return;
    state.shown = true;
    renderBars();
  };
  if (reduced() || !("IntersectionObserver" in window)) {
    reveal();
  } else {
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        io.disconnect();
        requestAnimationFrame(reveal);
      }
    }, { threshold: 0, rootMargin: "0px 0px -40px 0px" });
    io.observe(bars);
    section.addEventListener("focusin", reveal, { once: true });
  }
})();
