import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { motion, useAnimationControls } from 'motion/react';
import { UiIcon } from '../UiIcon';
import { DashboardArtwork, DashboardContinue, DashboardBookShelf, bookTitle, bookAuthor, bookByline } from './DashboardHighlights';
import { RecommendationShuffleOverlay } from './RecommendationShuffleOverlay';
import { RecommendationPreferences } from './RecommendationPreferences';
import { CoverPreviewDialog } from './CoverPreviewDialog';
import { DashboardReadingInsights } from './DashboardReadingInsights';
import { DashboardFinishedShelf, DashboardPassage, DashboardWeeklyTime } from './DashboardReadingShelves';
import { DashboardLibraryOnboarding } from './DashboardLibraryOnboarding';
import { useDailyRecommendation } from '../../hooks/useDailyRecommendation';
import { useReducedMotion } from '../../hooks/useReducedMotion';
import { useDashboardActivity } from '../../hooks/useDashboardActivity';
import { dashboardDate, dashboardMonth } from '../../dashboardActivityState';
import { dashboardFilePath, selectDashboardRecent } from '../../readingDashboardState';
import { dashboardCatalogSummary } from '../../dashboardCatalogCache';
import { trackTelemetry } from '../../telemetry.js';
import '../../styles/ReadingDashboard.css';

