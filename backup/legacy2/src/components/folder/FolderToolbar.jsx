import React, { useState } from 'react';
import {
  FOLDER_GROUP_KEYS,
  FOLDER_SORT_KEYS,
} from '../../folderToolbarState';
import { toggleBrowseFormat } from '../../folderBrowseState.js';
import { folderToggleLabelKey } from '../../folderToggleState';
import { UiIcon } from '../UiIcon.jsx';
import { FaIcon } from '../FaIcon';
import ToolbarDropdown from './ToolbarDropdown';

function FolderFilterMenu({ filters, t, onClose }) {
    const { selection, formats, onChange, onReset, count, folderCount, scanBusy } = filters;
    const selectedFormats = selection.formats || [];
    const choices = new Map(formats);
    for (const format of selectedFormats) {
        if (!choices.has(format)) choices.set(format, 0);
    }
    const statuses = [
        ['', t('workspace.allInitials')],
        ['unread', t('workspace.filterUnread')],
        ['reading', t('reading_lists.status_reading')],
        ['completed', t('workspace.filterCompleted')],
    ];
    const displayOptions = [
        {
            label: t(folderToggleLabelKey('subfolders', filters.includeSubfolders)),
            hint: t('folder.toolbar.include_subfolders_hint'),
            checked: filters.includeSubfolders,
            disabled: !filters.showingFolderList || scanBusy,
            toggle: filters.onToggleSubfolders,
        },
        {
            label: t('folder.toolbar.files_only'),
            hint: t('folder.toolbar.files_only_hint'),
            checked: filters.filesOnly,
            toggle: filters.onToggleFilesOnly,
        },
        {
            label: t('workspace.missingMetadata'),
            hint: t('filter_no_meta'),
            checked: filters.metadataMissingOnly,
            toggle: filters.onToggleMetadata,
        },
    ];

    return (
        <>
            <div className="folder-filter-choices" role="group" aria-label={t('workspace.typeFilter')}>
                <button type="button" role="menuitemcheckbox" tabIndex={-1} aria-checked={!selectedFormats.length}
                    onClick={() => onChange({ ...selection, formats: [] })}>
                    {t('workspace.allInitials')}
                </button>
                {[...choices].map(([format, total]) => (
                    <button key={format} type="button" role="menuitemcheckbox" tabIndex={-1}
                        aria-checked={selectedFormats.includes(format)} title={format + ' · ' + total.toLocaleString()}
                        onClick={() => onChange(toggleBrowseFormat(selection, format))}>
                        {format}
                    </button>
                ))}
            </div>
            <div className="folder-list-menu-title" aria-hidden="true">{t('reading_lists.reading_status')}</div>
            <div className="folder-filter-choices" role="group" aria-label={t('reading_lists.reading_status')}>
                {statuses.map(([status, label]) => (
                    <button key={status} type="button" role="menuitemradio" tabIndex={-1}
                        aria-checked={(selection.status || '') === status}
                        onClick={() => onChange({ ...selection, status })}>
                        {label}
                    </button>
                ))}
            </div>
            <div className="folder-list-menu-title" aria-hidden="true">{t('workspace.displayOptions')}</div>
            <div className="folder-filter-display" role="group" aria-label={t('workspace.displayOptions')}>
                {displayOptions.map(option => (
                    <button key={option.label} type="button" role="menuitemcheckbox" tabIndex={-1}
                        disabled={option.disabled} aria-checked={option.checked}
                        aria-label={option.label} aria-description={option.hint} data-tooltip={option.hint}
                        onClick={option.toggle}>
                        <UiIcon name={option.checked ? 'SquareCheck' : 'Square'} size={15} />
                        {option.label}
                    </button>
                ))}
            </div>
            <div className="folder-filter-footer">
                <button type="button" role="menuitem" tabIndex={-1}
                    disabled={scanBusy && filters.includeSubfolders}
                    onClick={() => { onReset(); onClose(); }}>
                    {t('workspace.clearFilters')}
                </button>
                <button type="button" role="menuitem" tabIndex={-1} className="folder-filter-view" onClick={onClose}>
                    {t(folderCount ? 'workspace.showItems' : 'workspace.showBooks', [count.toLocaleString()])}
                </button>
            </div>
        </>
    );
}

