var LRCharts = (function () {
  "use strict";
  var NS = "http://www.w3.org/2000/svg";
  function svg(tag, attrs) {
    var n = document.createElementNS(NS, tag);
    Object.keys(attrs).forEach(function (k) { if (k === "text") { n.textContent = attrs[k]; } else { n.setAttribute(k, attrs[k]); } });
    return n;
  }
  function clip(text, n) { text = text == null ? "" : String(text); return text.length > n ? text.slice(0, n - 1) + "…" : text; }
  function label(x, y, text, n) {
    var t = svg("text", { x: x, y: y, text: clip(text, n) });
    t.appendChild(svg("title", { text: String(text == null ? "" : text) }));
    return t;
  }
  function bars(title, items, top, bare) {
    var lw = 150, bw = 200, w = lw + bw + 290, y0 = bare ? 2 : 18, h = 18 * items.length + y0 + 2;
    var max = top || Math.max.apply(null, items.map(function (i) { return i.v || 0; }).concat([1]));
    var g = svg("svg", { "class": "chart", width: w, height: h, viewBox: "0 0 " + w + " " + h, role: "img", "aria-label": title });
    if (!bare) g.appendChild(svg("text", { x: 0, y: 12, text: title }));
    items.forEach(function (it, i) {
      var y = y0 + i * 18;
      g.appendChild(svg("rect", { "class": "bg", x: lw, y: y, width: bw, height: 12 }));
      g.appendChild(svg("rect", { "class": it.cls, x: lw, y: y, width: Math.round(bw * Math.min(it.v || 0, max) / max), height: 12 }));
      g.appendChild(label(0, y + 10, it.k, 24));
      g.appendChild(label(lw + bw + 6, y + 10, it.t, 44));
    });
    return g;
  }
  function meter(used, total, unit) {
    var text = used + "/" + total + unit;
    var g = svg("svg", { "class": "chart meter", width: 90 + 7 * text.length, height: 14, role: "img", "aria-label": used + " of " + total + " " + unit });
    g.appendChild(svg("rect", { "class": "bg", x: 0, y: 1, width: 80, height: 12 }));
    g.appendChild(svg("rect", { "class": "m", x: 0, y: 1, width: total ? Math.round(80 * Math.min(used, total) / total) : 0, height: 12 }));
    g.appendChild(svg("text", { x: 86, y: 11, text: text }));
    return g;
  }
  return { bars: bars, meter: meter, clip: clip };
}());
