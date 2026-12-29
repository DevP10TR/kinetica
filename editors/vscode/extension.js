// Kinetica in VS Code. All knowledge is in kin.exe; this only asks it and shows the answers.
"use strict";
const vscode = require("vscode");
const path = require("path");
const { spawn } = require("child_process");
const { read, unit } = require("./answers");

const NAME = "kinetica";
const kin = () => vscode.workspace.getConfiguration(NAME).get("path") || "kin";
let told = false;

/** Runs kin with this input; gives its output and exit code, or null when there is no kin. */
function ask(args, input, cwd, stop) {
  return new Promise((done) => {
    const p = spawn(kin(), args, { cwd, windowsHide: true, env: { ...process.env, NO_COLOR: "1" } });
    let out = "";
    const late = setTimeout(() => p.kill(), 15000);
    p.stdout.setEncoding("utf8").on("data", (t) => (out += t));
    p.stderr.resume();
    p.stdin.on("error", () => {});
    p.on("error", () => {
      clearTimeout(late);
      if (!told) {
        told = true;
        vscode.window.showErrorMessage("Kinetica: the command `kin` was not found. Run `kin.exe install`, or set `kinetica.path`.");
      }
      done(null);
    });
    p.on("close", (code) => {
      clearTimeout(late);
      done({ out, code });
    });
    if (stop) stop.onCancellationRequested(() => p.kill());
    p.stdin.end(input || "");
  });
}

const folder = (doc) => (doc.uri.scheme === "file" ? path.dirname(doc.fileName) : undefined);

