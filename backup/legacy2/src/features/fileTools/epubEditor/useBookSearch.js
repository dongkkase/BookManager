import { useEffect, useRef, useState } from 'react';
import { createBookSearchClient } from './bookSearchClient.js';

export default function useBookSearch({ editor, chapters, chapterId, query, caseSensitive, enabled, regex }) {
    const client = useRef(null);
    const [snapshot, setSnapshot] = useState(null);
    const book = enabled ? chapters : null;
    const activeId = regex ? chapterId : null;
    const doc = regex ? editor?.state.doc : null;
    const searching = !!(editor && query && (enabled || regex));
    useEffect(() => () => {
        client.current?.destroy();
        client.current = null;
    }, [editor]);
    useEffect(() => {
        if (!searching) {
            setSnapshot(null);
            client.current?.destroy();
            client.current = null;
            return;
        }
        let active = true;
        let pending = false;
        const input = { book, activeId, doc, query, caseSensitive };
        const timer = setTimeout(async () => {
            try {
                if (!client.current || client.current.failed) {
                    const worker = new Worker(new URL('./bookSearchWorker.js', import.meta.url), { type: 'module' });
                    client.current = createBookSearchClient(worker, editor.schema);
                }
                const current = client.current;
                const live = doc && { id: activeId, content: doc.toJSON() };
                current.sync(!book ? [live] : live ? book.map(item => item.id === activeId ? live : item) : book);
                pending = true;
                const counts = await current.request('find', { query, caseSensitive, regex, activeId });
                if (active) setSnapshot({ ...input, counts, matches: live ? counts.find(item => item.id === activeId)?.matches : null });
            } catch (error) {
                if (active && error.code !== 'CANCELED') setSnapshot({ ...input, error });
            } finally {
                pending = false;
            }
        }, 150);
        return () => {
            active = false;
            clearTimeout(timer);
            if (pending && regex) client.current?.destroy();
        };
    }, [editor, searching, book, doc, activeId, query, caseSensitive, regex]);
    const ready = searching && snapshot?.book === book && snapshot.activeId === activeId && snapshot.doc === doc
        && snapshot.query === query && snapshot.caseSensitive === caseSensitive;
    return {
        counts: ready ? snapshot.counts : null,
        matches: ready ? snapshot.matches : null,
        error: ready ? snapshot.error : null,
        searching: searching && !ready,
        replaceAll: async (currentChapters, replacement) => {
            const current = client.current;
            if (!current) throw Object.assign(new Error(), { code: 'CANCELED' });
            current.sync(currentChapters);
            return current.request('replaceAll', { query, caseSensitive, replacement, regex });
        },
    };
}