function FolderInitialMenu({ filters, onClose, t }) {
    const { selection, initials, onChange } = filters;
    const current = selection.initial || '';
    const choose = label => {
        onChange({ ...selection, initial: current === label ? '' : label });
        onClose();
    };
    return (
        <div className="folder-initial-grid" role="group" aria-label={t('workspace.initials')}>
            <button type="button" role="menuitemradio" tabIndex={-1} aria-checked={!current} onClick={() => choose('')}>
                {t('workspace.allInitials')}
            </button>
            {initials.map(({ label, count }) => (
                <button type="button" key={label} role="menuitemradio" tabIndex={-1}
                    aria-checked={current === label} title={label + ' · ' + count.toLocaleString()}
                    onClick={() => choose(label)}>
                    {label}
                </button>
            ))}
        </div>
    );
}

function FolderToolbar({
  t,
  sortKey,
  sortOrder,
  onSort,
  onToggleSortOrder,
  groupKey,
  setGroupKey,
    filters,
}) {
  const [openMenu, setOpenMenu] = useState('');
  const setMenu = menu => open => setOpenMenu(open ? menu : '');
    const hasFilters = filters.includeSubfolders || filters.filesOnly
        || filters.metadataMissingOnly || filters.selection.formats?.length || filters.selection.status
        || filters.selection.initial;

  const groupLabels = {
    none: t('menu_none'),
    folder_path: t('menu_folder'),
    ext: t('col_ext'),
    series: t('col_series'),
    author_series: `${t('col_writer')} + ${t('col_series')}`,
    title: t('col_title'),
    author: t('col_writer'),
    publisher: t('col_publisher'),
    genre: t('col_genre'),
  };
  const sortLabels = {
    name: t('col_name'),
    size: t('col_size'),
    modified: t('col_mtime'),
    ext: t('col_ext'),
    series: t('col_series'),
    title: t('col_title'),
    author: t('col_writer'),
  };

  return (
    <div className="folder-toolbar">
      <ToolbarDropdown
        buttonClassName={hasFilters ? 'active' : ''}
        className="folder-filter-control"
        icon="SlidersHorizontal"
        buttonLabel={t('folder_filter')}
        menuTitle={t('workspace.typeFilter')}
        menuClassName="folder-filter-menu"
        open={openMenu === 'filter'}
        setOpen={setMenu('filter')}
      >
        <FolderFilterMenu filters={filters} t={t} onClose={() => setOpenMenu('')} />
      </ToolbarDropdown>

      <ToolbarDropdown
        buttonClassName={groupKey !== 'none' ? 'active' : ''}
        icon="Layers"
        displayLabel={groupKey === 'none' ? undefined : groupLabels[groupKey]}
        buttonLabel={t('folder_grouped')}
        menuTitle={t('layout_group')}
        open={openMenu === 'group'}
        setOpen={setMenu('group')}
      >
        {FOLDER_GROUP_KEYS.map(key => (
          <button
            key={key}
            type="button"
            role="menuitemradio"
            tabIndex={-1}
            aria-checked={groupKey === key}
            className={`dropdown-item ${groupKey === key ? 'active' : ''}`}
            onClick={() => {
              setGroupKey(key);
              setOpenMenu('');
            }}
          >
            <span className="dropdown-item-label">{groupLabels[key]}</span>
            {groupKey === key && <UiIcon name="Check" size={15} />}
          </button>
        ))}
      </ToolbarDropdown>

      <ToolbarDropdown
        buttonClassName={sortKey !== 'name' || sortOrder !== 'asc' ? 'active' : ''}
        className="folder-sort-control"
        trailingIcon={sortOrder === 'asc' ? 'ArrowUp' : 'ArrowDown'}
        tooltip={t(sortOrder === 'asc' ? 'layout_order_asc' : 'layout_order_desc')}
        displayLabel={sortLabels[sortKey]}
        buttonLabel={t('folder_sorted')}
        menuTitle={t('layout_sort')}
        open={openMenu === 'sort'}
        setOpen={setMenu('sort')}
      >
        {FOLDER_SORT_KEYS.map(key => (
          <button
            key={key}
            type="button"
            role="menuitemradio"
            tabIndex={-1}
            aria-checked={sortKey === key}
            className={`dropdown-item ${sortKey === key ? 'active' : ''}`}
            onClick={() => {
              onSort(key, false);
              setOpenMenu('');
            }}
          >
            <span className="dropdown-item-label">{sortLabels[key]}</span>
            {sortKey === key && <UiIcon name="Check" size={15} />}
          </button>
        ))}
        <div className="dropdown-separator" role="separator" />
        <button type="button" role="menuitem" tabIndex={-1} className="dropdown-item"
            aria-description={t(sortOrder === 'asc' ? 'layout_order_asc' : 'layout_order_desc')}
            onClick={onToggleSortOrder}>
            <span className="dropdown-item-label">{t('menu_toggle_order')}</span>
            <UiIcon name={sortOrder === 'asc' ? 'ArrowUp' : 'ArrowDown'} size={15} />
        </button>
      </ToolbarDropdown>

        {(filters.initials.length > 1 || filters.selection.initial) && (
            <ToolbarDropdown
                className="folder-initial-control"
                buttonClassName={filters.selection.initial ? 'active' : ''}
                buttonLabel={t('workspace.initials')}
                displayLabel={filters.selection.initial || t('workspace.initialRange')}
                tooltip={t('workspace.initials')}
                chevron={false}
                menuTitle={t('workspace.initialTitle')}
                menuClassName="folder-initial-menu"
                menuColumns={5}
                open={openMenu === 'initials'}
                setOpen={setMenu('initials')}
            >
                <FolderInitialMenu filters={filters} t={t} onClose={() => setOpenMenu('')} />
            </ToolbarDropdown>
        )}
    </div>
  );
}

