import React, { useEffect, useRef, useState } from 'react';
import { UiIcon } from '../UiIcon';

export function CoverEditorWebSearch({ query, onQueryChange, selectionKey, searchRequest, active, disabled, onSelectImage, t, purpose = 'cover', hint }) {
    const [engine, setEngine] = useState('google');
    const [status, setStatus] = useState('idle');
    const componentId = React.useId();
    const generation = useRef(0);
    const id = React.useMemo(() => `${componentId}-${++generation.current}`, [componentId, selectionKey]);
    const surfaceRef = useRef(null);
    const inputRef = useRef(null);
    const layoutRef = useRef({ visible: false });
    const syncRef = useRef(() => {});
    const callbacksRef = useRef({ active, disabled, onSelectImage });
    callbacksRef.current = { active, disabled, onSelectImage };
    const available = Boolean(window.electronAPI?.coverEditorWebSearch);

    useEffect(() => {
        const api = window.electronAPI;
        setStatus('idle');
        const unsubscribe = api?.onCoverEditorWebSearchState?.(value => {
            if (value.id !== id) return;
            setStatus(value.status);
            const callbacks = callbacksRef.current;
            if (value.imageUrl && callbacks.active && !callbacks.disabled) callbacks.onSelectImage({ url: value.imageUrl });
        });
        return () => {
            unsubscribe?.();
            void api?.coverEditorWebSearch?.({ id, action: 'close' }).catch(() => {});
        };
    }, [id, selectionKey]);

    useEffect(() => {
        if (!available) return;
        const surface = surfaceRef.current;
        let frame;
        let previous = '';
        const sync = () => {
            frame = null;
            const rect = surface.getBoundingClientRect();
            let left = Math.max(0, rect.left);
            let top = Math.max(0, rect.top);
            let right = Math.min(window.innerWidth, rect.right);
            let bottom = Math.min(window.innerHeight, rect.bottom);
            for (let element = surface.parentElement; element; element = element.parentElement) {
                const style = getComputedStyle(element);
                const clip = element.getBoundingClientRect();
                if (/(auto|scroll|hidden|clip)/.test(style.overflowX)) {
                    left = Math.max(left, clip.left + element.clientLeft);
                    right = Math.min(right, clip.left + element.clientLeft + element.clientWidth);
                }
                if (/(auto|scroll|hidden|clip)/.test(style.overflowY)) {
                    top = Math.max(top, clip.top + element.clientTop);
                    bottom = Math.min(bottom, clip.top + element.clientTop + element.clientHeight);
                }
            }
            const { active, disabled } = callbacksRef.current;
            const points = [[left + 1, top + 1], [right - 1, top + 1],
                [left + 1, bottom - 1], [right - 1, bottom - 1], [(left + right) / 2, (top + bottom) / 2]];
            const visible = active && !disabled && !document.hidden && right - left > 2 && bottom - top > 2
                && points.every(([x, y]) => surface.contains(document.elementFromPoint(x, y)));
            const layout = { visible, bounds: { x: left, y: top, width: right - left, height: bottom - top } };
            layoutRef.current = layout;
            const next = JSON.stringify(layout);
            if (previous !== next) {
                previous = next;
                void window.electronAPI.coverEditorWebSearch({ id, action: 'update', ...layout }).catch(() => {});
            }
        };
        const schedule = () => { if (frame == null) frame = requestAnimationFrame(sync); };
        const resized = () => { previous = ''; schedule(); };
        syncRef.current = sync;
        const resize = new ResizeObserver(schedule);
        for (let element = surface; element; element = element.parentElement) resize.observe(element);
        const mutation = new MutationObserver(schedule);
        mutation.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['hidden', 'class', 'style', 'open'] });
        window.addEventListener('resize', resized);
        window.addEventListener('scroll', schedule, true);
        document.addEventListener('visibilitychange', schedule);
        sync();
        return () => {
            cancelAnimationFrame(frame);
            resize.disconnect();
            mutation.disconnect();
            window.removeEventListener('resize', resized);
            window.removeEventListener('scroll', schedule, true);
            document.removeEventListener('visibilitychange', schedule);
            syncRef.current = () => {};
        };
    }, [available, id, selectionKey]);

    useEffect(() => { syncRef.current(); }, [active, disabled]);

    const close = () => {
        setStatus('idle');
        void window.electronAPI?.coverEditorWebSearch?.({ id, action: 'close' }).catch(() => {});
    };
    const search = async event => {
        event?.preventDefault();
        if (disabled || !active || !query.trim() || !available) return;
        syncRef.current();
        setStatus('loading');
        try {
            const result = await window.electronAPI.coverEditorWebSearch({ id, action: 'search', engine, purpose, query: query.trim(), ...layoutRef.current });
            if (result?.error) setStatus('error');
        } catch { setStatus('error'); }
    };

    useEffect(() => {
        if (searchRequest && searchRequest.selectionKey === selectionKey) void search();
    }, [searchRequest]);

    const surface = <div ref={surfaceRef} className="cover-editor-web-surface" aria-label={t('cover_editor_web_results')}>
        <p className="cover-editor-note" role="status">{!available ? t('cover_editor_web_unavailable')
            : status === 'error' ? t('cover_editor_web_failed') : status === 'loading' ? t('cover_editor_web_loading')
                : hint || t('cover_editor_web_hint')}</p>
    </div>;
    if (purpose === 'author-photo') return surface;

    return <section className="cover-editor-web-search" aria-label={t('cover_editor_web_title')}>
        <form className="cover-editor-search cover-editor-web-toolbar" onSubmit={search}>
            <select className="cover-editor-search-api" aria-label={t('cover_editor_web_engine')} value={engine}
                disabled={disabled} onChange={event => { close(); setEngine(event.target.value); }}>
                <option value="google">Google</option>
                <option value="bing">Bing</option>
                <option value="naver">{t('cover_editor_web_naver')}</option>
            </select>
            <div className="cover-editor-search-field">
                <input ref={inputRef} type="text" value={query} maxLength={300} aria-label={t('cover_editor_search_query')}
                    disabled={disabled} onChange={event => onQueryChange(event.target.value)} />
                {(query || status !== 'idle') && <button type="button" className="cover-editor-search-clear" disabled={disabled}
                    aria-label={t('cover_editor_metadata_reset')} title={t('cover_editor_metadata_reset')}
                    onClick={() => { close(); onQueryChange(''); inputRef.current?.focus(); }}><UiIcon name="X" size={14} /></button>}
            </div>
            <button type="submit" className="cover-editor-search-submit" disabled={disabled || !query.trim() || !available}>
                <UiIcon name="Search" size={15} />{t('t3_btn_search')}
            </button>
        </form>
        {surface}
    </section>;
}
