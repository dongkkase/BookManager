import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ToolbarDropdown, ToolbarSelect } from './ToolbarDropdown';
import { UiIcon } from '../UiIcon';
import { FaIcon } from '../FaIcon';
import { CoverImage } from './CoverImage';
import { HIGHLIGHT_COLORS, annotationStyle } from '../../highlightColors.js';
import { fileExtensionLabel } from '../../folderBrowseState';
import {
    annotationDayKey,
    annotationMonthKey,
    filterAnnotations,
    groupAnnotationsByBook,
    groupAnnotationsByDay,
    summarizeAnnotations,
} from '../../annotationCatalog';
import '../../styles/AnnotationsBrowser.css';

const LABELS = {
    ko: {
        title: '주석',
        back: '서재로 돌아가기', description: '책을 읽으며 남긴 하이라이트, 밑줄과 취소선을 모았습니다.', search: '문장 또는 도서',
        marks: '개', books: '권', year: '년 주석', allNotes: '전체 주석', newest: '최신순', oldest: '오래된순', sort: '주석 정렬',
        reset: '초기화', resetLabel: '필터 초기화', unknownDate: '날짜 정보 없음', page: '쪽', open: '도서 열기',
        allStyles: '모든 표시', allColors: '모든 색상', allBooks: '모든 도서', allMonths: '전체 기간',
        months: '최근 12개월', shelf: '주석을 남긴 도서', deletePrompt: '이 주석을 삭제할까요? 뷰어와 대시보드에서도 사라집니다.',
        yellow: '노랑', green: '초록', blue: '파랑', pink: '분홍', purple: '보라', underline: '밑줄', strikethrough: '취소선',
        orange: '주황', red: '빨강', olive: '올리브', cyan: '청록', gray: '회색',
        empty: '기억하고 싶은 문장을 모아보세요', emptyHint: '텍스트·EPUB 뷰어에서 문장을 선택하고 하이라이트·밑줄·취소선을 남기면 이곳에 표시됩니다.',
        noResults: '조건에 맞는 주석이 없습니다', noResultsHint: '상단 검색어나 색상·도서 필터를 바꿔보세요.',
        unavailable: '일부 도서의 주석을 읽지 못했습니다. 저장된 주석은 변경하지 않았습니다.',
        retry: '다시 읽기', moreBooks: '도서 더 보기', noCover: '표지 없음',
        highlight: '하이라이트', filteredBook: '도서 필터', filteredColor: '색상 필터',
        grouping: '주석 묶기', byDate: '날짜별', byBook: '도서별', compact: '간결하게 보기', styles: '표시 방식', viewOptions: '주석 보기 설정',
        copy: '문장 복사', copiedAction: '복사됨', copyFailed: '복사하지 못했습니다. 문장을 선택해 복사해 주세요.',
        delete: '주석 삭제', deleteFailed: '주석을 삭제하지 못했습니다. 다시 시도해 주세요.',
        expand: '펼치기', collapse: '접기',
        shelfSearch: '주석 도서 검색', noBooks: '검색한 도서가 없습니다.', filteredMonth: '기간 필터',
    },
    en: {
        title: 'Annotations',
        back: 'Back to library', description: 'Highlights, underlines and strikethroughs from your books.', search: 'Passage or book',
        marks: ' annotations', books: ' books', year: '', allNotes: 'All annotations', newest: 'Newest first', oldest: 'Oldest first', sort: 'Sort annotations',
        reset: 'Reset', resetLabel: 'Reset filters', unknownDate: 'Date unavailable', page: 'Page', open: 'Open book',
        allStyles: 'All marks', allColors: 'All colours', allBooks: 'All books', allMonths: 'All months',
        months: 'Last 12 months', shelf: 'Books with annotations', deletePrompt: 'Delete this annotation? This also removes it from the reader and dashboard.',
        yellow: 'Yellow', green: 'Green', blue: 'Blue', pink: 'Pink', purple: 'Purple', underline: 'Underline', strikethrough: 'Strikethrough',
        orange: 'Orange', red: 'Red', olive: 'Olive', cyan: 'Cyan', gray: 'Gray',
        empty: 'Keep the passages that stay with you', emptyHint: 'Select text in the text or EPUB reader and add a highlight, underline, or strikethrough to see it here.',
        noResults: 'No matching annotations', noResultsHint: 'Change your search, colour, or book filter.',
        unavailable: 'Annotations for some books could not be read. Your saved annotations have not been changed.',
        retry: 'Reload', moreBooks: 'Show more books', noCover: 'No cover',
        highlight: 'Highlight', filteredBook: 'Book filter', filteredColor: 'Colour filter',
        grouping: 'Group annotations', byDate: 'By date', byBook: 'By book', compact: 'Compact view', styles: 'Style', viewOptions: 'Annotation view options',
        copy: 'Copy passage', copiedAction: 'Copied', copyFailed: 'Could not copy. Select the passage to copy it manually.',
        delete: 'Delete annotation', deleteFailed: 'Could not delete the annotation. Please try again.',
        expand: 'Expand passage', collapse: 'Collapse passage',
        shelfSearch: 'Search annotated books', noBooks: 'No matching books.', filteredMonth: 'Month filter',
    },
    ja: {
        title: '注釈',
        back: '本棚に戻る', description: '読書中に残したハイライト、下線、取り消し線をまとめました。', search: '文章または本',
        marks: '件', books: '冊', year: '年の注釈', allNotes: 'すべての注釈', newest: '新しい順', oldest: '古い順', sort: '注釈の並び順',
        reset: 'リセット', resetLabel: 'フィルターをリセット', unknownDate: '日付情報なし', page: 'ページ', open: '本を開く',
        allStyles: 'すべての表示', allColors: 'すべての色', allBooks: 'すべての本', allMonths: '全期間',
        months: '過去12か月', shelf: '注釈のある本', deletePrompt: 'この注釈を削除しますか？ ビューアとダッシュボードからも消えます。',
        yellow: '黄', green: '緑', blue: '青', pink: 'ピンク', purple: '紫', underline: '下線', strikethrough: '取り消し線',
        orange: 'オレンジ', red: '赤', olive: 'オリーブ', cyan: 'シアン', gray: 'グレー',
        empty: '心に残る文章を集めましょう', emptyHint: 'テキスト・EPUBビューアで文章を選択し、ハイライト・下線・取り消し線を付けると、ここに表示されます。',
        noResults: '条件に一致する注釈はありません', noResultsHint: '上部の検索語や色・本のフィルターを変更してください。',
        unavailable: '一部の本の注釈を読み込めませんでした。保存された注釈は変更していません。',
        retry: '再読み込み', moreBooks: '本をさらに表示', noCover: '表紙なし',
        highlight: 'ハイライト', filteredBook: '本のフィルター', filteredColor: '色のフィルター',
        grouping: '注釈のグループ化', byDate: '日付別', byBook: '本別', compact: 'コンパクト表示', styles: '表示形式', viewOptions: '注釈の表示設定',
        copy: '文章をコピー', copiedAction: 'コピー済み', copyFailed: 'コピーできませんでした。文章を選択してコピーしてください。',
        delete: '注釈を削除', deleteFailed: '注釈を削除できませんでした。もう一度お試しください。',
        expand: '文章を展開', collapse: '文章を折りたたむ',
        shelfSearch: '注釈のある本を検索', noBooks: '一致する本はありません。', filteredMonth: '月のフィルター',
    },
};