function FolderLayoutMenu({ t, savedLayouts, onEditLayout, onSaveLayout, onDeleteLayout, onApplyLayout }) {
    const [open, setOpen] = useState(false);
    const runLayoutAction = (action, ...args) => {
        setOpen(false);
        action(...args);
    };
    return (
        <ToolbarDropdown
            icon="Columns3"
            iconOnly
            className="folder-layout-control"
            tooltip={t('workspace.layoutHint')}
            buttonLabel={t('folder_layouts')}
            menuTitle={t('folder_layouts')}
            open={open}
            setOpen={setOpen}
            menuClassName="layout-menu"
        >
            <button type="button" role="menuitem" tabIndex={-1} className="dropdown-item" onClick={() => runLayoutAction(onEditLayout)}>
                <span className="dropdown-item-label">{t('menu_edit_layout')}</span>
            </button>
            <button type="button" role="menuitem" tabIndex={-1} className="dropdown-item" onClick={() => runLayoutAction(onSaveLayout)}>
                <span className="dropdown-item-label">{t('menu_save_layout')}</span>
            </button>
            {savedLayouts.length > 0 && <div className="dropdown-separator" role="separator" />}
            {savedLayouts.map(name => (
                <div key={name} className="saved-layout-row" role="none">
                    <button
                        type="button"
                        role="menuitem"
                        tabIndex={-1}
                        className="dropdown-item saved-layout-name"
                        title={name}
                        onClick={() => runLayoutAction(onApplyLayout, name)}
                    >
                        <span className="dropdown-item-label">{name}</span>
                    </button>
                    <button
                        type="button"
                        role="menuitem"
                        tabIndex={-1}
                        className="saved-layout-action"
                        title={t('layout_edit_named', [name])}
                        aria-label={t('layout_edit_named', [name])}
                        onClick={() => runLayoutAction(onEditLayout, name)}
                    >
                        <FaIcon name="pen" size={11} />
                    </button>
                    <button
                        type="button"
                        role="menuitem"
                        tabIndex={-1}
                        className="saved-layout-action saved-layout-delete"
                        title={t('layout_delete_named', [name])}
                        aria-label={t('layout_delete_named', [name])}
                        onClick={() => runLayoutAction(onDeleteLayout, name)}
                    >
                        <FaIcon name="trash" size={11} />
                    </button>
                </div>
            ))}
        </ToolbarDropdown>
    );
}

