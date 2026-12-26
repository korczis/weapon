/*
 * weapon — "network live" graphs.
 *
 * One projection → ELK Layered (in elk.bundled.js) → fixed positions on
 * Cytoscape.js. The owner's standard: node graphs are Cytoscape laid out by ELK
 * everywhere, in the homenet "network live" style — nodes as cards that link to
 * their page, edges coloured and dashed by kind, a node's edges lit on hover or
 * focus, a layout the reader can flip. The drawing fits its box and the page
 * never scrolls sideways; a text version comes from the same projection.
 *
 * Vanilla, self-hosted, loaded on use. ELK and Cytoscape are provided by the
 * caller (loaded lazily); this module only wires them together.
 */
(function () {
  'use strict';

  // Role / kind → colour. Tokens mirror the site's accessible palette.
  var ROLE = {
    core: { fill: '#1a56db', text: '#ffffff', w: 150, h: 46 },
    offense: { fill: '#e02424', text: '#ffffff', w: 132, h: 40 },
    defense: { fill: '#0e9f6e', text: '#ffffff', w: 132, h: 40 },
    surface: { fill: '#9333ea', text: '#ffffff', w: 126, h: 40 },
    peer: { fill: '#5850ec', text: '#ffffff', w: 126, h: 40 },
    kind: { fill: '#1f3a8a', text: '#ffffff', w: 132, h: 38 },
    leaf: { fill: '#e5edff', text: '#0b1020', w: 150, h: 34 },
  };
  var EDGE = {
    offense: { color: '#e02424', dashed: false },
    defense: { color: '#0e9f6e', dashed: false },
    surface: { color: '#9333ea', dashed: true },
    peer: { color: '#8b93f8', dashed: true },
    kind: { color: '#94a3b8', dashed: false },
    default: { color: '#cbd5e1', dashed: false },
  };
  var ROLE_DARK = {
    core: '#3b82f6', offense: '#f05252', defense: '#31c48d', surface: '#ac6bff',
    peer: '#8da2fb', kind: '#1e40af', leaf: '#1e293b',
  };

  function dims(role) { return ROLE[role] || ROLE.leaf; }

  // Lay a projection out with ELK Layered. `dir` is 'RIGHT' or 'DOWN'.
  function layout(ELK, proj, dir) {
    var elk = new ELK();
    var graph = {
      id: 'root',
      layoutOptions: {
        'elk.algorithm': 'layered',
        'elk.direction': dir,
        'elk.layered.spacing.nodeNodeBetweenLayers': '56',
        'elk.spacing.nodeNode': '26',
        'elk.layered.considerModelOrder.strategy': 'NODES_AND_EDGES',
        'elk.edgeRouting': 'ORTHOGONAL',
      },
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

  function styles(dark) {
    var rc = function (role) { return dark ? (ROLE_DARK[role] || ROLE_DARK.leaf) : dims(role).fill; };
    var base = [
      {
        selector: 'node',
        style: {
          shape: 'round-rectangle',
          'background-color': function (n) { return rc(n.data('role')); },
          label: 'data(label)',
          color: function (n) { return n.data('role') === 'leaf' && !dark ? '#0b1020' : '#ffffff'; },
          'font-size': 11,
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
          'transition-duration': '140ms',
        },
      },
      {
        selector: 'node[href]',
        style: { 'overlay-opacity': 0 },
      },
      {
        selector: 'edge',
        style: {
          width: 1.8,
          'curve-style': 'taxi',
          'taxi-direction': 'auto',
          'taxi-turn': '28px',
          'line-color': function (e) { return (EDGE[e.data('kind')] || EDGE.default).color; },
          'line-style': function (e) { return (EDGE[e.data('kind')] || EDGE.default).dashed ? 'dashed' : 'solid'; },
          'target-arrow-shape': 'triangle',
          'target-arrow-color': function (e) { return (EDGE[e.data('kind')] || EDGE.default).color; },
          'arrow-scale': 0.8,
          opacity: 0.85,
          'transition-property': 'opacity, width',
          'transition-duration': '140ms',
        },
      },
      { selector: '.dim', style: { opacity: 0.12 } },
      { selector: 'edge.lit', style: { width: 3, opacity: 1 } },
      { selector: 'node.lit', style: { 'border-width': 3, 'border-color': dark ? '#f1f5f9' : '#1a56db' } },
    ];
    return base;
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

  // Render `proj` into the element `el`. `opts`: { dark, onReady }.
  function render(ELK, cytoscape, el, proj, opts) {
    opts = opts || {};
    if (!ELK || !cytoscape || !el || !proj || !proj.nodes || !proj.nodes.length) return;
    var dark = !!opts.dark;
    var wide = el.clientWidth >= 520;
    var dir = opts.dir || (wide ? 'RIGHT' : 'DOWN');

    layout(ELK, proj, dir).then(function (pos) {
      el.textContent = '';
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
        layout: { name: 'preset', fit: true, padding: 18 },
        style: styles(dark),
        minZoom: 0.3,
        maxZoom: 2.5,
        wheelSensitivity: 0.2,
        autoungrabify: true,
      });

      // Plain wheel scrolls the page; Ctrl/Cmd + wheel zooms the graph.
      cy.userZoomingEnabled(false);
      el.addEventListener('wheel', function (ev) {
        if (!(ev.ctrlKey || ev.metaKey)) return;
        ev.preventDefault();
        var z = cy.zoom() * (ev.deltaY < 0 ? 1.1 : 0.9);
        cy.zoom({ level: Math.max(0.3, Math.min(2.5, z)), renderedPosition: { x: ev.offsetX, y: ev.offsetY } });
      }, { passive: false });

      // Light a node's neighbourhood on hover / focus; dim the rest.
      function lightUp(node) {
        var nb = node.closedNeighborhood();
        cy.elements().addClass('dim');
        nb.removeClass('dim');
        nb.nodes().addClass('lit');
        node.connectedEdges().removeClass('dim').addClass('lit');
      }
      function clearLight() { cy.elements().removeClass('dim lit'); }
      cy.on('mouseover', 'node', function (e) { lightUp(e.target); });
      cy.on('mouseout', 'node', clearLight);
      cy.on('tapstart', 'node', function (e) { lightUp(e.target); });

      // A node with a page opens it on tap.
      cy.on('tap', 'node[href]', function (e) {
        var href = e.target.data('href');
        if (href) window.location.href = href;
      });
      cy.nodes('[href]').forEach(function (n) {
        n.style('cursor', 'pointer');
      });

      cy.fit(undefined, 18);
      if (opts.onReady) opts.onReady(cy);
      el._cy = cy;
    }).catch(function () {
      // ELK failed: leave the text version in place.
      el.textContent = textVersion(proj);
      el.setAttribute('data-graph-fallback', 'text');
    });
  }

  window.weaponGraph = { render: render, textVersion: textVersion };
})();
