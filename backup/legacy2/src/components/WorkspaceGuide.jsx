import React, { useEffect, useMemo, useRef, useState } from 'react';
import { editorText } from '../features/fileTools/epubEditor/labels';
import { isApplePlatform } from '../interactionPolicy';
import { getCurrentLanguage } from '../utils/i18n';
import { matchShortcuts, shortcutSections } from '../shortcutGuide';
import { UiIcon } from './UiIcon';
import { AppSupportActions } from './AppSupportActions';
import '../styles/WorkspaceGuide.css';

const topics = [
    ['Library', 'setting', 'folder', 'workspace.manage'],
    ['Filter', 'tab', 'folder', 'tab_folders'],
    ['Resume', 'shelf', 'dashboard', 'workspace.dashboard'],
    ['Rename', 'tab', 'folder', 'tab_folders'],
    ['Duplicate', 'tab', 'folder', 'tab_folders'],
    ['Archive', 'tab', 'organizer', 'tab1'],
    ['Pages', 'tab', 'renamer', 'tab2'],
];

function ShortcutGuide({ t, inDialog }) {
    const [mac, setMac] = useState(() => isApplePlatform(navigator.platform));
    const [query, setQuery] = useState('');
    const [section, setSection] = useState('');
    const input = useRef(null);
    const list = useRef(null);
    const language = getCurrentLanguage();
    const sections = useMemo(() => shortcutSections(t, editorText, language, mac), [t, language, mac]);
    const visible = useMemo(() => matchShortcuts(sections, section, query), [sections, section, query]);
    useEffect(() => {
        if (inDialog) input.current?.focus({ preventScroll: true });
    }, [inDialog]);
    useEffect(() => { list.current.scrollTop = 0; }, [section, mac, query]);
    return (
        <div className="guide-keys">
            <div className="guide-search">
                <label>
                    <UiIcon name="Search" />
                    <input ref={input} type="search" data-initial-focus="" aria-label={t('workspace.guideSearch')}
                        placeholder={t('workspace.guideSearch')} value={query} onChange={event => setQuery(event.target.value)} />
                </label>
                <div className="guide-platform" role="group" aria-label={t('workspace.guidePlatform')}>
                    {[true, false].map(apple => (
                        <button key={String(apple)} aria-pressed={mac === apple} onClick={() => setMac(apple)}>
                            {t(apple ? 'workspace.guideMac' : 'workspace.guideWindows')}
                        </button>
                    ))}
                </div>
            </div>
            <div className="guide-topics" role="group" aria-label={t('workspace.guideContext')}>
                {[{ id: '', title: t('workspace.guideAll') }, ...sections].map(({ id, title }) => (
                    <button key={id} aria-pressed={section === id} onClick={() => setSection(id)}>{title}</button>
                ))}
            </div>
            <p className="guide-hint"><UiIcon name="Info" size={14} />{t('workspace.guideHint', [mac ? '⌘' : 'Ctrl'])}</p>
            <div ref={list} className="guide-results" tabIndex={0} role="region" aria-label={t('workspace.guideTitle')}>
                {!visible.length && <p role="status">{t('workspace.guideNone')}</p>}
                {visible.map(({ id, title, icon, rows }) => (
                    <section key={id} data-topic={id} className={rows.length > 24 ? 'guide-long' : undefined}>
                        <h3><UiIcon name={icon} />{title}<small>{rows.length}</small></h3>
                        <dl>
                            {rows.map(row => (
                                <div key={row.key}>
                                    <dt>{row.text}</dt>
                                    <dd><kbd>{row.key}</kbd></dd>
                                </div>
                            ))}
                        </dl>
                    </section>
                ))}
            </div>
        </div>
    );
}

function HelpGuide({ t, onChoose, onSection, showToast }) {
    const link = (type, target) => onChoose({ type, target, fromGuide: true });
    const cards = [
        ['Folders', 'guideStart', () => link('setting', 'folder')],
        ['Keyboard', 'guideShort', () => onSection('keyboard')],
        ['History', 'guideHistory', () => onSection('releases')],
    ];
    return (
        <div className="guide-help" tabIndex={0} role="region" aria-label={t('workspace.help')}>
            <div className="guide-actions">
                {cards.map(([icon, label, open]) => (
                    <button key={icon} onClick={open}>
                        <span><UiIcon name={icon} size={19} /></span>{t('workspace.' + label)}<UiIcon name="ChevronRight" />
                    </button>
                ))}
            </div>
            <div className="guide-help-grid">
                <section>
                    <h3>{t('workspace.guideQuestions')}</h3>
                    {topics.map(([key, type, target, label], index) => (
                        <details key={key} open={index === 0}>
                            <summary>{t('workspace.faq' + key)}<UiIcon name="ChevronDown" size={14} /></summary>
                            <p>{t('workspace.faq' + key + 'A')}</p>
                            <button className="guide-link" onClick={() => link(type, target)}>{t(label)}<UiIcon name="ArrowRight" size={14} /></button>
                        </details>
                    ))}
                </section>
                <section>
                    <h3><UiIcon name="BookOpen" />{t('workspace.help')}</h3>
                    <button className="guide-link" onClick={() => link('help', 'manual')}>{t('btn_manual')} · Wiki <UiIcon name="ArrowRight" size={14} /></button>
                    <button className="guide-link" onClick={() => link('help', 'discord')}>{t('btn_issue')} · Discord <UiIcon name="ArrowRight" size={14} /></button>
                    <p>{t('workspace.guideFeedback')}</p>
                    <p>{t('workspace.guideExample')}</p>
                    {['guideBug', 'guideIdea'].map(key => (
                        <details key={key}>
                            <summary>{t('workspace.' + key)} <UiIcon name="ChevronDown" size={14} /></summary>
                            <p>{t('workspace.' + key + 'Text')}</p>
                        </details>
                    ))}
                    <div className="workspace-support"><AppSupportActions t={t} showToast={showToast} /></div>
                </section>
            </div>
        </div>
    );
}

export default function WorkspaceGuide({ section, ...props }) {
    return section === 'keyboard' ? <ShortcutGuide {...props} /> : <HelpGuide {...props} />;
}
