import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { FaIcon } from '../FaIcon';
import { UiIcon } from '../UiIcon';
import { SelectionSummary } from './SelectionSummary';
import { CoverArtwork } from '../CoverArtwork';
import { SmoothCoverImage } from '../SmoothCoverImage';
import { resolveBookType } from '../../metadata/metadataTypes';
import { AudiobookDetailPanel } from './AudiobookDetailPanel';
import { BookDetailPanel } from './BookDetailPanel';
import { ComicDetailPanel } from './ComicDetailPanel';
import { PdfDetailPanel } from './PdfDetailPanel';
import { DetailCoverFrame, DetailCoverPreviewContext, DetailFieldGroup, DetailOpenButton, formatDate, useDetailContentHeight } from './detailPanelCommon';
import { CoverPreviewDialog } from './CoverPreviewDialog';
import { useFolderCoverPreview } from './FolderCoverPreviewContext';
import { useReducedMotion } from '../../hooks/useReducedMotion';

const DirectoryDetailPanel = ({ selectedFile, onContentHeightChange, isActive = true, t }) => {
    const { contentRef, scrollRef } = useDetailContentHeight(selectedFile, onContentHeightChange);
    const [result, setResult] = useState(null);
    const [preview, setPreview] = useState(null);
    const [failedCover, setFailedCover] = useState('');
    const folderPath = selectedFile.full_path || selectedFile.path;
    const cover = selectedFile.cover || preview?.cover || '';
    const coverAvailable = Boolean(cover && cover !== failedCover);

    useEffect(() => {
        if (!isActive || !folderPath) return undefined;
        let disposed = false;
        const requestId = crypto.randomUUID();
        setResult(null);
        const timeout = window.setTimeout(async () => {
            try {
                const response = await window.electronAPI?.getFolderDetails?.(folderPath, requestId);
                if (!disposed && !response?.cancelled) setResult(response || { success: false });
            } catch {
                if (!disposed) setResult({ success: false });
            }
        }, 120);
        return () => {
            disposed = true;
            window.clearTimeout(timeout);
            window.electronAPI?.cancelFolderDetails?.(requestId)?.catch(() => {});
        };
    }, [folderPath, selectedFile.mtime, isActive]);

    useEffect(() => {
        if (!isActive || !folderPath || selectedFile.cover) return undefined;
        let disposed = false;
        const timeout = window.setTimeout(async () => {
            try {
                const response = await window.electronAPI?.getFilePreview?.(folderPath, { force: false });
                if (!disposed && response?.success) setPreview(response.file);
            } catch {
                // 표지를 읽지 못하면 폴더 기본 이미지를 유지한다.
            }
        }, 120);
        return () => {
            disposed = true;
            window.clearTimeout(timeout);
        };
    }, [folderPath, selectedFile.mtime, selectedFile.cover, isActive]);

    const details = result?.success ? result.details : null;
    const pendingValue = result ? '-' : t('folder.detail.loading');
    const count = value => Number(value || 0).toLocaleString();
    const pageCount = details
        ? details.unknownPageFileCount > 0
            ? t('folder.detail.partial_pages', [count(details.pageCount), count(details.unknownPageFileCount)])
            : count(details.pageCount)
        : pendingValue;
    const minutes = Math.ceil((details?.estimatedReadingSeconds || 0) / 60);
    const duration = minutes >= 60
        ? t('folder.detail.hours_minutes', [count(Math.floor(minutes / 60)), minutes % 60])
        : t('folder.detail.minutes', [minutes]);
    const readingTime = details
        ? details.unknownReadingTimeFileCount > 0
            ? t('folder.detail.partial_time', [duration, count(details.unknownReadingTimeFileCount)])
            : duration
        : pendingValue;
    const fields = [
        ['folder', t('org_folder_menu'), selectedFile.name],
        ['folderOpen', t('col_full_path'), selectedFile.full_path || selectedFile.path],
        ['file', t('folder.detail.file_count'), details ? count(details.fileCount) : pendingValue],
        ['folder', t('folder.detail.folder_count'), details ? count(details.folderCount) : pendingValue],
        ['fileLines', t('col_page_count'), pageCount],
        ['bookOpen', t('folder.detail.reading_time'), readingTime],
        ['calendar', t('col_ctime'), formatDate(selectedFile.created || selectedFile.ctime)],
        ['clock', t('col_mtime'), formatDate(selectedFile.modified || selectedFile.mtime)],
    ];

    return (
        <div className="folder-detail-panel directory-detail-panel">
            <div className="folder-detail-scroll" ref={scrollRef}>
                <div className="folder-detail-content" ref={contentRef}>
                    <div className="detail-cover-section">
                        <DetailCoverFrame selectedFile={selectedFile} coverSrc={coverAvailable ? cover : ''} coverAlt={selectedFile.name || ''}
                            coverFilePath={selectedFile.cover_file_path || preview?.cover_file_path || ''} isActive={isActive} t={t}>
                            {coverAvailable ? (
                                <>
                                    <SmoothCoverImage src={cover} alt={selectedFile.name || ''} className="detail-cover-image" onError={() => setFailedCover(cover)} />
                                    <span className="folder-item-cover-badge"><FaIcon name="folder" size={18} title={t('folder_item_type')} /></span>
                                </>
                            ) : (
                                <CoverArtwork isDirectory className="detail-cover-placeholder" fallbackAlt={t('folder_item_type')} />
                            )}
                        </DetailCoverFrame>
                    </div>
                    <div className="detail-metadata-section">
                        <div className="detail-heading">
                            <div className="detail-series">{t('folder_item_type')}</div>
                            <div className="detail-title">{selectedFile.name || '-'}</div>
                        </div>
                        <DetailFieldGroup fields={fields} />
                        <p className="directory-detail-note">{t('folder.detail.scope')}</p>
                        <p className="directory-detail-note">{t('folder.detail.reading_basis', [details?.secondsPerPage || 20])}</p>
                        {details?.unknownPageFileCount > 0 && <p className="directory-detail-note">{t('folder.detail.missing_pages')}</p>}
                        {details?.unreadableFolderCount > 0 && <p className="directory-detail-note" role="status">{t('folder.detail.unreadable', [count(details.unreadableFolderCount)])}</p>}
                        {result?.success === false && <p className="directory-detail-note" role="status">{t('folder.detail.error')}</p>}
                    </div>
                </div>
            </div>
        </div>
    );
};

