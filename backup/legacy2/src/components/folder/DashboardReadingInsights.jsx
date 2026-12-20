import React, { useEffect, useMemo, useRef, useState } from 'react';
import { UiIcon } from '../UiIcon';
import { bookTitle, bookByline, DashboardArtwork } from './DashboardHighlights';
import { dashboardDate, dashboardMonth, dashboardMonthDays, readingDurationLabel, shiftDashboardMonth } from '../../dashboardActivityState';
import { readingStatePathKey } from '../../folderReadingStates';
import '../../styles/DashboardReadingInsights.css';
import '../../styles/DashboardJournal.css';

function GoalProgress({ value, target, kind, t }) {
    const isBooks = kind === 'books';
    const label = t(isBooks ? 'dashboard.completed' : 'dashboard.time');
    const current = isBooks ? t('dashboard.book_count', [value]) : readingDurationLabel(value * 60, t);
    const limit = !target ? t('dashboard.no_goal') : isBooks ? t('dashboard.book_count', [target])
        : target % 60 === 0 ? t('dashboard.hours', [target / 60]) : readingDurationLabel(target * 60, t);
    const percent = target ? Math.min(100, Math.max(0, value / target * 100)) : 0;
    return <div className={`dashboard-goal-progress dashboard-goal-${kind}`}>
        <div className="dashboard-goal-caption">
            <span><UiIcon name={isBooks ? 'BookCheck' : 'Clock3'} size={14} />{label}</span>
            {percent >= 100 && <span className="dashboard-goal-reached" title={t('dashboard.goal_reached')}>
                <UiIcon name="Check" size={14} /><span className="dashboard-visually-hidden">{t('dashboard.goal_reached')}</span>
            </span>}
            <strong>{current}</strong><span>/ {limit}</span>
        </div>
        <div className="dashboard-goal-meter" role={target ? 'progressbar' : undefined} aria-hidden={!target || undefined}
            aria-label={label} aria-valuemin={0} aria-valuemax={target || undefined} aria-valuenow={Math.min(value, target || 0)}
            aria-valuetext={`${current} / ${limit}`}><i style={{ width: `${percent}%` }} /></div>
    </div>;
}

function MonthlyGoal({ goal = {}, totals = {}, saveGoal, month, t }) {
    const [editing, setEditing] = useState(false);
    const [books, setBooks] = useState('0');
    const [hours, setHours] = useState('0');
    const [saving, setSaving] = useState(false);
    const [error, setError] = useState(false);
    const mountedRef = useRef(true);
    const pendingSave = useRef(false);
    const restoreButton = useRef(false);
    const buttonRef = useRef(null);
    const inputRef = useRef(null);
    useEffect(() => { mountedRef.current = true; return () => { mountedRef.current = false; }; }, []);
    useEffect(() => {
        if (editing) inputRef.current?.focus();
        else if (restoreButton.current) {
            restoreButton.current = false;
            buttonRef.current?.focus({ preventScroll: true });
        }
    }, [editing]);
    const edit = () => {
        setBooks(String(goal.books || 0));
        setHours(String((goal.minutes || 0) / 60));
        setError(false);
        setEditing(true);
    };
    const finish = () => {
        restoreButton.current = true;
        setEditing(false);
    };
    const submit = async event => {
        event.preventDefault();
        if (pendingSave.current) return;
        pendingSave.current = true;
        setSaving(true);
        setError(false);
        try {
            await saveGoal({ books: Number(books), minutes: Math.round(Number(hours) * 60) });
            if (mountedRef.current) finish();
        } catch {
            if (mountedRef.current) setError(true);
        } finally {
            pendingSave.current = false;
            if (mountedRef.current) setSaving(false);
        }
    };
    return <div className="dashboard-monthly-goal" data-month={month}>
        <div className="dashboard-panel-heading"><h3>{t('dashboard.goal')}</h3>
            {!editing && <button type="button" className="reading-dashboard-link" ref={buttonRef} onClick={edit}><UiIcon name="Pencil" size={14} />{t(goal.books || goal.minutes ? 'dashboard.edit_goal' : 'dashboard.set_goal')}</button>}
        </div>
        {editing ? <form className="dashboard-goal-form" onSubmit={submit} onKeyDown={event => {
            if (event.key !== 'Escape' || event.nativeEvent.isComposing) return;
            event.preventDefault();
            event.stopPropagation();
            if (!saving) finish();
        }}>
            <div className="dashboard-goal-inputs">
                <label>{t('dashboard.goal_books')}<input ref={inputRef} aria-label={t('dashboard.goal_books')} type="number" min="0" max="1000" step="1" required value={books} onChange={event => setBooks(event.target.value)} disabled={saving} /></label>
                <label>{t('dashboard.goal_hours')}<input aria-label={t('dashboard.goal_hours')} type="number" min="0" max="744" step="any" required value={hours} onChange={event => setHours(event.target.value)} disabled={saving} /></label>
            </div>
            <p>{t('dashboard.goal_optional')}</p>
            {error && <p role="alert">{t('dashboard.goal_failed')}</p>}
            <div className="dashboard-inline-actions"><button type="button" className="reading-dashboard-link" disabled={saving} onClick={finish}>{t('dashboard.cancel')}</button>
                <button type="submit" className="reading-dashboard-settings" disabled={saving}>{t(saving ? 'dashboard.saving' : 'dashboard.save')}</button></div>
        </form> : <div className="dashboard-goal-overview">
            <GoalProgress value={totals.completedBooks || 0} target={goal.books} kind="books" t={t} />
            <GoalProgress value={(totals.seconds || 0) / 60} target={goal.minutes} kind="time" t={t} />
        </div>}
    </div>;
}

