/*
 * weapon — node graphs in the owner's one look, ported from waveglass (src/graph.js).
 *
 * One projection → ELK Layered → fixed positions on Cytoscape.js. A node is a card on the page's
 * surface with a stripe in the colour of its role; an edge follows the route ELK found, coloured
 * and dashed by kind. Hover, focus or a tap lights a node's edges and fades the rest. The drawing
 * goes left to right where that reads at full size and top to bottom otherwise, with as many cards
 * in a row as the width holds, fits its box, and the box takes its height. The page never scrolls sideways.
 *
 * A plain wheel and one finger scroll the page. Ctrl or Cmd and the wheel, two fingers, the buttons
 * and the keys zoom; a mouse drag, two fingers and the arrow keys pan.
 *
 * Vanilla, self-hosted, loaded on use. The caller loads ELK and Cytoscape.
 */
(function () {
  'use strict';

  // Every colour is a token of styles/theme.css, so the drawing follows the theme of the page.
  function set(name) {
    return getComputedStyle(document.documentElement).getPropertyValue('--' + name).trim();
  }
  function token(name) { return set('color-' + name); }
  // The stripe of a card says its role. A kind's edge has a colour, a pattern and a width.
  var EDGE = { offense: 1, defense: 1, surface: 1, peer: 1 };
  var WIDE = { w: 176, h: 52, font: 13, gap: 48 };
  var COMPACT = { w: 124, h: 62, font: 12, gap: 32 };
  var READABLE = 0.85; // under this scale the next layout is tried
  var PAD = 12;
  var STEP = 1.25; // of one press of a button or a key
  var PAN = 60;
  var KEYS = { '+': 'in', '=': 'in', '-': 'out', 0: 'fit', ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };

  function reduceMotion() {
    return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  }
  function coarsePointer() {
    return !!(window.matchMedia && window.matchMedia('(pointer: coarse)').matches);
  }

  // Lay a projection out with ELK. `dir` is 'RIGHT' or 'DOWN'; `row` is the most cards of one row.
  function layout(ELK, proj, dir, size, row) {
    return new ELK().layout({
      id: 'root',
      layoutOptions: Object.assign({
        'elk.algorithm': 'layered',
        'elk.direction': dir,
        'elk.edgeRouting': 'ORTHOGONAL',
        'elk.layered.nodePlacement.strategy': 'NETWORK_SIMPLEX',
        'elk.layered.considerModelOrder.strategy': 'NODES_AND_EDGES',
        'elk.layered.spacing.nodeNodeBetweenLayers': String(size.gap),
        'elk.spacing.nodeNode': '20',
      }, row && {
        'elk.layered.layering.strategy': 'COFFMAN_GRAHAM',
        'elk.layered.layering.coffmanGraham.layerBound': String(row),
        'elk.spacing.nodeNode': '12',
        'elk.spacing.edgeNode': '8',
        'elk.spacing.edgeEdge': '6',
        'elk.layered.spacing.edgeNodeBetweenLayers': '8',
        'elk.layered.spacing.edgeEdgeBetweenLayers': '8',
      }),
      children: proj.nodes.map(function (n) { return { id: n.id, width: size.w, height: size.h }; }),
      edges: proj.edges.map(function (e, i) {
        return { id: 'e' + i, sources: [e.source], targets: [e.target] };
      }),
    }).then(function (laid) { laid.dir = dir; return laid; });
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
          id: l.id, source: e.source, target: e.target, kind: e.kind,
          weights: bent.weights, distances: bent.distances,
          from: (way.startPoint.x - a.x) + 'px ' + (way.startPoint.y - a.y) + 'px',
          to: (way.endPoint.x - b.x) + 'px ' + (way.endPoint.y - b.y) + 'px',
        },
      };
    }));
  }

  function styles() {
    var kind = function (e) { return EDGE[e.data('kind')] ? e.data('kind') : 'plain'; };
    var line = function (e) { return token('line-' + kind(e)); };
    var surface = token('neutral-primary'), lit = token('brand');
    var dur = reduceMotion() ? '0' : '140ms';
    return [
      {
        selector: 'node',
        style: {
          shape: 'rectangle', width: 'data(w)', height: 'data(h)',
          'border-width': 1, 'border-color': token('default-medium'),
          'background-fill': 'linear-gradient',
          'background-gradient-direction': 'to-right',
          'background-gradient-stop-positions': [0, 3, 3, 100],
          'background-gradient-stop-colors': function (n) {
            var stripe = token('line-' + n.data('role'));
            return [stripe, stripe, surface, surface];
          },
          label: 'data(label)', color: token('heading'),
          'font-family': getComputedStyle(document.body).fontFamily, 'font-size': 'data(font)', 'font-weight': 600, 'line-height': 1.2,
          'text-valign': 'center', 'text-halign': 'center', 'text-wrap': 'wrap',
          'text-max-width': function (n) { return (n.data('w') - 18) + 'px'; },
          'overlay-opacity': 0,
          'transition-property': 'opacity', 'transition-duration': dur,
        },
      },
      {
        selector: 'edge',
        style: {
          width: function (e) { return parseFloat(set('width-' + kind(e))); }, 'curve-style': 'straight',
          'source-endpoint': 'data(from)', 'target-endpoint': 'data(to)',
          'line-color': line, 'target-arrow-color': line,
          'line-style': function (e) { return set('line-' + kind(e)); },
          'target-arrow-shape': 'triangle', 'arrow-scale': 0.8,
          'transition-property': 'opacity', 'transition-duration': dur,
        },
      },
      {
        selector: 'edge.bent',
        style: { 'curve-style': 'segments', 'edge-distances': 'endpoints', 'segment-weights': 'data(weights)', 'segment-distances': 'data(distances)' },
      },
      { selector: '.dim', style: { opacity: 0.25 } },
      { selector: 'edge.lit', style: { width: 4.5, 'line-color': lit, 'target-arrow-color': lit, 'z-index': 9 } },
      { selector: 'node.lit', style: { 'border-color': lit } },
    ];
  }

  // Build a projection's accessible text version (same data).
  function textVersion(proj) {
    var out = [];
    var byId = {};
    proj.nodes.forEach(function (n) { byId[n.id] = n; });
    proj.nodes.forEach(function (n) {
      var outs = proj.edges.filter(function (e) { return e.source === n.id; })
        .map(function (e) { return byId[e.target].label; });
      out.push(outs.length ? n.label + ' → ' + outs.join(', ') : n.label);
    });
    return out.join('\n');
  }

  // The whole drawing, never above its own size in the page. Where it came to rest is remembered.
  function fit(el) {
    var cy = el._cy;
    cy.fit(undefined, PAD);
    if (cy.zoom() > 1 && !el._full) { cy.zoom(1); cy.center(); }
    el._home = { zoom: cy.zoom(), x: cy.pan('x'), y: cy.pan('y') };
  }
  function zoom(el, factor, at) {
    var cy = el._cy; // it keeps the level between its own minZoom and maxZoom
    cy.zoom({ level: cy.zoom() * factor, renderedPosition: at || { x: cy.width() / 2, y: cy.height() / 2 } });
  }
  var ACTS = {
    in: function (el) { zoom(el, STEP); },
    out: function (el) { zoom(el, 1 / STEP); },
    fit: fit,
    left: function (el) { el._cy.panBy({ x: PAN, y: 0 }); },
    right: function (el) { el._cy.panBy({ x: -PAN, y: 0 }); },
    up: function (el) { el._cy.panBy({ x: 0, y: PAN }); },
    down: function (el) { el._cy.panBy({ x: 0, y: -PAN }); },
  };
  // What a button or a key asks for. Before the drawing there is nothing to move.
  function act(el, name) { if (el._cy) ACTS[name](el); }
  // The box has another height: fit again, unless the reader has moved the drawing.
  function refit(el) {
    var cy = el._cy, home = el._home;
    if (cy && cy.zoom() === home.zoom && cy.pan('x') === home.x && cy.pan('y') === home.y) { cy.resize(); fit(el); }
  }

  // The gestures of a box, wired once: a later drawing in it is found through `el._cy`.
  function wire(el) {
    el._wired = true;
    el.addEventListener('wheel', function (ev) {
      if (!el._cy || !(ev.ctrlKey || ev.metaKey)) return;
      ev.preventDefault();
      zoom(el, ev.deltaY < 0 ? 1.1 : 0.9, { x: ev.offsetX, y: ev.offsetY });
    }, { passive: false });
    el.addEventListener('keydown', function (ev) {
      var name = KEYS[ev.key];
      if (!name || ev.ctrlKey || ev.metaKey || ev.altKey) return; // the browser's own
      ev.preventDefault();
      act(el, name);
    });
    // Cytoscape takes the focus away on a press; a click gives it to the graph, as to any control.
    el.addEventListener('click', function () { el.focus({ preventScroll: true }); });
    // One finger is the page's. Cytoscape listens on the window and holds the page still when the
    // finger starts on a node, so it does not hear that finger move, and it is told that the touch
    // is off, or it would take the end of a swipe for a tap. In the full screen nothing scrolls,
    // and one finger pans. Its zooming is on only while a finger is down: its wheel holds the page.
    ['touchstart', 'touchend', 'touchcancel'].forEach(function (type) {
      el.addEventListener(type, function (ev) { if (el._cy) el._cy.userZoomingEnabled(ev.touches.length > 0); }, { passive: true });
    });
    el.addEventListener('touchend', function (ev) { el._touched = ev.timeStamp; }, { passive: true });
    var from = null;
    el.addEventListener('touchstart', function (ev) { from = ev.touches[0]; }, { passive: true });
    el.addEventListener('touchmove', function (ev) {
      var now = ev.touches[0];
      if (ev.touches.length > 1 || el._full) return;
      ev.stopPropagation();
      if (Math.hypot(now.clientX - from.clientX, now.clientY - from.clientY) > 8) el.dispatchEvent(new TouchEvent('touchcancel', { bubbles: true }));
    }, { passive: true });
  }

  // The first layout that reads in `width`: to the right, down, then down with fewer cards in a row.
  // When none does, the one that comes nearest. `dir` leaves only the layouts of one direction.
  function readable(ELK, proj, dir, size, width) {
    var fits = Math.floor((width - 2 * PAD + 12) / (size.w + 12));
    var ways = [{ dir: 'RIGHT' }, { dir: 'DOWN' }];
    for (var row = fits; row > 0; row--) ways.push({ dir: 'DOWN', row: row });
    ways = ways.filter(function (way) { return !dir || way.dir === dir; });
    function next(i, best) {
      if (i === ways.length) return best;
      return layout(ELK, proj, ways[i].dir, size, ways[i].row).then(function (laid) {
        laid.scale = Math.min(1, (width - 2 * PAD) / laid.width);
        if (laid.scale >= READABLE) return laid;
        return next(i + 1, best && best.scale >= laid.scale ? best : laid);
      });
    }
    return next(0, null);
  }

  // Render `proj` into `el`. opts: { dir, full }; without `dir` the more readable one is taken.
  function render(ELK, cytoscape, el, proj, opts) {
    var width = el.clientWidth;
    var size = width < 640 ? COMPACT : WIDE;
    var touch = coarsePointer();
    if (!el._wired) wire(el);

    return readable(ELK, proj, opts.dir, size, width).then(function (laid) {
      el.textContent = '';
      el.removeAttribute('data-graph-fallback');
      el.style.height = opts.full ? '' : Math.ceil(laid.height * laid.scale) + 2 * PAD + 'px';

      var cy = cytoscape({
        container: el,
        elements: elements(proj, laid, size),
        pixelRatio: Math.max(2, window.devicePixelRatio), // at 1 the small labels lose their last lines
        layout: { name: 'preset', fit: true, padding: PAD },
        style: styles(),
        minZoom: 0.3,
        maxZoom: 2.5,
        autoungrabify: true,
        userZoomingEnabled: false,
      });

      // Light a node's neighbourhood; dim the rest.
      var active = null, tapped = null, answered = 0; // a mouse lights a node too, and that is no first tap
      function lightUp(node) {
        if (active !== node) tapped = null;
        active = node;
        var nb = node.closedNeighborhood();
        cy.elements().addClass('dim');
        nb.removeClass('dim');
        nb.nodes().addClass('lit');
        node.connectedEdges().removeClass('dim').addClass('lit');
      }
      function clearLight() { active = tapped = null; cy.elements().removeClass('dim lit'); }
      cy.on('mouseover', 'node', function (e) {
        lightUp(e.target);
        el.style.cursor = e.target.data('href') ? 'pointer' : '';
      });
      cy.on('mouseout', 'node', function () {
        el.style.cursor = '';
        if (!touch) clearLight();
      });
      // Tapping the background clears a stuck highlight (the only way to reset on touch).
      cy.on('tap', function (e) { if (e.target === cy) clearLight(); });
      // Tap a node: light it; a node with a page opens it (second tap on an
      // already-lit linked node, so touch users see the highlight first).
      cy.on('tap', 'node', function (e) {
        var node = e.target, href = node.data('href');
        if (!href) { lightUp(node); return; }
        // Some browsers send a click after a touch, or in its place: it is that touch.
        var finger = e.originalEvent.timeStamp - el._touched < 1000;
        if (finger && answered === el._touched) return;
        answered = el._touched;
        if (touch && finger && tapped !== node) { lightUp(node); tapped = node; return; }
        window.location.href = href;
      });

      el._cy = cy;
      el._dir = laid.dir;
      el._full = !!opts.full;
      fit(el);
    }).catch(function () {
      // ELK failed: leave the text version in place, and no older drawing to act on.
      el._cy = null;
      el.textContent = textVersion(proj);
      el.setAttribute('data-graph-fallback', 'text');
    });
  }

  window.weaponGraph = { render: render, textVersion: textVersion, act: act, refit: refit };
})();
