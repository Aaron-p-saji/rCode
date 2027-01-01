//! Embedded JS Extension Host runtime & P0 `vscode.*` API shim (T041-T042 / ADR-0014).
//!
//! Speaks OxideCode's exact 13-byte big-endian `oxide-rpc` binary wire protocol over stdio
//! pipes, redirects `console.log` to `stderr` so stdout stays strictly binary-framed, and
//! intercepts `require("vscode")` via `Module._load` to expose live P0 VS Code APIs.

/// Self-contained CommonJS bootstrapper executed inside the isolated Extension Host worker process.
pub const OXIDE_EXT_HOST_RUNTIME_CJS: &str = r##"'use strict';

const Module = require('module');
const fs = require('fs');
const path = require('path');
const { pathToFileURL } = require('url');

// Keep stdout strictly reserved for 13-byte big-endian binary oxide-rpc frames.
const rawStdoutWrite = process.stdout.write.bind(process.stdout);
console.log = (...args) => process.stderr.write('[ext-host] ' + args.map(String).join(' ') + '\n');
console.info = console.log;
console.warn = (...args) => process.stderr.write('[ext-host:warn] ' + args.map(String).join(' ') + '\n');
console.error = (...args) => process.stderr.write('[ext-host:err] ' + args.map(String).join(' ') + '\n');

const MSG = {
  RequestJsonArgs: 1,
  RequestJsonArgsWithCancellation: 2,
  Acknowledged: 5,
  Cancel: 6,
  ReplyOkEmpty: 7,
  ReplyOkBuffer: 8,
  ReplyOkJson: 9,
  ReplyErrError: 10,
  ReplyErrEmpty: 11,
};

const MAIN_CTX = {
  MainThreadCommands: 1,
  MainThreadConfiguration: 2,
  MainThreadDocuments: 3,
  MainThreadTextEditors: 4,
  MainThreadBulkEdits: 5,
  MainThreadDiagnostics: 6,
  MainThreadLanguageFeatures: 7,
  MainThreadMessageService: 8,
  MainThreadQuickOpen: 9,
  MainThreadStatusBar: 10,
  MainThreadOutputService: 11,
  MainThreadTreeViews: 12,
  MainThreadFileSystem: 13,
  MainThreadWorkspace: 14,
  MainThreadTerminalService: 15,
  MainThreadDebugService: 16,
  MainThreadScm: 17,
  MainThreadWebviews: 18,
  MainThreadSecretState: 19,
  MainThreadAuthentication: 20,
  MainThreadNotebooks: 21,
  MainThreadLanguageModels: 22,
  MainThreadChatAgents: 23,
  MainThreadMcp: 24,
  MainThreadTask: 25,
  MainThreadTesting: 26,
  MainThreadComments: 27,
  MainThreadNativeOps: 28,
};

const EXT_CTX = {
  ExtHostExtensionService: 101,
  ExtHostCommands: 102,
  ExtHostConfiguration: 103,
  ExtHostDocumentsAndEditors: 104,
  ExtHostDocuments: 105,
  ExtHostLanguageFeatures: 106,
  ExtHostWorkspace: 110,
  ExtHostTerminalService: 111,
  ExtHostDebugService: 112,
  ExtHostWebviews: 113,
  ExtHostSecretState: 114,
  ExtHostAuthentication: 115,
  ExtHostTask: 116,
  ExtHostScm: 117,
  ExtHostTesting: 118,
};

// --- 13-byte big-endian oxide-rpc wire client/server ---
let nextReqId = 1;
const pendingCalls = new Map();
const inFlightTokens = new Map();
const extHandlers = new Map();

function sendFrame(msgType, reqId, ackOrMeta, payloadBuf) {
  const payload = payloadBuf || Buffer.alloc(0);
  const header = Buffer.alloc(13);
  header.writeUInt8(msgType, 0);
  header.writeUInt32BE(reqId >>> 0, 1);
  header.writeUInt32BE(ackOrMeta >>> 0, 5);
  header.writeUInt32BE(payload.length >>> 0, 9);
  rawStdoutWrite(Buffer.concat([header, payload]));
}

function callMain(rpcId, method, args = []) {
  const reqId = nextReqId++;
  const payload = Buffer.from(JSON.stringify({ rpcId, method, args }), 'utf8');
  return new Promise((resolve, reject) => {
    pendingCalls.set(reqId, { resolve, reject });
    sendFrame(MSG.RequestJsonArgs, reqId, 0, payload);
  });
}

let rxBuffer = Buffer.alloc(0);
process.stdin.on('data', (chunk) => {
  rxBuffer = Buffer.concat([rxBuffer, chunk]);
  while (rxBuffer.length >= 13) {
    const msgType = rxBuffer.readUInt8(0);
    const reqId = rxBuffer.readUInt32BE(1);
    const payloadLen = rxBuffer.readUInt32BE(9);
    if (rxBuffer.length < 13 + payloadLen) break;
    const payload = rxBuffer.subarray(13, 13 + payloadLen);
    rxBuffer = rxBuffer.subarray(13 + payloadLen);
    handleIncomingFrame(msgType, reqId, payload);
  }
});

process.stdin.on('end', () => process.exit(0));

async function handleIncomingFrame(msgType, reqId, payload) {
  if (msgType === MSG.Cancel) {
    const cts = inFlightTokens.get(reqId);
    if (cts) {
      cts.cancel();
      inFlightTokens.delete(reqId);
    }
    return;
  }

  if (msgType === MSG.ReplyOkEmpty) {
    const p = pendingCalls.get(reqId);
    if (p) { pendingCalls.delete(reqId); p.resolve(undefined); }
    return;
  }
  if (msgType === MSG.ReplyOkJson) {
    const p = pendingCalls.get(reqId);
    if (p) {
      pendingCalls.delete(reqId);
      try { p.resolve(JSON.parse(payload.toString('utf8'))); }
      catch (e) { p.reject(e); }
    }
    return;
  }
  if (msgType === MSG.ReplyErrError) {
    const p = pendingCalls.get(reqId);
    if (p) {
      pendingCalls.delete(reqId);
      try {
        const body = JSON.parse(payload.toString('utf8'));
        const err = new Error(body.message || 'Remote RPC error');
        err.name = body.name || 'RpcError';
        p.reject(err);
      } catch (e) {
        p.reject(new Error('Remote RPC error'));
      }
    }
    return;
  }

  if (msgType === MSG.RequestJsonArgs || msgType === MSG.RequestJsonArgsWithCancellation) {
    let req;
    try {
      req = JSON.parse(payload.toString('utf8'));
    } catch (err) {
      sendErrorReply(reqId, 'SerializationError', String(err));
      return;
    }

    const handler = extHandlers.get(req.rpcId);
    if (!handler) {
      sendErrorReply(reqId, 'UnknownProxy', `No ExtHost handler registered for rpcId ${req.rpcId}`);
      return;
    }

    const cts = new CancellationTokenSource();
    if (msgType === MSG.RequestJsonArgsWithCancellation) {
      inFlightTokens.set(reqId, cts);
    }

    try {
      const result = await handler(req.method, req.args || [], cts.token);
      inFlightTokens.delete(reqId);
      if (result === undefined || result === null) {
        sendFrame(MSG.ReplyOkEmpty, reqId, 0, null);
      } else {
        const encoded = Buffer.from(JSON.stringify(result), 'utf8');
        sendFrame(MSG.ReplyOkJson, reqId, 0, encoded);
      }
    } catch (err) {
      inFlightTokens.delete(reqId);
      sendErrorReply(reqId, (err && err.name) || 'ExtensionError', (err && err.message) || String(err));
    }
  }
}

function sendErrorReply(reqId, name, message) {
  const body = Buffer.from(JSON.stringify({ name, message, code: null }), 'utf8');
  sendFrame(MSG.ReplyErrError, reqId, 0, body);
}

// --- Core VS Code P0 Data Types ---
class Disposable {
  constructor(callOnDispose) {
    this._cb = callOnDispose;
    this._disposed = false;
  }
  dispose() {
    if (!this._disposed) {
      this._disposed = true;
      if (typeof this._cb === 'function') this._cb();
    }
  }
  static from(...items) {
    return new Disposable(() => {
      for (const it of items) {
        if (it && typeof it.dispose === 'function') it.dispose();
      }
    });
  }
}

class EventEmitter {
  constructor() {
    this._listeners = new Set();
    this.event = (listener, thisArgs, disposables) => {
      const fn = thisArgs ? listener.bind(thisArgs) : listener;
      this._listeners.add(fn);
      const d = new Disposable(() => this._listeners.delete(fn));
      if (Array.isArray(disposables)) disposables.push(d);
      return d;
    };
  }
  fire(data) {
    for (const fn of Array.from(this._listeners)) {
      try { fn(data); } catch (e) { console.error(e); }
    }
  }
  dispose() { this._listeners.clear(); }
}

class CancellationTokenSource {
  constructor() {
    this._emitter = new EventEmitter();
    this._cancelled = false;
    const self = this;
    this.token = {
      get isCancellationRequested() { return self._cancelled; },
      onCancellationRequested: this._emitter.event,
    };
  }
  cancel() {
    if (!this._cancelled) {
      this._cancelled = true;
      this._emitter.fire(undefined);
    }
  }
  dispose() { this._emitter.dispose(); }
}