const EMPTY_CATALOG = { entries: [], errors: [] };
const PAGE_SIZE = 100;

const COLOR_HEX = Object.fromEntries(HIGHLIGHT_COLORS.map(color => [color.id, color.hex]));
const PREVIEW_LENGTH = 36;
const INITIAL_BOOK_LIMIT = 8;

function markCount(count, locale, labels) {
    return count.toLocaleString(locale) + (locale === 'en-US' && count === 1 ? ' annotation' : labels.marks);
}

function formatDate(timestamp, labels) {
    return timestamp === null ? labels.unknownDate : annotationDayKey(timestamp).replaceAll('-', '.');
}

function BookCover({ book, labels }) {
    return <CoverImage file={book.file} src={book.file.cover} className="annotation-mini-cover" alt=""
        t={() => labels.noCover} showLoadingIndicator={false} />;
}

function AnnotationEntry({ entry, compact, labels, locale, onOpenFile, onCopy, onDelete, copied }) {
    const [expanded, setExpanded] = useState(false);
    const date = entry.timestamp === null ? null : new Date(entry.timestamp);
    const fullDate = date?.toLocaleString(locale);
    const page = entry.pageIndex === null ? '' : (entry.pageIndex + 1).toLocaleString(locale);
    const byline = [entry.author, fileExtensionLabel(entry.file)].filter(Boolean).join(' · ');
    const preview = useMemo(() => {
        if (!compact || entry.text.length <= PREVIEW_LENGTH) return '';
        const letters = Array.from(entry.text.slice(0, PREVIEW_LENGTH * 2 + 1));
        return letters.length > PREVIEW_LENGTH ? letters.slice(0, PREVIEW_LENGTH).join('') + '…' : '';
    }, [compact, entry.text]);
    useEffect(() => { if (!compact) setExpanded(false); }, [compact]);
    const color = entry.markerColor ?? entry.color;
    const copyLabel = copied ? labels.copiedAction : labels.copy;
    const open = () => onOpenFile?.(entry.file);
    return <article className={`annotation-entry annotation-card is-${entry.color}`} style={{ '--annotation-color': COLOR_HEX[color] }}>
        <div className="annotation-entry-header">
            <div className="annotation-book-heading">
                <button type="button" className="annotation-book-link" onClick={open} title={`${labels.open}: ${entry.title}`} disabled={!onOpenFile}>
                    <BookCover book={entry} labels={labels} />
                    <span><strong>{entry.title}</strong>{byline && <small>{byline}</small>}</span>
                </button>
                {page && <span className="annotation-page">{locale === 'en-US' ? `${labels.page} ${page}` : page + labels.page}</span>}
            </div>
            <div className="annotation-entry-actions">
                <button type="button" className="annotation-open" onClick={open} data-tooltip={labels.open} aria-label={labels.open} disabled={!onOpenFile}>
                    <UiIcon name="BookOpen" size={16} />
                </button>
                <button type="button" className={`annotation-copy${copied ? ' is-copied' : ''}`} onClick={() => onCopy(entry)} data-tooltip={copyLabel} aria-label={copyLabel}>
                    <UiIcon name={copied ? 'Check' : 'Copy'} size={16} />
                </button>
                <button type="button" className="annotation-delete" onClick={() => onDelete?.(entry)} data-tooltip={labels.delete} aria-label={labels.delete} disabled={!onDelete}>
                    <UiIcon name="Trash2Outline" size={16} />
                </button>
            </div>
        </div>
        <div className="annotation-text" data-color={color}>
            <div className="annotation-entry-meta">
                <span title={labels[color]}>{labels[annotationStyle(entry.color)]}</span><span aria-hidden="true">·</span>
                {date ? <time className="annotation-date" dateTime={date.toISOString()} title={fullDate} aria-label={fullDate}>
                    {formatDate(entry.timestamp, labels)}
                </time> : <span className="annotation-date is-unknown">{labels.unknownDate}</span>}
            </div>
            <blockquote>{preview && !expanded ? preview : entry.text}</blockquote>
            {preview && <button type="button" className="annotation-expand annotations-link" aria-expanded={expanded} onClick={() => setExpanded(value => !value)}>
                {expanded ? labels.collapse : labels.expand}
            </button>}
        </div>
    </article>;
}

