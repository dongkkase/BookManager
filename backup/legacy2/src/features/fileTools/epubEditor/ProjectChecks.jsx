import React, { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { FaIcon } from '../../../components/FaIcon';
import { TaskTableRows } from '../../../components/TaskTableRows';
import { useTaskViewport } from '../../../hooks/useTaskViewport';
import { editorText as l } from './labels';

function IssueList({ issues, chapters, onSelect }) {
    const ref = useRef(null);
    const [current, setCurrent] = useState(0);
    const focus = useRef(false);
    const rows = useTaskViewport(ref, issues.length, 'tr[data-index]', { estimate: 42, revision: issues });
    const names = useMemo(() => new Map(chapters.map(chapter => [chapter.id, chapter.title])), [chapters]);
    useLayoutEffect(() => {
        ref.current.scrollTop = 0;
        setCurrent(0);
        rows.setPinned(0);
    }, [issues, rows.setPinned]);
    useLayoutEffect(() => {
        if (!focus.current) return;
        const next = ref.current.querySelector(`[data-index="${current}"] button`);
        if (next) {
            next.focus({ preventScroll: true });
            focus.current = false;
        }
    }, [current, rows.start, rows.end]);
    const move = event => {
        if (event.isComposing || event.altKey || event.metaKey || event.ctrlKey) return;
        const next = event.key === 'Tab' ? current + (event.shiftKey ? -1 : 1)
            : { ArrowDown: current + 1, ArrowUp: current - 1, Home: 0, End: issues.length - 1 }[event.key];
        if (next === undefined || (event.key === 'Tab' && (next < 0 || next >= issues.length))) return;
        event.preventDefault();
        event.stopPropagation();
        if (next === current || next < 0 || next >= issues.length) return;
        focus.current = true;
        setCurrent(next);
        rows.setPinned(next);
        rows.revealIndex(next);
    };
    return <div className="ee-check-list" ref={ref} onKeyDown={move}>
        <table aria-rowcount={issues.length} aria-label={l('inspect')}><tbody>
            <TaskTableRows items={issues} rows={rows} columns={1}>{(issue, index) => {
                const name = issue.chapterId ? names.get(issue.chapterId) || l('chapter') : l('book');
                return <tr key={index} data-index={index} aria-rowindex={index + 1}><td>
                    <button type="button" className={`is-${issue.severity}`} tabIndex={current === index ? 0 : -1}
                        title={`${name} · ${l(issue.code)}`} onClick={() => onSelect(issue)}
                        onFocus={() => { setCurrent(index); rows.setPinned(index); }}>
                        <span>{l(issue.severity === 'error' ? 'failure' : 'warning')}</span>
                        <strong>{name}</strong>
                        <span className="ee-issue-label">{l(issue.code)}</span>
                        <FaIcon name="chevronRight" size={10} />
                    </button>
                </td></tr>;
            }}</TaskTableRows>
        </tbody></table>
    </div>;
}

export default function ProjectChecks({ issues, project, onSelect, close }) {
    const errors = useMemo(() => issues.filter(item => item.severity === 'error').length, [issues]);
    return <section className="ee-checks">
        <div className="ee-checks-heading">
            <h3 title={l('checkHint')}>{l('inspect')}</h3>
            <span className="ee-output-info" aria-label={l('projectOverview')}>
                EPUB 3 · {l('chapters')} {project.chapters.length} · {l('assets')} {project.assets.length}
            </span>
            {issues.length > 0
                ? <strong role="status">{l('failure')} {errors} · {l('warning')} {issues.length - errors}</strong>
                : <strong role="status" className="ee-checked">{l('checked')}</strong>}
            <small>{l('checkHint')}</small>
            <button className="ee-icon-button" type="button" aria-label={l('close')} onClick={close}><FaIcon name="xmark" /></button>
        </div>
        {issues.length > 0 && <IssueList issues={issues} chapters={project.chapters} onSelect={onSelect} />}
    </section>;
}
