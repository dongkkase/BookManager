import { Extension } from '@tiptap/core';
import { Plugin, PluginKey, TextSelection } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';
import { closeHistory } from '@tiptap/pm/history';
import { regexReplacementParts } from '../../../utils/regexReplacement.js';

export const searchPluginKey = new PluginKey('epubEditorSearch');
const replacementMeta = 'epubEditorSearchReplacement';

export function findDocumentMatches(document, query, { caseSensitive = false, regex = false } = {}) {
    if (!query) return [];
    const pattern = regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const expression = new RegExp(pattern, 'gu' + (caseSensitive ? '' : 'i') + (regex ? 'dm' : ''));
    const matches = [];
    document.descendants((node, position) => {
        if (!node.isTextblock) return;
        let text = '';
        let start = position + 1;
        const collect = () => {
            if (!text && node.content.size) return;
            const range = pair => pair && [start + pair[0], start + pair[1]];
            // matchAll advances by a Unicode code point even for zero-length matches.
            for (const match of text.matchAll(expression)) {
                const from = start + match.index;
                const found = { from, to: from + match[0].length };
                if (regex) {
                    if (matches.length >= 100000) throw Object.assign(new Error(), { code: 'REGEX_TOO_MANY' });
                    found.captures = match.indices.map(range);
                    if (match.indices.groups) {
                        found.named = Object.fromEntries(Object.entries(match.indices.groups).map(([key, pair]) => [key, range(pair)]));
                    }
                    found.start = start;
                    found.end = start + text.length;
                }
                matches.push(found);
            }
            text = '';
        };
        node.forEach((child, offset) => {
            if (child.isText) {
                if (!text) start = position + 1 + offset;
                text += child.text;
            } else {
                collect();
            }
        });
        collect();
        return false;
    });
    return matches;
}

export function selectedSearchIndex(matches, selection) {
    return matches.findIndex(match => match.from === selection.from && match.to === selection.to);
}

export function adjacentSearchIndex(matches, selection, direction = 1) {
    if (!matches.length) return -1;
    const current = selectedSearchIndex(matches, selection);
    if (current >= 0) return (current + (direction < 0 ? -1 : 1) + matches.length) % matches.length;
    if (direction < 0) {
        for (let index = matches.length - 1; index >= 0; index -= 1) {
            if (matches[index].to <= selection.from) return index;
        }
        return matches.length - 1;
    }
    const next = matches.findIndex(match => match.from >= selection.to);
    return next < 0 ? 0 : next;
}

function matchDecoration(match, active) {
    const className = `ee-search-match${active ? ' is-active' : ''}`;
    if (match.from === match.to) {
        return Decoration.widget(match.from, view => {
            const marker = view.dom.ownerDocument.createElement('span');
            marker.className = className + ' is-empty';
            marker.setAttribute('aria-hidden', 'true');
            return marker;
        }, { key: className, side: -1 });
    }
    return Decoration.inline(match.from, match.to, { class: className });
}

function searchState(document, selection, query, caseSensitive, matches, regex = false) {
    const activeIndex = selectedSearchIndex(matches, selection);
    return {
        query, caseSensitive, matches, activeIndex, regex,
        decorations: matches.length ? DecorationSet.create(document, matches.map((match, index) => matchDecoration(match, index === activeIndex))) : DecorationSet.empty,
    };
}

export function createSearchPlugin() {
    return new Plugin({
        key: searchPluginKey,
        state: {
            init: (_, state) => searchState(state.doc, state.selection, '', false, []),
            apply(transaction, previous, _oldState, nextState) {
                const configuration = transaction.getMeta(searchPluginKey);
                const query = configuration?.query ?? previous.query;
                const caseSensitive = configuration?.caseSensitive ?? previous.caseSensitive;
                const regex = configuration?.regex ?? previous.regex;
                const changed = transaction.docChanged || !!configuration;
                if (!changed && !transaction.selectionSet) return previous;
                if (!changed) {
                    const activeIndex = selectedSearchIndex(previous.matches, nextState.selection);
                    if (activeIndex === previous.activeIndex) return previous;
                    const indexes = [previous.activeIndex, activeIndex].filter(index => index >= 0);
                    const remove = indexes.flatMap(index => {
                        const match = previous.matches[index];
                        return previous.decorations.find(match.from, match.to).filter(decoration => decoration.from === match.from && decoration.to === match.to);
                    });
                    const add = indexes.map(index => matchDecoration(previous.matches[index], index === activeIndex));
                    return { ...previous, activeIndex, decorations: previous.decorations.remove(remove).add(nextState.doc, add) };
                }
                // User regexes only run in the worker. Edits invalidate the previous ranges.
                const matches = configuration?.matches ?? (regex ? [] : findDocumentMatches(nextState.doc, query, { caseSensitive }));
                return searchState(nextState.doc, nextState.selection, query, caseSensitive, matches, regex);
            },
        },
        props: { decorations: state => searchPluginKey.getState(state)?.decorations },
        appendTransaction(transactions, _oldState, nextState) {
            if (transactions.some(transaction => transaction.getMeta(replacementMeta))) {
                return closeHistory(nextState.tr).setMeta('addToHistory', false);
            }
            return null;
        },
    });
}

