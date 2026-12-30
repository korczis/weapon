// The parts of CodeMirror 6 (MIT) the Rhai editor uses and the grammar of Rhai, as one self-hosted file. The editor
// itself is site/static/assets/editor.js.
import { autocompletion } from '@codemirror/autocomplete';
import { indentWithTab } from '@codemirror/commands';
import { StreamLanguage, indentUnit, syntaxHighlighting } from '@codemirror/language';
import { lintGutter, linter } from '@codemirror/lint';
import { EditorState, StateEffect } from '@codemirror/state';
import { EditorView, keymap } from '@codemirror/view';
import { classHighlighter } from '@lezer/highlight';
import { basicSetup } from 'codemirror';
import { ATOMS, KEYWORDS, RHAI } from './rhai.mjs';

window.weaponCodeMirror = { autocompletion, indentWithTab, StreamLanguage,
  indentUnit, syntaxHighlighting, lintGutter, linter, EditorState, StateEffect, EditorView, keymap,
  classHighlighter, basicSetup, ATOMS, KEYWORDS, RHAI };
