import React, { useEffect, useRef } from 'react';
import { EditorState, Transaction } from '@codemirror/state';
import { EditorView, lineNumbers, highlightActiveLine, keymap, drawSelection } from '@codemirror/view';
import { defaultKeymap, history, historyKeymap, indentWithTab, isolateHistory } from '@codemirror/commands';
import { bracketMatching, syntaxHighlighting, HighlightStyle, indentUnit } from '@codemirror/language';
import { tags } from '@lezer/highlight';
import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';

const highlight = HighlightStyle.define([
    { tag: [tags.tagName, tags.typeName, tags.className], color: 'var(--ee-code-tag)' },
    { tag: [tags.attributeName, tags.propertyName], color: 'var(--ee-code-attribute)' },
    { tag: [tags.string, tags.color, tags.number, tags.unit], color: 'var(--ee-code-string)' },
    { tag: [tags.keyword, tags.modifier, tags.meta], color: 'var(--ee-code-keyword)' },
    { tag: tags.comment, color: 'var(--ui-muted)', fontStyle: 'italic' },
    { tag: [tags.punctuation, tags.operator], color: 'var(--ui-ink)' },
]);

export default function CodeEditor({ states, stateKey, value, onChange, language = 'css', readOnly = false, label, apiRef }) {
    const host = useRef(null);
    const view = useRef(null);
    const syncing = useRef(false);
    const change = useRef(onChange);
    change.current = onChange;
    useEffect(() => {
        view.current = new EditorView({
            parent: host.current,
            dispatchTransactions(transactions, current) { current.update(transactions); if (!readOnly && !syncing.current && transactions.some(transaction => transaction.docChanged)) change.current?.(current.state.doc.toString()); },
            state: states?.get(stateKey)?.doc.toString() === value ? states.get(stateKey) : EditorState.create({ doc: value, extensions: [
                language === 'css' ? css() : html(), lineNumbers(), history(), drawSelection(),
                highlightActiveLine(), bracketMatching(), syntaxHighlighting(highlight),
                keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
                EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly),
                EditorView.contentAttributes.of({ 'aria-label': label, role: 'textbox', 'aria-multiline': 'true', ...(readOnly ? { tabindex: '0', 'aria-readonly': 'true' } : {}) }),
                EditorState.tabSize.of(4), indentUnit.of('    '), EditorView.lineWrapping,

                EditorView.theme({
                    '&': { height: '100%', backgroundColor: 'var(--ui-card)', color: 'var(--ui-ink)', fontSize: 'var(--font-base)' },
                    '.cm-scroller': { overflow: 'auto', fontFamily: 'ui-monospace, SFMono-Regular, Consolas, monospace', lineHeight: '1.7' },
                    '.cm-content': { padding: '12px 0', caretColor: 'var(--ui-ink)' },
                    '.cm-gutters': { backgroundColor: 'var(--ui-panel)', color: 'var(--ui-muted)', border: 'none' },
                    '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--ui-soft)' },
                    '&.cm-focused .cm-selectionBackground, .cm-selectionBackground': { backgroundColor: 'var(--ee-code-selection)' },
                    '.cm-cursor': { borderLeftColor: 'var(--ui-ink)' },
                    '&.cm-focused': { outline: '1px solid var(--ui-accent)' },
                }),
            ] }),
        });
        if (apiRef) apiRef.current = {
            selectedText: () => view.current.state.sliceDoc(view.current.state.selection.main.from, view.current.state.selection.main.to),
            replace: text => {
                if (readOnly) return;
                const current = view.current;
                current.dispatch({ changes: { from: 0, to: current.state.doc.length, insert: text }, selection: { anchor: text.length }, annotations: isolateHistory.of('full'), scrollIntoView: true });
            },
            focus: () => view.current?.focus(),
        };
        return () => { if (apiRef) apiRef.current = null; if (!readOnly) states?.set(stateKey, view.current.state); view.current.destroy(); view.current = null; };
    }, [language, readOnly, label]);
    useEffect(() => {
        const current = view.current;
        if (current && current.state.doc.toString() !== value) {
            syncing.current = true;
            try { current.dispatch({ changes: { from: 0, to: current.state.doc.length, insert: value }, annotations: Transaction.addToHistory.of(false) }); }
            finally { syncing.current = false; }
        }
    }, [value]);
    return <div className="ee-code-editor" ref={host} />;
}