function FolderMoreMenu({
    t, collectionRoot, onEditLayout, onExportCsv, detailPosition, onMoveDetails,
    onSelectAll, hasResults, duplicateEnabled, duplicateBusy, scanBusy, onToggleDuplicates,
    onCheckMissing, checkingMissing, onRename, canRename,
}) {
    const [open, setOpen] = useState(false);
    const commands = [
        { label: t('workspace.columnsAndLayout'), icon: 'Columns3', action: onEditLayout },
        { label: t('folder_export_csv'), icon: 'Download', action: onExportCsv, hint: t('folder.toolbar.export_csv_hint') },
        !collectionRoot && {
            label: t(detailPosition === 'bottom' ? 'workspace.detailBelow' : 'workspace.detailRight'),
            icon: detailPosition === 'bottom' ? 'PanelBottom' : 'PanelRight',
            action: onMoveDetails,
        },
        { label: t('workspace.selectResults'), icon: 'SquareCheck', action: onSelectAll, disabled: !hasResults },
        !collectionRoot && {
            label: t(duplicateEnabled ? 'workspace.stopDuplicates' : 'folder_dup_check_off'),
            hint: t('folder.toolbar.duplicate_check_hint'),
            icon: 'Files',
            action: onToggleDuplicates,
            checked: duplicateEnabled,
            busy: duplicateBusy,
            disabled: scanBusy,
        },
        !collectionRoot && {
            label: t('tf_btn_check_missing'), icon: 'ScanSearch', action: onCheckMissing,
            disabled: checkingMissing || scanBusy, busy: checkingMissing,
        },
        !collectionRoot && {
            label: t('workspace.batchRename'), icon: 'FilePenLine', action: onRename,
            disabled: !canRename, hint: canRename ? undefined : t('workspace.renameFilesHint'),
        },
    ].filter(Boolean);

    return (
        <ToolbarDropdown
            icon="Ellipsis"
            iconOnly
            className="folder-more-control"
            tooltip={t('workspace.moreHint')}
            buttonLabel={t('folder.detail.more_actions')}
            buttonClassName={duplicateEnabled ? 'checked' : ''}
            busy={duplicateBusy || checkingMissing}
            open={open}
            setOpen={setOpen}
            menuClassName="folder-more-menu"
        >
            {commands.map(command => (
                <button key={command.icon} type="button" className="dropdown-item" tabIndex={-1}
                    role={command.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
                    aria-checked={command.checked} disabled={command.disabled} aria-busy={command.busy}
                    aria-description={command.hint} data-tooltip={command.hint}
                    onClick={() => {
                        setOpen(false);
                        command.action();
                    }}>
                    {command.busy
                        ? <FaIcon name="spinner" className="content-index-spinner" size={15} />
                        : <UiIcon name={command.icon} size={16} />}
                    <span className="dropdown-item-label">{command.label}</span>
                </button>
            ))}
        </ToolbarDropdown>
    );
}

export { FolderToolbar, FolderLayoutMenu, FolderMoreMenu };
