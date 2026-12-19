import React, { useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import { canContinueResult, filterExistingResultPaths, normalizeResultStats, resultLogLines } from '../resultLog';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import { isShortcutKey } from '../interactionPolicy';
import { VirtualLog } from './VirtualLog';
import { UiIcon } from './UiIcon';

export function ResultLogDialog({ result, title, overview, outputPaths = [], continueLabelKey, onClose, onContinue, verifyOutput, t }) {
    const continued = useRef(false);
    const [handoff, setHandoff] = useState('');
    const search = useRef(null);
    const dialogRef = useModalAccessibility(Boolean(result), onClose);
    const [query, setQuery] = useState('');
    const [copyStatus, setCopyStatus] = useState('');
    const filter = useDeferredValue(query);
    const stats = useMemo(() => normalizeResultStats(result?.stats), [result?.stats]);
    const lines = useMemo(() => resultLogLines(stats, filter), [stats, filter]);
    const showContinue = continueLabelKey && onContinue && canContinueResult(result, outputPaths);

    useEffect(() => {
        continued.current = false;
        setQuery('');
        setCopyStatus('');
        setHandoff('');
        return () => { continued.current = false; };
    }, [result]);

    useEffect(() => {
        const node = dialogRef.current;
        node.showModal();
        node.querySelector('[data-initial-focus]')?.focus({ preventScroll: true });
        return () => node.close();
    }, [dialogRef]);

    const blockDrop = event => {
        event.preventDefault();
        event.stopPropagation();
        if (event.dataTransfer) event.dataTransfer.dropEffect = 'none';
    };

    const handleContinue = async () => {
        if (continued.current) return;
        const request = {};
        continued.current = request;
        if (!verifyOutput) {
            onContinue();
            return;
        }
        setHandoff('checking');
        const current = () => continued.current === request && dialogRef.current?.open;
        const paths = await filterExistingResultPaths(outputPaths, verifyOutput, current);
        if (!current()) return;
        if (!paths.length) {
            continued.current = false;
            setHandoff('missing');
            return;
        }
        onContinue(paths);
    };

    const copy = async () => {
        try {
            await navigator.clipboard.writeText(resultLogLines(stats).join('\n'));
            setCopyStatus('copied');
        } catch {
            setCopyStatus('copyFailed');
        }
    };

    return (
        <dialog className="result-log-overlay" ref={dialogRef} role="dialog" aria-modal="true" aria-labelledby="result-log-title"
            onMouseDown={event => event.stopPropagation()} onCancel={event => event.preventDefault()}
            onDragOver={blockDrop} onDrop={blockDrop}
            onKeyDown={event => {
                event.stopPropagation();
                if ((event.ctrlKey || event.metaKey) && isShortcutKey(event, 'f') && !event.nativeEvent.isComposing) {
                    event.preventDefault();
                    search.current?.focus();
                    search.current?.select();
                }
            }}>
            <section className="result-log-dialog" data-overview={overview ? '' : undefined}>
                <h2 id="result-log-title">{title || t('log_title')}</h2>
                <div className="result-log-summary">
                    {result?.cancelled && <strong>{t('workspace.cancelled')}</strong>}
                    {t('log_summary', [stats.success.length, stats.skip.length, stats.error.length])}
                </div>
                {!filter.trim() && overview}
                <div className="result-log-tools">
                    <label>
                        <UiIcon name="Search" size={15} />
                        <input type="search" ref={search} value={query} onChange={event => setQuery(event.target.value)}
                            aria-label={t('workspace.findLog')} placeholder={t('workspace.findLog')} />
                    </label>
                    {copyStatus && <span role="status">{t('workspace.' + copyStatus)}</span>}
                    <button className="ui-button" type="button" onClick={copy}
                        disabled={!stats.success.length && !stats.skip.length && !stats.error.length}>
                        <UiIcon name="Files" size={15} />{t('workspace.copyLog')}
                    </button>
                </div>
                {!lines.length ? (
                    <div className="result-log-content result-empty" role="status">
                        {t(filter.trim() ? 'workspace.noMatchLog' : 'workspace.emptyLog')}
                    </div>
                ) : lines.length > 250 ? (
                    <VirtualLog lines={lines} label={t('log_title')} />
                ) : (
                    <textarea className="result-log-content" value={lines.join('\n')} readOnly spellCheck={false}
                        aria-label={t('log_title')} />
                )}
                <div className="result-log-actions">
                    {handoff === 'missing' && <span role="alert">{t('workspace.stillNoOutput')}</span>}
                    {showContinue && (
                        <button className="result-log-continue" disabled={handoff === 'checking'} onClick={handleContinue}>
                            {t(continueLabelKey)}
                        </button>
                    )}
                    <button className="result-log-close" data-initial-focus="" onClick={onClose}>
                        {t('btn_close')}
                    </button>
                </div>
            </section>
        </dialog>
    );
}
