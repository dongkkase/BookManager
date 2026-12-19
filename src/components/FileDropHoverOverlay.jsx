import React from 'react';
import { FaIcon } from './FaIcon';
import { UiIcon } from './UiIcon';
import { REPLACE_DROP_RATIO } from '../dropPolicy';

export function FileDropHoverOverlay({ opensViewer, dropMode, t, imageDrop = false }) {
    if (imageDrop) {
        return (
            <div className="app-file-drop-hover" role="status" aria-live="polite">
                <div className="app-file-drop-hover-card">
                    <FaIcon name="image" size={32} />
                    <span>{t('cover_editor_image_drop_hint')}</span>
                </div>
            </div>
        );
    }
    if (!opensViewer) {
        return (
            <div className="app-file-drop-hover is-split" style={{ '--replace-drop-ratio': `${REPLACE_DROP_RATIO * 100}%` }}>
                {['replace', 'append'].map(mode => (
                    <div key={mode} className={`app-file-drop-zone is-${mode} ${dropMode === mode ? 'is-active' : ''}`} aria-hidden="true">
                        <div className="app-file-drop-hover-card">
                            <span className="app-file-drop-symbol">
                                <UiIcon name={mode === 'replace' ? 'FolderSync' : 'FilePlus2'} size={26} />
                            </span>
                            <div className="app-file-drop-copy">
                                <strong>{t(`drag_drop_${mode}`)}</strong>
                                <span>{t(`drag_drop_${mode}_hint`)}</span>
                            </div>
                        </div>
                        {dropMode === mode && (
                            <span className="app-file-drop-target">
                                <UiIcon name="ArrowDown" size={15} />{t('drag_drop_here')}
                            </span>
                        )}
                    </div>
                ))}
                <span className="app-file-drop-announcement" role="status" aria-live="polite" aria-atomic="true">
                    {t(`drag_drop_${dropMode}`)}. {t(`drag_drop_${dropMode}_hint`)}
                </span>
            </div>
        );
    }
    return (
        <div
            className={`app-file-drop-hover ${opensViewer ? 'is-viewer-open' : ''}`.trim()}
            role="status"
            aria-live="polite"
        >
            <div className="app-file-drop-hover-card">
                <FaIcon name={opensViewer ? 'bookOpen' : 'fileCirclePlus'} size={32} />
                <span>{t(opensViewer ? 'folder.drop.open_in_viewer' : 'drag_drop')}</span>
            </div>
        </div>
    );
}