class Uri {
  constructor(scheme, authority, p, query, fragment) {
    this.scheme = scheme || 'file';
    this.authority = authority || '';
    this.path = p || '';
    this.query = query || '';
    this.fragment = fragment || '';
  }
  get fsPath() {
    if (this.scheme === 'file' && /^\/[a-zA-Z]:/.test(this.path)) {
      return process.platform === 'win32'
        ? this.path.slice(1).replace(/\//g, '\\')
        : this.path.slice(1);
    }
    return this.path;
  }
  with(change) {
    return new Uri(
      change.scheme !== undefined ? change.scheme : this.scheme,
      change.authority !== undefined ? change.authority : this.authority,
      change.path !== undefined ? change.path : this.path,
      change.query !== undefined ? change.query : this.query,
      change.fragment !== undefined ? change.fragment : this.fragment
    );
  }
  toString() {
    let out = `${this.scheme}:`;
    if (this.authority || this.scheme === 'file') out += `//${this.authority}`;
    out += this.path;
    if (this.query) out += `?${this.query}`;
    if (this.fragment) out += `#${this.fragment}`;
    return out;
  }
  toJSON() {
    return {
      $mid: 1,
      scheme: this.scheme,
      authority: this.authority,
      path: this.path,
      query: this.query,
      fragment: this.fragment,
      external: this.toString(),
    };
  }
  static file(fsPath) {
    let raw = String(fsPath);
    if (raw.startsWith('\\\\?\\UNC\\') || raw.startsWith('//?/UNC/')) {
      raw = '//' + raw.slice(8);
    } else if (raw.startsWith('\\\\?\\') || raw.startsWith('//?/')) {
      raw = raw.slice(4);
    }
    let p = raw.replace(/\\/g, '/');
    if (/^[A-Za-z]:/.test(p)) p = '/' + p[0].toLowerCase() + p.slice(1);
    else if (!p.startsWith('/')) p = '/' + p;
    return new Uri('file', '', p, '', '');
  }
  static parse(value) {
    if (value && typeof value === 'object' && value.scheme) {
      return new Uri(value.scheme, value.authority, value.path, value.query, value.fragment);
    }
    const str = String(value);
    const idx = str.indexOf(':');
    if (idx <= 0) return Uri.file(str);
    const scheme = str.slice(0, idx);
    let rest = str.slice(idx + 1);
    let authority = '';
    if (rest.startsWith('//')) {
      rest = rest.slice(2);
      const slash = rest.indexOf('/');
      if (slash >= 0) { authority = rest.slice(0, slash); rest = rest.slice(slash); }
      else { authority = rest; rest = ''; }
    }
    return new Uri(scheme, authority, rest, '', '');
  }
  static joinPath(base, ...segments) {
    const joined = path.posix.join(base.path, ...segments.map((s) => String(s).replace(/\\/g, '/')));
    return base.with({ path: joined });
  }
}

class Position {
  constructor(line, character) { this.line = line; this.character = character; }
  isEqual(other) { return this.line === other.line && this.character === other.character; }
  isBefore(other) { return this.line < other.line || (this.line === other.line && this.character < other.character); }
  isAfter(other) { return !this.isBefore(other) && !this.isEqual(other); }
  translate(lineDelta = 0, charDelta = 0) { return new Position(this.line + lineDelta, this.character + charDelta); }
  with(line, character) { return new Position(line ?? this.line, character ?? this.character); }
}

class Range {
  constructor(start, end, endLine, endChar) {
    if (typeof start === 'number') {
      this.start = new Position(start, end);
      this.end = new Position(endLine, endChar);
    } else {
      this.start = start;
      this.end = end;
    }
  }
  get isEmpty() { return this.start.isEqual(this.end); }
  get isSingleLine() { return this.start.line === this.end.line; }
}

class Selection extends Range {
  constructor(anchor, active, activeLine, activeChar) {
    const a = typeof anchor === 'number' ? new Position(anchor, active) : anchor;
    const b = typeof anchor === 'number' ? new Position(activeLine, activeChar) : active;
    super(a.isBefore(b) ? a : b, a.isBefore(b) ? b : a);
    this.anchor = a;
    this.active = b;
  }
}

class Location {
  constructor(uri, rangeOrPos) {
    this.uri = uri;
    this.range = rangeOrPos instanceof Range ? rangeOrPos : new Range(rangeOrPos, rangeOrPos);
  }
}

class MarkdownString {
  constructor(value = '', supportThemeIcons = false) {
    this.value = value;
    this.isTrusted = false;
    this.supportThemeIcons = supportThemeIcons;
  }
  appendText(v) { this.value += v; return this; }
  appendMarkdown(v) { this.value += v; return this; }
  appendCodeblock(code, lang = '') { this.value += `\n\`\`\`${lang}\n${code}\n\`\`\`\n`; return this; }
}

class Hover {
  constructor(contents, range) {
    this.contents = Array.isArray(contents) ? contents : [contents];
    this.range = range;
  }
}

class CompletionItem {
  constructor(label, kind) {
    this.label = label;
    this.kind = kind ?? 0;
  }
}

class TextEdit {
  constructor(range, newText) { this.range = range; this.newText = newText; }
  static replace(range, newText) { return new TextEdit(range, newText); }
  static insert(position, newText) { return new TextEdit(new Range(position, position), newText); }
  static delete(range) { return new TextEdit(range, ''); }
}

class WorkspaceEdit {
  constructor() { this._edits = []; }
  replace(uri, range, newText) { this._edits.push({ uri: uri.toJSON(), range, newText }); }
  insert(uri, pos, newText) { this.replace(uri, new Range(pos, pos), newText); }
  delete(uri, range) { this.replace(uri, range, ''); }
  entries() { return this._edits; }
}

class Diagnostic {
  constructor(range, message, severity = 0) {
    this.range = range;
    this.message = message;
    this.severity = severity;
  }
}

class ThemeColor { constructor(id) { this.id = id; } }
class ThemeIcon { constructor(id, color) { this.id = id; this.color = color; } }
class CodeLens { constructor(range, command) { this.range = range; this.command = command; this.isResolved = !!command; } }
class RelativePattern { constructor(base, pattern) { this.base = base; this.pattern = pattern; } }
class CodeAction {
  constructor(title, kind) { this.title = title; this.kind = kind; }
}
class CodeActionKind {
  constructor(value) { this.value = value; }
  append(parts) { return new CodeActionKind(`${this.value}.${parts}`); }
}
CodeActionKind.Empty = new CodeActionKind('');
CodeActionKind.QuickFix = new CodeActionKind('quickfix');
CodeActionKind.Refactor = new CodeActionKind('refactor');
CodeActionKind.Source = new CodeActionKind('source');
CodeActionKind.SourceFixAll = new CodeActionKind('source.fixAll');
class DiagnosticRelatedInformation {
  constructor(location, message) { this.location = location; this.message = message; }
}
class TreeItem {
  constructor(label, collapsibleState = 0) {
    this.label = label;
    this.collapsibleState = collapsibleState;
  }
}

// --- Live ExtHost State Stores ---
const localCommands = new Map();
const documents = new Map();
const languageProviders = new Map();
const webviewViewProviders = new Map();
const activeWebviews = new Map();
const diagnosticCollections = new Map();
let nextHandle = 1;
let configSnapshot = {};
let workspaceFolders = [];
const activeExtensions = new Map();

const onDidOpenTextDocument = new EventEmitter();
const onDidChangeTextDocument = new EventEmitter();
const onDidSaveTextDocument = new EventEmitter();
const onDidWillSaveTextDocument = new EventEmitter();
const onDidCloseTextDocument = new EventEmitter();
const onDidChangeConfiguration = new EventEmitter();
const onDidChangeWorkspaceFolders = new EventEmitter();
const onDidGrantWorkspaceTrust = new EventEmitter();
const onDidChangeActiveTextEditor = new EventEmitter();
const onDidChangeVisibleTextEditors = new EventEmitter();
const onDidChangeTextEditorSelection = new EventEmitter();
const onDidChangeTextEditorVisibleRanges = new EventEmitter();
const onDidChangeWindowState = new EventEmitter();
const onDidChangeActiveColorTheme = new EventEmitter();
const onDidChangeDiagnostics = new EventEmitter();
const onDidChangeTelemetryEnabled = new EventEmitter();
const onDidChangeExtensions = new EventEmitter();

function seedConfigDefaultsFromPackageJson(pkgJson) {
  if (!pkgJson || !pkgJson.contributes || !pkgJson.contributes.configuration) return;
  const cfgs = Array.isArray(pkgJson.contributes.configuration)
    ? pkgJson.contributes.configuration
    : [pkgJson.contributes.configuration];
  for (const cfg of cfgs) {
    if (!cfg || !cfg.properties || typeof cfg.properties !== 'object') continue;
    for (const [key, schema] of Object.entries(cfg.properties)) {
      if (!Object.prototype.hasOwnProperty.call(configSnapshot, key) && schema && Object.prototype.hasOwnProperty.call(schema, 'default')) {
        configSnapshot[key] = schema.default;
      }
    }
  }
}

function getNestedConfigValue(prefix, key, defaultValue) {
  const full = prefix + key;
  if (Object.prototype.hasOwnProperty.call(configSnapshot, full)) {
    return configSnapshot[full];
  }
  // Support section-level nested object reads (e.g., config.get('gutter') when keys are 'errorLens.gutter.enabled').
  const nestedPrefix = full + '.';
  const obj = {};
  let found = false;
  for (const [k, v] of Object.entries(configSnapshot)) {
    if (k.startsWith(nestedPrefix)) {
      found = true;
      const parts = k.slice(nestedPrefix.length).split('.');
      let cur = obj;
      for (let i = 0; i < parts.length - 1; i++) {
        if (!cur[parts[i]] || typeof cur[parts[i]] !== 'object') cur[parts[i]] = {};
        cur = cur[parts[i]];
      }
      cur[parts[parts.length - 1]] = v;
    }
  }
  return found ? obj : defaultValue;
}

function wrapTextDocument(doc) {
  const lines = () => doc.text.split(/\r?\n/);
  return {
    uri: Uri.parse(doc.uri),
    fileName: Uri.parse(doc.uri).fsPath,
    languageId: doc.languageId,
    version: doc.version,
    isDirty: !!doc.isDirty,
    isUntitled: Uri.parse(doc.uri).scheme === 'untitled',
    get lineCount() { return lines().length; },
    getText(range) {
      if (!range) return doc.text;
      const ls = lines();
      if (range.start.line === range.end.line) {
        return (ls[range.start.line] || '').slice(range.start.character, range.end.character);
      }
      return doc.text;
    },
    lineAt(lineOrPos) {
      const idx = typeof lineOrPos === 'number' ? lineOrPos : lineOrPos.line;
      const text = lines()[idx] || '';
      return {
        lineNumber: idx,
        text,
        range: new Range(new Position(idx, 0), new Position(idx, text.length)),
        isEmptyOrWhitespace: text.trim().length === 0,
      };
    },
  };
}

// --- P0 vscode API Module Object ---
const vscodeApi = {
  version: '1.96.0',
  Uri,
  Position,
  Range,
  Selection,
  Location,
  MarkdownString,
  Hover,
  CompletionItem,
  TextEdit,
  WorkspaceEdit,
  Diagnostic,
  DiagnosticRelatedInformation,
  ThemeColor,
  ThemeIcon,
  CodeLens,
  RelativePattern,
  CodeAction,
  CodeActionKind,
  TreeItem,
  Disposable,
  EventEmitter,
  CancellationTokenSource,
  DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
  DiagnosticTag: { Unnecessary: 1, Deprecated: 2 },
  EndOfLine: { LF: 1, CRLF: 2 },
  StatusBarAlignment: { Left: 1, Right: 2 },
  ViewColumn: { Active: -1, Beside: -2, One: 1, Two: 2, Three: 3 },
  TreeItemCollapsibleState: { None: 0, Collapsed: 1, Expanded: 2 },
  DecorationRangeBehavior: { OpenOpen: 0, ClosedClosed: 1, OpenClosed: 2, ClosedOpen: 3 },
  OverviewRulerLane: { Left: 1, Center: 2, Right: 4, Full: 7 },
  ConfigurationTarget: { Global: 1, Workspace: 2, WorkspaceFolder: 3 },
  ExtensionMode: { Production: 1, Development: 2, Test: 3 },
  LanguageStatusSeverity: { Information: 0, Warning: 1, Error: 2 },
  LogLevel: { Off: 0, Trace: 1, Debug: 2, Info: 3, Warning: 4, Error: 5 },
  ColorThemeKind: { Light: 1, Dark: 2, HighContrast: 3, HighContrastLight: 4 },
  FileType: { Unknown: 0, File: 1, Directory: 2, SymbolicLink: 64 },
  FileChangeType: { Changed: 1, Created: 2, Deleted: 3 },
  FilePermission: { Readonly: 1 },
  EndOfLine: { LF: 1, CRLF: 2 },
  DiagnosticTag: { Unnecessary: 1, Deprecated: 2 },
  ViewColumn: { Active: -1, Beside: -2, One: 1, Two: 2, Three: 3, Four: 4, Five: 5, Six: 6, Seven: 7, Eight: 8, Nine: 9 },
  ExtensionKind: { UI: 1, Workspace: 2 },
  ExtensionMode: { Production: 1, Development: 2, Test: 3 },
  TextEditorRevealType: { Default: 0, InCenter: 1, InCenterIfOutsideViewport: 2, AtTop: 3 },
  TextEditorSelectionChangeKind: { Keyboard: 1, Mouse: 2, Command: 3 },
  TextDocumentChangeReason: { Undo: 1, Redo: 2 },
  TextEditorCursorStyle: { Line: 1, Block: 2, Underline: 3, LineThin: 4, BlockOutline: 5, UnderlineThin: 6 },
  TextEditorLineNumbersStyle: { Off: 0, On: 1, Relative: 2, Interval: 3 },
  OverviewRulerLane: { Left: 1, Center: 2, Right: 4, Full: 7 },
  DecorationRangeBehavior: { OpenOpen: 0, ClosedClosed: 1, OpenClosed: 2, ClosedOpen: 3 },
  EnvironmentVariableMutatorType: { Replace: 1, Append: 2, Prepend: 3 },
  TerminalExitReason: { Unknown: 0, Shutdown: 1, Process: 2, User: 3, Extension: 4 },
  QuickPickItemKind: { Separator: -1, Default: 0 },
  UIKind: { Desktop: 1, Web: 2 },
  ProgressLocation: { SourceControl: 1, Window: 10, Notification: 15 },
  CompletionItemKind: {
    Text: 0, Method: 1, Function: 2, Constructor: 3, Field: 4, Variable: 5, Class: 6,
    Interface: 7, Module: 8, Property: 9, Keyword: 13, Snippet: 14, Struct: 21,
  },

  commands: {
    registerCommand(id, callback, thisArg) {
      const fn = thisArg ? callback.bind(thisArg) : callback;
      localCommands.set(id, fn);
      callMain(MAIN_CTX.MainThreadCommands, '$registerCommand', [id]).catch(() => {});
      return new Disposable(() => {
        localCommands.delete(id);
        callMain(MAIN_CTX.MainThreadCommands, '$unregisterCommand', [id]).catch(() => {});
      });
    },
    registerTextEditorCommand(id, callback, thisArg) {
      return vscodeApi.commands.registerCommand(id, (...args) => {
        return callback.call(thisArg, vscodeApi.window.activeTextEditor, {}, ...args);
      });
    },
    async executeCommand(id, ...args) {
      if (localCommands.has(id)) {
        return await localCommands.get(id)(...args);
      }
      return await callMain(MAIN_CTX.MainThreadCommands, '$executeCommand', [id, ...args]);
    },
    async getCommands() {
      const remote = await callMain(MAIN_CTX.MainThreadCommands, '$getCommands', []).catch(() => []);
      return Array.from(new Set([...localCommands.keys(), ...(Array.isArray(remote) ? remote : [])]));
    },
  },

  window: {
    activeTextEditor: undefined,
    visibleTextEditors: [],
    state: { focused: true, active: true },
    activeColorTheme: { kind: 2 },
    onDidChangeActiveTextEditor: onDidChangeActiveTextEditor.event,
    onDidChangeVisibleTextEditors: onDidChangeVisibleTextEditors.event,
    onDidChangeTextEditorSelection: onDidChangeTextEditorSelection.event,
    onDidChangeTextEditorVisibleRanges: onDidChangeTextEditorVisibleRanges.event,
    onDidChangeWindowState: onDidChangeWindowState.event,
    onDidChangeActiveColorTheme: onDidChangeActiveColorTheme.event,
    terminals: [],
    activeTerminal: undefined,
    onDidOpenTerminal: new EventEmitter().event,
    onDidCloseTerminal: new EventEmitter().event,
    onDidChangeActiveTerminal: new EventEmitter().event,
    onDidChangeTerminalState: new EventEmitter().event,
    onDidChangeTerminalShellIntegration: new EventEmitter().event,
    onDidStartTerminalShellExecution: new EventEmitter().event,
    onDidEndTerminalShellExecution: new EventEmitter().event,
    activeNotebookEditor: undefined,
    visibleNotebookEditors: [],
    onDidChangeActiveNotebookEditor: new EventEmitter().event,
    onDidChangeVisibleNotebookEditors: new EventEmitter().event,
    tabGroups: {
      all: [],
      activeTabGroup: { isActive: true, viewColumn: 1, activeTab: undefined, tabs: [] },
      onDidChangeTabGroups: new EventEmitter().event,
      onDidChangeTabs: new EventEmitter().event,
      async close() { return true; },
    },
    createTerminal(nameOrOpts) {
      const name = typeof nameOrOpts === 'string' ? nameOrOpts : (nameOrOpts && nameOrOpts.name) || 'Oxide Terminal';
      return {
        name,
        processId: Promise.resolve(process.pid),
        creationOptions: nameOrOpts || {},
        exitStatus: undefined,
        state: { isInteractedWith: false },
        sendText() {},
        show() {},
        hide() {},
        dispose() {},
      };
    },
    createTreeView(viewId, _options = {}) {
      callMain(MAIN_CTX.MainThreadTreeViews, '$registerTreeViewDataProvider', [viewId]).catch(() => {});
      return {
        visible: true,
        selection: [],
        onDidExpandElement: new EventEmitter().event,
        onDidCollapseElement: new EventEmitter().event,
        onDidChangeSelection: new EventEmitter().event,
        onDidChangeVisibility: new EventEmitter().event,
        onDidChangeCheckboxState: new EventEmitter().event,
        async reveal() {},
        dispose() {},
      };
    },
    createQuickPick() {
      return {
        value: '', placeholder: '', items: [], activeItems: [], selectedItems: [],
        title: '', step: undefined, totalSteps: undefined, enabled: true, busy: false,
        ignoreFocusOut: false, canSelectMany: false, matchOnDescription: false, matchOnDetail: false,
        buttons: [],
        onDidChangeValue: new EventEmitter().event,
        onDidAccept: new EventEmitter().event,
        onDidChangeActive: new EventEmitter().event,
        onDidChangeSelection: new EventEmitter().event,
        onDidTriggerButton: new EventEmitter().event,
        onDidTriggerItemButton: new EventEmitter().event,
        onDidHide: new EventEmitter().event,
        show() {}, hide() {}, dispose() {},
      };
    },
    createInputBox() {
      return {
        value: '', placeholder: '', password: false, prompt: '', validationMessage: undefined,
        title: '', step: undefined, totalSteps: undefined, enabled: true, busy: false,
        ignoreFocusOut: false, buttons: [],
        onDidChangeValue: new EventEmitter().event,
        onDidAccept: new EventEmitter().event,
        onDidTriggerButton: new EventEmitter().event,
        onDidHide: new EventEmitter().event,
        show() {}, hide() {}, dispose() {},
      };
    },
    setStatusBarMessage(_text, _hideAfterTimeout) {
      return new Disposable(() => {});
    },
    showInformationMessage(message, ...items) {
      return callMain(MAIN_CTX.MainThreadMessageService, '$showMessage', ['info', String(message), items]);
    },
    showWarningMessage(message, ...items) {
      return callMain(MAIN_CTX.MainThreadMessageService, '$showMessage', ['warning', String(message), items]);
    },
    showErrorMessage(message, ...items) {
      return callMain(MAIN_CTX.MainThreadMessageService, '$showMessage', ['error', String(message), items]);
    },
    createTextEditorDecorationType(options) {
      return { key: `oxide.deco.${nextHandle++}`, options, dispose() {} };
    },
    async showTextDocument(docOrUri) {
      const doc = docOrUri && docOrUri.getText ? docOrUri : await vscodeApi.workspace.openTextDocument(docOrUri);
      const editor = {
        document: doc,
        selection: new Selection(0, 0, 0, 0),
        selections: [new Selection(0, 0, 0, 0)],
        visibleRanges: [new Range(0, 0, 0, 0)],
        options: { tabSize: 4, insertSpaces: true },
        setDecorations() {},
        revealRange() {},
        edit: async () => true,
      };
      vscodeApi.window.activeTextEditor = editor;
      return editor;
    },
    async showOpenDialog() { return undefined; },
    async showSaveDialog() { return undefined; },
    async withProgress(_options, task) {
      const cts = new CancellationTokenSource();
      return await task({ report() {} }, cts.token);
    },
    createStatusBarItem(alignmentOrId, alignmentOrPriority, maybePriority) {
      const id = typeof alignmentOrId === 'string' ? alignmentOrId : `oxide.sb.${nextHandle++}`;
      const alignment = typeof alignmentOrId === 'number' ? alignmentOrId : (typeof alignmentOrPriority === 'number' ? alignmentOrPriority : 1);
      const priority = typeof alignmentOrId === 'number' ? (alignmentOrPriority || 0) : (maybePriority || 0);
      const item = {
        id,
        alignment,
        priority,
        text: '',
        tooltip: '',
        command: undefined,
        name: id,
        color: undefined,
        backgroundColor: undefined,
        show() {
          callMain(MAIN_CTX.MainThreadStatusBar, '$setEntry', [{
            id: this.id,
            text: this.text,
            tooltip: typeof this.tooltip === 'string' ? this.tooltip : (this.tooltip && this.tooltip.value) || '',
            alignment: this.alignment,
            priority: this.priority,
            command: typeof this.command === 'string' ? this.command : (this.command && this.command.command) || null,
          }]).catch(() => {});
        },
        hide() {
          callMain(MAIN_CTX.MainThreadStatusBar, '$dispose', [this.id]).catch(() => {});
        },
        dispose() { this.hide(); },
      };
      return item;
    },
    createOutputChannel(name, _options) {
      const channelName = String(name);
      const onDidChangeLogLevel = new EventEmitter();
      callMain(MAIN_CTX.MainThreadOutputService, '$register', [channelName]).catch(() => {});
      const appendLine = (val) => callMain(MAIN_CTX.MainThreadOutputService, '$append', [channelName, String(val) + '\n']).catch(() => {});
      return {
        name: channelName,
        logLevel: 3,
        onDidChangeLogLevel: onDidChangeLogLevel.event,
        append(val) { callMain(MAIN_CTX.MainThreadOutputService, '$append', [channelName, String(val)]).catch(() => {}); },
        appendLine,
        replace(val) {
          callMain(MAIN_CTX.MainThreadOutputService, '$clear', [channelName]).catch(() => {});
          callMain(MAIN_CTX.MainThreadOutputService, '$append', [channelName, String(val)]).catch(() => {});
        },
        trace(msg, ...args) { appendLine('[TRACE] ' + [msg, ...args].map(String).join(' ')); },
        debug(msg, ...args) { appendLine('[DEBUG] ' + [msg, ...args].map(String).join(' ')); },
        info(msg, ...args) { appendLine('[INFO] ' + [msg, ...args].map(String).join(' ')); },
        warn(msg, ...args) { appendLine('[WARN] ' + [msg, ...args].map(String).join(' ')); },
        error(msg, ...args) { appendLine('[ERROR] ' + [msg, ...args].map(String).join(' ')); },
        clear() { callMain(MAIN_CTX.MainThreadOutputService, '$clear', [channelName]).catch(() => {}); },
        show() { callMain(MAIN_CTX.MainThreadOutputService, '$reveal', [channelName]).catch(() => {}); },
        hide() {},
        dispose() { onDidChangeLogLevel.dispose(); },
      };
    },
    showQuickPick(items) {
      return callMain(MAIN_CTX.MainThreadQuickOpen, '$show', [Array.isArray(items) ? items : []]);
    },
    showInputBox(options = {}) {
      return callMain(MAIN_CTX.MainThreadQuickOpen, '$input', [options]);
    },
    registerTreeDataProvider(viewId) {
      callMain(MAIN_CTX.MainThreadTreeViews, '$registerTreeViewDataProvider', [viewId]).catch(() => {});
      return new Disposable(() => {});
    },
    createWebviewPanel(viewType, title, _showOptions, options = {}) {
      const handle = `wv.${nextHandle++}`;
      const onMsg = new EventEmitter();
      const onDispose = new EventEmitter();
      const roots = Array.isArray(options.localResourceRoots)
        ? options.localResourceRoots.map((u) => (u && u.fsPath) || String(u))
        : [];
      callMain(MAIN_CTX.MainThreadWebviews, '$createWebviewPanel', [
        handle,
        String(viewType),
        String(title),
        {
          enableScripts: !!options.enableScripts,
          retainContextWhenHidden: !!options.retainContextWhenHidden,
          localResourceRoots: roots,
        },
      ]).catch(() => {});
      let _html = '';
      let _title = String(title);
      const isWin = process.platform === 'win32';
      const cspSource = isWin
        ? 'http://127.0.0.1:* http://localhost:* http://oxide-webview.localhost https://oxide-webview.localhost'
        : 'http://127.0.0.1:* http://localhost:* oxide-webview:';
      activeWebviews.set(handle, { onMsg, onDispose, onVis: null, setVisible: null });
      return {
        viewType: String(viewType),
        get title() { return _title; },
        set title(v) {
          _title = String(v);
          callMain(MAIN_CTX.MainThreadWebviews, '$setTitle', [handle, _title]).catch(() => {});
        },
        webview: {
          options,
          get html() { return _html; },
          set html(v) {
            _html = String(v);
            callMain(MAIN_CTX.MainThreadWebviews, '$setHtml', [handle, _html]).catch(() => {});
          },
          onDidReceiveMessage: onMsg.event,
          async postMessage(msg) {
            await callMain(MAIN_CTX.MainThreadWebviews, '$postMessage', [handle, msg]).catch(() => {});
            return true;
          },
          asWebviewUri(localUri) {
            let p = ((localUri && localUri.fsPath) || String(localUri)).replace(/\\/g, '/');
            if (p.startsWith('//?/')) p = p.slice(4);
            const encoded = encodeURIComponent(p);
            return Uri.parse(
              isWin
                ? `http://oxide-webview.localhost/${encoded}`
                : `oxide-webview://localhost/${encoded}`
            );
          },
          cspSource,
        },
        onDidDispose: onDispose.event,
        reveal() {},
        dispose() {
          activeWebviews.delete(handle);
          callMain(MAIN_CTX.MainThreadWebviews, '$disposeWebview', [handle]).catch(() => {});
          onDispose.fire(undefined);
        },
      };
    },
    registerCustomEditorProvider(viewType, _provider, options = {}) {
      callMain(MAIN_CTX.MainThreadWebviews, '$registerCustomEditor', [
        String(viewType),
        String(viewType),
        [],
        !!options.supportsMultipleEditorsPerDocument,
      ]).catch(() => {});
      return new Disposable(() => {});
    },
    registerUriHandler(_handler) {
      return new Disposable(() => {});
    },
    registerWebviewViewProvider(viewId, provider, options = {}) {
      const id = String(viewId);
      webviewViewProviders.set(id, { provider, options: options || {} });
      callMain(MAIN_CTX.MainThreadWebviews, '$registerWebviewViewProvider', [
        id,
        options || {},
      ]).catch(() => {});
      return new Disposable(() => {
        webviewViewProviders.delete(id);
      });
    },
    registerWebviewPanelSerializer(_viewType, _serializer) {
      return new Disposable(() => {});
    },
    registerFileDecorationProvider(_provider) {
      return new Disposable(() => {});
    },
    registerTerminalLinkProvider(_provider) {
      return new Disposable(() => {});
    },
    registerTerminalProfileProvider(_id, _provider) {
      return new Disposable(() => {});
    },
  },

  workspace: {
    isTrusted: true,
    get workspaceFolders() { return workspaceFolders; },
    get name() { return workspaceFolders[0] ? workspaceFolders[0].name : undefined; },
    get textDocuments() { return Array.from(documents.values()).map(wrapTextDocument); },
    onDidOpenTextDocument: onDidOpenTextDocument.event,
    onDidChangeTextDocument: onDidChangeTextDocument.event,
    onDidSaveTextDocument: onDidSaveTextDocument.event,
    onWillSaveTextDocument: onDidWillSaveTextDocument.event,
    onDidCloseTextDocument: onDidCloseTextDocument.event,
    onDidChangeConfiguration: onDidChangeConfiguration.event,
    onDidChangeWorkspaceFolders: onDidChangeWorkspaceFolders.event,
    onDidGrantWorkspaceTrust: onDidGrantWorkspaceTrust.event,
    getWorkspaceFolder(uri) {
      if (!uri) return undefined;
      const target = String(uri.fsPath || uri.path || uri);
      return workspaceFolders.find((f) => target.startsWith(f.uri.fsPath));
    },
    asRelativePath(pathOrUri) {
      const p = typeof pathOrUri === 'string' ? pathOrUri : (pathOrUri && pathOrUri.fsPath) || '';
      if (workspaceFolders[0] && p.startsWith(workspaceFolders[0].uri.fsPath)) {
        return path.relative(workspaceFolders[0].uri.fsPath, p);
      }
      return p;
    },
    createFileSystemWatcher() {
      const c = new EventEmitter();
      const ch = new EventEmitter();
      const d = new EventEmitter();
      return {
        onDidCreate: c.event,
        onDidChange: ch.event,
        onDidDelete: d.event,
        dispose() { c.dispose(); ch.dispose(); d.dispose(); },
      };
    },
    async findFiles() { return []; },
    fs: {
      async stat(uri) {
        const st = await fs.promises.stat(uri.fsPath);
        return {
          type: st.isDirectory() ? 2 : st.isSymbolicLink() ? 64 : 1,
          ctime: Math.floor(st.ctimeMs),
          mtime: Math.floor(st.mtimeMs),
          size: st.size,
        };
      },
      async readFile(uri) { return new Uint8Array(await fs.promises.readFile(uri.fsPath)); },
      async writeFile(uri, content) { await fs.promises.writeFile(uri.fsPath, content); },
      async readDirectory(uri) {
        const entries = await fs.promises.readdir(uri.fsPath, { withFileTypes: true });
        return entries.map((e) => [e.name, e.isDirectory() ? 2 : e.isSymbolicLink() ? 64 : 1]);
      },
      async createDirectory(uri) { await fs.promises.mkdir(uri.fsPath, { recursive: true }); },
      async delete(uri, opts) { await fs.promises.rm(uri.fsPath, { recursive: !!(opts && opts.recursive), force: true }); },
      async rename(src, dst) { await fs.promises.rename(src.fsPath, dst.fsPath); },
      async copy(src, dst) { await fs.promises.copyFile(src.fsPath, dst.fsPath); },
    },
    getConfiguration(section) {
      const prefix = section ? `${section}.` : '';
      const base = {
        get(key, defaultValue) {
          return getNestedConfigValue(prefix, key, defaultValue);
        },
        has(key) { return getNestedConfigValue(prefix, key, undefined) !== undefined; },
        inspect(key) {
          const val = getNestedConfigValue(prefix, key, undefined);
          return { key: prefix + key, defaultValue: val, globalValue: undefined, workspaceValue: undefined };
        },
        update(key, value) {
          const full = prefix + key;
          configSnapshot[full] = value;
          return callMain(MAIN_CTX.MainThreadConfiguration, '$updateConfigurationOption', [full, value]);
        },
      };
      return new Proxy(base, {
        get(target, prop, receiver) {
          if (prop in target || typeof prop === 'symbol') return Reflect.get(target, prop, receiver);
          return getNestedConfigValue(prefix, String(prop), undefined);
        },
      });
    },
    async applyEdit(edit) {
      const entries = typeof edit.entries === 'function' ? edit.entries() : [];
      return await callMain(MAIN_CTX.MainThreadBulkEdits, '$tryApplyWorkspaceEdit', [entries]);
    },
    async openTextDocument(uriOrPath) {
      const u = typeof uriOrPath === 'string' ? Uri.file(uriOrPath) : uriOrPath;
      const key = u.toString();
      if (documents.has(key)) return wrapTextDocument(documents.get(key));
      const res = await callMain(MAIN_CTX.MainThreadDocuments, '$tryOpenDocument', [u.toJSON()]);
      if (res && res.uri) {
        documents.set(key, res);
        return wrapTextDocument(res);
      }
      return wrapTextDocument({ uri: u.toJSON(), languageId: 'plaintext', version: 1, text: '' });
    },
    registerTextDocumentContentProvider(_scheme, _provider) {
      return new Disposable(() => {});
    },
    registerFileSystemProvider(_scheme, _provider, _options = {}) {
      return new Disposable(() => {});
    },
    registerNotebookSerializer(_notebookType, _serializer, _options = {}) {
      return new Disposable(() => {});
    },
    onDidCreateFiles: new EventEmitter().event,
    onDidDeleteFiles: new EventEmitter().event,
    onDidRenameFiles: new EventEmitter().event,
    onWillCreateFiles: new EventEmitter().event,
    onWillDeleteFiles: new EventEmitter().event,
    onWillRenameFiles: new EventEmitter().event,
    notebookDocuments: [],
    onDidOpenNotebookDocument: new EventEmitter().event,
    onDidCloseNotebookDocument: new EventEmitter().event,
    onDidChangeNotebookDocument: new EventEmitter().event,
    onDidSaveNotebookDocument: new EventEmitter().event,
    onWillSaveNotebookDocument: new EventEmitter().event,
    async openNotebookDocument(uri) {
      return { uri, notebookType: 'jupyter-notebook', version: 1, isDirty: false, isUntitled: false, isClosed: false, metadata: {}, cellCount: 0, cellAt: () => undefined, getCells: () => [], save: async () => true };
    },
    async saveAll() { return true; },
  },

  languages: {
    onDidChangeDiagnostics: onDidChangeDiagnostics.event,
    getDiagnostics(resource) {
      if (resource) {
        const key = resource.toString();
        const out = [];
        for (const col of diagnosticCollections.values()) {
          if (col.has(key)) out.push(...col.get(key));
        }
        return out;
      }
      const grouped = new Map();
      for (const col of diagnosticCollections.values()) {
        for (const [uriStr, ds] of col.entries()) {
          if (!grouped.has(uriStr)) grouped.set(uriStr, []);
          grouped.get(uriStr).push(...ds);
        }
      }
      return Array.from(grouped.entries()).map(([u, ds]) => [Uri.parse(u), ds]);
    },
    async getLanguages() {
      return ['plaintext', 'rust', 'typescript', 'typescriptreact', 'javascript', 'javascriptreact', 'json', 'jsonc', 'html', 'css', 'markdown', 'python', 'go', 'yaml', 'toml'];
    },
    match(selector, doc) {
      if (!selector || !doc) return 0;
      if (typeof selector === 'string') return selector === '*' || selector === doc.languageId ? 10 : 0;
      if (Array.isArray(selector)) return Math.max(0, ...selector.map((s) => vscodeApi.languages.match(s, doc)));
      if (selector.language && selector.language !== '*' && selector.language !== doc.languageId) return 0;
      if (selector.scheme && doc.uri && selector.scheme !== doc.uri.scheme) return 0;
      return 10;
    },
    createLanguageStatusItem(id, selector) {
      const sbId = `oxide.langstatus.${id}`;
      const item = {
        id,
        name: id,
        selector,
        _text: '',
        detail: '',
        severity: 0,
        busy: false,
        command: undefined,
        get text() { return this._text; },
        set text(v) {
          this._text = String(v || '');
          callMain(MAIN_CTX.MainThreadStatusBar, '$setEntry', [{
            id: sbId,
            text: this._text,
            tooltip: this.detail || this.name,
            alignment: 2,
            priority: 10,
            command: this.command && this.command.command ? this.command.command : null,
          }]).catch(() => {});
        },
        dispose() {
          callMain(MAIN_CTX.MainThreadStatusBar, '$dispose', [sbId]).catch(() => {});
        },
      };
      return item;
    },
    createDiagnosticCollection(name = 'default') {
      const owner = String(name);
      const entries = new Map();
      diagnosticCollections.set(owner, entries);
      const flush = () => {
        const serialized = [];
        for (const [uriStr, diags] of entries.entries()) {
          serialized.push([
            uriStr,
            diags.map((d) => ({
              range: d.range,
              message: d.message,
              severity: d.severity ?? 0,
              source: d.source || owner,
              code: d.code != null ? String(d.code) : null,
            })),
          ]);
        }
        callMain(MAIN_CTX.MainThreadDiagnostics, '$changeMany', [owner, serialized]).catch(() => {});
        onDidChangeDiagnostics.fire({ uris: Array.from(entries.keys()).map((u) => Uri.parse(u)) });
      };
      return {
        name: owner,
        set(uri, diagnostics) {
          if (Array.isArray(uri)) {
            for (const [u, ds] of uri) entries.set(u.toString(), ds || []);
          } else if (diagnostics) {
            entries.set(uri.toString(), diagnostics);
          } else {
            entries.delete(uri.toString());
          }
          flush();
        },
        delete(uri) { entries.delete(uri.toString()); flush(); },
        clear() { entries.clear(); callMain(MAIN_CTX.MainThreadDiagnostics, '$clear', [owner]).catch(() => {}); },
        dispose() { this.clear(); diagnosticCollections.delete(owner); },
      };
    },
    registerCodeLensProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'codelens', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerCodeActionsProvider(selector, provider, metadata) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'codeActions', selector, provider, metadata });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerSignatureHelpProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'signatureHelp', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerReferenceProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'references', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerDocumentHighlightProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'documentHighlight', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerDocumentSymbolProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'documentSymbol', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerWorkspaceSymbolProvider(provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'workspaceSymbol', selector: '*', provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerRenameProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'rename', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerFoldingRangeProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'foldingRange', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerDocumentSemanticTokensProvider(selector, provider, legend) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'semanticTokens', selector, provider, legend });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerInlayHintsProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'inlayHints', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerOnTypeFormattingEditProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'onTypeFormatting', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerDocumentLinkProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'documentLink', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerColorProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'color', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerInlineCompletionItemProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'inlineCompletion', selector, provider });
      return new Disposable(() => { languageProviders.delete(handle); });
    },
    registerHoverProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'hover', selector, provider });
      callMain(MAIN_CTX.MainThreadLanguageFeatures, '$registerHoverProvider', [handle, selector]).catch(() => {});
      return new Disposable(() => {
        languageProviders.delete(handle);
        callMain(MAIN_CTX.MainThreadLanguageFeatures, '$unregister', [handle]).catch(() => {});
      });
    },
    registerCompletionItemProvider(selector, provider, ...triggerChars) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'completion', selector, provider });
      callMain(MAIN_CTX.MainThreadLanguageFeatures, '$registerCompletionSupport', [handle, selector, triggerChars]).catch(() => {});
      return new Disposable(() => {
        languageProviders.delete(handle);
        callMain(MAIN_CTX.MainThreadLanguageFeatures, '$unregister', [handle]).catch(() => {});
      });
    },
    registerDefinitionProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'definition', selector, provider });
      callMain(MAIN_CTX.MainThreadLanguageFeatures, '$registerDefinitionSupport', [handle, selector]).catch(() => {});
      return new Disposable(() => {
        languageProviders.delete(handle);
        callMain(MAIN_CTX.MainThreadLanguageFeatures, '$unregister', [handle]).catch(() => {});
      });
    },
    registerDocumentFormattingEditProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'formatting', selector, provider });
      callMain(MAIN_CTX.MainThreadLanguageFeatures, '$registerDocumentFormattingSupport', [handle, selector]).catch(() => {});
      return new Disposable(() => {
        languageProviders.delete(handle);
        callMain(MAIN_CTX.MainThreadLanguageFeatures, '$unregister', [handle]).catch(() => {});
      });
    },
    registerDocumentRangeFormattingEditProvider(selector, provider) {
      const handle = nextHandle++;
      languageProviders.set(handle, { kind: 'rangeFormatting', selector, provider });
      callMain(MAIN_CTX.MainThreadLanguageFeatures, '$registerDocumentFormattingSupport', [handle, selector]).catch(() => {});
      return new Disposable(() => {
        languageProviders.delete(handle);
        callMain(MAIN_CTX.MainThreadLanguageFeatures, '$unregister', [handle]).catch(() => {});
      });
    },
  },

  env: {
    appName: 'OxideCode',
    appRoot: process.cwd(),
    uriScheme: 'oxide',
    language: 'en',
    machineId: 'oxide-local',
    sessionId: `oxide-session-${process.pid}`,
    uiKind: 1,
    remoteName: undefined,
    isNewAppInstall: false,
    isTelemetryEnabled: false,
    onDidChangeTelemetryEnabled: onDidChangeTelemetryEnabled.event,
    async asExternalUri(target) {
      if (!target) return Uri.parse('');
      return target instanceof Uri ? target : Uri.parse(String(target));
    },
    async openExternal(target) {
      try {
        const url = typeof target === 'string' ? target : (target && typeof target.toString === 'function' ? target.toString() : '');
        if (!/^https?:\/\/|^mailto:/i.test(url)) return false;
        const cp = require('child_process');
        if (process.platform === 'win32') {
          const child = cp.spawn('cmd', ['/c', 'start', '', url], { detached: true, stdio: 'ignore', windowsHide: true });
          child.unref();
        } else if (process.platform === 'darwin') {
          const child = cp.spawn('open', [url], { detached: true, stdio: 'ignore' });
          child.unref();
        } else {
          const child = cp.spawn('xdg-open', [url], { detached: true, stdio: 'ignore' });
          child.unref();
        }
        return true;
      } catch (_) {
        return false;
      }
    },
    clipboard: {
      readText: async () => '',
      writeText: async () => {},
    },
  },

  extensions: {
    onDidChange: onDidChangeExtensions.event,
    get all() {
      return Array.from(activeExtensions.values()).map((e) => ({
        id: e.id,
        extensionPath: e.extensionPath,
        extensionUri: Uri.file(e.extensionPath),
        isActive: true,
        packageJSON: e.packageJSON || {},
        exports: e.exports,
      }));
    },
    getExtension(id) {
      const e = activeExtensions.get(id);
      return e
        ? {
            id: e.id,
            extensionPath: e.extensionPath,
            extensionUri: Uri.file(e.extensionPath),
            isActive: true,
            packageJSON: e.packageJSON || {},
            exports: e.exports,
          }
        : undefined;
    },
  },

  l10n: {
    t(message, ...args) {
      return String(message).replace(/\{(\d+)\}/g, (_, i) => (args[Number(i)] !== undefined ? String(args[Number(i)]) : `{${i}}`));
    },
  },

  // --- Phase 4 P1 Classes & Enums ---
  SourceBreakpoint: class SourceBreakpoint {
    constructor(location, enabled = true, condition, hitCondition, logMessage) {
      this.id = `bp.${nextHandle++}`;
      this.location = location;
      this.enabled = enabled;
      this.condition = condition;
      this.hitCondition = hitCondition;
      this.logMessage = logMessage;
    }
  },
  FunctionBreakpoint: class FunctionBreakpoint {
    constructor(functionName, enabled = true, condition, hitCondition, logMessage) {
      this.id = `fbp.${nextHandle++}`;
      this.functionName = functionName;
      this.enabled = enabled;
      this.condition = condition;
      this.hitCondition = hitCondition;
      this.logMessage = logMessage;
    }
  },
  TaskScope: { Global: 1, Workspace: 2 },
  TaskGroup: { Clean: { id: 'clean' }, Build: { id: 'build' }, Rebuild: { id: 'rebuild' }, Test: { id: 'test' } },
  ShellExecution: class ShellExecution {
    constructor(commandLine, options) {
      this.commandLine = commandLine;
      this.options = options || {};
    }
  },
  ProcessExecution: class ProcessExecution {
    constructor(processPath, args, options) {
      this.process = processPath;
      this.args = Array.isArray(args) ? args : [];
      this.options = options || {};
    }
  },
  Task: class Task {
    constructor(definition, scope, name, source, execution, problemMatchers) {
      this.definition = definition;
      this.scope = scope;
      this.name = name;
      this.source = source;
      this.execution = execution;
      this.problemMatchers = problemMatchers || [];
    }
  },
  TestRunProfileKind: { Run: 1, Debug: 2, Coverage: 3 },
  TestMessage: class TestMessage {
    constructor(message) { this.message = message; }
    static diff(message, expected, actual) {
      const m = new vscodeApi.TestMessage(message);
      m.expectedOutput = expected;
      m.actualOutput = actual;
      return m;
    }
  },
  CommentMode: { Editing: 0, Preview: 1 },
  CommentThreadCollapsibleState: { Collapsed: 0, Expanded: 1 },

  // --- Phase 4 P1 Namespaces ---
  authentication: {
    onDidChangeSessions: new EventEmitter().event,
    async getSession(providerId, scopes, options = {}) {
      return await callMain(MAIN_CTX.MainThreadAuthentication, '$getSession', [
        String(providerId),
        Array.isArray(scopes) ? scopes : [],
        options,
      ]);
    },
    registerAuthenticationProvider(id, label, provider, options = {}) {
      callMain(MAIN_CTX.MainThreadAuthentication, '$registerAuthenticationProvider', [
        String(id),
        String(label),
        !!options.supportsMultipleAccounts,
      ]).catch(() => {});
      return new Disposable(() => {
        callMain(MAIN_CTX.MainThreadAuthentication, '$unregisterAuthenticationProvider', [String(id)]).catch(() => {});
      });
    },
  },

  debug: {
    activeDebugSession: undefined,
    breakpoints: [],
    onDidChangeActiveDebugSession: new EventEmitter().event,
    onDidStartDebugSession: new EventEmitter().event,
    onDidTerminateDebugSession: new EventEmitter().event,
    onDidChangeBreakpoints: new EventEmitter().event,
    async startDebugging(folder, nameOrConfig) {
      const cfg = typeof nameOrConfig === 'string' ? { name: nameOrConfig } : (nameOrConfig || {});
      return await callMain(MAIN_CTX.MainThreadDebugService, '$startDebugging', [
        folder ? folder.uri.toString() : null,
        cfg,
      ]);
    },
    async stopDebugging(session) {
      return await callMain(MAIN_CTX.MainThreadDebugService, '$stopDebugging', [session ? session.id : null]);
    },
    addBreakpoints(bps) {
      const list = Array.isArray(bps) ? bps : [];
      vscodeApi.debug.breakpoints.push(...list);
      const serialized = list.map((b) => ({
        id: b.id || `bp.${nextHandle++}`,
        uri: b.location && b.location.uri ? b.location.uri.toString() : null,
        line: b.location && b.location.range ? b.location.range.start.line : 0,
        enabled: b.enabled !== false,
        condition: b.condition || null,
      }));
      callMain(MAIN_CTX.MainThreadDebugService, '$addBreakpoints', [serialized]).catch(() => {});
    },
    removeBreakpoints(bps) {
      const ids = new Set((Array.isArray(bps) ? bps : []).map((b) => b.id));
      vscodeApi.debug.breakpoints = vscodeApi.debug.breakpoints.filter((b) => !ids.has(b.id));
      callMain(MAIN_CTX.MainThreadDebugService, '$removeBreakpoints', [Array.from(ids)]).catch(() => {});
    },
    registerDebugAdapterDescriptorFactory(debugType, _factory) {
      callMain(MAIN_CTX.MainThreadDebugService, '$registerDebugType', [String(debugType)]).catch(() => {});
      return new Disposable(() => {});
    },
    registerDebugConfigurationProvider(debugType, _provider) {
      callMain(MAIN_CTX.MainThreadDebugService, '$registerDebugType', [String(debugType)]).catch(() => {});
      return new Disposable(() => {});
    },
  },

  tasks: {
    onDidStartTask: new EventEmitter().event,
    onDidEndTask: new EventEmitter().event,
    registerTaskProvider(type, provider) {
      const handle = nextHandle++;
      callMain(MAIN_CTX.MainThreadTask, '$registerTaskProvider', [handle, String(type)]).catch(() => {});
      return new Disposable(() => {
        callMain(MAIN_CTX.MainThreadTask, '$unregisterTaskProvider', [handle]).catch(() => {});
      });
    },
    async executeTask(task) {
      const cmd = task && task.execution
        ? (task.execution.commandLine || [task.execution.process, ...(task.execution.args || [])].join(' '))
        : '';
      const execId = await callMain(MAIN_CTX.MainThreadTask, '$executeTask', [{
        name: (task && task.name) || 'Extension Task',
        source: (task && task.source) || 'extension',
        taskType: (task && task.definition && task.definition.type) || 'shell',
        command: cmd,
      }]);
      return { task, terminate() { callMain(MAIN_CTX.MainThreadTask, '$terminateTask', [execId]).catch(() => {}); } };
    },
    async fetchTasks(filter = {}) {
      return await callMain(MAIN_CTX.MainThreadTask, '$fetchTasks', [filter]).catch(() => []);
    },
  },

  scm: {
    createSourceControl(id, label, rootUri) {
      const scId = String(id);
      callMain(MAIN_CTX.MainThreadScm, '$registerSourceControl', [
        scId,
        String(label),
        rootUri ? rootUri.toString() : null,
      ]).catch(() => {});
      return {
        id: scId,
        label: String(label),
        rootUri,
        inputBox: { value: '', placeholder: '' },
        createResourceGroup(groupId, groupLabel) {
          let _states = [];
          callMain(MAIN_CTX.MainThreadScm, '$registerResourceGroup', [scId, String(groupId), String(groupLabel)]).catch(() => {});
          return {
            id: String(groupId),
            label: String(groupLabel),
            get resourceStates() { return _states; },
            set resourceStates(v) {
              _states = Array.isArray(v) ? v : [];
              const mapped = _states.map((s) => ({
                uri: s.resourceUri ? s.resourceUri.toString() : '',
                decorations: s.decorations || null,
              }));
              callMain(MAIN_CTX.MainThreadScm, '$updateResourceStates', [scId, String(groupId), mapped]).catch(() => {});
            },
            dispose() {},
          };
        },
        dispose() {
          callMain(MAIN_CTX.MainThreadScm, '$unregisterSourceControl', [scId]).catch(() => {});
        },
      };
    },
  },

  tests: {
    createTestController(id, label) {
      const ctrlId = String(id);
      const itemsMap = new Map();
      callMain(MAIN_CTX.MainThreadTesting, '$registerTestController', [ctrlId, String(label)]).catch(() => {});
      const syncItems = () => {
        const list = Array.from(itemsMap.values()).map((it) => ({
          id: it.id,
          label: it.label,
          uri: it.uri ? it.uri.toString() : null,
        }));
        callMain(MAIN_CTX.MainThreadTesting, '$syncTestItems', [ctrlId, list]).catch(() => {});
      };
      return {
        id: ctrlId,
        label: String(label),
        items: {
          add(item) { itemsMap.set(item.id, item); syncItems(); },
          delete(itemId) { itemsMap.delete(itemId); syncItems(); },
          get(itemId) { return itemsMap.get(itemId); },
          replace(list) { itemsMap.clear(); for (const it of list) itemsMap.set(it.id, it); syncItems(); },
          forEach(cb) { itemsMap.forEach(cb); },
          get size() { return itemsMap.size; },
        },
        createTestItem(itemId, itemLabel, uri) {
          return { id: String(itemId), label: String(itemLabel), uri, children: { add() {}, delete() {} } };
        },
        createRunProfile(profileLabel, kind, runHandler) {
          return { label: profileLabel, kind, runHandler, dispose() {} };
        },
        createTestRun(request) {
          return {
            name: (request && request.name) || ctrlId,
            enqueued(item) { callMain(MAIN_CTX.MainThreadTesting, '$reportTestState', [ctrlId, item.id, 'running', null]).catch(() => {}); },
            started(item) { callMain(MAIN_CTX.MainThreadTesting, '$reportTestState', [ctrlId, item.id, 'running', null]).catch(() => {}); },
            passed(item) { callMain(MAIN_CTX.MainThreadTesting, '$reportTestState', [ctrlId, item.id, 'passed', null]).catch(() => {}); },
            failed(item, msg) {
              const txt = msg && msg.message ? String(msg.message) : String(msg || 'failed');
              callMain(MAIN_CTX.MainThreadTesting, '$reportTestState', [ctrlId, item.id, 'failed', txt]).catch(() => {});
            },
            skipped(item) { callMain(MAIN_CTX.MainThreadTesting, '$reportTestState', [ctrlId, item.id, 'skipped', null]).catch(() => {}); },
            end() {},
          };
        },
        dispose() {
          callMain(MAIN_CTX.MainThreadTesting, '$unregisterTestController', [ctrlId]).catch(() => {});
        },
      };
    },
  },

  comments: {
    createCommentController(id, label) {
      const ctrlId = String(id);
      callMain(MAIN_CTX.MainThreadComments, '$registerCommentController', [ctrlId, String(label)]).catch(() => {});
      return {
        id: ctrlId,
        label: String(label),
        createCommentThread(uri, range, comments) {
          const threadId = `ct.${nextHandle++}`;
          const mapped = (Array.isArray(comments) ? comments : []).map((c) => ({
            author: (c.author && c.author.name) || 'Extension',
            body: typeof c.body === 'string' ? c.body : (c.body && c.body.value) || '',
          }));
          callMain(MAIN_CTX.MainThreadComments, '$createCommentThread', [
            ctrlId,
            threadId,
            uri ? uri.toString() : '',
            range ? range.start.line : 0,
            mapped,
          ]).catch(() => {});
          return {
            uri,
            range,
            comments,
            collapsibleState: 1,
            dispose() {
              callMain(MAIN_CTX.MainThreadComments, '$disposeCommentThread', [threadId]).catch(() => {});
            },
          };
        },
        dispose() {},
      };
    },
  },

  // --- Phase 5 P2 Namespaces (Notebooks, LM, Chat, MCP) ---
  notebooks: {
    createNotebookController(id, notebookType, label, _handler) {
      const cid = String(id);
      const ctrl = {
        id: cid,
        notebookType: String(notebookType),
        label: String(label),
        supportedLanguages: [],
        dispose() {
          callMain(MAIN_CTX.MainThreadNotebooks, '$unregisterController', [cid]).catch(() => {});
        },
      };
      callMain(MAIN_CTX.MainThreadNotebooks, '$registerController', [
        cid,
        String(notebookType),
        String(label),
        [],
      ]).catch(() => {});
      return ctrl;
    },
  },

  lm: {
    async selectChatModels(selector = {}) {
      return await callMain(MAIN_CTX.MainThreadLanguageModels, '$selectModels', [
        selector.vendor || null,
        selector.family || null,
      ]).catch(() => []);
    },
    registerTool(name, tool) {
      callMain(MAIN_CTX.MainThreadLanguageModels, '$registerTool', [
        String(name),
        (tool && tool.displayName) || String(name),
        (tool && tool.description) || '',
        (tool && tool.inputSchema) || {},
      ]).catch(() => {});
      return new Disposable(() => {
        callMain(MAIN_CTX.MainThreadLanguageModels, '$unregisterTool', [String(name)]).catch(() => {});
      });
    },
  },

  chat: {
    createChatParticipant(id, _handler) {
      const pid = String(id);
      callMain(MAIN_CTX.MainThreadChatAgents, '$registerParticipant', [pid, pid, '', []]).catch(() => {});
      return {
        id: pid,
        iconPath: undefined,
        dispose() {
          callMain(MAIN_CTX.MainThreadChatAgents, '$unregisterParticipant', [pid]).catch(() => {});
        },
      };
    },
  },

  mcp: {
    registerMcpServerDefinitionProvider(id, provider) {
      const pid = String(id);
      const list = provider && typeof provider.provideMcpServerDefinitions === 'function'
        ? Promise.resolve(provider.provideMcpServerDefinitions()).catch(() => [])
        : Promise.resolve([]);
      list.then((defs) => {
        if (Array.isArray(defs)) {
          for (const d of defs) {
            callMain(MAIN_CTX.MainThreadMcp, '$registerServer', [{
              id: d.id || `${pid}:${d.label || 'server'}`,
              label: d.label || pid,
              transport: d.uri ? 'http' : 'stdio',
              commandOrUrl: d.uri ? String(d.uri) : String(d.command || ''),
              args: Array.isArray(d.args) ? d.args.map(String) : [],
            }]).catch(() => {});
          }
        }
      });
      return new Disposable(() => {
        callMain(MAIN_CTX.MainThreadMcp, '$unregisterServer', [pid]).catch(() => {});
      });
    },
  },
};

