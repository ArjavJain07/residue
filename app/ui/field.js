// One small square for every entry on the PC. The few that matter are coloured, so the numbers get a size.
"use strict";

class Field {
  constructor(canvas) {
    this.canvas = canvas;
    this.context = canvas.getContext("2d");
    this.cells = [];
    this.filled = 0;
    this.still = matchMedia("(prefers-reduced-motion: reduce)");
    new ResizeObserver(() => this.layout()).observe(canvas);
    canvas.addEventListener("pointermove", (e) => {
      const cell = this.at(e);
      canvas.style.cursor = cell && this.pick && cell.row !== undefined ? "pointer" : "";
      canvas.title = (cell && cell.title) || "";
    });
    canvas.addEventListener("click", (e) => {
      const cell = this.at(e);
      if (cell && this.pick && cell.row !== undefined) this.pick(cell.row);
    });
  }

  // marks: [{ level, row, title }]. They are spread out in the same way every time.
  set(total, marks = [], fraction = 1) {
    this.cells = Array.from({ length: Math.max(total, marks.length, 1) }, () => ({ level: "cell", shown: 0 }));
    let seed = 7;
    const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
    this.order = this.cells.map((_, i) => i);
    for (let i = this.order.length - 1; i > 0; i--) {
      const j = Math.floor(random() * (i + 1));
      [this.order[i], this.order[j]] = [this.order[j], this.order[i]];
    }
    marks.forEach((m, i) => Object.assign(this.cells[this.order[i]], m));
    this.fill(fraction);
    this.layout();
  }
  fill(fraction) {
    this.filled = Math.round(Math.min(1, Math.max(0, fraction)) * this.cells.length);
    (this.order || []).forEach((cell, i) => (this.cells[cell].goal = i < this.filled ? 1 : 0));
    this.run();
  }

  layout() {
    const box = this.canvas.getBoundingClientRect();
    if (!box.width || !box.height || !this.cells.length) return;
    const scale = devicePixelRatio || 1;
    this.canvas.width = Math.round(box.width * scale);
    this.canvas.height = Math.round(box.height * scale);
    // The biggest squares that still fit, in whole pixels so that the edges stay sharp.
    let size = Math.floor(Math.sqrt((this.canvas.width * this.canvas.height) / this.cells.length));
    const fits = (s) => Math.floor(this.canvas.width / s) * Math.floor(this.canvas.height / s) >= this.cells.length;
    while (size > 2 && !fits(size)) size--;
    size = Math.min(size, Math.round(30 * scale));
    this.size = size;
    this.columns = Math.floor(this.canvas.width / size);
    this.scale = scale;
    this.draw();
  }
  at(event) {
    if (!this.size) return null;
    const x = Math.floor((event.offsetX * this.scale) / this.size);
    const y = Math.floor((event.offsetY * this.scale) / this.size);
    return x < this.columns ? this.cells[y * this.columns + x] : null;
  }

  run() {
    if (this.still.matches) this.cells.forEach((c) => (c.shown = c.goal));
    if (!this.frame) this.frame = requestAnimationFrame(() => this.step());
  }
  step() {
    this.frame = 0;
    let moving = false;
    for (const c of this.cells) {
      const gap = c.goal - c.shown;
      if (Math.abs(gap) < 0.02) c.shown = c.goal;
      else { c.shown += gap * 0.16; moving = true; }
    }
    this.draw();
    if (moving) this.run();
  }
  draw() {
    if (!this.size) return;
    const { context: g, size } = this;
    const style = getComputedStyle(document.documentElement);
    const color = (name) => style.getPropertyValue("--" + name).trim();
    const colors = { cell: color("cell"), high: color("high"), notice: color("amber"), new: color("new") };
    const empty = color("empty");
    const side = Math.max(1, size - Math.max(1, Math.round(size * 0.24)));
    const round = size >= 7 ? side * 0.18 : 0;
    g.clearRect(0, 0, this.canvas.width, this.canvas.height);
    const square = (i, s, fill) => {
      const inset = (side - s) / 2;
      const x = (i % this.columns) * size + inset;
      const y = Math.floor(i / this.columns) * size + inset;
      g.fillStyle = fill;
      if (round) { g.beginPath(); g.roundRect(x, y, s, s, round); g.fill(); } else g.fillRect(x, y, s, s);
    };
    this.cells.forEach((c, i) => {
      if (c.shown < 1) square(i, side, empty);
      if (c.shown > 0.02) square(i, side * (0.4 + 0.6 * c.shown), colors[c.level] || colors.cell);
    });
  }
}
