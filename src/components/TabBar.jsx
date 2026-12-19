import React, { useCallback, useEffect, useRef, useState } from 'react';
import { canAcceptTabDrop, isFilePathDrag } from '../appShell';
import { TAB_ICONS } from '../workspaceCommands';
import { UiIcon } from './UiIcon';

export function TabBar({ tabs, activeTab, onTabChange, onTabDrop, disabled = false, releaseNotice, t, onEpub, epubActive }) {
    const [dragHoverTab, setDragHoverTab] = useState('');
    const hoverTimerRef = useRef(null);
    const currentHover = useRef('');
    const nav = useRef(null);

    const clearDragHover = useCallback(() => {
        if (hoverTimerRef.current) window.clearTimeout(hoverTimerRef.current);
        hoverTimerRef.current = null;
        currentHover.current = '';
        setDragHoverTab('');
    }, []);

    useEffect(() => {
        if (disabled) clearDragHover();
        const quit = event => { if (event.key === 'Escape') clearDragHover(); };
        const leave = event => { if (!event.relatedTarget) clearDragHover(); };
        window.addEventListener('blur', clearDragHover);
        window.addEventListener('dragend', clearDragHover);
        window.addEventListener('drop', clearDragHover);
        window.addEventListener('dragleave', leave);
        window.addEventListener('keydown', quit);
        return () => {
            clearDragHover();
            window.removeEventListener('blur', clearDragHover);
            window.removeEventListener('dragend', clearDragHover);
            window.removeEventListener('drop', clearDragHover);
            window.removeEventListener('dragleave', leave);
            window.removeEventListener('keydown', quit);
        };
    }, [clearDragHover, disabled]);

    useEffect(() => {
        nav.current?.querySelector('.active')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }, [activeTab, epubActive]);

    const handleDragOver = (event, tabId) => {
        if (!isFilePathDrag(event.dataTransfer)) {
            clearDragHover();
            return;
        }
        event.preventDefault();
        event.stopPropagation();
        if (!canAcceptTabDrop(tabId, disabled, event.dataTransfer)) {
            event.dataTransfer.dropEffect = 'none';
            clearDragHover();
            return;
        }
        event.dataTransfer.dropEffect = 'copy';
        if (currentHover.current === tabId) return;
        clearDragHover();
        currentHover.current = tabId;
        setDragHoverTab(tabId);
        hoverTimerRef.current = window.setTimeout(() => {
            hoverTimerRef.current = null;
            if (currentHover.current === tabId) onTabChange(tabId);
        }, 350);
    };

    const handleDrop = (event, tabId) => {
        if (!isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault();
        event.stopPropagation();
        clearDragHover();
        if (canAcceptTabDrop(tabId, disabled, event.dataTransfer)) onTabDrop?.(tabId, event.dataTransfer);
    };

    return (
        <nav ref={nav} className="tab-bar-container" aria-label={t('workspace.navigation')}>
            {tabs.map(tab => {
                const active = activeTab === tab.id && !(tab.id === 'tools' && epubActive);
                const unread = tab.id === 'releases' && releaseNotice;
                return (
                    <React.Fragment key={tab.id}>
                        <button type="button"
                            className={`tab-item ${active ? 'active' : ''} ${dragHoverTab === tab.id ? 'drag-hover' : ''}`.trim()}
                            onClick={() => onTabChange(tab.id)} disabled={disabled} data-tab={tab.id}
                            aria-current={active ? 'page' : undefined} aria-label={tab.label}
                            onDragEnter={event => handleDragOver(event, tab.id)}
                            onDragOver={event => handleDragOver(event, tab.id)}
                            onDragLeave={event => {
                                if (!event.currentTarget.contains(event.relatedTarget)) clearDragHover();
                            }}
                            onDrop={event => handleDrop(event, tab.id)}
                            data-tooltip={unread ? t('release_new_notice', [releaseNotice.date]) : tab.label}>
                            <UiIcon name={TAB_ICONS[tab.id]} size={15} />
                            <span>{tab.id === 'releases' ? t('workspace.release') : tab.label}</span>
                            {unread && <i className="ui-release-dot" aria-label={t('release_new_notice', [releaseNotice.date])} />}
                        </button>
                        {tab.id === 'tools' && (
                            <button type="button" data-tool-shortcut="epub-editor" disabled={disabled}
                                className={epubActive ? 'tab-item active' : 'tab-item'}
                                aria-current={epubActive ? 'page' : undefined} aria-label={t('workspace.epub')}
                                onClick={onEpub} data-tooltip={t('workspace.epub')}
                                onDragEnter={clearDragHover} onDrop={event => handleDrop(event, null)}>
                                <UiIcon name="NotebookPen" size={15} />
                                <span>{t('workspace.epub')}</span>
                            </button>
                        )}
                    </React.Fragment>
                );
            })}
        </nav>
    );
}

export default TabBar;
