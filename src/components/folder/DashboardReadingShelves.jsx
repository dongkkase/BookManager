import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { DashboardArtwork, DashboardBookShelf } from './DashboardHighlights';
import { UiIcon } from '../UiIcon';
import { dashboardDate, randomPassage, readingDurationLabel, weeklyReadingSummary } from '../../dashboardActivityState';
import '../../styles/DashboardKeepsakes.css';

const EMPTY_CATALOG = { entries: [], errors: [] };

export function DashboardPassage({ catalog = EMPTY_CATALOG, onOpenFile, onNavigate, onRefresh, t }) {
    const [chosenId, setChosenId] = useState(() => randomPassage(catalog.entries)?.id || null);
    const [expanded, setExpanded] = useState(false);
    const [copyState, setCopyState] = useState('');
    const [overflowing, setOverflowing] = useState(false);
    const passageRef = useRef(null);
    const entryIdRef = useRef(null);
    const folderActiveRef = useRef(true);
    const entry = catalog.entries.find(item => item.id === chosenId && item.text?.trim());
    entryIdRef.current = entry?.id;
    useEffect(() => {
        if (!entry) setChosenId(randomPassage(catalog.entries)?.id || null);
    }, [catalog.entries, entry]);
    useEffect(() => {
        const onActiveTabChanged = event => {
            const activeTab = event.detail?.activeTab;
            if (typeof activeTab !== 'string') return;
            const returning = activeTab === 'folder' && !folderActiveRef.current;
            folderActiveRef.current = activeTab === 'folder';
            if (returning) {
                setChosenId(randomPassage(catalog.entries)?.id || null);
                setExpanded(false);
                setCopyState('');
            }
        };
        window.addEventListener('bookmanager:active-tab-changed', onActiveTabChanged);
        return () => window.removeEventListener('bookmanager:active-tab-changed', onActiveTabChanged);
    }, [catalog.entries]);
    useEffect(() => { setExpanded(false); setCopyState(''); }, [entry?.id]);
    useLayoutEffect(() => {
        const element = passageRef.current;
        if (!element || expanded) return undefined;
        const measure = () => setOverflowing(element.scrollHeight > element.clientHeight + 1);
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(element);
        return () => observer.disconnect();
    }, [entry?.text, expanded]);
    const next = () => {
        const index = catalog.entries.findIndex(item => item.id === entry?.id);
        setChosenId(catalog.entries[(index + 1) % catalog.entries.length]?.id || null);
        setExpanded(false);
        setCopyState('');
    };
    const copy = async () => {
        const id = entry.id;
        try { await navigator.clipboard.writeText(entry.text); if (entryIdRef.current === id) setCopyState('copied'); }
        catch { if (entryIdRef.current === id) setCopyState('copy_failed'); }
    };
    const copyLabel = t(copyState === 'copied' ? 'dashboard.copied' : 'dashboard.copy');
    return <section className="reading-dashboard-section dashboard-passage">
        <div className="reading-dashboard-section-heading">
            <h2>{t('dashboard.passages')}</h2>
            <button type="button" className="reading-dashboard-link" onClick={() => onNavigate?.('annotations')}>
                {t('dashboard.all_passages')}<UiIcon name="ChevronRight" size={13} />
            </button>
        </div>
        {catalog.errors.length > 0 && <div className="dashboard-inline-error" role="status">
            {t('dashboard.passage_failed')}<button type="button" className="reading-dashboard-link" onClick={onRefresh}>{t('dashboard.retry')}</button>
        </div>}
        {entry ? <div className="dashboard-passage-card">
            <div className="dashboard-passage-text">
                <UiIcon name="Quote" size={21} className="dashboard-quote-mark" />
                <blockquote ref={passageRef} className={expanded ? 'is-expanded' : ''}>{entry.text}</blockquote>
                {(expanded || overflowing) && <button type="button" className="reading-dashboard-link dashboard-passage-expand"
                    aria-expanded={expanded} onClick={() => setExpanded(value => !value)}>
                    {t(expanded ? 'dashboard.collapse' : 'dashboard.expand')}
                </button>}
            </div>
            <div className="dashboard-passage-footer">
                <button type="button" className="dashboard-passage-book" onClick={() => onOpenFile?.(entry.file)}
                    aria-label={`${t('dashboard.open_book')}: ${entry.title}`}>
                    <span className="reading-dashboard-cover"><DashboardArtwork file={entry.file} /></span>
                    <span><strong>{entry.title}</strong><small>{entry.author}</small></span>
                    <UiIcon name="ChevronRight" size={14} />
                </button>
                <div className="dashboard-passage-actions">
                    <button type="button" className="reading-dashboard-link" aria-label={copyLabel} title={copyLabel} onClick={copy}>
                        <UiIcon name={copyState === 'copied' ? 'Check' : 'Copy'} />
                    </button>
                    <button type="button" className="reading-dashboard-link" aria-label={t('dashboard.next_passage')}
                        title={t('dashboard.next_passage')} disabled={catalog.entries.length < 2} onClick={next}>
                        <UiIcon name="Shuffle" />
                    </button>
                </div>
            </div>
            {copyState && <p className={copyState === 'copy_failed' ? 'dashboard-passage-copy-error' : 'dashboard-visually-hidden'}
                role="status">{t(`dashboard.${copyState}`)}</p>}
        </div> : <div className="reading-dashboard-empty dashboard-keepsake-empty">
            <UiIcon name="Quote" size={21} /><strong>{t('dashboard.passage_empty')}</strong><span>{t('dashboard.passage_empty_hint')}</span>
        </div>}
    </section>;
}

