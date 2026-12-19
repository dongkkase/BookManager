import React from 'react';
import { SUPPORTED_ARCHIVE_EXTENSIONS } from '../dropPolicy';
import { UiIcon } from './UiIcon';

export function ArchiveEmpty({ image, title, onFolder, onFiles, note, t }) {
    return (
        <div className="archive-empty">
            <img src={image} alt="" />
            <strong>{title}</strong>
            <p>{t('drag_drop')}</p>
            <div>
                <button type="button" className="ui-button is-primary" onClick={onFolder}>
                    <UiIcon name="FolderPlus" />{t('add_folder')}
                </button>
                <button type="button" className="ui-button" onClick={onFiles}>
                    <UiIcon name="FilePlus2" />{t('add_file')}
                </button>
            </div>
            <small>{note || SUPPORTED_ARCHIVE_EXTENSIONS.map(extension => extension.slice(1).toUpperCase()).join(' · ')}</small>
        </div>
    );
}