function DailyRecommendation({ recommendation, files, libraries, onOpenFile, active, t }) {
    const { file, loading, error, refresh } = recommendation;
    const reducedMotion = useReducedMotion();
    const [shuffleOpen, setShuffleOpen] = useState(false);
    const [preferencesOpen, setPreferencesOpen] = useState(false);
    const [coverPreview, setCoverPreview] = useState(null);
    const [paused, setPaused] = useState(false);
    const [hovered, setHovered] = useState(false);
    const [focused, setFocused] = useState(false);
    const [coverFocused, setCoverFocused] = useState(false);
    const [failedCover, setFailedCover] = useState('');
    const [hidden, setHidden] = useState(() => document.visibilityState === 'hidden');
    const directionRef = useRef(1);
    const slideAnimation = useAnimationControls();
    const sectionRef = useRef(null);
    const preferencesButtonRef = useRef(null);
    const shuffleButtonRef = useRef(null);
    const recommendationCoverRef = useRef(null);
    const recommendationCoverTriggerRef = useRef(null);
    const lastShuffleOriginRef = useRef(null);
    const canOpen = Boolean(file) && !loading && !error;
    const picks = recommendation.recommendations || (file ? [file] : []);
    const currentPath = file ? dashboardFilePath(file) : '';
    const currentIndex = Math.max(0, picks.findIndex(pick => dashboardFilePath(pick) === currentPath));
    const coverAvailable = Boolean(file?.cover && file.cover !== failedCover);
    const controlsDisabled = shuffleOpen || preferencesOpen || Boolean(coverPreview) || recommendation.newRecommendationLoading;
    const autoplay = active && canOpen && picks.length > 1 && !reducedMotion && !paused && !hovered && !focused && !hidden && !controlsDisabled;
    const nextCover = picks.length > 1 && picks[(currentIndex + 1) % picks.length]?.cover;
    useEffect(() => {
        if (!active || hidden || !nextCover || reducedMotion || controlsDisabled) return;
        const image = new Image();
        image.decoding = 'async';
        image.src = nextCover;
        void image.decode().catch(() => {});
        return () => image.removeAttribute('src');
    }, [active, hidden, nextCover, reducedMotion, controlsDisabled]);

    const selectPick = index => {
        if (controlsDisabled || picks.length < 2) return;
        const nextIndex = (index + picks.length) % picks.length;
        directionRef.current = index < currentIndex ? -1 : 1;
        recommendation.selectRecommendation(dashboardFilePath(picks[nextIndex]));
    };
    const navigateCoverPreview = direction => {
        if (!coverPreview || picks.length < 2 || recommendation.newRecommendationLoading) return;
        directionRef.current = direction;
        const nextIndex = (currentIndex + direction + picks.length) % picks.length;
        recommendation.selectRecommendation(dashboardFilePath(picks[nextIndex]));
    };
    useLayoutEffect(() => {
        setCoverPreview(current => current && file ? {
            ...current,
            src: file.cover || '',
            filePath: currentPath,
            alt: bookTitle(file),
            previewKey: currentPath,
            sourceElement: recommendationCoverRef.current?.querySelector('img'),
        } : current);
    }, [file, currentPath]);
    useEffect(() => {
        if (!active || reducedMotion || !currentPath) {
            slideAnimation.set({ opacity: 1, x: 0 });
        } else {
            slideAnimation.set({ opacity: 0.35, x: directionRef.current * 16 });
            void slideAnimation.start({ opacity: 1, x: 0, transition: { duration: 0.28, ease: 'easeOut' } });
        }
        return () => slideAnimation.stop();
    }, [active, currentPath, reducedMotion, slideAnimation]);
    useEffect(() => {
        const onVisibility = () => setHidden(document.visibilityState === 'hidden');
        document.addEventListener('visibilitychange', onVisibility);
        return () => document.removeEventListener('visibilitychange', onVisibility);
    }, []);
    useEffect(() => {
        setFocused(Boolean(sectionRef.current?.contains(document.activeElement)));
        setCoverFocused(recommendationCoverTriggerRef.current === document.activeElement);
    }, [canOpen, reducedMotion]);
    useEffect(() => {
        if (!autoplay) return;
        const timer = window.setTimeout(() => {
            directionRef.current = 1;
            recommendation.selectRecommendation(dashboardFilePath(picks[(currentIndex + 1) % picks.length]));
        }, 7000);
        return () => window.clearTimeout(timer);
    }, [autoplay, currentPath, currentIndex, picks, recommendation.selectRecommendation]);
    const description = [file, file?.metadata, file?.full_meta].flatMap(source => (
        ['description', 'summary', 'Summary', 'Description'].map(key => source?.[key])
    )).find(value => typeof value === 'string' && value.trim())?.trim() || '';
    const openBook = () => onOpenFile?.(file);
    const openCoverPreview = event => {
        if (!coverAvailable || controlsDisabled) return;
        event.currentTarget.focus();
        setCoverPreview({
            src: file.cover,
            filePath: currentPath,
            alt: bookTitle(file),
            previewKey: currentPath,
            sourceElement: recommendationCoverRef.current?.querySelector('img'),
            returnFocusElement: event.currentTarget,
        });
    };
    return <><section ref={sectionRef} className="reading-dashboard-recommendation" aria-busy={loading}
        aria-label={t('reading_lists.dashboard_recommendation')} aria-roledescription={t('reading_lists.dashboard_recommendation_carousel')}
        data-file-path={canOpen ? currentPath : undefined}
        onMouseEnter={() => setHovered(true)} onMouseLeave={() => setHovered(false)}
        onFocusCapture={() => setFocused(true)} onBlurCapture={event => {
            if (!event.currentTarget.contains(event.relatedTarget)) setFocused(false);
        }}
        onKeyDown={event => {
            if (event.nativeEvent.isComposing || event.keyCode === 229 || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || !canOpen || picks.length < 2 || controlsDisabled) return;
            if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
                event.preventDefault();
                event.stopPropagation();
                selectPick(currentIndex + (event.key === 'ArrowLeft' ? -1 : 1));
            }
        }}>
        <div className="reading-dashboard-recommendation-heading">
            <h2 className="reading-dashboard-recommendation-label"><UiIcon name="Sparkles" size={17} />{t('reading_lists.dashboard_recommendation')}</h2>
            <button type="button" ref={preferencesButtonRef} className="reading-dashboard-preferences-button"
                aria-label={t('recommendation_preferences.title')} title={t('recommendation_preferences.title')}
                disabled={shuffleOpen || recommendation.newRecommendationLoading}
                onClick={() => setPreferencesOpen(true)}><UiIcon name="SlidersHorizontal" /></button>
            {canOpen && <button type="button" ref={shuffleButtonRef} className="reading-dashboard-recommendation-shuffle" onClick={() => {
                trackTelemetry('feature_used', { feature: 'daily-recommendation-refresh', source: 'navigation' });
                setShuffleOpen(true);
            }} disabled={shuffleOpen || recommendation.newRecommendationLoading}>
                <UiIcon name="Shuffle" size={14} />{t('reading_lists.dashboard_new_recommendation')}
            </button>}
        </div>
        <motion.div className="reading-dashboard-recommendation-slide" data-empty={!canOpen || undefined} initial={false} animate={slideAnimation}>
            <div className="reading-dashboard-recommendation-copy">
                {canOpen ? <>
                    <strong className="reading-dashboard-book-title" title={bookTitle(file)}>{bookTitle(file)}</strong>
                    <span className="reading-dashboard-book-author" title={bookByline(file)}>{bookByline(file)}</span>
                    {description ? <p className="reading-dashboard-recommendation-description">{description}</p>
                        : <p className="reading-dashboard-recommendation-hint">{t('reading_lists.dashboard_recommendation_hint')}</p>}
                    <div className="reading-dashboard-recommendation-actions">
                        <button type="button" className="reading-dashboard-recommendation-read" onClick={openBook}
                            aria-label={`${t('reading_lists.dashboard_read')}: ${bookTitle(file)}`}>
                            {t('reading_lists.dashboard_read')}<UiIcon name="ArrowRight" size={14} />
                        </button>
                    </div>
                </> : <>
                    <span className="reading-dashboard-recommendation-message" role={loading ? 'status' : error ? 'alert' : undefined}>
                        {t(loading ? 'reading_lists.dashboard_recommendation_loading' : error ? 'reading_lists.dashboard_recommendation_failed' : 'reading_lists.dashboard_recommendation_empty')}
                    </span>
                    {error && !loading && <button type="button" className="reading-dashboard-link" onClick={refresh}>{t('reading_lists.dashboard_retry')}</button>}
                </>}
            </div>
            {canOpen ? <motion.div ref={recommendationCoverRef} className="reading-dashboard-recommendation-cover"
                initial="rest" animate={coverFocused ? 'engaged' : 'rest'} whileHover="engaged">
                <span className="reading-dashboard-cover-perspective" aria-hidden="true">
                    <motion.span className="reading-dashboard-cover"
                        variants={{ rest: { rotateY: reducedMotion ? 0 : -12, scale: 1 }, engaged: { rotateY: 0, scale: reducedMotion ? 1 : 1.035 } }}
                        transition={{ duration: reducedMotion ? 0 : 0.3, ease: 'easeOut' }}>
                        <DashboardArtwork file={file} onError={setFailedCover} />
                    </motion.span>
                </span>
                <button type="button" ref={recommendationCoverTriggerRef} className="reading-dashboard-recommendation-cover-trigger"
                    onClick={openCoverPreview} disabled={!coverAvailable} aria-haspopup="dialog"
                    aria-label={`${t('cover_preview')}: ${bookTitle(file)}`}
                    onFocus={() => setCoverFocused(true)} onBlur={() => setCoverFocused(false)} />
            </motion.div>
                : <span className="reading-dashboard-recommendation-placeholder" aria-hidden="true"><UiIcon name="BookOpen" size={38} /></span>}
        </motion.div>
        {canOpen && <div className="reading-dashboard-recommendation-controls">
            {picks.length > 1 && <>
                <div className="reading-dashboard-recommendation-navigation">
                    <button type="button" className="reading-dashboard-recommendation-prev" disabled={controlsDisabled}
                        aria-label={t('reading_lists.dashboard_recommendation_previous')} onClick={() => selectPick(currentIndex - 1)}><UiIcon name="ChevronLeft" size={15} /></button>
                    <div className="reading-dashboard-recommendation-dots" role="group" aria-label={t('reading_lists.dashboard_recommendation_choose')}>
                        {picks.map((pick, index) => <button type="button" key={dashboardFilePath(pick)} className="reading-dashboard-recommendation-dot"
                            disabled={controlsDisabled} aria-current={index === currentIndex ? 'true' : undefined}
                            aria-label={t('reading_lists.dashboard_recommendation_goto', [index + 1, bookTitle(pick)])}
                            onClick={() => selectPick(index)}><span /></button>)}
                    </div>
                    <button type="button" className="reading-dashboard-recommendation-next" disabled={controlsDisabled}
                        aria-label={t('reading_lists.dashboard_recommendation_next')} onClick={() => selectPick(currentIndex + 1)}><UiIcon name="ChevronRight" size={15} /></button>
                </div>
                {!reducedMotion && <button type="button" className="reading-dashboard-recommendation-playback" disabled={controlsDisabled}
                    aria-pressed={paused} onClick={() => setPaused(value => !value)}
                    aria-label={t(paused ? 'reading_lists.dashboard_recommendation_resume' : 'reading_lists.dashboard_recommendation_pause')}>
                    <UiIcon name={paused ? 'Play' : 'Pause'} size={14} />
                </button>}
            </>}
            <span className="reading-dashboard-recommendation-position" aria-live={autoplay ? 'off' : 'polite'} aria-atomic="true"
                aria-label={t('reading_lists.dashboard_recommendation_position', [currentIndex + 1, picks.length])}>{currentIndex + 1} / {picks.length}</span>
        </div>}
    </section>
        {coverPreview && file && <CoverPreviewDialog {...coverPreview} t={t} onClose={() => setCoverPreview(null)}
            author={bookAuthor(file) || file.artist} fileName={file.name}
            index={currentIndex} count={picks.length} recommendation
            onNavigate={picks.length > 1 ? navigateCoverPreview : undefined} />}
        {preferencesOpen && <RecommendationPreferences preferences={recommendation.preferences} options={recommendation.preferenceOptions} libraries={libraries} currentFile={file}
            onApply={next => { recommendation.updatePreferences(next); setPreferencesOpen(false); }} onClose={() => setPreferencesOpen(false)} returnFocusElement={preferencesButtonRef.current} t={t} />}
        {shuffleOpen && <RecommendationShuffleOverlay files={files} currentFile={file} t={t}
            returnFocusElement={shuffleButtonRef.current} destinationRef={recommendationCoverRef} lastOriginRef={lastShuffleOriginRef}
            prepare={recommendation.prepareNewRecommendation} commit={recommendation.commitNewRecommendation}
            cancel={recommendation.cancelNewRecommendation} onClose={() => setShuffleOpen(false)} />}
    </>;
}