export function DashboardWeeklyTime({ activity, locale, onOpenJournal, t }) {
    const { data, error, refresh } = activity;
    const today = dashboardDate();
    const { days, seconds, change } = weeklyReadingSummary(data, today);
    const shortDate = date => date.slice(5).replace('-', '.');
    const weekday = new Intl.DateTimeFormat(locale, { weekday: 'short' });
    const peakMinutes = Math.max(...days.map(day => day.seconds / 60));
    const ceiling = Math.max(1, Math.ceil(peakMinutes / 20) * 20) * 60;
    const comparison = t('dashboard.comparison', [`${change > 0 ? '+' : ''}${change}%`]);
    return <section className="reading-dashboard-section dashboard-weekly">
        <div className="reading-dashboard-section-heading">
            <h2>{t('dashboard.weekly')}</h2>
            <button type="button" className="reading-dashboard-link" onClick={() => onOpenJournal(today)}>
                {t('dashboard.journal')}<UiIcon name="ChevronRight" size={13} />
            </button>
        </div>
        {!data ? <div className="reading-dashboard-empty" role="status">
            {t(error ? 'dashboard.failed' : 'dashboard.loading')}
            {error && <button type="button" className="reading-dashboard-link" onClick={refresh}>{t('dashboard.retry')}</button>}
        </div> : <>
            <div className="dashboard-weekly-summary">
                <strong>{readingDurationLabel(seconds, t).split(/(\d+)/).map((part, index) => index % 2
                    ? <span key={index}>{part}</span> : part)}</strong>
                {change !== null && <span className="dashboard-weekly-change" data-up={change > 0} title={comparison}>
                    <span className="dashboard-visually-hidden">{comparison}</span>
                    {change !== 0 && <UiIcon name={change > 0 ? 'ArrowUp' : 'ArrowDown'} size={12} />}
                    <span aria-hidden="true">{Math.abs(change)}%</span>
                </span>}
                <small>{shortDate(days[0].date)} – {shortDate(today)}</small>
            </div>
            <div className="dashboard-weekly-chart" role="group" aria-label={t('dashboard.daily_time')}>
                {days.map(day => {
                    const duration = readingDurationLabel(day.seconds, t);
                    const date = new Date(`${day.date}T12:00:00`);
                    return <button key={day.date} type="button" data-date={day.date} aria-current={day.date === today ? 'date' : undefined}
                        aria-label={`${shortDate(day.date)} ${weekday.format(date)} · ${duration}`} onClick={() => onOpenJournal(day.date)}>
                        <span className="dashboard-weekly-track"><i data-duration={duration}
                            style={{ height: day.seconds ? `max(3px, ${day.seconds / ceiling * 100}%)` : 0 }} /></span>
                        <small>{weekday.format(date)}</small>
                    </button>;
                })}
            </div>
        </>}
    </section>;
}

export function DashboardFinishedShelf({ activity, onOpenFile, onNavigate, t }) {
    const { data, loading, error, refresh } = activity;
    return <DashboardBookShelf finished files={data?.completedFiles || []} count={data?.completedCount}
        loading={loading} onOpenFile={onOpenFile} onNavigate={onNavigate} t={t}>
        {!data ? <div className="reading-dashboard-empty" role="status">
            <span>{t(error ? 'dashboard.shelf_failed' : 'dashboard.loading')}</span>
            {error && <button type="button" className="reading-dashboard-link" onClick={refresh}>{t('dashboard.retry')}</button>}
        </div> : <div className="reading-dashboard-empty dashboard-keepsake-empty">
            <UiIcon name="BookOpen" /><strong>{t('dashboard.shelf_empty')}</strong><span>{t('dashboard.shelf_empty_hint')}</span>
        </div>}
    </DashboardBookShelf>;
}