function AnnotationFilter({ name, label, all, value, onChange, options, total, locale, labels }) {
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [limit, setLimit] = useState(INITIAL_BOOK_LIMIT);
    const inputRef = useRef(null);
    const isBooks = name === 'book';
    const selected = value && options.find(option => option.value === value);
    const matches = useMemo(() => {
        if (!isBooks) return options;
        if (!query.trim()) {
            if (!selected || options.slice(0, INITIAL_BOOK_LIMIT).includes(selected)) return options;
            return [selected, ...options.filter(option => option !== selected)];
        }
        const words = query.normalize('NFKC').toLocaleLowerCase(locale).trim().split(/\s+/);
        return options.filter(({ book }) => {
            const content = `${book.title} ${book.author}`.normalize('NFKC').toLocaleLowerCase(locale);
            return words.every(word => content.includes(word));
        });
    }, [isBooks, options, query, locale, selected]);
    useEffect(() => {
        if (open) inputRef.current?.focus({ preventScroll: true });
        else {
            setQuery('');
            setLimit(INITIAL_BOOK_LIMIT);
        }
    }, [open]);
    const renderOption = option => {
        const checked = option.value === value;
        const { book, color } = option;
        return <button type="button" role="menuitemradio" key={option.value} tabIndex={-1}
            className={`dropdown-item${book ? ' annotations-shelf-book' : ''}${checked ? ' active' : ''}`}
            data-value={option.value} aria-checked={checked} title={book?.title} disabled={option.count === 0 && !checked}
            onClick={() => {
                onChange(option.value);
                setOpen(false);
            }}>
            <span className="dropdown-item-label">
                {color && <i className={`annotation-color is-${color}`} style={{ backgroundColor: COLOR_HEX[color] }} aria-hidden="true">
                    {color === 'strikethrough' && <FaIcon name="strikethrough" size={11} />}
                </i>}
                {book && <BookCover book={book} labels={labels} />}
                <span className="annotations-option-label">{option.label}{book?.author && <small>{book.author}</small>}</span>
                <small className="annotations-option-count">{option.count.toLocaleString(locale)}</small>
            </span>
            {checked && <UiIcon name="Check" size={15} />}
        </button>;
    };
    return <ToolbarDropdown chevron open={open} setOpen={setOpen} value={value}
        buttonLabel={selected?.label || all} ariaLabel={label}
        menuTitle={isBooks ? `${labels.shelf} · ${total.toLocaleString(locale)}${labels.books}` : label}
        className={`annotations-${name}-select`} buttonClassName={value ? 'is-filtered' : ''}
        menuClassName={`annotations-filter-menu annotations-${name}-filters`}>
        {isBooks && <label className="annotations-shelf-search">
            <UiIcon name="Search" size={14} />
            <input ref={inputRef} type="search" value={query} aria-label={labels.shelfSearch} placeholder={labels.shelfSearch}
                onChange={event => { setQuery(event.target.value); setLimit(INITIAL_BOOK_LIMIT); }}
                onKeyDown={event => {
                    if (!['ArrowDown', 'ArrowUp', 'Tab'].includes(event.key)) event.stopPropagation();
                    if (event.nativeEvent.isComposing || !query.trim() || !matches.length) return;
                    if (event.key === 'Enter') {
                        event.preventDefault();
                        onChange(matches[0].value);
                        setOpen(false);
                    } else if (event.key === 'ArrowDown') {
                        event.preventDefault();
                        event.stopPropagation();
                        event.currentTarget.closest('[role="menu"]').querySelector('.annotations-shelf-book')?.focus();
                    }
                }} />
        </label>}
        {renderOption({ value: '', label: all, count: total })}
        {(isBooks ? matches.slice(0, limit) : matches).map(renderOption)}
        {isBooks && !matches.length && <p className="annotations-shelf-empty">{labels.noBooks}</p>}
        {isBooks && matches.length > limit && <button type="button" role="menuitem" className="annotations-more-books" tabIndex={-1}
            onClick={() => setLimit(count => count + 20)}>{labels.moreBooks}</button>}
    </ToolbarDropdown>;
}