// --- T050: Known-Native Replacement Table routed directly to pure-Rust OxideCode ops ---
const nativeKeytar = {
  getPassword: (service, account) =>
    callMain(MAIN_CTX.MainThreadSecretState, '$getPassword', [String(service), String(account)]),
  setPassword: (service, account, password) =>
    callMain(MAIN_CTX.MainThreadSecretState, '$setPassword', [String(service), String(account), String(password)]),
  deletePassword: (service, account) =>
    callMain(MAIN_CTX.MainThreadSecretState, '$deletePassword', [String(service), String(account)]),
  findCredentials: (service) =>
    callMain(MAIN_CTX.MainThreadSecretState, '$findCredentials', [String(service)]),
};

const nativeRipgrep = {
  rgPath: 'oxide-native-ripgrep',
  search: (root, pattern, opts = {}) =>
    callMain(MAIN_CTX.MainThreadNativeOps, '$ripgrepSearch', [String(root), String(pattern), opts]),
};

const nativeNodePty = {
  spawn(file, args = [], options = {}) {
    const dataEmitter = new EventEmitter();
    const exitEmitter = new EventEmitter();
    const idPromise = callMain(MAIN_CTX.MainThreadNativeOps, '$ptySpawn', [
      String(file || ''),
      Array.isArray(args) ? args : [],
      options || {},
    ]).catch(() => 0);
    return {
      pid: process.pid,
      cols: (options && options.cols) || 80,
      rows: (options && options.rows) || 24,
      onData: dataEmitter.event,
      onExit: exitEmitter.event,
      write(data) {
        idPromise.then((id) => callMain(MAIN_CTX.MainThreadNativeOps, '$ptyWrite', [id, String(data)]).catch(() => {}));
      },
      resize(cols, rows) {
        this.cols = cols;
        this.rows = rows;
        idPromise.then((id) => callMain(MAIN_CTX.MainThreadNativeOps, '$ptyResize', [id, rows, cols]).catch(() => {}));
      },
      kill() {
        idPromise.then((id) => callMain(MAIN_CTX.MainThreadNativeOps, '$ptyKill', [id]).catch(() => {}));
      },
      snapshot: () => idPromise.then((id) => callMain(MAIN_CTX.MainThreadNativeOps, '$ptySnapshot', [id])),
    };
  },
};

