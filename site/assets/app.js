/*
 * weapon landing behaviour.
 *
 * Loaded BEFORE alpine.min.js so this alpine:init listener is registered before
 * Alpine starts and processes x-data="weapon". Heavy visualisation libraries are
 * self-hosted under assets/vendor and loaded only when their section scrolls into
 * view (load-on-use), so the first paint stays light.
 */
(function () {
  'use strict';

  var KIND_LABELS = {
    just_recipe: 'just recipe',
    cargo_bin: 'cargo bin',
    script: 'script',
    mcp_server: 'MCP server',
    rhai_pipeline: 'Rhai pipeline',
    plugin: 'plugin',
    exec: 'exec',
  };
  // Accessible, colour-blind-safe palette (not raw brand ramp).
  var PALETTE = ['#1a56db', '#9333ea', '#0e9f6e', '#ff5a1f', '#e3a008', '#e02424', '#057a55', '#5850ec'];

  function prefersReducedMotion() {
    return window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function themeIsDark() {
    try {
      var s = localStorage.getItem('color-theme');
      if (s) return s === 'dark';
    } catch (e) {}
    return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
  }

  // Load a script once; resolve when ready.
  var loaded = {};
  function loadScript(src) {
    if (loaded[src]) return loaded[src];
    loaded[src] = new Promise(function (resolve, reject) {
      var s = document.createElement('script');
      s.src = src;
      s.onload = function () { resolve(); };
      s.onerror = function () { reject(new Error('failed to load ' + src)); };
      document.head.appendChild(s);
    });
    return loaded[src];
  }

  // Run `cb` once when `el` first nears the viewport.
  function onVisible(el, cb) {
    if (!el) return;
    if (!('IntersectionObserver' in window)) { cb(); return; }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting) { io.disconnect(); cb(); }
      });
    }, { rootMargin: '200px' });
    io.observe(el);
  }

  function kindCounts(caps) {
    var m = {};
    caps.forEach(function (c) { m[c.kind] = (m[c.kind] || 0) + 1; });
    return Object.keys(m).map(function (k) { return { kind: k, n: m[k] }; })
      .sort(function (a, b) { return b.n - a.n; });
  }

  // ---- Visualisations (lazy) -------------------------------------------------
  var echartsInstance = null;
  function renderChart(caps, dark) {
    var el = document.getElementById('kind-chart');
    if (!el || !window.echarts) return;
    if (echartsInstance) echartsInstance.dispose();
    echartsInstance = window.echarts.init(el, null, { renderer: 'canvas' });
    var rows = kindCounts(caps);
    echartsInstance.setOption({
      textStyle: { color: dark ? '#9ca3af' : '#4b5563' },
      tooltip: { trigger: 'item' },
      series: [{
        type: 'pie', radius: ['45%', '72%'], avoidLabelOverlap: true,
        itemStyle: { borderColor: dark ? '#1f2937' : '#ffffff', borderWidth: 2 },
        label: { color: dark ? '#e5e7eb' : '#111827' },
        data: rows.map(function (r, i) {
          return { value: r.n, name: KIND_LABELS[r.kind] || r.kind, itemStyle: { color: PALETTE[i % PALETTE.length] } };
        }),
      }],
    });
  }

  // The two network graphs share one renderer: Cytoscape laid out by ELK, in the
  // "network live" style (assets/graph.js). Each graph keeps its projection so a
  // theme flip or a layout change re-renders from the same data.
  var GRAPHS = {
    'cap-graph': { proj: null, dir: null },
    'eco-graph': { proj: null, dir: null },
  };
  // Per-graph presentation (data stays in graph.json; look lives here).
  var GRAPH_CFG = {
    'cap-graph': {
      dir: 'RIGHT', curve: 'taxi',
      layoutOptions: {
        'elk.spacing.nodeNode': '18',
        'elk.layered.spacing.nodeNodeBetweenLayers': '64',
        'elk.layered.nodePlacement.strategy': 'LINEAR_SEGMENTS',
      },
    },
    // Federation is a pure hub-and-spoke: radial puts weapon in the centre.
    'eco-graph': {
      curve: 'straight',
      layoutOptions: { 'elk.algorithm': 'radial', 'elk.radial.radius': '160', 'elk.spacing.nodeNode': '44' },
    },
  };

  function paintGraph(elId, dark) {
    var g = GRAPHS[elId];
    var el = document.getElementById(elId);
    if (!g || !g.proj || !el || !window.weaponGraph || !window.ELK || !window.cytoscape) return;
    var cfg = GRAPH_CFG[elId] || {};
    window.weaponGraph.render(window.ELK, window.cytoscape, el, g.proj, {
      dark: dark,
      dir: g.dir || cfg.dir || null,
      curve: cfg.curve,
      layoutOptions: cfg.layoutOptions,
    });
  }

  // Legend chips + an always-present accessible list, both derived from the same
  // projection, so screen-reader and keyboard users get every link the canvas
  // encodes regardless of whether ELK renders.
  function esc(s) { return String(s).replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; }); }
  // Edge role → colour/label, mirroring graph.js EDGE (kept here so the legend
  // renders immediately, before the lazy graph renderer loads).
  var EDGE_LEGEND = {
    offense: { color: '#e02424', dashed: false, label: 'offensive / recon' },
    defense: { color: '#0e9f6e', dashed: false, label: 'defensive' },
    surface: { color: '#9333ea', dashed: true, label: 'surface' },
    peer: { color: '#8b93f8', dashed: true, label: 'federated peer' },
    kind: { color: '#94a3b8', dashed: false, label: 'capability kind' },
    default: { color: '#cbd5e1', dashed: false, label: 'link' },
  };
  function buildLegend(elId, proj) {
    var box = document.getElementById(elId + '-legend');
    if (!box) return;
    var seen = {};
    (proj.edges || []).forEach(function (e) { seen[e.kind || 'default'] = 1; });
    box.innerHTML = Object.keys(seen).map(function (k) {
      var it = EDGE_LEGEND[k] || EDGE_LEGEND.default;
      return '<li class="inline-flex items-center gap-1.5">' +
        '<span class="inline-block h-0 w-5 border-t-2" style="border-color:' + it.color + ';border-top-style:' + (it.dashed ? 'dashed' : 'solid') + '"></span>' +
        esc(it.label) + '</li>';
    }).join('');
  }
  function buildSrList(elId, proj) {
    var box = document.getElementById(elId + '-sr');
    if (!box) return;
    var byId = {};
    proj.nodes.forEach(function (n) { byId[n.id] = n; });
    var lis = proj.nodes.map(function (n) {
      var outs = proj.edges.filter(function (e) { return e.source === n.id; })
        .map(function (e) { return (byId[e.target] || {}).label || e.target; });
      var name = n.href ? '<a class="underline" href="' + esc(n.href) + '">' + esc(n.label) + '</a>' : esc(n.label);
      return '<li>' + name + (outs.length ? ' → ' + outs.map(esc).join(', ') : '') + '</li>';
    }).join('');
    box.innerHTML = '<ul class="list-disc pl-5">' + lis + '</ul>';
  }

  // Load ELK + Cytoscape + the renderer, then paint. Called on first visibility.
  function loadAndPaint(elId, dark) {
    if (!GRAPHS[elId] || !GRAPHS[elId].proj) return;
    Promise.all([
      loadScript('assets/vendor/cytoscape.min.js'),
      loadScript('assets/vendor/elk.bundled.js'),
      loadScript('assets/graph.js'),
    ]).then(function () { paintGraph(elId, dark); }).catch(function () {});
  }

  function renderMermaid(dark) {
    if (!window.mermaid) return;
    try {
      window.mermaid.initialize({ startOnLoad: false, theme: dark ? 'dark' : 'default', securityLevel: 'strict' });
      window.mermaid.run({ querySelector: '.mermaid' });
    } catch (e) { /* diagram stays as text */ }
  }

  function heroCanvas() {
    var c = document.getElementById('hero-canvas');
    if (!c || prefersReducedMotion()) return;
    var ctx = c.getContext('2d');
    if (!ctx) return;
    var pts = [];
    function resize() { c.width = c.offsetWidth; c.height = c.offsetHeight; }
    resize();
    window.addEventListener('resize', resize);
    for (var i = 0; i < 48; i++) {
      pts.push({ x: Math.random() * c.width, y: Math.random() * c.height, vx: (Math.random() - 0.5) * 0.3, vy: (Math.random() - 0.5) * 0.3 });
    }
    function tick() {
      ctx.clearRect(0, 0, c.width, c.height);
      for (var i = 0; i < pts.length; i++) {
        var p = pts[i];
        p.x += p.vx; p.y += p.vy;
        if (p.x < 0 || p.x > c.width) p.vx *= -1;
        if (p.y < 0 || p.y > c.height) p.vy *= -1;
        for (var j = i + 1; j < pts.length; j++) {
          var q = pts[j], dx = p.x - q.x, dy = p.y - q.y, d = Math.sqrt(dx * dx + dy * dy);
          if (d < 110) { ctx.strokeStyle = 'rgba(26,86,219,' + (0.14 * (1 - d / 110)) + ')'; ctx.beginPath(); ctx.moveTo(p.x, p.y); ctx.lineTo(q.x, q.y); ctx.stroke(); }
        }
        ctx.fillStyle = 'rgba(26,86,219,0.5)'; ctx.beginPath(); ctx.arc(p.x, p.y, 1.6, 0, Math.PI * 2); ctx.fill();
      }
      requestAnimationFrame(tick);
    }
    requestAnimationFrame(tick);
  }

  // ---- Alpine component ------------------------------------------------------
  document.addEventListener('alpine:init', function () {
    window.Alpine.data('weapon', function () {
      return {
        dark: themeIsDark(),
        total: '—',
        kindCount: '—',
        moduleCount: '—',
        builtNote: '',
        _caps: [],
        _eco: null,

        init: function () {
          var self = this;
          heroCanvas();
          if (window.initFlowbite) window.initFlowbite();

          // Derived graph projections (capability + ecosystem), rendered on use.
          fetch('data/graph.json').then(function (r) { return r.ok ? r.json() : null; }).then(function (g) {
            if (!g) return;
            [['cap-graph', g.capability], ['eco-graph', g.ecosystem]].forEach(function (pair) {
              var id = pair[0], proj = pair[1];
              if (!proj) return;
              GRAPHS[id].proj = proj;
              buildLegend(id, proj);
              buildSrList(id, proj);
              onVisible(document.getElementById(id), function () { loadAndPaint(id, self.dark); });
            });
          }).catch(function () {});

          fetch('data/capabilities.json').then(function (r) { return r.ok ? r.json() : []; }).then(function (caps) {
            if (!Array.isArray(caps)) caps = [];
            self._caps = caps;
            self.total = caps.length;
            self.kindCount = new Set(caps.map(function (c) { return c.kind; })).size;
            self.moduleCount = new Set(caps.map(function (c) { return c.module; }).filter(Boolean)).size;

            onVisible(document.getElementById('kind-chart'), function () {
              loadScript('assets/vendor/echarts.min.js').then(function () { renderChart(self._caps, self.dark); }).catch(function () {});
            });
          }).catch(function () {});

          fetch('data/build.json').then(function (r) { return r.ok ? r.json() : null; }).then(function (b) {
            if (b && b.commit) self.builtNote = 'commit ' + String(b.commit).slice(0, 8) + (b.built_at ? ' · ' + b.built_at : '');
          }).catch(function () {});

          onVisible(document.getElementById('arch-diagram'), function () {
            loadScript('assets/vendor/mermaid.min.js').then(function () { renderMermaid(self.dark); }).catch(function () {});
          });
        },

        flip: function (elId) {
          var g = GRAPHS[elId];
          if (!g || !g.proj) return;
          var el = document.getElementById(elId);
          var wide = el && el.clientWidth >= 520;
          var current = g.dir || (wide ? 'RIGHT' : 'DOWN');
          g.dir = current === 'RIGHT' ? 'DOWN' : 'RIGHT';
          loadAndPaint(elId, this.dark);
        },

        toggleTheme: function () {
          this.dark = !this.dark;
          try { localStorage.setItem('color-theme', this.dark ? 'dark' : 'light'); } catch (e) {}
          var d = this.dark;
          if (window.echarts && this._caps.length) renderChart(this._caps, d);
          paintGraph('cap-graph', d);
          paintGraph('eco-graph', d);
          if (window.mermaid) { document.querySelectorAll('.mermaid').forEach(function (n) { if (n.getAttribute('data-processed')) { n.removeAttribute('data-processed'); } }); renderMermaid(d); }
        },
      };
    });
  });
})();
