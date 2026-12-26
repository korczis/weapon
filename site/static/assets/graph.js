/*
 * weapon — node graphs in the owner's one look, ported from waveglass (src/graph.js).
 *
 * One projection → ELK Layered → fixed positions on Cytoscape.js. A node is a card on the page's
 * surface with a stripe in the colour of its role; an edge follows the route ELK found, coloured
 * and dashed by kind. Hover, focus or a tap lights a node's edges and fades the rest. The drawing
 * goes left to right where that reads at full size and top to bottom otherwise, fits its box, and
 * the box takes its height. The page never scrolls sideways.
 *
 * Vanilla, self-hosted, loaded on use. The caller loads ELK and Cytoscape.
 */
(function () {
  'use strict';

  // The palette of waveglass, validated on both surfaces: [light, dark].
  var BLUE = ['#2a78d6', '#3987e5'], ORANGE = ['#eb6834', '#d95926'], GREEN = ['#1baf7a', '#199e70'];
  var PINK = ['#e87ba4', '#d55181'], VIOLET = ['#6250d6', '#9085e9'], RED = ['#e34948', '#e66767'];
  var MUTED = ['#4b5563', '#9ca3af'], INK = ['#111827', '#f9fafb'], SURFACE = ['#ffffff', '#111827'];
  // The stripe of a card says its role; the edge of a kind is dashed when it is optional.
  var ROLE = { core: BLUE, offense: RED, defense: GREEN, surface: PINK, peer: VIOLET, kind: ORANGE };
  var EDGE = { offense: RED, defense: GREEN, surface: PINK, peer: VIOLET };
  var DASHED = { surface: 1, peer: 1 };
  var FONT = 'Inter, ui-sans-serif, system-ui, sans-serif';
  var WIDE = { w: 176, h: 52, font: 13, gap: 48 };
  var COMPACT = { w: 124, h: 62, font: 12, gap: 32 };
  var READABLE = 0.85; // under this scale the other direction is tried

  function reduceMotion() {
    return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  }
  function coarsePointer() {
    return !!(window.matchMedia && window.matchMedia('(pointer: coarse)').matches);
  }

  // Lay a projection out with ELK. `dir` is 'RIGHT' or 'DOWN'.
  function layout(ELK, proj, dir, size) {
    return new ELK().layout({
      id: 'root',
      layoutOptions: {
        'elk.algorithm': 'layered',
        'elk.direction': dir,
        'elk.edgeRouting': 'ORTHOGONAL',
        'elk.layered.nodePlacement.strategy': 'NETWORK_SIMPLEX',
        'elk.layered.considerModelOrder.strategy': 'NODES_AND_EDGES',
        'elk.layered.spacing.nodeNodeBetweenLayers': String(size.gap),
        'elk.spacing.nodeNode': '20',
      },
      children: proj.nodes.map(function (n) { return { id: n.id, width: size.w, height: size.h }; }),
      edges: proj.edges.map(function (e, i) {
        return { id: 'e' + i, sources: [e.source], targets: [e.target] };
      }),
    });
  }

  // Cytoscape's weights and distances of the bend points, relative to the line between the ends.
  function segments(s, t, points) {
    var dx = t.x - s.x, dy = t.y - s.y, len2 = dx * dx + dy * dy;
    return {
      weights: points.map(function (p) { return ((p.x - s.x) * dx + (p.y - s.y) * dy) / len2; }),
      distances: points.map(function (p) { return ((p.y - s.y) * dx - (p.x - s.x) * dy) / Math.sqrt(len2); }),
    };
  }

  function elements(proj, laid, size) {
    var at = {};
    laid.children.forEach(function (c) { at[c.id] = { x: c.x + c.width / 2, y: c.y + c.height / 2 }; });
    var nodes = proj.nodes.map(function (n) {
      return { data: { id: n.id, label: n.label, role: n.role, href: n.href || '', w: size.w, h: size.h, font: size.font }, position: at[n.id] };
    });
    return nodes.concat(laid.edges.map(function (l, i) {
      var e = proj.edges[i], way = l.sections[0], bends = way.bendPoints || [];
      var a = at[e.source], b = at[e.target], bent = segments(way.startPoint, way.endPoint, bends);
      return {
        classes: bends.length ? 'bent' : '',
        data: {
          id: l.id, source: e.source, target: e.target, kind: e.kind || 'default',
          weights: bent.weights, distances: bent.distances,
          from: (way.startPoint.x - a.x) + 'px ' + (way.startPoint.y - a.y) + 'px',
          to: (way.endPoint.x - b.x) + 'px ' + (way.endPoint.y - b.y) + 'px',
        },
      };
    }));
  }

  function styles(dark) {
    var pick = function (pair) { return pair[dark ? 1 : 0]; };
    var line = function (e) { return pick(EDGE[e.data('kind')] || MUTED); };
    var surface = pick(SURFACE);
    var dur = reduceMotion() ? '0' : '140ms';
    return [
      {
        selector: 'node',
        style: {
          shape: 'round-rectangle', width: 'data(w)', height: 'data(h)',
          'border-width': 1.5, 'border-color': pick(MUTED),
          'background-fill': 'linear-gradient',
          'background-gradient-direction': 'to-right',
          'background-gradient-stop-positions': [0, 3, 3, 100],
          'background-gradient-stop-colors': function (n) {
            var stripe = pick(ROLE[n.data('role')] || MUTED);
            return [stripe, stripe, surface, surface];
          },
          label: 'data(label)', color: pick(INK),
          'font-family': FONT, 'font-size': 'data(font)', 'font-weight': 600, 'line-height': 1.2,
          'text-valign': 'center', 'text-halign': 'center', 'text-wrap': 'wrap',
          'text-max-width': function (n) { return (n.data('w') - 18) + 'px'; },
          'overlay-opacity': 0,
          'transition-property': 'opacity', 'transition-duration': dur,
        },
      },
      {
        selector: 'edge',
        style: {
          width: 1.5, 'curve-style': 'straight',
          'source-endpoint': 'data(from)', 'target-endpoint': 'data(to)',
          'line-color': line, 'target-arrow-color': line,
          'line-style': function (e) { return DASHED[e.data('kind')] ? 'dashed' : 'solid'; },
          'target-arrow-shape': 'triangle', 'arrow-scale': 0.8,
          'transition-property': 'opacity', 'transition-duration': dur,
        },
      },
      {
        selector: 'edge.bent',
        style: { 'curve-style': 'segments', 'edge-distances': 'endpoints', 'segment-weights': 'data(weights)', 'segment-distances': 'data(distances)' },
      },
      { selector: '.dim', style: { opacity: 0.25 } },
      { selector: 'edge.lit', style: { width: 3.5, 'line-color': pick(BLUE), 'target-arrow-color': pick(BLUE), 'z-index': 9 } },
      { selector: 'node.lit', style: { 'border-color': pick(BLUE) } },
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

  // Render `proj` into `el`. opts: { dark, dir, full }; without `dir` the more readable one is taken.
  function render(ELK, cytoscape, el, proj, opts) {
    opts = opts || {};
    if (!ELK || !cytoscape || !el || !proj || !proj.nodes || !proj.nodes.length) return;
    var dark = !!opts.dark;
    var width = el.clientWidth;
    var size = width < 640 ? COMPACT : WIDE;
    var touch = coarsePointer();
    var FLOOR = 0.3;
    var pad = 12;

    layout(ELK, proj, opts.dir || 'RIGHT', size).then(function (laid) {
      if (opts.dir || width / laid.width >= READABLE) return laid;
      return layout(ELK, proj, 'DOWN', size).then(function (down) { return down.width < laid.width ? down : laid; });
    }).then(function (laid) {
      el.textContent = '';
      el.removeAttribute('data-graph-fallback');
      var scale = Math.min(1, (width - 2 * pad) / laid.width);
      el.style.height = opts.full ? '' : Math.ceil(laid.height * scale) + 2 * pad + 'px';

      var cy = cytoscape({
        container: el,
        elements: elements(proj, laid, size),
        layout: { name: 'preset', fit: true, padding: pad },
        style: styles(dark),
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
      if (cy.zoom() > 1 && !opts.full) { cy.zoom(1); cy.center(); }
      el._cy = cy;
    }).catch(function () {
      // ELK failed: leave the text version in place.
      el.textContent = textVersion(proj);
      el.setAttribute('data-graph-fallback', 'text');
    });
  }

  window.weaponGraph = { render: render, textVersion: textVersion };
})();