function activate(context) {
  const add = (...v) => context.subscriptions.push(...v);
  const problems = vscode.languages.createDiagnosticCollection(NAME);
  const waiting = new Map();
  const fixes = new Map();
  add(problems);

  async function check(doc) {
    if (doc.languageId !== NAME || doc.uri.scheme !== "file") return;
    const key = doc.uri.toString();
    const version = doc.version;
    const r = await ask(["check", doc.fileName, "--editor"], doc.getText(), folder(doc));
    if (!r || doc.isClosed || doc.version !== version) return;
    const all = [];
    const repairs = [];
    for (const d of read(r.out)) {
      const here = path.resolve(folder(doc), d.file).toLowerCase() === doc.fileName.toLowerCase();
      const spot = ([line, col]) => {
        const l = Math.min(Math.max(line - 1, 0), doc.lineCount - 1);
        return new vscode.Position(l, unit(doc.lineAt(l).text, col));
      };
      // A mistake in another file stands at the top, with its place.
      const at = here ? spot([d.line, d.col]) : new vscode.Position(0, 0);
      const range = (here && doc.getWordRangeAtPosition(at)) || new vscode.Range(at, at.translate(0, 1));
      const text = (here ? "" : `${d.file}:${d.line}: `) + d.message + (d.hint ? `\n${d.hint}` : "");
      const x = new vscode.Diagnostic(range, text, vscode.DiagnosticSeverity.Error);
      x.code = d.code;
      x.source = NAME;
      all.push(x);
      if (here && d.fix) repairs.push({ x, name: d.fix.name, version, edits: d.fix.edits.map((e) => new vscode.TextEdit(new vscode.Range(spot(e.from), spot(e.to)), e.text)) });
    }
    problems.set(doc.uri, all);
    fixes.set(key, repairs);
  }
  const later = (doc) => {
    const key = doc.uri.toString();
    clearTimeout(waiting.get(key));
    waiting.set(key, setTimeout(() => (waiting.delete(key), check(doc)), 250));
  };
  add(
    vscode.workspace.onDidOpenTextDocument(check),
    vscode.workspace.onDidChangeTextDocument((e) => e.document.languageId === NAME && later(e.document)),
    // Another file may use the saved one.
    vscode.workspace.onDidSaveTextDocument((d) => d.languageId === NAME && vscode.workspace.textDocuments.forEach(check)),
    vscode.workspace.onDidCloseTextDocument((d) => {
      const key = d.uri.toString();
      clearTimeout(waiting.get(key));
      waiting.delete(key);
      fixes.delete(key);
      problems.delete(d.uri);
    }),
  );
  vscode.workspace.textDocuments.forEach(check);

  add(
    vscode.languages.registerCodeActionsProvider(NAME, {
      provideCodeActions: (doc, range) =>
        (fixes.get(doc.uri.toString()) || [])
          .filter((f) => f.version === doc.version && f.x.range.intersection(range))
          .map((f) => {
            const a = new vscode.CodeAction(f.name.split("\n")[0] || "Repair", vscode.CodeActionKind.QuickFix);
            a.edit = new vscode.WorkspaceEdit();
            a.edit.set(doc.uri, f.edits);
            a.diagnostics = [f.x];
            a.isPreferred = true;
            return a;
          }),
    }),
    vscode.languages.registerDocumentFormattingEditProvider(NAME, { provideDocumentFormattingEdits: (doc) => rewrite(doc, "nice") }),
    vscode.languages.registerHoverProvider(NAME, {
      async provideHover(doc, at, stop) {
        const range = doc.getWordRangeAtPosition(at, /[A-Za-z_][\w.]*/);
        if (!range) return;
        const whole = doc.getText(range);
        const own = places(doc).find((p) => p.name === whole);
        if (own) return new vscode.Hover(new vscode.MarkdownString().appendCodeblock(doc.lineAt(own.line).text.trim(), NAME), range);
        const r = await ask(["learn", whole.split(".").pop()], "", folder(doc), stop);
        if (!r || r.code || stop.isCancellationRequested || /^nothing matches/.test(r.out) || r.out.length > 1500) return;
        return new vscode.Hover(new vscode.MarkdownString().appendCodeblock(r.out.trim(), NAME), range);
      },
    }),
    vscode.languages.registerDefinitionProvider(NAME, {
      async provideDefinition(doc, at) {
        const range = doc.getWordRangeAtPosition(at);
        if (!range) return;
        const name = doc.getText(range);
        const docs = [doc];
        for (const m of doc.getText().matchAll(/^use ([\w/.-]+)/gm)) {
          try {
            docs.push(await vscode.workspace.openTextDocument(path.resolve(folder(doc) || "", `${m[1]}.kin`)));
          } catch {
            // A module of Kinetica itself has no file.
          }
        }
        for (const d of docs) {
          const p = places(d).find((p) => p.name === name);
          if (p) return new vscode.Location(d.uri, new vscode.Position(p.line, 0));
        }
      },
    }),
    vscode.languages.registerDocumentSymbolProvider(NAME, {
      provideDocumentSymbols: (doc) =>
        places(doc).map((p) => {
          const kind = { to: "Function", thing: "Struct", kind: "Enum", test: "Event", start: "Function" }[p.what] || "Constant";
          return new vscode.DocumentSymbol(p.name, "", vscode.SymbolKind[kind], new vscode.Range(p.line, 0, p.end, 0), doc.lineAt(p.line).range);
        }),
    }),
  );

  async function rewrite(doc, how) {
    // It works on a file, so what is not saved yet goes into one next to nothing else.
    const os = require("os");
    const fs = require("fs").promises;
    const dir = await fs.mkdtemp(path.join(os.tmpdir(), "kin-"));
    try {
      const f = path.join(dir, "a.kin");
      await fs.writeFile(f, doc.getText());
      const r = await ask([how, f], "", folder(doc));
      if (!r || r.code || !r.out.trim()) {
        if (r) vscode.window.showWarningMessage("Kinetica: repair the errors first.");
        return [];
      }
      return [vscode.TextEdit.replace(new vscode.Range(0, 0, doc.lineCount, 0), r.out.replace(/\r\n/g, "\n"))];
    } finally {
      await fs.rm(dir, { recursive: true, force: true });
    }
  }

  const command = (name, f) =>
    add(
      vscode.commands.registerCommand(`${NAME}.${name}`, async () => {
        const doc = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document;
        if (!doc || doc.languageId !== NAME) return;
        if (name !== "short" && !(await doc.save()) && doc.isDirty) return;
        await f(doc);
      }),
    );
  const inTerminal = (what) => (doc) => {
    if (!vscode.workspace.isTrusted) return;
    const task = new vscode.Task({ type: "process" }, vscode.TaskScope.Workspace, `${what} ${path.basename(doc.fileName)}`, NAME, new vscode.ProcessExecution(kin(), [what, doc.fileName], { cwd: folder(doc) }));
    task.presentationOptions = { clear: true, focus: true, panel: vscode.TaskPanelKind.Shared };
    return vscode.tasks.executeTask(task);
  };
  command("run", inTerminal("run"));
  command("test", inTerminal("test"));
  command("debug", (doc) => vscode.debug.startDebugging(vscode.workspace.getWorkspaceFolder(doc.uri), { type: NAME, request: "launch", name: "Kinetica", program: doc.fileName }));
  command("short", async (doc) => {
    const e = new vscode.WorkspaceEdit();
    e.set(doc.uri, await rewrite(doc, "short"));
    await vscode.workspace.applyEdit(e);
  });

  add(
    vscode.debug.registerDebugConfigurationProvider(NAME, {
      resolveDebugConfiguration(where, c) {
        const doc = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document;
        if (!c.type && doc && doc.languageId === NAME) c = { type: NAME, request: "launch", name: "Kinetica", program: doc.fileName };
        if (!c.program) return;
        if (!c.cwd) c.cwd = where ? where.uri.fsPath : path.dirname(c.program);
        return c;
      },
    }),
    vscode.debug.registerDebugAdapterDescriptorFactory(NAME, { createDebugAdapterDescriptor: () => new vscode.DebugAdapterExecutable(kin(), ["debug-server"]) }),
  );
}

/** Everything a file defines: name, word before it, first line and the line after its end. */
function places(doc) {
  const v = [];
  for (let i = 0; i < doc.lineCount; i++) {
    const t = doc.lineAt(i).text;
    if (!/^[^\s#]/.test(t)) continue;
    if (v.length && v[v.length - 1].end < 0) v[v.length - 1].end = i;
    const m = /^(to|thing|kind)\s+(\w+)|^(test)\s+"([^"]*)"|^(start)\b|^(const)\s+(\w+)/.exec(t);
    if (m) v.push({ what: m[1] || m[3] || m[5] || m[6], name: m[2] || m[4] || m[5] || m[7] || "test", line: i, end: -1 });
  }
  if (v.length && v[v.length - 1].end < 0) v[v.length - 1].end = doc.lineCount - 1;
  v.forEach((p) => (p.end = Math.max(p.end, p.line)));
  return v;
}

module.exports = { activate, deactivate() {} };
