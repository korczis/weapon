/* weapon site logic: derived, data-driven. */
'use strict';

const KIND_COLORS = {
  just_recipe: '#6d28d9',
  cargo_bin: '#db2777',
  script: '#0ea5e9',
  mcp_server: '#059669',
  rhai_pipeline: '#d97706',
  plugin: '#7c3aed',
  exec: '#dc2626',
};
const KIND_LABELS = {
  just_recipe: 'just recipe',
  cargo_bin: 'cargo binary',
  script: 'script',
  mcp_server: 'MCP server',
  rhai_pipeline: 'Rhai pipeline',
  plugin: 'plugin',
  exec: 'exec',
};

let CAPS = [];

async function loadData() {
  try {
    const res = await fetch('data/capabilities.json', { cache: 'no-store' });
    if (res.ok) CAPS = await res.json();
  } catch (_e) { CAPS = []; }
  try {
    const b = await fetch('data/build.json', { cache: 'no-store' });
    if (b.ok) {
      const meta = await b.json();
      const el = document.getElementById('buildline');
      if (el) el.textContent = `Built from ${String(meta.commit || '').slice(0, 7)} · ${meta.built_at || ''}`;
    }
  } catch (_e) { /* optional */ }
  return CAPS;
}

function reduceMotion() {
  return window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/* ---- Alpine component ---- */
document.addEventListener('alpine:init', () => {
  window.Alpine.data('weapon', () => ({
    dark: true,
    open: false,
    total: '—',
    kindCount: '—',
    moduleCount: '—',
    init() {
      const stored = localStorage.getItem('weapon-theme');
      this.dark = stored ? stored === 'dark'
        : !(window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches);
      loadData().then((caps) => {
        this.total = caps.length;
        this.kindCount = new Set(caps.map((c) => c.kind)).size;
        this.moduleCount = new Set(caps.map((c) => c.module).filter(Boolean)).size
          + caps.filter((c) => c.kind === 'mcp_server').length;
        renderWhenReady(caps, () => this.dark);
      });
    },
    toggle() {
      this.dark = !this.dark;
      localStorage.setItem('weapon-theme', this.dark ? 'dark' : 'light');
    },
  }));
});

/* ---- Rendering (waits for deferred CDN libs) ---- */
function renderWhenReady(caps, isDark) {
  let tries = 0;
  const tick = () => {
    tries += 1;
    const ready = typeof window.echarts !== 'undefined' && typeof window.cytoscape !== 'undefined';
    if (ready || tries > 50) {
      renderChart(caps);
      renderGraph(caps);
      renderLegend(caps);
      renderMermaid(isDark());
      startHero();
    } else {
      setTimeout(tick, 100);
    }
  };
  tick();
}

function kindCounts(caps) {
  const m = {};
  caps.forEach((c) => { m[c.kind] = (m[c.kind] || 0) + 1; });
  return m;
}

function renderChart(caps) {
  const el = document.getElementById('echart');
  if (!el || typeof window.echarts === 'undefined') return;
  const counts = kindCounts(caps);
  const kinds = Object.keys(counts);
  const chart = window.echarts.init(el, null, { renderer: 'canvas' });
  chart.setOption({
    grid: { left: 10, right: 20, top: 20, bottom: 24, containLabel: true },
    tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } },
    xAxis: { type: 'category', data: kinds.map((k) => KIND_LABELS[k] || k), axisLabel: { color: '#94a3b8' } },
    yAxis: { type: 'value', axisLabel: { color: '#94a3b8' }, splitLine: { lineStyle: { color: 'rgba(148,163,184,.2)' } } },
    series: [{
      type: 'bar',
      data: kinds.map((k) => ({ value: counts[k], itemStyle: { color: KIND_COLORS[k] || '#6d28d9', borderRadius: [6, 6, 0, 0] } })),
      barMaxWidth: 54,
    }],
  });
  window.addEventListener('resize', () => chart.resize());
}