function DayDetail({ selectedDate, day, files, locale, onOpenFile, t }) {
    const date = new Date(`${selectedDate}T12:00:00`);
    const synced = Boolean(day?.hasSyncedActivity || day?.syncedSeconds || day?.syncedBookCount);
    const books = day?.books || [];
    const syncedTime = readingDurationLabel(day?.syncedSeconds, t);
    const syncedLabel = t('dashboard.synced_day', [syncedTime, day?.syncedBookCount || 0]);
    return <div className="dashboard-day-detail" aria-live="polite">
        <div className="dashboard-panel-heading">
            <h3>{date.toLocaleDateString(locale, { month: 'long', day: 'numeric' })}
                <small>{date.toLocaleDateString(locale, { weekday: 'long' })}</small>
            </h3>
            <strong>{readingDurationLabel(day?.seconds, t)}</strong>
        </div>
        {books.length > 0 ? <ul key={selectedDate} aria-label={t('dashboard.daily_books')}>
            {books.map(book => {
                const file = files.get(readingStatePathKey(book.path, navigator.platform));
                const name = file ? bookTitle(file) : t('dashboard.book_unavailable');
                return <li key={book.path}>
                    <button type="button" disabled={!file} title={name} onClick={() => onOpenFile?.(file)}>
                        <span className="reading-dashboard-cover">
                            {file ? <DashboardArtwork file={file} /> : <UiIcon name="BookDashed" />}
                        </span>
                        <span className="dashboard-day-book">
                            <strong>{name}</strong>
                            {file && <small>{bookByline(file)}</small>}
                        </span>
                        {book.completed && <span className="dashboard-day-completed" title={t('dashboard.completed')}>
                            <UiIcon name="BookCheck" size={15} /><span className="dashboard-visually-hidden">{t('dashboard.completed')}</span>
                        </span>}
                        <b>{readingDurationLabel(book.seconds, t)}</b>
                        <UiIcon name="ChevronRight" size={14} />
                    </button>
                </li>;
            })}
            {day.bookCount > books.length && <li className="dashboard-journal-muted">{t('dashboard.more_books', [day.bookCount - books.length])}</li>}
        </ul> : !synced && <p className="dashboard-day-empty">{t('dashboard.no_day')}</p>}
        {synced && <div className="dashboard-synced-activity" role="group" title={syncedLabel} aria-label={syncedLabel}>
            <UiIcon name="Smartphone" size={15} />Readive<small>{t('dashboard.synced_total')}</small><b>{syncedTime}</b>
        </div>}
    </div>;
}