function AnnotationTimeline({ months, count, monthKey, onMonth, labels, locale }) {
    const formatMonth = useMemo(() => new Intl.DateTimeFormat(locale, { month: 'short' }), [locale]);
    const formatPeriod = useMemo(() => new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'long' }), [locale]);
    const year = new Date(months[0].timestamp).getFullYear();
    const peak = Math.max(1, ...months.map(month => month.count));
    const inPeriod = months.reduce((sum, month) => sum + month.count, 0);
    const period = inPeriod < count ? labels.allNotes
        : year === new Date(months.at(-1).timestamp).getFullYear() ? year + labels.year : labels.months;
    return <section className="annotation-timeline" aria-label={labels.filteredMonth}>
        <div className="annotations-total">
            <h3 title={`${formatPeriod.format(months[0].timestamp)} – ${formatPeriod.format(months.at(-1).timestamp)}`}>{period}</h3>
            <strong>{markCount(count, locale, labels)}</strong>
            {monthKey && <button type="button" className="annotations-link" onClick={() => onMonth('')}>{labels.allMonths}</button>}
        </div>
        {months.map(month => {
            const selected = monthKey === month.key;
            const label = `${formatPeriod.format(month.timestamp)} · ${markCount(month.count, locale, labels)}`;
            return <button type="button" className="annotations-chart-column" key={month.key} title={label} aria-label={label}
                aria-pressed={selected} onClick={() => onMonth(selected ? '' : month.key)}>
                <span className={month.count ? 'has-marks' : ''} style={{ height: `max(3px, ${month.count / peak * 100}%)` }} />
                <small>{formatMonth.format(month.timestamp)}</small>
            </button>;
        })}
    </section>;
}

