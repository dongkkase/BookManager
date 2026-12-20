import React, { useId, useMemo, useState } from 'react';
import { UiIcon } from '../UiIcon';
import { TagInput } from './MetadataTagInput';
import { METADATA_SEARCH_SETTING_TYPES, metadataSearchTerms, normalizeMetadataSearchSettings } from '../../metadataSearchSettings';
import '../../styles/MetadataSearchSettingsFields.css';

export function MetadataSearchSettingsFields({ settings, initialType = 'comic', onChange, disabled = false, settingsPage = false, t }) {
    const [type, setType] = useState(initialType);
    const id = useId();
    const normalized = useMemo(() => normalizeMetadataSearchSettings(settings), [settings]);
    const label = key => t(`metadata_search_settings.${key}`);

    const renderRule = field => {
        const title = field === 'excludedTags' ? t('workspace.metaOmitted') : label(field);
        return (
            <div className="meta-search-rule" data-search-setting={field} aria-labelledby={`${id}-${field}`}>
                <strong id={`${id}-${field}`} data-tooltip={label(`${field}_hint`)}>{title}</strong>
                <TagInput key={`${type}:${field}`} className="meta-input" value={normalized[type][field].join(', ')}
                    ariaLabel={title} disabled={disabled} placeholder={t('enter_after_input')}
                    additionalPlaceholder={label('more')} removeLabel={tag => t('metadata_search_settings.remove', [tag])}
                    onChange={value => onChange({
                        ...normalized,
                        [type]: { ...normalized[type], [field]: metadataSearchTerms(value) },
                    })} />
            </div>
        );
    };

    return (
        <div className="meta-search-settings-fields">
            <label className={`meta-search-settings-type${settingsPage ? ' settings-control-field' : ''}`}>
                <span className={settingsPage ? 'settings-field-label' : undefined}>{label('book_type')}</span>
                <select className={settingsPage ? 'settings-select' : undefined} value={type} aria-label={label('book_type')} aria-describedby={`${id}-hint`}
                    disabled={disabled} onChange={event => setType(event.target.value)}>
                    {METADATA_SEARCH_SETTING_TYPES.map(value => <option key={value} value={value}>{label(value)}</option>)}
                </select>
                {!settingsPage && <small id={`${id}-hint`}>{label('type_hint')}</small>}
            </label>
            {settingsPage && <small id={`${id}-hint`}>{label('type_hint')}</small>}
            <section className="meta-exclusion-group">
                <h3><UiIcon name="SearchX" size={17} />{t('workspace.metaExclusion')}</h3>
                <p>{t('workspace.metaFilters')}</p>
                {renderRule('excludedTitleTerms')}
                {renderRule('excludedResultTags')}
            </section>
            <section className="meta-exclusion-group">
                <h3><UiIcon name="Tags" size={17} />{t('workspace.metaApplyExclusion')}</h3>
                <p>{t('workspace.metaApplyHelp')}</p>
                {renderRule('excludedTags')}
            </section>
            <small>{label('input_hint')}</small>
        </div>
    );
}