const nativeOniguruma = {
  loadWASM: async () => undefined,
  OnigString: class OnigString {
    constructor(content) { this.content = String(content); }
    dispose() {}
  },
  OnigScanner: class OnigScanner {
    constructor(patterns) {
      this._regexes = (Array.isArray(patterns) ? patterns : []).map((p) => {
        try { return new RegExp(String(p), 'gd'); } catch (_) { return new RegExp(String(p), 'g'); }
      });
    }
    findNextMatchSync(strOrOnig, startPosition = 0) {
      const text = typeof strOrOnig === 'string' ? strOrOnig : (strOrOnig && strOrOnig.content) || '';
      let best = null;
      for (let idx = 0; idx < this._regexes.length; idx++) {
        const re = this._regexes[idx];
        re.lastIndex = startPosition;
        const m = re.exec(text);
        if (!m) continue;
        if (!best || m.index < best.start) {
          const indices = m.indices
            ? m.indices.map((pair, i) => ({ index: i, start: pair ? pair[0] : -1, end: pair ? pair[1] : -1, length: pair ? pair[1] - pair[0] : 0 }))
            : [{ index: 0, start: m.index, end: m.index + m[0].length, length: m[0].length }];
          best = { index: idx, start: m.index, captureIndices: indices };
        }
      }
      return best ? { index: best.index, captureIndices: best.captureIndices } : null;
    }
    dispose() {}
  },
};

