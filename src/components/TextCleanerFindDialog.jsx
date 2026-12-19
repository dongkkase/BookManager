import React, { useEffect, useLayoutEffect, useRef } from 'react';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import TextCleanerSearch from './TextCleanerSearch';
import { FaIcon } from './FaIcon';

function SearchExcerpt({ text, result, cursor, t }) {
    // Use the same starting position as single replacement, including wrap-around.
    const current = result.index >= 0 ? result.index : result.matches.findIndex(start => start >= cursor);
    const index = Math.max(current, 0);
    const mark = useRef(null);
    const start = result.matches[index];
    const end = result.ends?.[index];
    useLayoutEffect(() => {
        if (mark.current) {
            const excerpt = mark.current.parentElement;
            excerpt.scrollTop = mark.current.offsetTop - excerpt.offsetTop - excerpt.clientHeight / 2;
        }
    }, [result, index]);
    if (result.pending || result.error || start === undefined || end === undefined) {
        if (result.query && !result.pending && !result.error) return <p>{t('workspace.textNoResults')}</p>;
        return <pre>{text.slice(0, 460)}</pre>;
    }
    return <pre>
        {start > 160 && '…'}{text.slice(Math.max(0, start - 160), start)}
        <mark ref={mark}>{text.slice(start, Math.min(start + 140, end))}{end - start > 140 && '…'}</mark>
        {text.slice(end, end + 240)}{text.length > end + 240 && '…'}
    </pre>;
}

export default function TextCleanerFindDialog({ search, text, cursor, onClose }) {
    const { t, result } = search;
    const dialog = useModalAccessibility(true, onClose);
    useEffect(() => {
        const node = dialog.current;
        node.showModal();
        node.querySelector('input[type="search"]')?.focus();
        return () => node.close();
    }, [dialog]);

    return <dialog className="text-cleaner-find-dialog" ref={dialog} aria-labelledby="text-find-title"
        onCancel={event => { event.preventDefault(); onClose(); }}>
        <header>
            <h2 id="text-find-title">{t('workspace.textFind')}</h2>
            <button type="button" className="ui-button" onClick={onClose} aria-label={t('btn_close')}>
                <FaIcon name="xmark" size={13} />
            </button>
        </header>
        <TextCleanerSearch {...search} />
        <section>
            <strong>{t('tools.text_cleaner.result')}</strong>
            <SearchExcerpt result={result} text={text} cursor={cursor} t={t} />
        </section>
        <footer><button type="button" className="ui-button" onClick={onClose}>{t('btn_close')}</button></footer>
    </dialog>;
}
