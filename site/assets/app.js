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
    JustRecipe: 'just recipe',
    CargoBin: 'cargo bin',
    Script: 'script',
    McpServer: 'MCP server',
    RhaiPipeline: 'Rhai pipeline',
    Plugin: 'plugin',
    Exec: 'exec',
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

  function renderGraph(caps, dark) {
    var el = document.getElementById('cap-graph');
    if (!el || !window.cytoscape) return;
    var nodes = [];
    var edges = [];
    var seenKind = {};
    caps.slice(0, 40).forEach(function (c, i) {
      if (!seenKind[c.kind]) {
        seenKind[c.kind] = true;
        nodes.push({ data: { id: 'k:' + c.kind, label: KIND_LABELS[c.kind] || c.kind, kind: 1 } });
      }
      var id = 'c:' + i;
      nodes.push({ data: { id: id, label: (c.name || c.id || '').slice(0, 18) } });
      edges.push({ data: { source: 'k:' + c.kind, target: id } });
    });
    var cy = window.cytoscape({
      container: el, elements: { nodes: nodes, edges: edges },
      style: [
        { selector: 'node', style: { 'background-color': dark ? '#4b5563' : '#cbd5e1', label: 'data(label)', color: dark ? '#e5e7eb' : '#111827', 'font-size': 8, 'text-valign': 'center', width: 14, height: 14 } },
        { selector: 'node[kind]', style: { 'background-color': '#1a56db', width: 26, height: 26, 'font-size': 10 } },
        { selector: 'edge', style: { width: 1, 'line-color': dark ? '#374151' : '#e5e7eb', 'curve-style': 'bezier' } },
      ],
      layout: { name: 'concentric', concentric: function (n) { return n.data('kind') ? 10 : 1; }, minNodeSpacing: 14 },
    });
    cy.userZoomingEnabled(false);
  }

  // Ecosystem / federation graph: weapon at the centre, neighbours around it.
  function renderEcoGraph(eco, dark) {
    var el = document.getElementById('eco-graph');
    if (!el || !window.cytoscape || !eco || !Array.isArray(eco.nodes)) return;
    var cy = window.cytoscape({
      container: el,
      elements: {
        nodes: eco.nodes.map(function (n) { return { data: { id: n.id, label: n.label, role: n.role || 'peer' } }; }),
        edges: (eco.edges || []).map(function (e, i) { return { data: { id: 'e' + i, source: e.source, target: e.target } }; }),
      },
      style: [
        { selector: 'node', style: { 'background-color': dark ? '#4b5563' : '#cbd5e1', label: 'data(label)', color: dark ? '#e5e7eb' : '#111827', 'font-size': 9, 'text-valign': 'bottom', 'text-margin-y': 3, width: 20, height: 20 } },
        { selector: 'node[role = "core"]', style: { 'background-color': '#1a56db', width: 40, height: 40, 'font-size': 11, color: dark ? '#f1f5f9' : '#0b1020', 'font-weight': 'bold' } },
        { selector: 'node[role = "offense"]', style: { 'background-color': '#e02424', width: 26, height: 26 } },
        { selector: 'node[role = "defense"]', style: { 'background-color': '#0e9f6e', width: 26, height: 26 } },
        { selector: 'node[role = "surface"]', style: { 'background-color': '#9333ea', width: 22, height: 22 } },
        { selector: 'edge', style: { width: 1.2, 'line-color': dark ? '#374151' : '#cbd5e1', 'curve-style': 'bezier', 'target-arrow-shape': 'triangle', 'target-arrow-color': dark ? '#374151' : '#cbd5e1', 'arrow-scale': 0.7 } },
      ],
      layout: { name: 'concentric', concentric: function (n) { return n.data('role') === 'core' ? 10 : 1; }, minNodeSpacing: 28, levelWidth: function () { return 1; } },
    });
    cy.userZoomingEnabled(false);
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

          fetch('data/ecosystem.json').then(function (r) { return r.ok ? r.json() : null; }).then(function (eco) {
            self._eco = eco;
            onVisible(document.getElementById('eco-graph'), function () {
              loadScript('assets/vendor/cytoscape.min.js').then(function () { renderEcoGraph(self._eco, self.dark); }).catch(function () {});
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
            onVisible(document.getElementById('cap-graph'), function () {
              loadScript('assets/vendor/cytoscape.min.js').then(function () { renderGraph(self._caps, self.dark); }).catch(function () {});
            });
          }).catch(function () {});

          fetch('data/build.json').then(function (r) { return r.ok ? r.json() : null; }).then(function (b) {
            if (b && b.commit) self.builtNote = 'commit ' + String(b.commit).slice(0, 8) + (b.built_at ? ' · ' + b.built_at : '');
          }).catch(function () {});

          onVisible(document.getElementById('arch-diagram'), function () {
            loadScript('assets/vendor/mermaid.min.js').then(function () { renderMermaid(self.dark); }).catch(function () {});
          });
        },

        toggleTheme: function () {
          this.dark = !this.dark;
          try { localStorage.setItem('color-theme', this.dark ? 'dark' : 'light'); } catch (e) {}
          var d = this.dark;
          if (window.echarts && this._caps.length) renderChart(this._caps, d);
          if (window.cytoscape && this._caps.length) renderGraph(this._caps, d);
          if (window.cytoscape && this._eco) renderEcoGraph(this._eco, d);
          if (window.mermaid) { document.querySelectorAll('.mermaid').forEach(function (n) { if (n.getAttribute('data-processed')) { n.removeAttribute('data-processed'); } }); renderMermaid(d); }
        },
      };
    });
  });
})();