export const SearchHighlights = Extension.create({
    name: 'epubEditorSearch',
    addProseMirrorPlugins() { return [createSearchPlugin()]; },
});

export function configureEditorSearch(editor, query, caseSensitive = false, { regexMatches, select = true, index } = {}) {
    if (!editor || editor.isDestroyed) return;
    const { state } = editor;
    if (!query && !searchPluginKey.getState(state)?.query) return;
    const matches = regexMatches ?? findDocumentMatches(state.doc, query, { caseSensitive });
    const current = selectedSearchIndex(matches, state.selection);
    const nearest = matches.findIndex(match => match.from >= state.selection.from);
    const match = matches[index ?? (current >= 0 ? current : nearest >= 0 ? nearest : 0)];
    const transaction = state.tr.setMeta(searchPluginKey, { query, caseSensitive, matches, regex: !!regexMatches }).setMeta('addToHistory', false);
    if (match && select) transaction.setSelection(TextSelection.create(state.doc, match.from, match.to)).scrollIntoView();
    editor.view.dispatch(transaction);
}

export function moveEditorSearch(editor, direction = 1) {
    if (!editor || editor.isDestroyed) return false;
    const matches = searchPluginKey.getState(editor.state)?.matches || [];
    return selectEditorSearchMatch(editor, adjacentSearchIndex(matches, editor.state.selection, direction));
}

export function selectEditorSearchMatch(editor, index) {
    if (!editor || editor.isDestroyed) return false;
    const match = searchPluginKey.getState(editor.state)?.matches[index];
    if (!match) return false;
    editor.view.dispatch(editor.state.tr.setSelection(TextSelection.create(editor.state.doc, match.from, match.to)).scrollIntoView().setMeta('addToHistory', false));
    return true;
}

function regexReplacementNodes(state, match, template, marks) {
    const { doc, schema } = state;
    const parts = regexReplacementParts(template, match.captures, match.named,
        () => [match.start, match.from], () => [match.to, match.end]);
    const nodes = [];
    const breaks = schema.nodes.hardBreak && !doc.resolve(match.from).parent.type.spec.code;
    let literal = '';
    const flush = () => {
        const text = literal.replace(/\r\n?/g, '\n');
        const lines = breaks ? text.split('\n') : [text];
        lines.forEach((line, index) => {
            if (index) nodes.push(schema.nodes.hardBreak.create(null, null, marks));
            if (line) nodes.push(schema.text(line, marks));
        });
        literal = '';
    };
    for (const part of parts) {
        if (typeof part === 'string') {
            literal += part;
        } else {
            flush();
            doc.slice(part[0], part[1]).content.forEach(node => nodes.push(node));
        }
    }
    flush();
    return nodes;
}

export function replaceSearchMatches(state, matches, replacement) {
    const transaction = state.tr;
    let count = 0;
    for (const match of [...matches].sort((a, b) => b.from - a.from)) {
        const { from, to } = match;
        const marks = from === to ? state.doc.resolve(from).marks() : state.doc.nodeAt(from)?.marks || [];
        const nodes = match.captures ? regexReplacementNodes(state, match, replacement, marks)
            : replacement ? [state.schema.text(replacement, marks)] : [];
        const value = nodes.map(node => node.isText ? node.text : '\n').join('');
        if (state.doc.textBetween(from, to) === value) continue;
        if (nodes.length) transaction.replaceWith(from, to, nodes);
        else transaction.delete(from, to);
        count += 1;
    }
    if (count) closeHistory(transaction).setMeta(replacementMeta, true);
    return { transaction, count };
}

export function replaceEditorSearch(editor, replacement, all = false, { wrap = true } = {}) {
    if (!editor || editor.isDestroyed || !editor.isEditable || editor.view.composing) return 0;
    const search = searchPluginKey.getState(editor.state);
    if (!search?.matches.length) return 0;
    const selected = search.matches[selectedSearchIndex(search.matches, editor.state.selection)];
    if (!all && !selected) {
        moveEditorSearch(editor);
        return 0;
    }
    const { transaction, count } = replaceSearchMatches(editor.state, all ? search.matches : [selected], replacement);
    if (!all) {
        const after = transaction.mapping.map(selected.to, 1);
        let next;
        if (search.regex) {
            const following = search.matches[search.activeIndex + 1] || (wrap ? search.matches[0] : null);
            if (following && (following !== selected || !count)) {
                next = { from: transaction.mapping.map(following.from, 1), to: transaction.mapping.map(following.to, -1) };
            }
        } else {
            const matches = findDocumentMatches(transaction.doc, search.query, { caseSensitive: search.caseSensitive });
            next = matches.find(match => match.from >= after) || (wrap ? matches[0] : null);
        }
        transaction.setSelection(TextSelection.create(transaction.doc, next?.from ?? after, next?.to ?? after));
    }
    if (count || transaction.selectionSet) editor.view.dispatch(transaction.scrollIntoView());
    return count;
}