function MonthlyCalendar({ totals, dayMap, dates, offset, today, selectedDate, onSelectDate, dayLabel, locale, peakTime, t }) {
    const weekday = new Intl.DateTimeFormat(locale, { weekday: 'short' });
    const moveDay = event => {
        if (event.altKey || event.ctrlKey || event.metaKey || event.nativeEvent.isComposing) return;
        const delta = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[event.key];
        if (!delta) return;
        event.preventDefault();
        event.stopPropagation();
        const index = dates.indexOf(event.target.dataset.date);
        const limit = dates.at(-1) < today ? dates.length - 1 : dates.indexOf(today);
        const next = dates[Math.max(0, Math.min(index + delta, limit))];
        onSelectDate(next);
        event.currentTarget.querySelector(`[data-date="${next}"]`)?.focus();
    };
    return <div className="dashboard-calendar-panel">
        <div className="dashboard-calendar-summary">
            <div><span><UiIcon name="CalendarCheck" size={14} />{t('dashboard.days')}</span>
                <strong>{t('dashboard.day_count', [totals.readingDays || 0])}</strong></div>
            <div className="dashboard-time-total"><span><UiIcon name="Clock3" size={14} />{t('dashboard.time')}</span>
                <strong>{readingDurationLabel(totals.seconds, t)}</strong></div>
            <div><span><UiIcon name="BookCheck" size={14} />{t('dashboard.completed')}</span>
                <strong>{t('dashboard.book_count', [totals.completedBooks || 0])}</strong></div>
        </div>
        <div className="dashboard-calendar-weekdays" aria-hidden="true">
            {Array.from({ length: 7 }, (_, index) => <span key={index}>{weekday.format(new Date(2023, 0, 1 + index))}</span>)}
        </div>
        <div className="dashboard-calendar-days" role="group" aria-label={t('dashboard.calendar')} onKeyDown={moveDay}>
            {Array.from({ length: offset }, (_, index) => <span key={index} />)}
            {dates.map(date => {
                const day = dayMap.get(date);
                const seconds = day?.seconds || 0;
                const active = seconds > 0 || day?.hasActivity;
                const amount = active ? 8 + Math.round(16 * seconds / Math.max(1, peakTime)) : 0;
                const label = dayLabel(date);
                return <button key={date} type="button" data-date={date} style={{ '--day-tint': `${amount}%` }}
                    aria-label={label} title={label} tabIndex={selectedDate === date ? 0 : -1}
                    aria-pressed={selectedDate === date} aria-current={date === today ? 'date' : undefined}
                    disabled={date > today} onClick={() => onSelectDate(date)}>
                    <span className="dashboard-calendar-number">{Number(date.slice(-2))}</span>
                    {active && <small>{seconds < 60 ? readingDurationLabel(seconds, t) : t('dashboard.minutes', [Math.floor(seconds / 60)])}</small>}
                    {!active && day?.completedCount > 0 && <small>{t('dashboard.book_count', [day.completedCount])}</small>}
                </button>;
            })}
        </div>
        <div className="dashboard-calendar-key" aria-hidden="true">
            {t('dashboard.short')}{[8, 13, 18, 24].map(amount => <i key={amount} style={{ '--day-tint': `${amount}%` }} />)}{t('dashboard.long')}
        </div>
    </div>;
}

