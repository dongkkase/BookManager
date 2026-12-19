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

    return (
        <div className="meta-search-settings-fields">
            <label className={`meta-search-settings-type${settingsPage ? ' settings-control-field' : ''}`}>
                <span className={settingsPage ? 'settings-field-label' : undefined}>{label('book_type')}</span>
                <select className={settingsPage ? 'settings-select' : undefined} value={type} disabled={disabled} onChange={event => setType(event.target.value)}>
                    {METADATA_SEARCH_SETTING_TYPES.map(value => <option key={value} value={value}>{label(value)}</option>)}
                </select>
            </label>
            <p className="meta-search-settings-hint">{label('input_hint')}</p>
            {['excludedTitleTerms', 'excludedResultTags', 'excludedTags'].map(field => (
                <React.Fragment key={field}>
                    {field !== 'excludedResultTags' && (
                        <div className="meta-exclusion-group">
                            <h3>
                                <UiIcon name={field === 'excludedTags' ? 'Tags' : 'Search'} size={16} />
                                {t(field === 'excludedTags' ? 'workspace.metaApplyExclusion' : 'workspace.metaExclusion')}
                            </h3>
                            <p>{t(field === 'excludedTags' ? 'workspace.metaApplyHelp' : 'workspace.metaFilters')}</p>
                        </div>
                    )}
                    <section data-search-setting={field} aria-labelledby={`${id}-${field}`}>
                        <div>
                            <strong id={`${id}-${field}`}>{field === 'excludedTags' ? t('workspace.metaOmitted') : label(field)}</strong>
                            {field !== 'excludedTags' && <p>{label(`${field}_hint`)}</p>}
                        </div>
                        <TagInput key={`${type}:${field}`} className="meta-input" value={normalized[type][field].join(', ')}
                            ariaLabel={label(field)} disabled={disabled} placeholder={t('enter_after_input')}
                            onChange={value => onChange({
                                ...normalized,
                                [type]: { ...normalized[type], [field]: metadataSearchTerms(value) },
                            })} />
                    </section>
                </React.Fragment>
            ))}
        </div>
    );
}
