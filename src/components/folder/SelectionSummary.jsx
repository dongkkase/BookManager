import React from 'react';
import { UiIcon } from '../UiIcon';
import { useFolderCoverPreview } from './FolderCoverPreviewContext';
import { supportsCoverEditor } from '../../coverEditorBatch';

function SampleCover({ file }) {
    const { cover } = useFolderCoverPreview(file);
    return (
        <span aria-hidden="true">
            <UiIcon name={file.isDirectory ? 'Folder' : 'BookOpen'} size={18} />
            {cover && <img key={cover} src={cover} alt="" draggable={false}
                onError={event => { event.currentTarget.hidden = true; }} />}
        </span>
    );
}

export function SelectionSummary({ entries, fileCount, fileSize, readingList, onAction, busy, t }) {
    const directories = entries.length - fileCount;
    const summary = [
        directories > 0 && t('workspace.directoryTotals', [directories.toLocaleString()]),
        fileCount > 0 && t('workspace.fileTotals', [fileCount.toLocaleString(), fileSize]),
    ].filter(Boolean).join(' · ');
    const controls = [
        !readingList && !directories && ['move-library', 'FolderOpen', 'action_move_file_to_library'],
        !readingList && ['send-file-organizer', 'FileArchive', 'action_flatten_structure'],
        !readingList && ['send-file-renamer', 'FilePenLine', 'action_inner_ren'],
        !readingList && ['send-file-metadata', 'Tags', 'action_meta_edit'],
        (directories || entries.every(supportsCoverEditor)) && ['edit-cover', 'BookMarked', 'cover_editor_open_tool'],
        !readingList && !directories && ['multi-rename', 'Files', 'tf_menu_rename_multi'],
        readingList && ['collection-add', 'FolderPlus', 'reading_lists.collection_add'],
        readingList && ['mark-read', 'BookCheck', 'folder.reading.mark_read', busy],
        readingList && ['reset-progress', 'RefreshCw', 'folder.reading.reset_progress', busy],
    ].filter(Boolean);

    return (
        <aside className="browse-batch" aria-label={t('workspace.bulkCommands')}>
            <div className="browse-batch-summary">
                <div className="browse-batch-covers">
                    {entries.slice(0, 3).map(file => <SampleCover key={file.path} file={file} />)}
                </div>
                <div>
                    <strong>{t('workspace.chosenCount', [entries.length.toLocaleString()])}</strong>
                    <div>{summary}</div>
                </div>
            </div>
            <div className="browse-batch-actions">
                {controls.map(([action, icon, text, disabled]) => (
                    <button type="button" className="btn" key={action} onClick={() => onAction(action)}
                        data-batch={action} disabled={disabled} title={t(text)}>
                        <UiIcon name={icon} size={16} />
                        <span>{t(text)}</span>
                    </button>
                ))}
            </div>
        </aside>
    );
}
