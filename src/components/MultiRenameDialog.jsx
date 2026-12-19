import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { UiIcon } from './UiIcon';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import { usePreviewRows } from '../hooks/usePreviewRows';
import { useReducedMotion } from '../hooks/useReducedMotion.js';
import { runSearchWorker } from '../utils/runSearchWorker.js';
import {
  folderNameRenamePattern,
  inferRenamePattern,
  normalPatternToRegex,
  normalReplacementToRegex,
  previewRename,
  regexPatternToNormal,
  regexReplacementToNormal,
    renameFileFolderName,
  resolveRenamePreviewConflicts,
} from '../multiRenamePolicy';
import '../styles/MultiRenameDialog.css';

function basename(filePath = '') {
  return String(filePath || '').split(/[\\/]/).pop() || '';
}

function MultiRenameDialog({ files, onExecute, onClose, t, exists, organizer = false, undoShortcut }) {
    const reducedMotion = useReducedMotion();
  const renameFiles = useMemo(() => (
    files.map(file => {
      const fullPath = file.full_path || file.path || '';
      return {
        ...file,
        name: file.name || basename(fullPath),
        path: file.path || fullPath,
        full_path: fullPath,
      };
    })
  ), [files]);
    const renameFolderName = renameFileFolderName(renameFiles[0]);
  const renameFilesSignature = useMemo(() => (
    renameFiles
        .map(file => [file.full_path || file.path, file.name || '', file.renameFolderName || '', file.displayPath || ''].join('\u001f'))
      .join('\u001e')
  ), [renameFiles]);
  const inferred = useMemo(
    () => inferRenamePattern(renameFiles.map(file => file.name || basename(file.path))),
    [renameFilesSignature],
  );
  const [oldPattern, setOldPattern] = useState(inferred.oldPattern);
  const [newPattern, setNewPattern] = useState(inferred.newPattern);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [regexMode, setRegexMode] = useState(false);
  const [folderNameMode, setFolderNameMode] = useState(false);
  const [previousNewPattern, setPreviousNewPattern] = useState(inferred.newPattern);
  const [padNumbersEnabled, setPadNumbersEnabled] = useState(false);
  const [numberDigits, setNumberDigits] = useState(3);
  const [addSequence, setAddSequence] = useState(false);
  const [sequenceStart, setSequenceStart] = useState(1);
  const [sequenceDigits, setSequenceDigits] = useState(3);
  const [sequencePosition, setSequencePosition] = useState('before');
  const [rows, setRows] = useState([]);
  const [previewing, setPreviewing] = useState(false);
  const [previewProgressVisible, setPreviewProgressVisible] = useState(false);
  const [executing, setExecuting] = useState(false);
  const [progress, setProgress] = useState(0);
    const range = usePreviewRows(rows.length, 34);
    const modal = useModalAccessibility(true, () => { if (!executing) onClose(); });
    const inFlight = useRef(false);
    const [executionError, setExecutionError] = useState('');
    const [previewError, setPreviewError] = useState('');
    const patternSnapshot = useRef(null);
    const [columnWidths, setColumnWidths] = useState(null);
  const previewGenerationRef = useRef(0);
  const existsRef = useRef(exists);
  const tableResizeRef = useRef(null);
  const newPatternInputRef = useRef(null);

  useEffect(() => {
    existsRef.current = exists;
  }, [exists]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
        newPatternInputRef.current?.focus({ preventScroll: true });
        newPatternInputRef.current?.select();
    }, 0);
    return () => window.clearTimeout(timer);
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    const generation = previewGenerationRef.current + 1;
    previewGenerationRef.current = generation;
    setPreviewError('');
    setPreviewing(true);
    setPreviewProgressVisible(false);
    const progressTimer = window.setTimeout(() => {
      if (previewGenerationRef.current === generation) setPreviewProgressVisible(true);
    }, 300);
    const timer = window.setTimeout(async () => {
        const options = {
            oldPattern, newPattern, caseSensitive, regexMode,
            padNumbers: padNumbersEnabled, numberDigits,
            addSequence, sequenceStart, sequenceDigits, sequencePosition,
        };
        try {
            const candidates = regexMode && oldPattern
                ? await runSearchWorker({
                    files: renameFiles.map(({ name, full_path, displayPath }) => ({ name, full_path, displayPath })),
                    options,
                }, {
                    signal: controller.signal,
                    createWorker: () => new Worker(new URL('../workers/renamePreviewWorker.js', import.meta.url), { type: 'module' }),
                })
                : renameFiles.map((file, index) => previewRename(file, options, index));
            const previews = await resolveRenamePreviewConflicts(
                candidates,
                existsRef.current || (targetPath => window.electronAPI?.exists?.(targetPath)),
                controller.signal,
            );
            if (controller.signal.aborted) return;
            setRows(previews.map(row => row.status === 'ok' && row.oldName === row.newName
                ? { ...row, status: 'unchanged' } : row));
        } catch (error) {
            if (controller.signal.aborted) return;
            setRows([]);
            setPreviewError(error.code || 'search_failed');
        } finally {
            window.clearTimeout(progressTimer);
            if (previewGenerationRef.current === generation && !controller.signal.aborted) {
                setPreviewing(false);
                setPreviewProgressVisible(false);
            }
        }
    }, 100);
    return () => {
      controller.abort();
      window.clearTimeout(timer);
      window.clearTimeout(progressTimer);
    };
  }, [
    addSequence,
    caseSensitive,
    newPattern,
    numberDigits,
    oldPattern,
    padNumbersEnabled,
    renameFilesSignature,
    regexMode,
    sequenceDigits,
    sequencePosition,
    sequenceStart,
  ]);

    const toggleRegexMode = checked => {
        const before = { oldPattern, newPattern, previousNewPattern };
        const saved = patternSnapshot.current;
        const converted = checked ? normalPatternToRegex(oldPattern) : null;
        const convertReplacement = value => checked
            ? normalReplacementToRegex(value, converted.variables) : regexReplacementToNormal(value);
        const after = {
            oldPattern: checked ? converted.source : regexPatternToNormal(oldPattern),
            newPattern: convertReplacement(newPattern),
            previousNewPattern: convertReplacement(previousNewPattern),
        };
        // Restore unedited fields exactly. Arbitrary regex syntax cannot be converted losslessly.
        if (saved && saved.mode === checked) {
            for (const key of Object.keys(before)) {
                if (before[key] === saved.after[key]) after[key] = saved.before[key];
            }
        }
        patternSnapshot.current = { mode: regexMode, before, after };
        setOldPattern(after.oldPattern);
        setNewPattern(after.newPattern);
        setPreviousNewPattern(after.previousNewPattern);
        setRegexMode(checked);
    };

  const toggleFolderNameMode = checked => {
    if (checked) {
        if (!renameFolderName) return;
      setPreviousNewPattern(newPattern);
        setNewPattern(folderNameRenamePattern(newPattern, renameFolderName, regexMode));
    } else {
      setNewPattern(previousNewPattern);
    }
    setFolderNameMode(checked);
  };

    const targets = useMemo(() => rows.filter(row => row.status === 'ok' && row.oldName !== row.newName), [rows]);
    const canExecute = !executing && !previewing && targets.length > 0;

    const execute = async () => {
        if (!canExecute || inFlight.current) return;
        inFlight.current = true;
        setExecutionError('');
        setExecuting(true);
        setProgress(10);
        try {
            const result = await onExecute(targets);
            setProgress(100);
            if ((result?.errors?.length || 0) === 0 && result?.successCount > 0) onClose();
        } catch (error) {
            setExecutionError(error.message || t('msg_failed'));
        } finally {
            setExecuting(false);
            inFlight.current = false;
        }
    };

  const handleNewPatternKeyDown = event => {
    if (event.key !== 'Enter' || event.nativeEvent?.isComposing) return;
    event.preventDefault();
    execute();
  };

  const statusText = status => ({
    ok: t('tf_status_ok'),
    conflict: t('tf_status_conflict'),
    unchanged: t('workspace.unchanged'),
    error: t('tf_status_invalid'),
    invalid: t('tf_status_invalid'),
  })[status] || status;

    const applyPreset = preset => {
        patternSnapshot.current = null;
        const swap = preset === 'swap';
        setOldPattern(swap ? '%1 %2' : inferred.oldPattern);
        setNewPattern(swap ? '%2 %1' : inferred.newPattern);
        setPreviousNewPattern(inferred.newPattern);
        setCaseSensitive(false);
        setRegexMode(false);
        setFolderNameMode(false);
        setPadNumbersEnabled(false);
        setNumberDigits(3);
        setAddSequence(preset === 'prefix');
        setSequenceStart(1);
        setSequenceDigits(preset === 'prefix' ? 2 : 3);
        setSequencePosition('before');
    };

    const tableWidth = columnWidths?.reduce((total, width) => total + width, 0);
    const previewColumnLabels = [t('tf_col_old_name'), t('tf_col_new_name'), t('tf_col_status'), t('tf_col_path')];
    const measuredWidths = header => Array.from(header.closest('tr').cells, cell => cell.getBoundingClientRect().width);

  const measureColumnTextWidth = useCallback((text) => {
    const canvas = measureColumnTextWidth.canvas || document.createElement('canvas');
    measureColumnTextWidth.canvas = canvas;
    const context = canvas.getContext('2d');
    context.font = '800 12px sans-serif';
    return Math.ceil(context.measureText(String(text || '')).width);
  }, []);

  const autoResizeColumn = useCallback((columnIndex, header) => {
    const values = rows.map(row => ([
      row.oldName,
      row.newName,
      statusText(row.status),
        row.displayPath,
    ][columnIndex]));
    const maxTextWidth = [previewColumnLabels[columnIndex], ...values]
      .reduce((max, value) => Math.max(max, measureColumnTextWidth(value)), 0);
    const nextWidth = Math.min(Math.max(maxTextWidth + 28, 60), 720);
    const measured = measuredWidths(header);
    setColumnWidths(measured.map((width, index) => (
      index === columnIndex ? nextWidth : width
    )));
  }, [measureColumnTextWidth, previewColumnLabels, rows, statusText]);

  const startColumnResize = (event, columnIndex) => {
    event.preventDefault();
    event.stopPropagation();
    const widths = measuredWidths(event.currentTarget);
    setColumnWidths(widths);
    tableResizeRef.current = {
      columnIndex,
      startX: event.clientX,
      startWidth: widths[columnIndex],
    };
    document.body.classList.add('multi-rename-resizing');
  };

  useEffect(() => {
    const handleMouseMove = event => {
      const state = tableResizeRef.current;
      if (!state) return;
      event.preventDefault();
      const delta = event.clientX - state.startX;
      setColumnWidths(widths => widths.map((width, index) => (
        index === state.columnIndex ? Math.max(60, state.startWidth + delta) : width
      )));
    };
    const handleMouseUp = () => {
      tableResizeRef.current = null;
      document.body.classList.remove('multi-rename-resizing');
    };
    window.addEventListener('mousemove', handleMouseMove);
    window.addEventListener('mouseup', handleMouseUp);
    return () => {
      document.body.classList.remove('multi-rename-resizing');
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', handleMouseUp);
    };
  }, []);

  const renderResizeHeader = (label, columnIndex, className = '') => (
    <th className={className}>
      <span>{label}</span>
      <span
        className="multi-rename-column-resizer"
        onMouseDown={event => startColumnResize(event, columnIndex)}
        onDoubleClick={event => {
          event.preventDefault();
          event.stopPropagation();
          autoResizeColumn(columnIndex, event.currentTarget);
        }}
        title={t('column_resize')}
      />
    </th>
  );

    const title = t(files.length > 1 ? 'tf_rename_title' : 'tf_menu_rename_multi');
    const errors = useMemo(() => rows.reduce((count, row) =>
        count + Number(row.status !== 'ok' && row.status !== 'unchanged'), 0), [rows]);
    const rulesHint = t(regexMode ? 'workspace.renameRegexHint' : 'workspace.renamePatternHint');
    const previewHint = organizer ? t('workspace.renameOutputHint') : t('workspace.renameUndoHint', [undoShortcut]);

    return (
        <div className="folder-dialog-backdrop multi-rename-backdrop" onMouseDown={executing ? undefined : onClose}>
            <div className="multi-rename-launch-dialog" ref={modal} role="dialog" aria-modal="true"
                aria-label={title} onMouseDown={event => event.stopPropagation()}>
                <header className="multi-rename-titlebar">
                    <h2>{title}</h2>
                    <button type="button" className="ui-icon-button" aria-label={t('btn_close')} onClick={onClose} disabled={executing}>
                        <UiIcon name="X" size={16} />
                    </button>
                </header>
                <div className="multi-rename-body">
                    <fieldset className="multi-rename-rules" disabled={executing} aria-label={t('tf_rename_mode')}>
                        {!organizer && (
                            <div className="multi-rename-presets">
                                <button type="button" onClick={() => applyPreset('prefix')}>{t('workspace.renamePrefix')}</button>
                                <button type="button" onClick={() => applyPreset('swap')}>{t('workspace.renameSwap')}</button>
                                <button type="button" onClick={() => applyPreset('reset')}>
                                    <UiIcon name="RotateCcw" size={14} />{t('workspace.renameReset')}
                                </button>
                            </div>
                        )}
                        <div className="multi-rename-patterns">
                            <label>
                                {t('tf_old_format')}
                                <input value={oldPattern} spellCheck={false} onChange={event => setOldPattern(event.target.value)} />
                            </label>
                            <label>
                                {t('tf_new_format')}
                                <input ref={newPatternInputRef} data-initial-focus="" value={newPattern} spellCheck={false}
                                    onChange={event => setNewPattern(event.target.value)} onKeyDown={handleNewPatternKeyDown} />
                            </label>
                        </div>
                        {previewError
                            ? <p role="alert" className="rename-error">{t('tools.text_cleaner.' + previewError)}</p>
                            : <p>{rulesHint}</p>}
                        <div className="multi-rename-options multi-rename-options-primary">
                            <label><input type="checkbox" checked={caseSensitive} onChange={event => setCaseSensitive(event.target.checked)} />{t('tf_case_sensitive')}</label>
                            <label><input type="checkbox" checked={regexMode} onChange={event => toggleRegexMode(event.target.checked)} />{t('tf_use_regex')}</label>
                            <label><input type="checkbox" checked={folderNameMode} disabled={!renameFolderName} onChange={event => toggleFolderNameMode(event.target.checked)} />{t('tf_use_folder_name')}</label>
                            <div className="multi-rename-padding">
                                <label><input type="checkbox" checked={padNumbersEnabled} onChange={event => setPadNumbersEnabled(event.target.checked)} />{t('tf_use_padding')}</label>
                                <input type="number" aria-label={t('tf_use_padding')} min="1" max="4" value={numberDigits}
                                    disabled={!padNumbersEnabled} onChange={event => setNumberDigits(Number(event.target.value))} />
                            </div>
                        </div>
                        <div className="multi-rename-options multi-rename-options-sequence">
                            <label>
                                <input type="checkbox" checked={addSequence} onChange={event => setAddSequence(event.target.checked)} />
                                {t('tf_rule_numbering')}
                            </label>
                            <label>
                                {t('tf_num_start')}
                                <input type="number" min="0" max="99999" value={sequenceStart} disabled={!addSequence}
                                    onChange={event => setSequenceStart(Number(event.target.value))} />
                            </label>
                            <label>
                                {t('tf_num_digits')}
                                <input type="number" min="1" max="10" value={sequenceDigits} disabled={!addSequence}
                                    onChange={event => setSequenceDigits(Number(event.target.value))} />
                            </label>
                            <label>
                                {t('tf_num_pos')}
                                <select value={sequencePosition} disabled={!addSequence} onChange={event => setSequencePosition(event.target.value)}>
                                    <option value="before">{t('tf_pos_front')}</option>
                                    <option value="after">{t('tf_pos_back')}</option>
                                </select>
                            </label>
                        </div>
                    </fieldset>
                    <section className="multi-rename-results" aria-busy={previewing}>
                        <div className="multi-rename-summary">
                            <h3>{t('workspace.renamePreview')}</h3>
                            <span className="rename-count" role="status"
                                aria-label={t('workspace.renameCounts', [rows.length, targets.length, rows.length - targets.length])}>
                                {t('workspace.renameTotal', [renameFiles.length.toLocaleString()])}{' '}
                                <strong>{t('workspace.renameChanges', [targets.length.toLocaleString()])}</strong>
                                {errors > 0 && <span className="rename-error"> · {t('workspace.renameIssues', [errors.toLocaleString()])}</span>}
                            </span>
                        </div>
                        <div className="multi-rename-preview" {...range.viewportProps} aria-label={t('workspace.renamePreview')} role="region">
                            <table aria-rowcount={rows.length + 1} style={{ width: tableWidth }}>
                                <colgroup>
                                    {previewColumnLabels.map((label, index) => <col key={index} style={{ width: columnWidths?.[index] }} />)}
                                </colgroup>
                                <thead>
                                    <tr>
                                        {renderResizeHeader(previewColumnLabels[0], 0)}
                                        {renderResizeHeader(previewColumnLabels[1], 1)}
                                        {renderResizeHeader(previewColumnLabels[2], 2, 'multi-rename-status-column')}
                                        {renderResizeHeader(previewColumnLabels[3], 3)}
                                    </tr>
                                </thead>
                                <tbody>
                                    {range.before > 0 && <tr aria-hidden="true"><td colSpan={4} style={{ height: range.before }} /></tr>}
                                    {rows.slice(range.start, range.end).map((row, index) => (
                                        <tr key={row.path} data-preview-row aria-rowindex={range.start + index + 2} className={`rename-status-${row.status}`}>
                                            <td title={row.oldName}>{row.oldName}</td>
                                            <td className={row.oldName !== row.newName ? 'rename-new-name-changed' : ''} title={row.newName}>{row.newName}</td>
                                            <td className="multi-rename-status-column" title={row.error || statusText(row.status)}>
                                                <span>{statusText(row.status)}</span>
                                            </td>
                                            <td title={row.displayPath}>{row.displayPath}</td>
                                        </tr>
                                    ))}
                                    {range.after > 0 && <tr aria-hidden="true"><td colSpan={4} style={{ height: range.after }} /></tr>}
                                </tbody>
                            </table>
                        </div>
                        <p><UiIcon name="Info" size={14} />{previewHint}</p>
                        {(previewProgressVisible || executing) && (
                            <div className="multi-rename-progress" role="status">
                                {(executing || !reducedMotion) && <progress max="100" value={executing ? progress : undefined} />}
                                <span>{executing ? `${progress}%` : t('tf_preview_updating')}</span>
                            </div>
                        )}
                    </section>
                </div>
                <footer className="multi-rename-footer">
                    {executionError && <span role="alert" className="rename-error">{executionError}</span>}
                    <button type="button" className="ui-button multi-rename-cancel" disabled={executing} onClick={onClose}>{t('btn_cancel')}</button>
                    <button type="button" className="ui-button is-primary" disabled={!canExecute} onClick={execute}>{t('btn_ok')}</button>
                </footer>
            </div>
        </div>
    );
}

export { MultiRenameDialog };
export default MultiRenameDialog;
