// What `kin check FILE --editor` says, without anything of VS Code, so it can be tested alone.
"use strict";

const plain = (t) => t.replace(/\\(.)/g, (_, c) => (c === "n" ? "\n" : c === "t" ? "\t" : c));

/** Lines with tabs: code, file, line, column, message, hint, name of the fix, then its changes. */
function read(out) {
  return out.split(/\r?\n/).filter((l) => /^[A-Z]\d+\t/.test(l)).map((l) => {
    const f = l.split("\t");
    const d = { code: f[0], file: plain(f[1]), line: +f[2], col: +f[3], message: plain(f[4]), hint: plain(f[5] || ""), fix: null };
    if (f.length > 6) {
      d.fix = { name: plain(f[6]), edits: [] };
      for (let i = 7; i + 4 < f.length; i += 5) d.fix.edits.push({ from: [+f[i], +f[i + 1]], to: [+f[i + 2], +f[i + 3]], text: plain(f[i + 4]) });
    }
    return d;
  });
}

/** Kinetica counts letters, VS Code counts UTF-16 units. */
function unit(line, col) {
  let n = 0;
  for (const c of line) {
    if (--col < 1) break;
    n += c.length;
  }
  return n;
}

module.exports = { read, unit };