const DetailPanelContent = (props) => {
    const selectedFile = useFolderCoverPreview(props.selectedFile) || {};
    const previewProps = { ...props, selectedFile };
    if (selectedFile?.isDirectory) {
        return <DirectoryDetailPanel {...previewProps} />;
    }
    if (resolveBookType(selectedFile) === 'pdf') {
        return <PdfDetailPanel {...previewProps} />;
    }
    if (resolveBookType(selectedFile) === 'book') {
        return <BookDetailPanel {...previewProps} />;
    }
    if (resolveBookType(selectedFile) === 'audio') {
        return <AudiobookDetailPanel {...previewProps} />;
    }
    return <ComicDetailPanel {...previewProps} />;
};

const DetailPanelLayer = ({ id, outgoing, onExited, children }) => {
    useEffect(() => {
        if (!outgoing) return undefined;
        const timeout = window.setTimeout(() => onExited(id), 280);
        return () => window.clearTimeout(timeout);
    }, [id, onExited, outgoing]);

    return (
        <div
            className={`detail-panel-layer${outgoing ? ' is-outgoing' : ''}`}
            aria-hidden={outgoing ? true : undefined}
            inert={outgoing ? '' : undefined}
            onAnimationEnd={event => {
                if (outgoing && event.target === event.currentTarget && event.animationName === 'detail-panel-fade-out') {
                    onExited(id);
                }
            }}
        >
            {children}
        </div>
    );
};