export function DashboardReadingInsights({ activity, month, journalRef, selectedDate, onSelectDate, files, locale, t, onOpenFile }) {
    const today = dashboardDate();
    const currentMonth = dashboardMonth();
    const goToMonth = target => onSelectDate(target === currentMonth ? today : `${target}-01`);
    const { data, loading, error, refresh, saveGoal } = activity;
    const totals = data?.totals || {};
    const dayMap = useMemo(() => new Map((data?.days || []).map(day => [day.date, day])), [data]);
    const fileMap = useMemo(() => new Map(files.map(file => [readingStatePathKey(file.full_path || file.path, navigator.platform), file])), [files]);
    const { dates, offset } = useMemo(() => dashboardMonthDays(month), [month]);
    const [year, monthIndex] = month.split('-').map(Number);
    const monthLabel = new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'long' }).format(new Date(year, monthIndex - 1, 1, 12));
    const dayFormatter = new Intl.DateTimeFormat(locale, { month: 'long', day: 'numeric', weekday: 'short' });
    const selectedDay = dayMap.get(selectedDate);
    const peakTime = Math.max(0, ...[...dayMap.values()].map(day => day.seconds || 0));
    const maxTime = Math.max(60, peakTime);
    const trackingDate = data?.trackingStartedAt && Number.isFinite(Date.parse(data.trackingStartedAt))
        ? new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'short', day: 'numeric' }).format(new Date(data.trackingStartedAt)) : '';
    const lastSyncedAt = data?.sync?.lastSyncedAt && Number.isFinite(Date.parse(data.sync.lastSyncedAt))
        ? new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(data.sync.lastSyncedAt)) : '';
    const dayLabel = date => t('dashboard.day_label', [dayFormatter.format(new Date(`${date}T12:00:00`)), readingDurationLabel(dayMap.get(date)?.seconds || 0, t), dayMap.get(date)?.completedCount || 0]);
    return <section className="reading-dashboard-section dashboard-journal" aria-busy={loading} aria-label={t('dashboard.journal')}
        ref={journalRef} tabIndex={-1}>
        <div className="reading-dashboard-section-heading">
            <h2>{t('dashboard.journal')}</h2>
            <div className="dashboard-month-navigation">
                <button type="button" className="reading-dashboard-link" onClick={() => onSelectDate(today)}>{t('dashboard.this_month')}</button>
                <button type="button" aria-label={t('dashboard.previous_month')} disabled={month <= '2000-01'}
                    onClick={() => goToMonth(shiftDashboardMonth(month, -1))}><UiIcon name="ChevronLeft" /></button>
                <strong aria-live="polite">{monthLabel}</strong>
                <button type="button" aria-label={t('dashboard.next_month')} disabled={month >= currentMonth}
                    onClick={() => goToMonth(shiftDashboardMonth(month, 1))}><UiIcon name="ChevronRight" /></button>
            </div>
        </div>
        {error && <div className="dashboard-inline-error" role="alert">
            <span>{t('dashboard.failed')}</span><button type="button" className="reading-dashboard-link" onClick={refresh}>{t('dashboard.retry')}</button>
        </div>}
        {!data ? !error && <div className="reading-dashboard-empty" role="status">{t('dashboard.loading')}</div> : <>
            <div className="dashboard-journal-grid">
                <MonthlyCalendar totals={totals} dayMap={dayMap} dates={dates} offset={offset} today={today} selectedDate={selectedDate}
                    onSelectDate={onSelectDate} dayLabel={dayLabel} locale={locale} peakTime={peakTime} t={t} />
                <div className="dashboard-day-panels">
                    <DayDetail selectedDate={selectedDate} day={selectedDay} files={fileMap} locale={locale} onOpenFile={onOpenFile} t={t} />
                    <MonthlyGoal key={month} month={month} goal={data.goal} totals={totals} saveGoal={saveGoal} t={t} />
                </div>
            </div>
            <details className="dashboard-tracking-details">
                <summary><UiIcon name="Info" size={14} />{t('dashboard.tracking_details')}</summary>
                <div className="dashboard-time-chart" role="img" aria-label={`${t('dashboard.daily_time')}: ${readingDurationLabel(totals.seconds, t)}`}>
                    <div className="dashboard-chart-caption">
                        <span>{t('dashboard.daily_time')}</span>
                        <span>{t('dashboard.average')} {readingDurationLabel(totals.readingDays ? totals.seconds / totals.readingDays : 0, t)}</span>
                    </div>
                    <div className="dashboard-time-bars" style={{ '--day-count': dates.length }}>{dates.map(date => {
                        const seconds = dayMap.get(date)?.seconds || 0;
                        return <span key={date} title={dayLabel(date)} aria-hidden="true" data-selected={date === selectedDate || undefined}>
                            <i style={{ height: `${Math.max(seconds ? 3 : 0, seconds / maxTime * 100)}%` }} />
                        </span>;
                    })}</div>
                    <div className="dashboard-time-axis" aria-hidden="true"><span>1</span><span>{Math.ceil(dates.length / 2)}</span><span>{dates.length}</span></div>
                </div>
                <p className="dashboard-tracking-note">{trackingDate && <span>{t('dashboard.tracking', [trackingDate])}</span>}<span>{t('dashboard.tracking_hint')}</span>
                    <span>{t('dashboard.sync_hint')}</span>{lastSyncedAt && <span>{t('dashboard.last_synced', [lastSyncedAt])}</span>}</p>
            </details>
        </>}
    </section>;
}