const nativeParcelWatcher = {
  async subscribe(dir, _cb, opts = {}) {
    const id = await callMain(MAIN_CTX.MainThreadNativeOps, '$watcherSubscribe', [String(dir), opts]).catch(() => 0);
    return {
      async unsubscribe() {
        await callMain(MAIN_CTX.MainThreadNativeOps, '$watcherUnsubscribe', [id]).catch(() => {});
      },
    };
  },
};

const NATIVE_REPLACEMENTS = {
  'keytar': nativeKeytar,
  '@vscode/ripgrep': nativeRipgrep,
  'vscode-ripgrep': nativeRipgrep,
  'node-pty': nativeNodePty,
  'vscode-oniguruma': nativeOniguruma,
  '@parcel/watcher': nativeParcelWatcher,
};

// Intercept `require('vscode')` & Known-Native Replacements (CJS + ESM).
globalThis.__OXIDE_VSCODE_API__ = vscodeApi;
globalThis.__OXIDE_NATIVE_REPLACEMENTS__ = NATIVE_REPLACEMENTS;
const origLoad = Module._load;
Module._load = function oxidePatchedLoad(request, parent, isMain) {
  if (request === 'vscode') {
    return vscodeApi;
  }
  if (Object.prototype.hasOwnProperty.call(NATIVE_REPLACEMENTS, request)) {
    return NATIVE_REPLACEMENTS[request];
  }
  return origLoad.apply(this, arguments);
};