export default function AnnotationsBrowser({
    catalog = EMPTY_CATALOG, onRefresh, onDelete, query = '', language = 'ko', onOpenFile, renderSearch, onResetSearch, onBack,
}) {
    const labels = LABELS[language] || LABELS.ko;
    const locale = language === 'ja' ? 'ja-JP' : language === 'en' ? 'en-US' : 'ko-KR';
    const scrollRef = useRef(null);
    const sentinelRef = useRef(null);
    const copyRequestRef = useRef(0);
    const [color, setColor] = useState('');
    const [bookPath, setBookPath] = useState('');
    const [sort, setSort] = useState('newest');
    const [groupBy, setGroupBy] = useState('date');
    const [style, setStyle] = useState('');
    const [monthKey, setMonthKey] = useState('');
    const [compact, setCompact] = useState(false);
    const [feedback, setFeedback] = useState(null);
    const [limit, setLimit] = useState(PAGE_SIZE);
    const summary = useMemo(() => summarizeAnnotations(catalog.entries), [catalog.entries]);
    const options = useMemo(() => ({
        styles: summary.styles.map(item => ({ value: item.style, label: labels[item.style], count: item.count })),
        colors: HIGHLIGHT_COLORS.map(({ id }) => ({
            color: id, value: id, label: labels[id], count: summary.colors.find(item => item.color === id)?.count ?? 0,
        })).concat(summary.colors.filter(item => !COLOR_HEX[item.color]).map(item => ({
            ...item, value: item.color, label: labels[item.color],
        }))),
        books: summary.books.map(book => ({ book, value: book.path, label: book.title, count: book.count })),
    }), [summary, labels]);
    const matches = useMemo(() => filterAnnotations(catalog.entries, { query, color, bookPath, style, sort }),
        [catalog.entries, query, color, bookPath, style, sort]);
    const months = useMemo(() => {
        if (matches.length === summary.total) return summary.months;
        const counts = new Map();
        for (const entry of matches) {
            const key = annotationMonthKey(entry.timestamp);
            counts.set(key, (counts.get(key) || 0) + 1);
        }
        return summary.months.map(month => ({ ...month, count: counts.get(month.key) || 0 }));
    }, [matches, summary]);
    const filtered = useMemo(() => monthKey ? matches.filter(entry => annotationMonthKey(entry.timestamp) === monthKey) : matches,
        [matches, monthKey]);
    const groups = useMemo(() => groupBy === 'book' ? groupAnnotationsByBook(filtered, locale) : groupAnnotationsByDay(filtered),
        [filtered, groupBy, locale]);
    const visibleGroups = useMemo(() => {
        let remaining = limit;
        const visible = [];
        for (const group of groups) {
            if (remaining <= 0) break;
            visible.push({ ...group, total: group.entries.length, entries: group.entries.slice(0, remaining) });
            remaining -= group.entries.length;
        }
        return visible;
    }, [groups, limit]);

    useEffect(() => {
        setLimit(PAGE_SIZE);
        scrollRef.current?.scrollTo({ top: 0 });
    }, [query, color, bookPath, style, monthKey, sort, groupBy]);

    useEffect(() => {
        if (limit >= filtered.length || !sentinelRef.current) return undefined;
        const observer = new IntersectionObserver(entries => {
            if (entries.some(entry => entry.isIntersecting)) setLimit(limit + PAGE_SIZE);
        }, { root: scrollRef.current, rootMargin: '0px 0px 240px 0px' });
        observer.observe(sentinelRef.current);
        return () => observer.disconnect();
    }, [filtered, limit]);

    useEffect(() => {
        if (!feedback) return undefined;
        const timeout = setTimeout(() => setFeedback(null), 4000);
        return () => clearTimeout(timeout);
    }, [feedback]);
    useEffect(() => {
        if (bookPath && !summary.books.some(book => book.path === bookPath)) setBookPath('');
        if (color && !summary.colors.some(item => item.color === color)) setColor('');
        if (style && !summary.styles.some(item => item.style === style && item.count)) setStyle('');
        if (monthKey && !summary.months.some(month => month.key === monthKey)) setMonthKey('');
    }, [bookPath, color, style, monthKey, summary]);

    const reset = () => {
        setColor('');
        setBookPath('');
        setStyle('');
        setMonthKey('');
        setSort('newest');
        setGroupBy('date');
        onResetSearch?.();
    };
    const copyEntry = async entry => {
        const request = ++copyRequestRef.current;
        try {
            await navigator.clipboard.writeText(entry.text);
            if (request === copyRequestRef.current) setFeedback({ copiedId: entry.id });
        } catch {
            if (request === copyRequestRef.current) setFeedback({ message: labels.copyFailed, error: true });
        }
    };
    const deleteEntry = async entry => {
        try {
            const answer = await window.electronAPI?.showMessage?.({
                type: 'question', title: labels.delete, buttons: 'yes-no', defaultChoice: 'no', language,
                message: `${entry.title}\n${entry.text.slice(0, 160)}${entry.text.length > 160 ? '…' : ''}\n\n${labels.deletePrompt}`,
            });
            if (answer === 'yes') await onDelete(entry);
        } catch {
            setFeedback({ message: labels.deleteFailed, error: true });
        }
    };
    const filterProps = { locale, labels, total: summary.total };
    const byBook = groupBy === 'book';
    const newest = sort === 'newest';
    return <section className={`annotations-browser annotations-feed-scroll${compact ? ' is-compact' : ''}`} aria-label={labels.title} ref={scrollRef}>
        <div className="annotations-page">
            <button type="button" className="annotations-back annotations-link" onClick={onBack}>
                <UiIcon name="ArrowLeft" size={15} />{labels.back}
            </button>
            <header className="annotations-heading">
                <div><h1>{labels.title}</h1><p>{labels.description}</p></div>
                <div className="folder-search-control">{renderSearch?.(labels.search)}</div>
            </header>
            {catalog.errors.length > 0 && <div className="annotations-warning" role="status">
                <span>{labels.unavailable}</span>
                <button type="button" className="annotations-link" onClick={onRefresh}>{labels.retry}</button>
            </div>}
            <AnnotationTimeline months={months} count={matches.length} monthKey={monthKey} onMonth={setMonthKey} labels={labels} locale={locale} />
            <div className="annotations-toolbar-controls" role="group" aria-label={labels.viewOptions}>
                <div className="annotations-filters">
                    <AnnotationFilter {...filterProps} name="style" label={labels.styles} all={labels.allStyles}
                        options={options.styles} value={style} onChange={setStyle} />
                    <AnnotationFilter {...filterProps} name="color" label={labels.filteredColor} all={labels.allColors}
                        options={options.colors} value={color} onChange={setColor} />
                    <AnnotationFilter {...filterProps} name="book" label={labels.filteredBook} all={labels.allBooks}
                        total={summary.bookCount} options={options.books} value={bookPath} onChange={setBookPath} />
                    <button type="button" className="annotations-reset annotations-link" aria-label={labels.resetLabel} onClick={reset}>
                        <UiIcon name="RotateCcw" size={14} />{labels.reset}
                    </button>
                </div>
                <div className="annotations-view">
                    <ToolbarSelect className="annotations-group-select" label={labels.grouping} menuTitle={labels.grouping} chevron align="end"
                        value={groupBy} onChange={setGroupBy} options={[
                            { value: 'date', label: labels.byDate },
                            { value: 'book', label: labels.byBook },
                        ]} />
                    <button type="button" className="annotations-sort" aria-label={labels.sort} aria-description={labels[sort]}
                        data-tooltip={labels[sort]} data-value={sort} onClick={() => setSort(newest ? 'oldest' : 'newest')}>
                        <UiIcon name={newest ? 'ArrowDown' : 'ArrowUp'} size={16} />
                    </button>
                    <button type="button" className="annotations-density annotations-link" aria-pressed={compact} onClick={() => setCompact(value => !value)}>
                        <UiIcon name={compact ? 'SquareCheck' : 'Square'} size={15} />{labels.compact}
                    </button>
                </div>
            </div>
            <div className="annotation-action-status" aria-live="polite">{feedback?.copiedId ? labels.copiedAction : ''}</div>
            {feedback?.error && <div className="annotations-feedback" role="status">{feedback.message}</div>}
            {!filtered.length ? <div className="annotations-empty">
                <UiIcon name="BookOpenText" size={32} />
                <h3>{catalog.entries.length ? labels.noResults : labels.empty}</h3>
                <p>{catalog.entries.length ? labels.noResultsHint : labels.emptyHint}</p>
            </div> : visibleGroups.map(group => {
                const name = byBook ? group.title : formatDate(group.timestamp, labels);
                return <section className={`annotations-group${byBook ? ' is-book-group' : ''}`} key={group.key} aria-label={name}>
                    <h3><span title={name}>{name}</span><small>{markCount(group.total, locale, labels)}</small></h3>
                    {group.entries.map(entry => <AnnotationEntry key={entry.id} entry={entry} compact={compact} labels={labels} locale={locale}
                        onOpenFile={onOpenFile} onCopy={copyEntry} onDelete={onDelete ? deleteEntry : undefined} copied={feedback?.copiedId === entry.id} />)}
                </section>;
            })}
            {limit < filtered.length && <div className="annotations-pagination" ref={sentinelRef} aria-live="polite">
                {limit.toLocaleString(locale)} / {filtered.length.toLocaleString(locale)}
            </div>}
        </div>
    </section>;
}
