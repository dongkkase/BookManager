import React, { useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import {
    canContinueResult, filterExistingResultPaths, filterResultLog, normalizeResultStats, resultLogEntries, resultLogText,
} from '../resultLog';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import { isShortcutKey } from '../interactionPolicy';
import { VirtualLog } from './VirtualLog';
import { UiIcon } from './UiIcon';

function LogEntry({ entry, metadata, t }) {
    const { type, text, path } = entry;
    const [first, ...rest] = text.split('\n');
    const reason = type !== 'success' && first.match(/^(.+\.[a-z0-9]{1,8}) - (.+)$/i);
    const name = reason ? reason[1] : first;
    const detail = [path, reason && reason[2], ...rest].filter(Boolean).join('\n');
    const format = metadata && (path || name).match(/\.([a-z0-9]{1,6})$/i)?.[1].toUpperCase();
    const badge = <span className="result-log-badge" data-status={type}>
        {t(type === 'success' ? 'msg_done' : type === 'skip' ? 'workspace.logSkipped' : 'workspace.logError')}
    </span>;
    return (
        <>
            {metadata ? <span className="result-log-format">{format || <UiIcon name="FileText" />}</span> : badge}
            <div className="result-log-item" title={path ? text + '\n' + path : text}>
                <b>{name}</b>
                {detail && <small>{detail}</small>}
            </div>
            {metadata && badge}
        </>
    );
}

export function ResultLogDialog({ result, title, overview, metadata = false, outputPaths = [], continueLabelKey, onClose, onContinue, verifyOutput, t }) {
    const continued = useRef(false);
    const [handoff, setHandoff] = useState('');
    const search = useRef(null);
    const dialogRef = useModalAccessibility(Boolean(result), onClose);
    const [query, setQuery] = useState('');
    const [plain, setPlain] = useState(false);
    const [copyStatus, setCopyStatus] = useState('');
    const filter = useDeferredValue(query);
    const stats = useMemo(() => normalizeResultStats(result?.stats), [result?.stats]);
    const entries = useMemo(() => resultLogEntries(stats, result), [stats, result]);
    const matches = useMemo(() => filterResultLog(entries, filter), [entries, filter]);
    const lines = useMemo(() => plain ? resultLogText(matches).split('\n') : null, [plain, matches]);
    const label = title || t(metadata ? 'workspace.metadataLog' : 'log_title');
    const state = result?.cancelled ? 'cancelled' : !entries.length ? 'empty'
        : stats.error.length ? 'error' : stats.skip.length ? 'skip' : 'success';
    const summary = {
        cancelled: 'workspace.cancelled', empty: 'workspace.logResult', error: 'workspace.logWithErrors',
        skip: 'workspace.logWithSkips', success: metadata ? 'workspace.logSaved' : 'workspace.logComplete',
    }[state];
    const showContinue = continueLabelKey && onContinue && canContinueResult(result, outputPaths);

    useEffect(() => {
        continued.current = false;
        setQuery('');
        setPlain(false);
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
            await navigator.clipboard.writeText(resultLogText(entries));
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
            <section className="result-log-dialog" data-overview={overview ? '' : undefined}
                data-metadata={metadata || undefined} data-many={entries.length >= 6 || undefined}>
                <header className="result-log-header">
                    <h2 id="result-log-title">{label}</h2>
                    <button type="button" className="ui-icon-button" aria-label={t('btn_close')} onClick={onClose}>
                        <UiIcon name="X" />
                    </button>
                </header>
                <div className="result-log-body">
                    <div className="result-log-summary" data-status={state}>
                        {state === 'success' ? <UiIcon name="Check" className="result-log-check" size={24} />
                            : <UiIcon name={state === 'empty' ? 'Info' : 'AlertCircle'} size={26} />}
                        <div>
                            <strong>{t(summary, [stats.success.length.toLocaleString(), entries.length.toLocaleString()])}</strong>
                            <p>{t('log_summary', [stats.success, stats.skip, stats.error].map(group => group.length.toLocaleString()))}</p>
                        </div>
                    </div>
                    {!filter.trim() && overview}
                    <div className="result-log-tools">
                        <label>
                            <UiIcon name="Search" size={15} />
                            <input type="search" ref={search} value={query} onChange={event => setQuery(event.target.value)}
                                aria-label={t('workspace.findLog')} placeholder={t('workspace.findLog')} />
                            {filter.trim() && <span role="status">{matches.length.toLocaleString()} / {entries.length.toLocaleString()}</span>}
                        </label>
                        <button className="ui-button result-log-view" type="button" disabled={!entries.length}
                            onClick={() => setPlain(value => !value)} aria-pressed={plain}
                            title={t(plain ? 'workspace.logList' : 'workspace.logPlain')}>
                            <UiIcon name={plain ? 'List' : 'FileText'} size={15} />
                            {t(plain ? 'workspace.logList' : 'workspace.logPlain')}
                        </button>
                        <button className="ui-button result-log-copy" type="button" onClick={copy} disabled={!entries.length}>
                            <UiIcon name="Files" size={15} />{t('workspace.copyLog')}
                        </button>
                    </div>
                    {!matches.length ? (
                        <div className="result-log-content result-empty" role="status">
                            <UiIcon name={filter.trim() ? 'Search' : 'FileText'} size={24} />
                            {t(filter.trim() ? 'workspace.noMatchLog' : 'workspace.emptyLog')}
                        </div>
                    ) : plain && lines.length <= 250 ? (
                        <textarea className="result-log-content" value={lines.join('\n')} readOnly spellCheck={false} aria-label={label} />
                    ) : (
                        <VirtualLog items={plain ? lines : matches} label={label} copyText={() => resultLogText(matches)}
                            renderItem={plain ? null : entry => <LogEntry entry={entry} metadata={metadata} t={t} />} />
                    )}
                </div>
                <footer className="result-log-actions">
                    {handoff === 'missing' ? <span role="alert">{t('workspace.stillNoOutput')}</span>
                        : copyStatus && <span role="status">{t('workspace.' + copyStatus)}</span>}
                    <button className={`ui-button result-log-close${metadata ? ' is-primary' : ''}`} type="button"
                        data-initial-focus="" onClick={onClose}>
                        {t(metadata ? 'btn_ok' : 'btn_close')}
                    </button>
                    {showContinue && (
                        <button className="ui-button is-primary result-log-continue" type="button"
                            disabled={handoff === 'checking'} onClick={handleContinue}>
                            <UiIcon name="ArrowRight" size={16} />{t(continueLabelKey)}
                        </button>
                    )}
                </footer>
            </section>
        </dialog>
    );
}