const vscodeEsmSource =
  'const __v = globalThis.__OXIDE_VSCODE_API__;\nexport default __v;\n' +
  Object.keys(vscodeApi)
    .map((k) => `export const ${k} = __v[${JSON.stringify(k)}];`)
    .join('\n') +
  '\n';

function buildNativeEsmSource(pkg) {
  const obj = NATIVE_REPLACEMENTS[pkg];
  return (
    `const __m = globalThis.__OXIDE_NATIVE_REPLACEMENTS__[${JSON.stringify(pkg)}];\nexport default __m;\n` +
    Object.keys(obj)
      .map((k) => `export const ${k} = __m[${JSON.stringify(k)}];`)
      .join('\n') +
    '\n'
  );
}

if (typeof Module.registerHooks === 'function') {
  Module.registerHooks({
    resolve(specifier, context, nextResolve) {
      if (specifier === 'vscode') {
        return { url: 'oxide-builtin:vscode', shortCircuit: true };
      }
      if (Object.prototype.hasOwnProperty.call(NATIVE_REPLACEMENTS, specifier)) {
        return { url: `oxide-native:${encodeURIComponent(specifier)}`, shortCircuit: true };
      }
      return nextResolve(specifier, context);
    },
    load(url, context, nextLoad) {
      if (url === 'oxide-builtin:vscode') {
        return { format: 'module', source: vscodeEsmSource, shortCircuit: true };
      }
      if (url.startsWith('oxide-native:')) {
        const pkg = decodeURIComponent(url.slice('oxide-native:'.length));
        return { format: 'module', source: buildNativeEsmSource(pkg), shortCircuit: true };
      }
      return nextLoad(url, context);
    },
  });
} else if (typeof Module.register === 'function') {
  const loaderJs = `
    export async function resolve(specifier, context, nextResolve) {
      if (specifier === 'vscode') return { url: 'oxide-builtin:vscode', shortCircuit: true };
      return nextResolve(specifier, context);
    }
    export async function load(url, context, nextLoad) {
      if (url === 'oxide-builtin:vscode') return { format: 'module', source: ${JSON.stringify(vscodeEsmSource)}, shortCircuit: true };
      return nextLoad(url, context);
    }
  `;
  Module.register('data:text/javascript,' + encodeURIComponent(loaderJs));
}

