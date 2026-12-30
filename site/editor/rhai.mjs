// The one grammar of Rhai: the editor of the site and of `weapon serve` reads it through
// codemirror.mjs, and scripts/site-highlight.mjs marks the pages with it.

const set = (text) => new Set(text.split(' '));
export const KEYWORDS = set('let const if else switch do while until loop for in continue break return throw try catch fn private import export as');
export const ATOMS = set('true false this global');
const OPERATOR = /[+\-*/%=<>!&|^~?:.]/;

// Rhai for CodeMirror's stream parser. `stack` holds what is open: a nested comment, a
// backtick string, or the code of a `${…}` in one, with the depth of its braces.
export const RHAI = {
  name: 'rhai',
  startState: () => ({ stack: [] }),
  copyState: (s) => ({ stack: structuredClone(s.stack) }),
  languageData: { commentTokens: { line: '//', block: { open: '/*', close: '*/' } }, closeBrackets: { brackets: ['(', '[', '{', '"', '`'] } },
  indent(state, after, cx) {
    const above = cx.state.doc.lineAt(Math.max(0, cx.pos - 1)).text;
    const deeper = Number(/[{([]\s*$/.test(above));
    const closing = Number(/^[})\]]/.test(after));
    return Math.max(0, /^\s*/.exec(above)[0].length + (deeper - closing) * cx.unit);
  },
  token(stream, state) {
    const open = state.stack.at(-1);
    if (open?.kind === 'comment') return comment(stream, state, open);
    if (open?.kind === 'text') return template(stream, state);
    if (stream.eatSpace()) return null;
    if (stream.match('//')) {
      stream.skipToEnd();
      return 'comment';
    }
    if (stream.match('/*')) {
      state.stack.push({ kind: 'comment', depth: 1 });
      return comment(stream, state, state.stack.at(-1));
    }
    if (stream.match('`')) {
      state.stack.push({ kind: 'text' });
      return template(stream, state);
    }
    if (stream.match(/^"(?:[^"\\]|\\.)*(?:"|\\?$)/) || stream.match(/^'(?:[^'\\]|\\.[^']*)'/)) return 'string';
    if (stream.match(/^(?:0x[\da-f_]+|0o[0-7_]+|0b[01_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:e[+-]?\d+)?)/i)) return 'number';
    if (stream.match(/^[\p{L}_][\p{L}\p{N}_]*/u)) return word(stream);
    const c = stream.next();
    if (open && c === '{') open.depth += 1;
    if (open && c === '}') {
      open.depth -= 1;
      if (!open.depth) state.stack.pop();
    }
    return OPERATOR.test(c) ? 'operator' : 'punctuation';
  },
};

function word(stream) {
  const text = stream.current();
  if (KEYWORDS.has(text)) return 'keyword';
  if (ATOMS.has(text)) return 'atom';
  return stream.match(/^\s*\(/, false) ? 'macroName' : 'variableName';
}

function comment(stream, state, open) {
  while (!stream.eol() && open.depth) {
    if (stream.match('/*')) open.depth += 1;
    else if (stream.match('*/')) open.depth -= 1;
    else stream.next();
  }
  if (!open.depth) state.stack.pop();
  return 'comment';
}

function template(stream, state) {
  while (!stream.eol()) {
    if (stream.match('${')) {
      state.stack.push({ kind: 'code', depth: 1 });
      return 'string';
    }
    if (stream.next() === '`') {
      state.stack.pop();
      return 'string';
    }
  }
  return 'string';
}
