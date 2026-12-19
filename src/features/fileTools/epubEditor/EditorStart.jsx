import React from 'react';
import { FaIcon } from '../../../components/FaIcon';
import { editorText as l } from './labels';

export default function EditorStart({ latest, busy, open }) {
    return <>
        <div className="ee-welcome-intro">
            <h1>{l('editor')}</h1>
            <p>{l('introduction')}</p>
        </div>
        {latest && <section className="ee-continue">
            <div>
                <div className="ee-continue-info">
                    <span>{l('recentManuscript')}</span>
                    <time dateTime={latest.updatedAt}>{new Date(latest.updatedAt).toLocaleString()}</time>
                </div>
                <h2 title={latest.title}>{latest.title || l('newBook')}</h2>
                <p>{latest.author && <span>{latest.author}</span>}EPUB 3
                    {latest.chapterCount > 0 && <span>{l('chapters')} · {latest.chapterCount.toLocaleString()}</span>}
                </p>
                <button className="ee-button" type="button" disabled={busy} onClick={() => open({ action: 'restore', id: latest.id })}>
                    <FaIcon name="bookOpen" />{l('continueEditing')}
                </button>
            </div>
            <div className="ee-continue-book" aria-hidden="true">
                <strong>{latest.title || l('newBook')}</strong>
                <small>{latest.author}</small>
            </div>
        </section>}
        <div className="ee-start-actions">
            <section>
                <h2>{l('newProject')}</h2>
                <div className="ee-template-grid">
                    {['blank', 'essay', 'guide'].map(template => <button type="button" key={template}
                        className={`ee-template is-${template}`} disabled={busy}
                        onClick={() => open({ action: 'create', template })}>
                        <span className="ee-template-art" aria-hidden="true">
                            <span className="ee-template-cover"><strong>{l(template)}</strong><span className="ee-template-lines" /></span>
                        </span>
                        <span className="ee-template-info">
                            <strong>{l(template)}</strong><small>{l(`${template}Hint`)}</small>
                        </span>
                    </button>)}
                </div>
            </section>
            <section>
                <h2>{l('importAndOpen')}</h2>
                {[['importEpub', 'importEpubHint', 'bookOpen'], ['open', 'openProjectHint', 'folderOpen']].map(([action, hint, icon]) =>
                    <button type="button" className="ee-open-project" key={action} disabled={busy} onClick={() => open({ action })}>
                        <FaIcon name={icon} />
                        <span><strong>{l(action)}</strong><small>{l(hint)}</small></span>
                        <FaIcon name="chevronRight" size={11} />
                    </button>)}
            </section>
        </div>
    </>;
}