const SingleItemDetails = (props) => {
    const reducedMotion = useReducedMotion();
    const isRight = props.position === 'right';
    const { selectedFile, selectionKey } = props;
    const [panels, setPanels] = useState(() => [{ id: 0, selectionKey, selectedFile, onEditRating: props.onEditRating }]);
    const currentPanel = panels[0];

    if (currentPanel.selectionKey !== selectionKey) {
        setPanels([{ id: currentPanel.id + 1, selectionKey, selectedFile, onEditRating: props.onEditRating }, ...(reducedMotion ? [] : panels.slice(0, 1))]);
    } else if (currentPanel.selectedFile !== selectedFile || (reducedMotion && panels.length > 1)) {
        setPanels([{ ...currentPanel, selectedFile }, ...(reducedMotion ? [] : panels.slice(1))]);
    }

    const removePanel = useCallback(id => {
        setPanels(current => current.filter((panel, index) => index === 0 || panel.id !== id));
    }, []);

    return (
        <div className="detail-panel-transition">
            {panels.map((panel, index) => (
                <DetailPanelLayer key={panel.id} id={panel.id} outgoing={index > 0} onExited={removePanel}>
                    <DetailPanelContent
                        {...props}
                        selectedFile={panel.selectedFile}
                        isActive={index === 0}
                        onContentHeightChange={index === 0 ? props.onContentHeightChange : undefined}
                        onEditRating={index === 0 ? props.onEditRating : panel.onEditRating}
                        onOpenFile={isRight ? undefined : props.onOpenFile}
                    />
                    {isRight && !panel.selectedFile.isDirectory && !panel.selectedFile.collectionId && props.onOpenFile && (
                        <div className="detail-panel-footer">
                            <DetailOpenButton
                                selectedFile={panel.selectedFile}
                                onOpenFile={props.onOpenFile}
                                onMore={props.onMore}
                                moreMenuOpen={index === 0 && props.moreMenuOpen}
                                t={props.t}
                            />
                        </div>
                    )}
                </DetailPanelLayer>
            ))}
        </div>
    );
};

const SelectedDetailPanel = (props) => {
    const { selectedFile, selection, t } = props;
    const selectionKey = `${selectedFile.isDirectory ? 'directory' : resolveBookType(selectedFile)}:${selectedFile.full_path || selectedFile.path || selectedFile.name}`;
    const [coverPreview, setCoverPreview] = useState(null);
    const updateCoverPreview = useCallback(preview => {
        setCoverPreview(current => current ? preview : null);
    }, []);
    const previewContext = useMemo(() => ({
        selectionKey,
        onOpen: setCoverPreview,
        onChange: updateCoverPreview,
    }), [selectionKey, updateCoverPreview]);

    return (
        <DetailCoverPreviewContext.Provider value={previewContext}>
            {selection ? (
                <SelectionSummary {...selection} activeFile={selectedFile} showShortcuts={props.position === 'right'} t={t} />
            ) : (
                <SingleItemDetails {...props} selectionKey={selectionKey} />
            )}
            {coverPreview && (
                <CoverPreviewDialog {...coverPreview} onNavigate={props.onNavigatePreview}
                    index={props.previewIndex} count={props.previewCount}
                    t={props.t} onClose={() => setCoverPreview(null)} />
            )}
        </DetailCoverPreviewContext.Provider>
    );
};

function EmptyDetailPanel({ t }) {
    return (
        <div className="folder-detail-panel empty">
            <div className="detail-empty-illustration" aria-hidden="true">
                <span><UiIcon name="BookOpen" size={32} /></span>
            </div>
            <div className="detail-selection-prompt" role="status">
                <strong>{t('folder.detail.empty')}</strong>
                <p>{t('folder.detail.select_item')}</p>
            </div>
        </div>
    );
}

const DetailPanel = React.memo((props) => {
    const { position, selectedFile, selection, onSelectionActions, onClearSelection, t } = props;
    const heading = selection ? 'workspace.allSelectedBooks'
        : selectedFile?.isDirectory ? 'folder.detail.folder_heading' : 'folder.detail.heading';

    return (
        <>
            {position === 'right' && (
                <header className="detail-panel-heading">
                    <h2>{t(heading)}</h2>
                    {selectedFile && onSelectionActions && (
                        <button type="button" onClick={onSelectionActions} aria-haspopup="menu"
                            data-tooltip={t('workspace.folderCommands')} aria-label={t('workspace.folderCommands')}>
                            <UiIcon name="Ellipsis" size={17} />
                        </button>
                    )}
                    {selectedFile && onClearSelection && (
                        <button type="button" onClick={onClearSelection}
                            data-tooltip={t('workspace.clearChoices')} aria-label={t('workspace.clearChoices')}>
                            <UiIcon name="X" size={16} />
                        </button>
                    )}
                </header>
            )}
            {selectedFile ? <SelectedDetailPanel {...props} /> : <EmptyDetailPanel t={t} />}
        </>
    );
});

export { DetailPanel };
export default DetailPanel;
