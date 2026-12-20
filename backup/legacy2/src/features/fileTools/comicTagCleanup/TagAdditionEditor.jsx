import React from 'react';
import { TagInput } from '../../../components/metadata/MetadataTagInput';
import { mergeComicTagValues } from '../../../metadata/comicTagValues';

export default function TagAdditionEditor({ additions, onChange, autoNumber, onAutoNumberChange, tags, disabled, text }) {
    const update = (field, value) => onChange({ ...additions, [field]: mergeComicTagValues('', value) });
    return <div className="comic-tag-add-editor">
        <section className="comic-tag-group">
            <h3>{text('numbering')}</h3>
            <label><input type="checkbox" checked={autoNumber} disabled={disabled}
                onChange={event => onAutoNumberChange(event.target.checked)} />{text('autoNumber')}</label>
            <p>{text('numberHint')}</p>
            {autoNumber && <p className="comic-tag-backup-warning">{text('countHint')}</p>}
        </section>
        {['Genre', 'Tags'].map(field => <section className="comic-tag-group" key={field}>
            <h3>{text(field)}</h3>
            <div className="comic-tag-add-columns">
                <div>
                    <strong>{text('existingValues')}</strong>
                    <div className="comic-tag-existing-values">
                        {tags.filter(tag => tag.field === field).map(tag => <button type="button" key={tag.id} disabled={disabled}
                            className="comic-tag-chip" title={text('useExisting', { value: tag.value })}
                            onClick={() => update(field, mergeComicTagValues(additions[field], tag.value))}>
                            <span className="comic-tag-chip-name">{tag.value}</span><span className="comic-tag-chip-count">{tag.count}</span>
                        </button>)}
                        {!tags.some(tag => tag.field === field) && <span className="comic-tag-muted">{text('empty')}</span>}
                    </div>
                </div>
                <div>
                    <strong>{text('addValues')}</strong>
                    <TagInput value={additions[field]} onChange={value => update(field, value)} disabled={disabled}
                        ariaLabel={text(field === 'Genre' ? 'genreInput' : 'tagInput')} placeholder={text('inputHint')} />
                </div>
            </div>
        </section>)}
        <section className="comic-tag-group">
            <h3>{text('examples')}</h3>
            <p>{text('examplesHint')}</p>
            {['Genre', 'Tags'].map(field => <div className="comic-tag-example-row" key={field}>
                <strong>{text(field)}</strong>
                {text(field === 'Genre' ? 'genreExamples' : 'tagExamples').split(', ').map(value => <button type="button"
                    className="comic-tag-chip" key={value} disabled={disabled} title={text('useExample', { value })}
                    onClick={() => update(field, mergeComicTagValues(additions[field], value))}>{value}</button>)}
            </div>)}
            <p>{text('kavitaHint')}</p><p>{text('komgaHint')}</p>
        </section>
    </div>;
}