function RegisteredDashboard({
    t, language = 'ko', files = [], recentFiles = [], libraries, collections = [], wishlistCount = 0, recentAddedCount = 0,
    recentLoading = false, recentError = '', active = true, catalogReady = true, overviewReady = true, catalogError, overviewError,
    annotationCatalog, onRefreshAnnotations, onRefreshCatalog, onRefreshOverview,
    onOpenFile, onNavigate, onOpenLibrarySettings, onRefreshRecent, onDetails, month, setMonth, activity,
}) {
    const journalRef = useRef(null);
    const [selectedDate, setSelectedDate] = useState(() => dashboardDate());
    const selectDate = date => {
        setMonth(date.slice(0, 7));
        setSelectedDate(date);
    };
    const openJournal = date => {
        selectDate(date);
        journalRef.current?.focus({ preventScroll: true });
        journalRef.current?.scrollIntoView({ block: 'start' });
    };
    const catalog = dashboardCatalogSummary(files, 12);
    const continueBooks = useMemo(() => selectDashboardRecent(recentFiles), [recentFiles]);
    const recommendation = useDailyRecommendation(files);
    const locale = language === 'ja' ? 'ja-JP' : language === 'en' ? 'en-US' : 'ko-KR';
    const numberFormat = useMemo(() => new Intl.NumberFormat(locale), [locale]);
    const dateFormat = useMemo(() => new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'short', day: 'numeric' }), [locale]);
    const countText = value => numberFormat.format(Math.max(0, Number(value) || 0));
    const summaries = [
        { key: 'books', icon: 'LibraryBig', label: t('reading_lists.dashboard_books'), value: catalog.bookCount },
        { key: 'recent-added', icon: 'Clock3', label: t('reading_lists.recent_added'), value: recentAddedCount },
        { key: 'collections', icon: 'Layers', label: t('reading_lists.collections'), value: collections.length },
        { key: 'wishlist', icon: 'Bookmark', label: t('reading_lists.wishlist'), value: wishlistCount },
    ];
    const unavailable = (failed, onRetry, key) => failed && <div className="dashboard-inline-error" role="alert">
        <UiIcon name="AlertCircle" /><span>{t(key)}</span>
        <button type="button" className="reading-dashboard-link" onClick={() => onRetry?.()}>{t('action_refresh')}</button>
    </div>;

    return <>
        {unavailable(catalogError, onRefreshCatalog, 'workspace.catalogFailed')}
        {unavailable(overviewError, onRefreshOverview, 'workspace.statsFailed')}
        {catalogReady && !catalogError && catalog.bookCount === 0 && <section className="reading-dashboard-welcome dashboard-registered-empty">
            <UiIcon name="BookOpen" size={25} />
            <div><h2>{t('reading_lists.dashboard_empty_title')}</h2><p>{t('reading_lists.dashboard_empty_library')}</p></div>
            <button type="button" className="reading-dashboard-settings" onClick={onOpenLibrarySettings}>
                {t('reading_lists.dashboard_library_settings')}<UiIcon name="ChevronRight" />
            </button>
        </section>}
        <div className="reading-dashboard-summary" aria-label={t('reading_lists.dashboard_overview')}>
            <div className="dashboard-lead">
                <DashboardContinue books={continueBooks} onDetails={onDetails} loading={recentLoading} error={recentError}
                    onRefresh={onRefreshRecent} onNavigate={onNavigate} onOpenFile={onOpenFile} t={t} />
                {catalogReady ? <DailyRecommendation recommendation={recommendation} files={files} libraries={libraries}
                    active={active} onOpenFile={onOpenFile} t={t} /> : <div className="reading-dashboard-empty" role="status">
                    <UiIcon name={catalogError ? 'AlertCircle' : 'Sparkles'} size={22} />
                    {t(catalogError ? 'reading_lists.dashboard_recommendation_failed' : 'reading_lists.loading')}
                </div>}
            </div>
            <div className="reading-dashboard-stats">{summaries.map(item => {
                const linked = item.key !== 'books';
                const Element = linked ? 'button' : 'div';
                const ready = linked ? overviewReady : catalogReady;
                return <Element key={item.key} className="reading-dashboard-stat" data-stat={item.key}
                    {...(linked ? { type: 'button', onClick: () => onNavigate?.(item.key) } : {})}>
                    <span className="reading-dashboard-stat-icon"><UiIcon name={item.icon} size={19} /></span>
                    <span className="dashboard-stat-label">{item.label}</span>
                    <strong>{ready ? countText(item.value) : '—'}</strong>
                    {linked && <UiIcon className="reading-dashboard-stat-arrow" name="ChevronRight" size={14} />}
                </Element>;
            })}</div>
        </div>
        <div className="reading-dashboard-main">
            {catalog.latest.length > 0 && <DashboardBookShelf files={catalog.latest} onOpenFile={onOpenFile}
                dateFormat={dateFormat} onNavigate={onNavigate} t={t} />}
            <div className="dashboard-keepsakes">
                <DashboardWeeklyTime activity={activity} locale={locale} onOpenJournal={openJournal} t={t} />
                <DashboardPassage catalog={annotationCatalog} onOpenFile={onOpenFile} onNavigate={onNavigate} onRefresh={onRefreshAnnotations} t={t} />
            </div>
            <DashboardFinishedShelf activity={activity} onOpenFile={onOpenFile} onNavigate={onNavigate} t={t} />
            <DashboardReadingInsights activity={activity} month={month} journalRef={journalRef} selectedDate={selectedDate}
                onSelectDate={selectDate} files={files} locale={locale} t={t} onOpenFile={onOpenFile} />
        </div>
        <div className="reading-dashboard-library-note"><UiIcon name="FolderOpen" /><p>{t('reading_lists.dashboard_scope_hint')}</p></div>
    </>;
}

