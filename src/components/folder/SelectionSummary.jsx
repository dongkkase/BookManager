import React, { useMemo, useState } from 'react';
import { UiIcon } from '../UiIcon';
import { CoverArtwork } from '../CoverArtwork';
import { useFolderCoverPreview } from './FolderCoverPreviewContext';
import { DetailCoverFrame, detailMetadataValue } from './detailPanelCommon';
import { supportsCoverEditor } from '../../coverEditorBatch';

const COVER_LIMIT = 4;

function SampleCover({ file, previewable, t }) {
    const item = useFolderCoverPreview(file);
    const [failed, setFailed] = useState('');
    const cover = item.cover && failed !== item.cover ? item.cover : '';
    const artwork = cover
        ? <img className={previewable ? 'detail-cover-image' : undefined} src={cover} alt="" draggable={false}
            onError={() => setFailed(cover)} />
        : <CoverArtwork isDirectory={item.isDirectory} />;

    return (
        <div className="browse-batch-cover">
            {previewable ? (
                <DetailCoverFrame selectedFile={item} coverSrc={cover} showStatus={false}
                    coverFilePath={item.isDirectory ? item.cover_file_path || '' : undefined}
                    coverAlt={detailMetadataValue(item, 'title', 'Title') || item.name}
                    coverAuthor={detailMetadataValue(item, 'writer', 'author', 'artist', 'Writer')} t={t}>
                    {artwork}
                </DetailCoverFrame>
            ) : artwork}
        </div>
    );
}

export function SelectionSummary({ entries, fileCount, fileSize, activeFile, showShortcuts, readingList, onAction, busy, t }) {
    const directories = entries.length - fileCount;
    const summary = [
        directories > 0 && t('workspace.directoryTotals', [directories.toLocaleString()]),
        fileCount > 0 && t('workspace.fileTotals', [fileCount.toLocaleString(), fileSize]),
    ].filter(Boolean).join(' · ');
    const otherCovers = entries.slice(0, COVER_LIMIT).filter(file => file.path !== activeFile.path).slice(0, COVER_LIMIT - 1);
    const canEditCover = useMemo(() => directories > 0 || entries.every(supportsCoverEditor), [directories, entries]);
    const controls = [
        !readingList && !directories && ['move-library', 'FolderOpen', 'action_move_file_to_library'],
        !readingList && ['send-file-organizer', 'FileArchive', 'action_flatten_structure', false, 'F1'],
        !readingList && ['send-file-renamer', 'FilePenLine', 'action_inner_ren', false, 'F2'],
        !readingList && ['send-file-metadata', 'Tags', 'action_meta_edit', false, 'F3'],
        canEditCover && ['edit-cover', 'BookMarked', 'cover_editor_open_tool'],
        !readingList && !directories && ['multi-rename', 'Files', 'tf_menu_rename_multi'],
        readingList && ['collection-add', 'FolderPlus', 'reading_lists.collection_add'],
        readingList && ['mark-read', 'BookCheck', 'folder.reading.mark_read', busy],
        readingList && ['reset-progress', 'RefreshCw', 'folder.reading.reset_progress', busy],
    ].filter(Boolean);

    return (
        <aside className="browse-selection browse-batch" aria-label={t('workspace.bulkCommands')}>
            <div className="browse-batch-summary">
                <div className="browse-batch-covers">
                    {otherCovers.map(file => <SampleCover key={file.path} file={file} />)}
                    <SampleCover key={activeFile.path} file={activeFile} previewable t={t} />
                </div>
                <div role="status">
                    <strong>{t('workspace.chosenCount', [entries.length.toLocaleString()])}</strong>
                    <div>{summary}</div>
                </div>
            </div>
            <div className="browse-batch-actions">
                {controls.map(([action, icon, text, disabled, shortcut]) => (
                    <button type="button" className="btn" key={action} onClick={() => onAction(action)}
                        data-batch={action} disabled={disabled} title={t(text)}>
                        <UiIcon name={icon} size={16} />
                        <span>{t(text)}</span>
                        {shortcut && showShortcuts && <kbd>{shortcut}</kbd>}
                    </button>
                ))}
            </div>
        </aside>
    );
}