// --- ExtHost* RPC Receiver Registration ---
extHandlers.set(EXT_CTX.ExtHostExtensionService, async (method, args) => {
  if (method === '$ping') {
    return { status: 'ok', pid: process.pid };
  }
  if (method === '$activateExtension') {
    const spec = args[0] || {};
    const extId = spec.extensionId;
    if (activeExtensions.has(extId)) {
      return { activated: true, cached: true };
    }
    const entryPath = path.resolve(spec.entryPath);
    const extDir = path.resolve(spec.extensionPath || path.dirname(entryPath));
    let packageJSON = {};
    try {
      const pkgFile = path.join(extDir, 'package.json');
      if (fs.existsSync(pkgFile)) {
        packageJSON = JSON.parse(fs.readFileSync(pkgFile, 'utf8'));
        seedConfigDefaultsFromPackageJson(packageJSON);
      }
    } catch (_) {}
    let mod;
    try {
      mod = require(entryPath);
    } catch (err) {
      if (
        err &&
        (err.code === 'ERR_REQUIRE_ESM' ||
          err.code === 'ERR_REQUIRE_ASYNC_MODULE' ||
          String(err.message || '').includes('ES Module'))
      ) {
        mod = await import(pathToFileURL(entryPath).href);
      } else {
        throw err;
      }
    }
    const subscriptions = [];
    const memento = () => {
      const store = new Map();
      return {
        get: (k, d) => (store.has(k) ? store.get(k) : d),
        update: async (k, v) => { store.set(k, v); },
        keys: () => Array.from(store.keys()),
        setKeysForSync: () => {},
      };
    };
    const secretEmitter = new EventEmitter();
    const secretStore = new Map();
    const extUri = Uri.file(extDir);
    const storagePath = path.join(extDir, '.storage');
    const globalStoragePath = path.join(extDir, '.global-storage');
    const logPath = path.join(extDir, '.logs');
    const context = {
      subscriptions,
      extensionPath: extDir,
      extensionUri: extUri,
      asAbsolutePath: (rel) => path.join(extDir, rel),
      globalState: memento(),
      workspaceState: memento(),
      storagePath,
      storageUri: Uri.file(storagePath),
      globalStoragePath,
      globalStorageUri: Uri.file(globalStoragePath),
      logPath,
      logUri: Uri.file(logPath),
      extensionMode: 1,
      secrets: {
        onDidChange: secretEmitter.event,
        get: async (k) => {
          try {
            const remote = await callMain(MAIN_CTX.MainThreadSecretState, '$getPassword', [extId, String(k)]);
            if (remote !== null && remote !== undefined) return String(remote);
          } catch (_) {}
          return secretStore.get(k);
        },
        store: async (k, v) => {
          secretStore.set(k, String(v));
          await callMain(MAIN_CTX.MainThreadSecretState, '$setPassword', [extId, String(k), String(v)]).catch(() => {});
          secretEmitter.fire({ key: k });
        },
        delete: async (k) => {
          secretStore.delete(k);
          await callMain(MAIN_CTX.MainThreadSecretState, '$deletePassword', [extId, String(k)]).catch(() => {});
          secretEmitter.fire({ key: k });
        },
      },
      extension: {
        id: extId,
        extensionUri: extUri,
        extensionPath: extDir,
        isActive: true,
        packageJSON,
      },
    };
    let exportsVal = undefined;
    if (typeof mod.activate === 'function') {
      exportsVal = await mod.activate(context);
    } else if (mod && mod.default && typeof mod.default.activate === 'function') {
      exportsVal = await mod.default.activate(context);
    }
    activeExtensions.set(extId, { id: extId, extensionPath: extDir, packageJSON, mod, subscriptions, exports: exportsVal });
    return { activated: true, cached: false };
  }
  if (method === '$deactivateAll') {
    for (const ext of activeExtensions.values()) {
      for (const sub of ext.subscriptions) {
        if (sub && typeof sub.dispose === 'function') sub.dispose();
      }
      if (ext.mod && typeof ext.mod.deactivate === 'function') {
        await ext.mod.deactivate();
      }
    }
    activeExtensions.clear();
    return { deactivated: true };
  }
  throw new Error(`Unsupported ExtHostExtensionService method: ${method}`);
});