function renderGraph(caps) {
  const el = document.getElementById('cy');
  if (!el || typeof window.cytoscape === 'undefined') return;
  const nodes = [];
  const edges = [];
  const seen = new Set();
  const addNode = (id, label, type) => {
    if (seen.has(id)) return;
    seen.add(id);
    nodes.push({ data: { id, label, type } });
  };
  caps.forEach((c) => {
    addNode(c.id, c.name, c.kind);
    const kindId = `kind:${c.kind}`;
    addNode(kindId, KIND_LABELS[c.kind] || c.kind, 'kind');
    edges.push({ data: { source: c.id, target: kindId } });
    const mod = c.module || 'local';
    const modId = `mod:${mod}`;
    addNode(modId, mod, 'module');
    edges.push({ data: { source: modId, target: c.id } });
  });
  const cy = window.cytoscape({
    container: el,
    elements: { nodes, edges },
    wheelSensitivity: 0.2,
    style: [
      { selector: 'node', style: { 'background-color': (n) => KIND_COLORS[n.data('type')] || '#64748b', label: 'data(label)', color: '#cbd5e1', 'font-size': 9, 'text-wrap': 'wrap', 'text-max-width': 90, width: 16, height: 16 } },
      { selector: 'node[type="kind"]', style: { shape: 'round-rectangle', 'background-color': '#1e293b', 'border-width': 2, 'border-color': (n) => KIND_COLORS[n.data('id').replace('kind:', '')] || '#6d28d9', color: '#f1f5f9', 'font-size': 11, width: 'label', height: 'label', padding: 8 } },
      { selector: 'node[type="module"]', style: { shape: 'diamond', 'background-color': '#0ea5e9', width: 24, height: 24, color: '#e0f2fe', 'font-size': 10 } },
      { selector: 'edge', style: { width: 1, 'line-color': 'rgba(148,163,184,.35)', 'curve-style': 'bezier', 'target-arrow-shape': 'none' } },
      { selector: '.faded', style: { opacity: 0.12 } },
      { selector: '.hot', style: { 'line-color': '#db2777', width: 2.2, opacity: 1 } },
    ],
    layout: { name: 'cose', animate: !reduceMotion(), idealEdgeLength: 70, nodeRepulsion: 9000, padding: 30 },
  });
  cy.on('mouseover', 'node', (e) => {
    const n = e.target;
    cy.elements().addClass('faded');
    const nb = n.closedNeighborhood();
    nb.removeClass('faded');
    n.connectedEdges().removeClass('faded').addClass('hot');
  });
  cy.on('mouseout', 'node', () => cy.elements().removeClass('faded hot'));
}

function renderLegend(caps) {
  const el = document.getElementById('legend');
  if (!el) return;
  const kinds = Array.from(new Set(caps.map((c) => c.kind)));
  el.innerHTML = kinds.map((k) =>
    `<span><i style="background:${KIND_COLORS[k] || '#64748b'}"></i>${KIND_LABELS[k] || k}</span>`).join('')
    + '<span><i style="background:#0ea5e9"></i>module</span>';
}

function renderMermaid(dark) {
  if (typeof window.mermaid === 'undefined') return;
  window.mermaid.initialize({ startOnLoad: true, theme: dark ? 'dark' : 'default', securityLevel: 'strict' });
  try { window.mermaid.run(); } catch (_e) { /* older api autostarts */ }
}

/* ---- p5 hero ---- */
function startHero() {
  if (typeof window.p5 === 'undefined' || reduceMotion()) return;
  const mount = document.getElementById('p5-hero');
  if (!mount || mount.dataset.started) return;
  mount.dataset.started = '1';
  /* eslint-disable no-new */
  new window.p5((p) => {
    let pts = [];
    p.setup = () => {
      const c = p.createCanvas(mount.offsetWidth, mount.offsetHeight);
      c.parent(mount);
      for (let i = 0; i < 70; i += 1) {
        pts.push({ x: p.random(p.width), y: p.random(p.height), vx: p.random(-0.3, 0.3), vy: p.random(-0.3, 0.3) });
      }
    };
    p.windowResized = () => p.resizeCanvas(mount.offsetWidth, mount.offsetHeight);
    p.draw = () => {
      p.clear();
      pts.forEach((a) => {
        a.x += a.vx; a.y += a.vy;
        if (a.x < 0 || a.x > p.width) a.vx *= -1;
        if (a.y < 0 || a.y > p.height) a.vy *= -1;
      });
      for (let i = 0; i < pts.length; i += 1) {
        for (let j = i + 1; j < pts.length; j += 1) {
          const d = p.dist(pts[i].x, pts[i].y, pts[j].x, pts[j].y);
          if (d < 110) { p.stroke(167, 139, 250, p.map(d, 0, 110, 90, 0)); p.line(pts[i].x, pts[i].y, pts[j].x, pts[j].y); }
        }
      }
      p.noStroke(); p.fill(219, 39, 119, 160);
      pts.forEach((a) => p.circle(a.x, a.y, 3));
    };
  });
}
