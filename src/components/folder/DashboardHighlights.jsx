import React, { useLayoutEffect, useRef, useState } from 'react';
import { motion } from 'motion/react';
import { dashboardAddedTimestamp, dashboardFilePath } from '../../readingDashboardState';
import { viewerReadingProgressParts } from '../../viewerStatusState';
import { useReducedMotion } from '../../hooks/useReducedMotion';
import { SmoothCoverImage } from '../SmoothCoverImage';
import { UiIcon } from '../UiIcon';

export function bookTitle(file) {
    return file.title || file.name || dashboardFilePath(file).split(/[\\/]/).pop();
}

export function bookAuthor(file) {
    const value = file.writer || file.author || file.creators || '';
    return Array.isArray(value) ? value.join(', ') : String(value);
}

export function bookByline(file) {
    const author = bookAuthor(file);
    const format = String(file.ext || '').replace(/^\./, '').toUpperCase();
    return [author, format].filter(Boolean).join(' · ');
}

export function DashboardArtwork({ file, onError }) {
    const [failed, setFailed] = useState('');
    if (file.cover && failed !== file.cover) {
        return <SmoothCoverImage src={file.cover} alt="" onError={() => {
            setFailed(file.cover);
            onError?.(file.cover);
        }} />;
    }
    const title = bookTitle(file);
    const tone = [...title].reduce((value, char) => (31 * value + char.codePointAt(0)) % 6, 0);
    return <span className="dashboard-no-art" data-tone={tone} aria-hidden="true">
        <span className="dashboard-no-art-format">{String(file.ext || '').replace(/^\./, '').toUpperCase()}</span>
        <span className="dashboard-no-art-title">{title}</span>
        <UiIcon name="BookOpen" />
    </span>;
}

function Journey({ file, onOpenFile, onDetails, t }) {
    const reduced = useReducedMotion();
    const status = file.viewerStatus || {};
    const progress = viewerReadingProgressParts(status);
    const positionText = status.isAudio || status.pageCount > 0 || status.pageIndex > 0 ? progress.pageText : '';
    const percent = Math.max(0, Math.min(100, Number(status.percent ?? status.scrollPercent) || 0));
    const title = bookTitle(file);
    const caption = t(status.isCompleted ? 'reading_lists.status_completed' : 'reading_lists.status_reading');
    const label = t(!status.hasReadingProgress ? 'reading_lists.dashboard_open_book'
        : status.isAudio ? 'workspace.keepListening' : 'workspace.keepReading');
    return <div className="dashboard-journey">
        <motion.div className="dashboard-journey-text" key={dashboardFilePath(file)}
            aria-live="polite" aria-atomic="true"
            initial={reduced ? false : { opacity: 0.6, x: 8 }} animate={{ opacity: 1, x: 0 }}
            transition={{ duration: reduced ? 0 : 0.18, ease: 'easeOut' }}>
            <h2 title={title}>{title}</h2>
            <p title={bookByline(file)}>{bookByline(file)}</p>
            {status.hasReadingProgress && <div className="dashboard-journey-position">
                <span>{status.isCompleted || !positionText ? caption : positionText}</span>
                <strong>{progress.percentText}</strong>
                <span className="reading-dashboard-progress" aria-hidden="true"><span style={{ width: percent + '%' }} /></span>
            </div>}
        </motion.div>
        <div className="dashboard-journey-actions">
            <button type="button" className="reading-dashboard-continue-book" onClick={() => onOpenFile?.(file)}>
                <UiIcon name="BookOpenText" size={17} />{label}<span className="dashboard-visually-hidden">{' ' + title}</span>
            </button>
            {onDetails && <button type="button" className="dashboard-journey-details" title={t('workspace.recentDetails')}
                aria-label={t('workspace.recentDetails') + ' · ' + title} onClick={() => onDetails(file)}><UiIcon name="Info" size={17} /></button>}
        </div>
    </div>;
}

