import React, { useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import { formatPrimaryShortcut } from '../interactionPolicy';
import { matchWorkspaceCommands, workspaceCommands } from '../workspaceCommands';
import { AppSupportActions } from './AppSupportActions';
import { UiIcon } from './UiIcon';

function ShortcutGuide({ t }) {
    const shortcut = key => formatPrimaryShortcut(key, navigator.platform);
    const sections = [
        ['workspace.navigation', [
            [shortcut('K'), 'workspace.menu'], ['Esc', 'workspace.closeLayer'],
        ]],
        ['workspace.inFolder', [
            ['F1', 'tab1'], ['F2', 'tab2'], ['F3', 'tab3'], ['F5', 'workspace.refresh'],
            [shortcut('L'), 'workspace.path'], [shortcut('F'), 'workspace.searchFiles'],
            [shortcut('A'), 'workspace.selectAll'], [shortcut('I'), 'workspace.invert'],
            [shortcut('Z'), 'workspace.undo'], ['Shift+R', 'workspace.rename'], ['1 / 2 / 3', 'workspace.modes'],
        ]],
        ['tab1', [
            ['↑ ↓ / Home / End', 'workspace.move'], ['← →', 'workspace.fold'],
            [shortcut('A'), 'workspace.selectAll'], ['Delete / Backspace', 'workspace.exclude'],
            ['Shift+R', 'workspace.rename'],
        ]],
        ['tab2', [['↑ ↓ / Home / End', 'workspace.move']]],
    ];
    return (
        <div className="ui-shortcuts">
            <p>{t('workspace.editHint')}</p>
            {sections.map(([label, keys]) => (
                <section key={label}>
                    <h3>{t(label)}</h3>
                    {keys.map(([key, description]) => (
                        <div key={key}><span>{t(description)}</span><kbd>{key}</kbd></div>
                    ))}
                </section>
            ))}
        </div>
    );
}

export function WorkspaceMenu({ kind, t, showToast, onChoose, onClose }) {
    const id = useId();
    const dialog = useModalAccessibility(true, onClose);
    const list = useRef(null);
    const [query, setQuery] = useState('');
    const [selected, setSelected] = useState(0);
    const commands = useMemo(() => workspaceCommands(t), [t]);
    const visible = useMemo(() => matchWorkspaceCommands(commands, query), [commands, query]);
    const keyboard = kind === 'keyboard';
    const help = kind === 'help';

    useLayoutEffect(() => {
        list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
    }, [selected, query]);

    const navigate = event => {
        if (event.nativeEvent.isComposing || event.keyCode === 229 || !visible.length) return;
        if (event.key === 'Enter') {
            event.preventDefault();
            if (!event.repeat && visible[selected]) onChoose(visible[selected]);
            return;
        }
        const keys = {
            ArrowDown: (selected + 1) % visible.length,
            ArrowUp: (selected + visible.length - 1) % visible.length,
            Home: 0,
            End: visible.length - 1,
        };
        if (!Object.hasOwn(keys, event.key)) return;
        event.preventDefault();
        setSelected(keys[event.key]);
    };

    return (
        <div className="ui-command-layer" onMouseDown={event => {
            if (event.target === event.currentTarget) onClose();
        }} onKeyDown={event => event.stopPropagation()}>
            <section ref={dialog} className="ui-command" role="dialog" aria-modal="true"
                aria-labelledby={id + '-heading'} tabIndex={-1}>
                <div className="ui-command-heading">
                    <UiIcon name={help ? 'CircleHelp' : keyboard ? 'Keyboard' : 'Grid2X2'} size={18} />
                    <h2 id={id + '-heading'}>{t(help ? 'workspace.help' : keyboard ? 'workspace.keyboard' : 'workspace.menu')}</h2>
                    <button className="ui-icon-button" onClick={onClose} aria-label={t('workspace.close')}>
                        <UiIcon name="X" />
                    </button>
                </div>
                {help ? (
                    <div className="ui-command-results">
                        {commands.filter(command => command.type === 'help').map(command => (
                            <button key={command.target} onClick={() => onChoose(command)}>
                                <UiIcon name={command.icon} /><span>{command.label}</span>
                                <UiIcon name="ChevronRight" />
                            </button>
                        ))}
                        <div className="workspace-support">
                            <AppSupportActions t={t} showToast={showToast} />
                        </div>
                    </div>
                ) : keyboard ? <ShortcutGuide t={t} /> : (
                    <>
                        <label className="ui-command-field">
                            <UiIcon name="Search" size={18} />
                            <input data-initial-focus="" role="combobox" autoComplete="off" aria-expanded="true" aria-autocomplete="list"
                                aria-label={t('workspace.search')} aria-controls={id}
                                aria-activedescendant={visible.length ? id + '-' + selected : undefined}
                                placeholder={t('workspace.searchHint')} value={query}
                                onChange={event => { setQuery(event.target.value); setSelected(0); }}
                                onKeyDown={navigate} />
                            <kbd>{formatPrimaryShortcut('K', navigator.platform)}</kbd>
                        </label>
                        <div ref={list} className="ui-command-results" role="listbox" aria-label={t('workspace.menu')} id={id}>
                            {visible.map((command, index) => (
                                <button key={command.type + command.target} id={id + '-' + index}
                                    type="button" role="option" aria-selected={selected === index} tabIndex={-1}
                                    onMouseDown={event => event.preventDefault()}
                                    onClick={() => onChoose(command)}>
                                    <UiIcon name={command.icon} />
                                    <span>{command.label}</span><small>{command.group}</small>
                                    <UiIcon name="ChevronRight" size={14} />
                                </button>
                            ))}
                            {!visible.length && <p role="status">{t('workspace.noResults')}</p>}
                        </div>
                        <footer>
                            <kbd>↑</kbd><kbd>↓</kbd>{t('workspace.goTo')}
                            <kbd>Enter</kbd>{t('workspace.pick')}
                            <kbd>Esc</kbd>{t('workspace.close')}
                        </footer>
                    </>
                )}
            </section>
        </div>
    );
}
