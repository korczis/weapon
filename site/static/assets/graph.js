/*
 * weapon — "network live" graphs.
 *
 * One projection → ELK (in elk.bundled.js) → fixed positions on Cytoscape.js.
 * The owner's standard: node graphs are Cytoscape laid out by ELK everywhere, in
 * the homenet "network live" style — nodes as cards that link to their page,
 * edges coloured and dashed by role, a node's edges lit on hover/focus/tap, a
 * layout the reader can flip. The drawing fits its box and the page never scrolls
 * sideways; an accessible text version comes from the same projection.
 *
 * Vanilla, self-hosted, loaded on use. ELK and Cytoscape are provided by the
 * caller (loaded lazily); this module only wires them together.
 */
(function () {
  'use strict';

  // Role → node colour and size.
  var ROLE = {
    core: { fill: '#1a56db', w: 150, h: 46 },
    offense: { fill: '#e02424', w: 134, h: 42 },
    defense: { fill: '#0e9f6e', w: 134, h: 42 },
    surface: { fill: '#9333ea', w: 128, h: 42 },
    peer: { fill: '#5850ec', w: 128, h: 42 },
    kind: { fill: '#1f3a8a', w: 152, h: 40 },
    leaf: { fill: '#e5edff', w: 120, h: 32 },
  };
  // Edge role → colour + dash, and a human label for the legend.
  var EDGE = {
    offense: { color: '#e02424', dashed: false, label: 'offensive / recon' },
    defense: { color: '#0e9f6e', dashed: false, label: 'defensive' },
    surface: { color: '#9333ea', dashed: true, label: 'surface' },
    peer: { color: '#8b93f8', dashed: true, label: 'federated peer' },
    kind: { color: '#94a3b8', dashed: false, label: 'capability kind' },
    default: { color: '#cbd5e1', dashed: false, label: 'link' },
  };
  // Dark-mode node fills chosen so the label text (see labelColor) clears WCAG AA.
  var ROLE_DARK = {
    core: '#3b82f6', offense: '#f05252', defense: '#31c48d', surface: '#ac6bff',
    peer: '#8da2fb', kind: '#1e40af', leaf: '#1e293b',
  };
  // In dark mode these fills are light enough that white text fails contrast, so
  // they take dark text instead.
  var DARK_NEEDS_DARK_TEXT = { defense: 1, peer: 1, surface: 1 };

  function dims(role) { return ROLE[role] || ROLE.leaf; }

  function reduceMotion() {
    return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  }
  function coarsePointer() {
    return !!(window.matchMedia && window.matchMedia('(pointer: coarse)').matches);
  }

  // Lay a projection out with ELK. `dir` is 'RIGHT' or 'DOWN'; `extra` overrides
  // or adds layout options (e.g. a radial algorithm for a pure hub-and-spoke).
  function layout(ELK, proj, dir, extra) {
    var elk = new ELK();
    var lo = {
      'elk.algorithm': 'layered',
      'elk.direction': dir,
      'elk.layered.spacing.nodeNodeBetweenLayers': '48',
      'elk.spacing.nodeNode': '22',
      'elk.layered.considerModelOrder.strategy': 'NODES_AND_EDGES',
      'elk.edgeRouting': 'ORTHOGONAL',
    };
    if (extra) { Object.keys(extra).forEach(function (k) { lo[k] = extra[k]; }); }
    var graph = {
      id: 'root',
      layoutOptions: lo,
      children: proj.nodes.map(function (n) {
        var d = dims(n.role);
        return { id: n.id, width: d.w, height: d.h };
      }),
      edges: proj.edges.map(function (e, i) {
        return { id: 'e' + i, sources: [e.source], targets: [e.target] };
      }),
    };
    return elk.layout(graph).then(function (laid) {
      var pos = {};
      (laid.children || []).forEach(function (c) {
        pos[c.id] = { x: c.x + c.width / 2, y: c.y + c.height / 2 };
      });
      return pos;
    });
  }

  function labelColor(dark) {
    return function (n) {
      var role = n.data('role');
      if (!dark) return role === 'leaf' ? '#0b1020' : '#ffffff';
      return DARK_NEEDS_DARK_TEXT[role] || role === 'leaf' ? '#0b1020' : '#ffffff';
    };
  }

  function styles(dark, curve, dir, narrow) {
    var rc = function (role) { return dark ? (ROLE_DARK[role] || ROLE_DARK.leaf) : dims(role).fill; };
    var dur = reduceMotion() ? '0' : '140ms';
    return [
      {
        selector: 'node',
        style: {
          shape: 'round-rectangle',
          'background-color': function (n) { return rc(n.data('role')); },
          label: 'data(label)',
          color: labelColor(dark),
          'font-size': narrow ? 16 : 12,
          'font-weight': 600,
          'text-valign': 'center',
          'text-halign': 'center',
          'text-wrap': 'ellipsis',
          'text-max-width': function (n) { return (dims(n.data('role')).w - 16) + 'px'; },
          width: function (n) { return dims(n.data('role')).w; },
          height: function (n) { return dims(n.data('role')).h; },
          'border-width': 1,
          'border-color': dark ? '#0b1020' : 'rgba(15,23,42,0.08)',
          'transition-property': 'opacity, border-color, border-width',
          'transition-duration': dur,
        },
      },
      // Hub/kind/role nodes are few and important: let their label use two lines.
      {
        selector: 'node[role != "leaf"]',
        style: { 'text-wrap': 'wrap', 'text-max-width': function (n) { return (dims(n.data('role')).w - 14) + 'px'; } },
      },
      { selector: 'node[href]', style: { 'overlay-opacity': 0 } },
      {
        selector: 'edge',
        style: {
          width: 1.8,
          'curve-style': curve || 'taxi',
          'taxi-direction': dir === 'DOWN' ? 'downward' : 'rightward',
          'taxi-turn': '50%',
          'line-color': function (e) { return (EDGE[e.data('kind')] || EDGE.default).color; },
          'line-style': function (e) { return (EDGE[e.data('kind')] || EDGE.default).dashed ? 'dashed' : 'solid'; },
          'target-arrow-shape': 'triangle',
          'target-arrow-color': function (e) { return (EDGE[e.data('kind')] || EDGE.default).color; },
          'arrow-scale': 0.8,
          opacity: 0.85,
          'transition-property': 'opacity, width',
          'transition-duration': dur,
        },
      },
      // A parent→child "kind" edge needs no arrow: direction is obvious.
      { selector: 'edge[kind = "kind"]', style: { 'target-arrow-shape': 'none' } },
      { selector: '.dim', style: { opacity: 0.12 } },
      { selector: 'edge.lit', style: { width: 3, opacity: 1 } },
      { selector: 'node.lit', style: { 'border-width': 3, 'border-color': dark ? '#f1f5f9' : '#1a56db' } },
    ];
  }

  // Build a projection's accessible text version (same data).
  function textVersion(proj) {
    var out = [];
    var byId = {};
    proj.nodes.forEach(function (n) { byId[n.id] = n; });
    proj.nodes.forEach(function (n) {
      var outs = proj.edges.filter(function (e) { return e.source === n.id; })
        .map(function (e) { return (byId[e.target] || {}).label || e.target; });
      out.push(outs.length ? n.label + ' → ' + outs.join(', ') : n.label);
    });
    return out.join('\n');
  }

  // The distinct edge roles present in a projection, as legend chips.
  function legendItems(proj) {
    var seen = {};
    (proj.edges || []).forEach(function (e) { seen[e.kind || 'default'] = 1; });
    return Object.keys(seen).map(function (k) {
      var d = EDGE[k] || EDGE.default;
      return { kind: k, color: d.color, dashed: d.dashed, label: d.label };
    });
  }

  // Render `proj` into `el`. opts: { dark, dir, layoutOptions, curve, onReady }.
  function render(ELK, cytoscape, el, proj, opts) {
    opts = opts || {};
    if (!ELK || !cytoscape || !el || !proj || !proj.nodes || !proj.nodes.length) return;
    var dark = !!opts.dark;
    var wide = el.clientWidth >= 520;
    var dir = opts.dir || (wide ? 'RIGHT' : 'DOWN');
    var touch = coarsePointer();
    var FLOOR = 0.5;
    var pad = wide ? 18 : 8;

    layout(ELK, proj, dir, opts.layoutOptions).then(function (pos) {
      el.textContent = '';
      el.removeAttribute('data-graph-fallback');
      var elements = proj.nodes.map(function (n) {
        return {
          data: { id: n.id, label: n.label, role: n.role || 'leaf', href: n.href || '' },
          position: pos[n.id] || { x: 0, y: 0 },
        };
      }).concat(proj.edges.map(function (e, i) {
        return { data: { id: 'e' + i, source: e.source, target: e.target, kind: e.kind || 'default' } };
      }));

      var cy = cytoscape({
        container: el,
        elements: elements,
        layout: { name: 'preset', fit: true, padding: pad },
        style: styles(dark, opts.curve, dir, !wide),
        minZoom: FLOOR,
        maxZoom: 2.5,
        wheelSensitivity: 0.2,
        autoungrabify: true,
      });

      if (touch) {
        // Touch: pinch-zooms (native), and one finger scrolls the page past the
        // card rather than panning the graph.
        cy.userZoomingEnabled(true);
        cy.panningEnabled(false);
      } else {
        // Fine pointer: a plain wheel scrolls the page; Ctrl/Cmd + wheel zooms.
        cy.userZoomingEnabled(false);
        el.addEventListener('wheel', function (ev) {
          if (!(ev.ctrlKey || ev.metaKey)) return;
          ev.preventDefault();
          var z = cy.zoom() * (ev.deltaY < 0 ? 1.1 : 0.9);
          cy.zoom({ level: Math.max(FLOOR, Math.min(2.5, z)), renderedPosition: { x: ev.offsetX, y: ev.offsetY } });
        }, { passive: false });
      }

      // Light a node's neighbourhood; dim the rest.
      var active = null;
      function lightUp(node) {
        active = node;
        var nb = node.closedNeighborhood();
        cy.elements().addClass('dim');
        nb.removeClass('dim');
        nb.nodes().addClass('lit');
        node.connectedEdges().removeClass('dim').addClass('lit');
      }
      function clearLight() { active = null; cy.elements().removeClass('dim lit'); }
      cy.on('mouseover', 'node', function (e) { lightUp(e.target); });
      cy.on('mouseout', 'node', function () { if (!touch) clearLight(); });
      // Tapping the background clears a stuck highlight (the only way to reset on touch).
      cy.on('tap', function (e) { if (e.target === cy) clearLight(); });
      // Tap a node: light it; a node with a page opens it (second tap on an
      // already-lit linked node, so touch users see the highlight first).
      cy.on('tap', 'node', function (e) {
        var node = e.target, href = node.data('href');
        if (!href) { lightUp(node); return; }
        if (touch && active !== node) { lightUp(node); return; }
        window.location.href = href;
      });
      cy.nodes('[href]').forEach(function (n) { n.style('cursor', 'pointer'); });

      cy.fit(undefined, pad);
      if (cy.zoom() < FLOOR) cy.zoom(FLOOR);
      if (opts.onReady) opts.onReady(cy);
      el._cy = cy;
    }).catch(function () {
      // ELK failed: leave the text version in place.
      el.textContent = textVersion(proj);
      el.setAttribute('data-graph-fallback', 'text');
    });
  }

  window.weaponGraph = { render: render, textVersion: textVersion, legendItems: legendItems };
})();