export function ReadingDashboard(props) {
    const { t, libraries = [], onOpenLibrarySettings, onOpenLibrary, onGoToPath } = props;
    const [month, setMonth] = useState(() => dashboardMonth());
    const activity = useDashboardActivity(month, JSON.stringify(libraries.map(library => library.path || library)));
    const registered = libraries.length > 0;
    return <div className={'reading-dashboard' + (registered ? '' : ' is-setup')}>
        <div className="reading-dashboard-inner">
            <header className="reading-dashboard-header">
                <h1>{t('reading_lists.dashboard')}</h1>
                {registered && <div className="dashboard-header-actions">
                    {onGoToPath && <button type="button" className="reading-dashboard-link"
                        aria-label={t('workspace.path')} title={t('workspace.path')} onClick={onGoToPath}><UiIcon name="FolderOpen" /></button>}
                    {onOpenLibrary && <button type="button" className="reading-dashboard-settings" onClick={onOpenLibrary}>
                        <UiIcon name="LibraryBig" />{t('workspace.openLibrary')}
                    </button>}
                </div>}
            </header>
            {registered ? <RegisteredDashboard {...props} month={month} setMonth={setMonth} activity={activity} />
                : <DashboardLibraryOnboarding t={t} onOpenLibrarySettings={onOpenLibrarySettings} />}
        </div>
    </div>;
}