export function DashboardContinue({ books, loading, error, onRefresh, onNavigate, onOpenFile, onDetails, t }) {
    const [choice, setChoice] = useState('');
    const index = Math.max(0, books.findIndex(file => dashboardFilePath(file) === choice));
    const file = !error && books[index];
    const step = delta => setChoice(dashboardFilePath(books[(index + delta + books.length) % books.length]));
    const cover = index > 0 && file?.cover;
    const onKeyDown = event => {
        if (books.length < 2 || !file || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey
            || event.nativeEvent.isComposing || !['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
        event.preventDefault();
        event.stopPropagation();
        step(event.key === 'ArrowLeft' ? -1 : 1);
    };
    return <section className="reading-dashboard-section reading-dashboard-continue-section"
        aria-label={t('reading_lists.dashboard_continue')} onKeyDown={onKeyDown}>
        {cover && <div className="dashboard-journey-art" aria-hidden="true">
            <img src={cover} alt="" /><span className="reading-dashboard-cover"><DashboardArtwork file={file} /></span>
        </div>}
        <button className="dashboard-continue-link" type="button" title={t('reading_lists.dashboard_continue_hint')}
            aria-label={t('workspace.recentShow')} onClick={() => onNavigate?.('recent-reading')}>
            <UiIcon name="BookOpen" size={17} />{t('reading_lists.dashboard_continue')}<UiIcon name="ChevronRight" size={14} />
        </button>
        {error ? <div className="reading-dashboard-empty" role="alert">
            <span>{t('reading_lists.dashboard_recent_failed')}</span>
            <button type="button" className="reading-dashboard-link" onClick={onRefresh} disabled={loading}>{t('reading_lists.dashboard_retry')}</button>
        </div> : file ? <div className="reading-dashboard-continue" aria-busy={loading}>
            <Journey file={file} onOpenFile={onOpenFile} onDetails={onDetails} t={t} />
            {books.length > 1 && <div className="dashboard-journey-deck">
                <button type="button" aria-label={t('workspace.prevBook')} onClick={() => step(-1)}><UiIcon name="ChevronLeft" /></button>
                {books.map((book, i) => <button type="button" className="dashboard-deck-dot" key={dashboardFilePath(book)}
                    aria-label={bookTitle(book)} title={bookTitle(book)} aria-current={index === i ? 'true' : undefined}
                    onClick={() => setChoice(dashboardFilePath(book))}><span /></button>)}
                <button type="button" aria-label={t('workspace.nextBook')} onClick={() => step(1)}><UiIcon name="ChevronRight" /></button>
            </div>}
        </div> : loading ? <div className="reading-dashboard-empty" role="status">{t('folder.recent.loading')}</div>
            : <div className="reading-dashboard-empty"><strong>{t('reading_lists.dashboard_recent_empty')}</strong>
                <span>{t('reading_lists.dashboard_recent_empty_hint')}</span></div>}
    </section>;
}

export function DashboardBookShelf({ files, dateFormat, onNavigate, onOpenFile, t, finished = false, count, loading, children }) {
    const [start, setStart] = useState(0);
    const [columns, setColumns] = useState(6);
    const shelf = useRef(null);
    useLayoutEffect(() => {
        const node = shelf.current;
        const measure = () => {
            if (!node.clientWidth) return;
            const width = Math.max(145, parseFloat(getComputedStyle(node).fontSize) * 12);
            setColumns(Math.max(1, Math.min(8, Math.round((node.clientWidth + 24) / (width + 24)))));
        };
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(node);
        return () => observer.disconnect();
    }, []);
    const canPage = files.length > columns;
    const offset = canPage && start < files.length ? start : 0;
    const visible = Array.from({ length: Math.min(files.length, columns) }, (_, index) => files[(offset + index) % files.length]);
    const move = direction => setStart((offset + direction * columns + files.length) % files.length);
    const title = t(finished ? 'dashboard.finished_shelf' : 'reading_lists.recent_added');
    const description = finished ? t('dashboard.book_count', [count || 0]) : t('reading_lists.dashboard_latest_hint');
    return <section ref={shelf} className={`reading-dashboard-section ${finished ? 'dashboard-finished' : 'reading-dashboard-latest-section'}`}
        aria-label={finished ? `${title} · ${description}` : t('reading_lists.dashboard_latest')} aria-busy={loading}>
        <div className="reading-dashboard-section-heading">
            <h2 title={description}>{title}</h2>
            <div className="dashboard-shelf-controls">
                {canPage && <>
                    <button type="button" aria-label={t(finished ? 'dashboard.previous_books' : 'workspace.prevShelf')}
                        onClick={() => move(-1)}><UiIcon name="ChevronLeft" /></button>
                    <button type="button" aria-label={t(finished ? 'dashboard.next_books' : 'workspace.nextShelf')}
                        onClick={() => move(1)}><UiIcon name="ChevronRight" /></button>
                </>}
                <button type="button" className="reading-dashboard-link" onClick={() => onNavigate?.(finished ? 'completed' : 'recent-added')}>
                    {t('reading_lists.dashboard_view_all')}<UiIcon name="ChevronRight" size={13} />
                </button>
            </div>
        </div>
        {visible.length ? <div className={`dashboard-book-row ${finished ? 'dashboard-finished-books' : 'reading-dashboard-latest'}`}
            aria-live="polite" style={{ '--columns': columns }}>
            {visible.map(file => {
                const date = !finished && dashboardAddedTimestamp(file);
                const added = date && !Number.isNaN(new Date(date).getTime()) ? dateFormat.format(date) : t('reading_lists.dashboard_date_unknown');
                return <button type="button" key={dashboardFilePath(file)}
                    className={`dashboard-shelf-book ${finished ? 'dashboard-finished-book' : 'reading-dashboard-latest-book'}`}
                    title={finished ? bookTitle(file) : [bookTitle(file), bookByline(file), added].filter(Boolean).join('\n')}
                    onClick={() => onOpenFile?.(file)}>
                    <span className="reading-dashboard-cover" aria-hidden="true">
                        <DashboardArtwork file={file} />
                        <span className="dashboard-shelf-read"><UiIcon name="BookOpen" size={16} />{t('reading_lists.dashboard_read')}</span>
                    </span>
                    <strong className="reading-dashboard-book-title">{bookTitle(file)}</strong>
                    <span className="reading-dashboard-book-author">{bookByline(file)}</span>
                    {!finished && <span className="dashboard-visually-hidden">{added}</span>}
                </button>;
            })}
        </div> : children}
    </section>;
}