extHandlers.set(EXT_CTX.ExtHostCommands, async (method, args) => {
  if (method === '$executeContributedCommand') {
    const [cmdId, cmdArgs] = args;
    const fn = localCommands.get(cmdId);
    if (!fn) throw new Error(`Contributed command not found in ExtHost: ${cmdId}`);
    return await fn(...(Array.isArray(cmdArgs) ? cmdArgs : []));
  }
  throw new Error(`Unsupported ExtHostCommands method: ${method}`);
});

function wrapTextEditor(wrappedDoc) {
  const sel = new Selection(0, 0, 0, 0);
  const fullRange = new Range(0, 0, Math.max(0, (wrappedDoc.lineCount || 1) - 1), 0);
  return {
    document: wrappedDoc,
    selection: sel,
    selections: [sel],
    visibleRanges: [fullRange],
    options: { tabSize: 4, insertSpaces: true, cursorStyle: 1, lineNumbers: 1 },
    viewColumn: 1,
    setDecorations(_decorationType, _rangesOrOptions) {},
    revealRange(_range, _revealType) {},
    show(_column) {},
    hide() {},
    async edit(callback) {
      const edits = [];
      const builder = {
        replace(loc, value) { edits.push({ range: loc, text: String(value) }); },
        insert(pos, value) { edits.push({ range: new Range(pos, pos), text: String(value) }); },
        delete(loc) { edits.push({ range: loc, text: '' }); },
        setEndOfLine() {},
      };
      if (typeof callback === 'function') callback(builder);
      if (edits.length > 0) {
        await callMain(MAIN_CTX.MainThreadBulkEdits, '$tryApplyWorkspaceEdit', [{
          edits: edits.map((e) => ({ resource: wrappedDoc.uri.toJSON(), range: e.range, text: e.text })),
        }]).catch(() => {});
      }
      return true;
    },
    async insertSnippet() { return true; },
  };
}

extHandlers.set(EXT_CTX.ExtHostDocuments, async (method, args) => {
  if (method === '$acceptModelAdded') {
    const doc = args[0];
    const key = Uri.parse(doc.uri).toString();
    documents.set(key, doc);
    const wrapped = wrapTextDocument(doc);
    const editor = wrapTextEditor(wrapped);
    vscodeApi.window.activeTextEditor = editor;
    vscodeApi.window.visibleTextEditors = [editor];
    onDidOpenTextDocument.fire(wrapped);
    onDidChangeActiveTextEditor.fire(editor);
    onDidChangeVisibleTextEditors.fire(vscodeApi.window.visibleTextEditors);
    return null;
  }
  if (method === '$acceptModelChanged') {
    const [uriObj, version, text] = args;
    const key = Uri.parse(uriObj).toString();
    const existing = documents.get(key);
    if (existing) {
      existing.version = version;
      existing.text = text;
      existing.isDirty = true;
      onDidChangeTextDocument.fire({ document: wrapTextDocument(existing), contentChanges: [] });
    }
    return null;
  }
  if (method === '$acceptModelRemoved') {
    const key = Uri.parse(args[0]).toString();
    const existing = documents.get(key);
    if (existing) {
      documents.delete(key);
      onDidCloseTextDocument.fire(wrapTextDocument(existing));
    }
    return null;
  }
  return null;
});

extHandlers.set(EXT_CTX.ExtHostConfiguration, async (method, args) => {
  if (method === '$initializeConfiguration' || method === '$acceptConfigurationChanged') {
    configSnapshot = Object.assign({}, configSnapshot, args[0] || {});
    onDidChangeConfiguration.fire({ affectsConfiguration: () => true });
    return null;
  }
  return null;
});

extHandlers.set(EXT_CTX.ExtHostWorkspace, async (method, args) => {
  if (method === '$initializeWorkspace') {
    const folders = Array.isArray(args[0]) ? args[0] : [];
    workspaceFolders = folders.map((f, index) => ({
      uri: Uri.parse(f.uri),
      name: f.name || path.basename(Uri.parse(f.uri).fsPath),
      index,
    }));
    return null;
  }
  return null;
});

extHandlers.set(EXT_CTX.ExtHostLanguageFeatures, async (method, args, token) => {
  const [handle, uriObj, posObj] = args;
  const entry = languageProviders.get(handle);
  if (!entry) return null;
  const key = Uri.parse(uriObj).toString();
  const doc = documents.has(key)
    ? wrapTextDocument(documents.get(key))
    : wrapTextDocument({ uri: uriObj, languageId: 'plaintext', version: 1, text: '' });
  const pos = posObj ? new Position(posObj.line || 0, posObj.character || 0) : new Position(0, 0);

  if (method === '$provideHover' && typeof entry.provider.provideHover === 'function') {
    const res = await entry.provider.provideHover(doc, pos, token);
    if (!res) return null;
    const contents = (Array.isArray(res.contents) ? res.contents : [res.contents]).map((c) =>
      typeof c === 'string' ? c : (c && c.value) || String(c)
    );
    return { contents, range: res.range || null };
  }
  if (method === '$provideCompletionItems' && typeof entry.provider.provideCompletionItems === 'function') {
    const res = await entry.provider.provideCompletionItems(doc, pos, token, {});
    const list = Array.isArray(res) ? res : (res && res.items) || [];
    return list.map((it) => ({
      label: typeof it.label === 'string' ? it.label : (it.label && it.label.label) || '',
      kind: it.kind || 0,
      detail: it.detail || null,
      insertText: typeof it.insertText === 'string' ? it.insertText : null,
    }));
  }
  if (method === '$provideDefinition' && typeof entry.provider.provideDefinition === 'function') {
    const res = await entry.provider.provideDefinition(doc, pos, token);
    const list = Array.isArray(res) ? res : res ? [res] : [];
    return list.map((loc) => ({
      uri: loc.uri && typeof loc.uri.toJSON === 'function' ? loc.uri.toJSON() : loc.uri,
      range: loc.range,
    }));
  }
  if (method === '$provideDocumentFormattingEdits' && typeof entry.provider.provideDocumentFormattingEdits === 'function') {
    const options = args[2] || { tabSize: 4, insertSpaces: true };
    const edits = await entry.provider.provideDocumentFormattingEdits(doc, options, token);
    return Array.isArray(edits) ? edits : [];
  }
  return null;
});

extHandlers.set(EXT_CTX.ExtHostWebviews, async (method, args, token) => {
  if (method === '$resolveWebviewView') {
    const [viewId, handleArg, titleArg] = args;
    const id = String(viewId);
    const entry = webviewViewProviders.get(id);
    if (!entry || !entry.provider || typeof entry.provider.resolveWebviewView !== 'function') {
      return { resolved: false };
    }
    const handle = String(handleArg || `wvview.${id}`);
    let _title = String(titleArg || id);
    let _description = '';
    let _badge = undefined;
    let _visible = true;
    let _html = '';
    let _wvOptions = {
      enableScripts: true,
      localResourceRoots: [],
    };
    const onMsg = new EventEmitter();
    const onDispose = new EventEmitter();
    const onVis = new EventEmitter();
    const isWin = process.platform === 'win32';
    const cspSource = isWin
      ? 'http://127.0.0.1:* http://localhost:* http://oxide-webview.localhost https://oxide-webview.localhost'
      : 'http://127.0.0.1:* http://localhost:* oxide-webview:';

    const normalizeRoots = (opts) => {
      const roots = opts && Array.isArray(opts.localResourceRoots)
        ? opts.localResourceRoots.map((u) => (u && u.fsPath) || String(u))
        : [];
      return {
        enableScripts: opts && opts.enableScripts !== undefined ? !!opts.enableScripts : true,
        retainContextWhenHidden: !!(entry.options && entry.options.webviewOptions && entry.options.webviewOptions.retainContextWhenHidden),
        localResourceRoots: roots,
      };
    };

    await callMain(MAIN_CTX.MainThreadWebviews, '$createWebviewPanel', [
      handle,
      id,
      _title,
      normalizeRoots(_wvOptions),
    ]).catch(() => {});

    activeWebviews.set(handle, {
      onMsg,
      onDispose,
      onVis,
      setVisible(v) {
        _visible = !!v;
        onVis.fire(undefined);
      },
    });

    const webviewView = {
      viewType: id,
      get title() { return _title; },
      set title(v) {
        _title = String(v || '');
        callMain(MAIN_CTX.MainThreadWebviews, '$setTitle', [handle, _title]).catch(() => {});
      },
      get description() { return _description; },
      set description(v) { _description = String(v || ''); },
      get badge() { return _badge; },
      set badge(v) { _badge = v; },
      get visible() { return _visible; },
      show(_preserveFocus) { _visible = true; },
      onDidDispose: onDispose.event,
      onDidChangeVisibility: onVis.event,
      webview: {
        get options() { return _wvOptions; },
        set options(v) {
          _wvOptions = v || {};
          callMain(MAIN_CTX.MainThreadWebviews, '$setWebviewOptions', [
            handle,
            normalizeRoots(_wvOptions),
          ]).catch(() => {});
        },
        get html() { return _html; },
        set html(v) {
          _html = String(v || '');
          callMain(MAIN_CTX.MainThreadWebviews, '$setHtml', [handle, _html]).catch(() => {});
        },
        onDidReceiveMessage: onMsg.event,
        async postMessage(msg) {
          await callMain(MAIN_CTX.MainThreadWebviews, '$postMessage', [handle, msg]).catch(() => {});
          return true;
        },
        asWebviewUri(localUri) {
          let p = ((localUri && localUri.fsPath) || String(localUri)).replace(/\\/g, '/');
          if (p.startsWith('//?/')) p = p.slice(4);
          const encoded = encodeURIComponent(p);
          return Uri.parse(
            isWin
              ? `http://oxide-webview.localhost/${encoded}`
              : `oxide-webview://localhost/${encoded}`
          );
        },
        cspSource,
      },
    };

    await entry.provider.resolveWebviewView(webviewView, { state: undefined }, token);
    return { resolved: true, handle, htmlLen: _html.length };
  }
  if (method === '$onMessage') {
    const [handle, msg] = args;
    const w = activeWebviews.get(String(handle));
    if (w && w.onMsg) {
      w.onMsg.fire(msg);
    }
    return true;
  }
  if (method === '$onDidChangeVisibility') {
    const [handle, visible] = args;
    const w = activeWebviews.get(String(handle));
    if (w && typeof w.setVisible === 'function') {
      w.setVisible(!!visible);
    }
    return true;
  }
  if (method === '$onDispose') {
    const [handle] = args;
    const w = activeWebviews.get(String(handle));
    if (w) {
      activeWebviews.delete(String(handle));
      if (w.onDispose) w.onDispose.fire(undefined);
    }
    return true;
  }
  return null;
});
"##;
