import React, { useEffect, useLayoutEffect, useRef } from 'react';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import TextCleanerSearch from './TextCleanerSearch';
import { UiIcon } from './UiIcon';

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

    const count = result.query && !result.pending && !result.error
        ? t(result.totalCount === 1 ? 'search_result_one' : 'search_result_count', { count: result.totalCount.toLocaleString() })
        : '';
    const renderDialog = ({ fields, replaceActions, canFind, findNext }) => <>
        <div className="text-cleaner-find-body">
            {fields}
            <section>
                <div className="text-cleaner-find-heading">
                    <strong>{t('tools.text_cleaner.result')}{count && ` · ${count}`}</strong>
                    <button type="button" className="ui-button" onClick={findNext} disabled={!canFind}>
                        <UiIcon name="Search" size={15} />{t('workspace.textFindAction')}
                    </button>
                </div>
                <SearchExcerpt result={result} text={text} cursor={cursor} t={t} />
            </section>
        </div>
        <footer>
            <button type="button" className="ui-button" onClick={onClose}>{t('btn_close')}</button>
            {replaceActions}
        </footer>
    </>;
    return <dialog className="text-cleaner-dialog text-cleaner-find-dialog" ref={dialog} aria-labelledby="text-find-title"
        onCancel={event => { event.preventDefault(); onClose(); }}>
        <header>
            <h2 id="text-find-title">{t('workspace.textFind')}</h2>
            <button type="button" onClick={onClose} aria-label={t('btn_close')} aria-keyshortcuts="Escape">
                <UiIcon name="X" size={17} />
            </button>
        </header>
        <TextCleanerSearch {...search} renderDialog={renderDialog} />
    </dialog>;
}
