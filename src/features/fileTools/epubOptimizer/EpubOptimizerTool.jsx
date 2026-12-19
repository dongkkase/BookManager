import React, { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useToolHeading } from '../../../components/ToolHeading';
import { ToolArtwork, useToolArtwork } from '../../../components/ToolArtwork';
import { UiIcon } from '../../../components/UiIcon';
import { TaskTableRows } from '../../../components/TaskTableRows';
import { useTaskViewport } from '../../../hooks/useTaskViewport';
import { FileDropHoverOverlay } from '../../../components/FileDropHoverOverlay';
import { ResultLogDialog } from '../../../components/ResultLogDialog';
import { droppedPathsFromDataTransfer, isFilePathDrag, normalizeDroppedPaths } from '../../../appShell';
import { createToolbarState, emitToolbarState } from '../../../toolbarState';
import { emitStatusState } from '../../../statusState';
import { resolveFileDropMode } from '../../../dropPolicy';
import { shouldPlayCompletionSound } from '../../../completionSoundPolicy';
import { collectCoverEditorFolderPaths } from '../coverEditor/coverEditorFolderPaths';
import { normalizeSettings, resourceSettings, resourceRemovalSelected } from '../../../../electron/epubOptimizer/model.js';
import { SizeComparison, OptimizationSummary } from './OptimizationSummary';
import { optimizerText, optimizerError } from './labels';
import { checkedEstimate, createBookEstimator, copyGeneralSettings, createFile, createResultLog, fileName, filterResources, formatBytes, isCancelled, isEpub, presetSettings, resourcePageSize, resourceProcessing, sortResources } from './state';
import dragDropImage from '../../../images/draganddrop.png';
import '../../../styles/RenamerTab.css';
import '../../../styles/CoverEditorDialog.css';
import './epubOptimizer.css';

const newOperationId = () => `epub-optimizer-${crypto.randomUUID()}`;
const resourceKindKey = { image: 'imageResources', font: 'fontResources', text: 'textResources', audio: 'audioResources', other: 'otherResources' };
const resourceIcons = { image: 'ImageOutline', font: 'Type', text: 'FileText', audio: 'AudioLines', other: 'File' };
const removalOptions = [
    { kind: 'font', setting: 'removeUnusedFonts' },
    { kind: 'image', setting: 'removeUnusedImages' },
    { kind: 'audio', setting: 'removeUnusedAudio' },
];

function NumberSetting({ value, onChange, label, min, max, allowZero = false, disabled = false, describedBy }) {
    const [draft, setDraft] = useState(String(value));
    useEffect(() => setDraft(String(value)), [value]);
    return <input className="epub-optimizer-number" type="number" value={draft} min={allowZero ? 0 : min} max={max} step="1" disabled={disabled}
        aria-label={label} aria-describedby={describedBy} title={label} onChange={event => {
            const next = event.target.value;
            setDraft(next);
            const number = Number(next);
            if (next !== '' && Number.isInteger(number) && ((allowZero && number === 0) || (number >= min && number <= max))) onChange(number);
        }} onBlur={() => setDraft(String(value))} />;
}

function ResourcePanel({ file, text, disabled, updateResource, resetResources, enableManual, filter, setFilter, page, setPage }) {
    const [query, setQuery] = useState('');
    const [order, setOrder] = useState('size');
    const tableRef = useRef(null);
    const resourceId = useId();
    const ordered = useMemo(() => sortResources(file.analysis.resources, order), [file.analysis, order]);
    const plan = filter === 'convert' || filter === 'remove' ? file.settings : undefined;
    const resources = useMemo(() => filter === 'all' && !query ? ordered : filterResources(ordered, filter, query, plan, file.analysis),
        [file.analysis, ordered, filter, query, plan]);
    const pageCount = Math.max(1, Math.ceil(resources.length / resourcePageSize));
    const currentPage = Math.min(page, pageCount - 1);
    const manual = file.settings.mode === 'manual';
    const filtered = filter !== 'all' || Boolean(query);
    const planKeys = { remove: 'removalPlanned', image: 'imagePlanned', font: 'fontPlanned', recompress: 'recompressPlanned', keep: 'contentsPreserved', structure: 'structurePlanned' };
    useEffect(() => { if (tableRef.current) tableRef.current.scrollTop = 0; }, [filter, query, order, currentPage]);
    return <section className="epub-optimizer-panel epub-optimizer-resources" data-manual={manual} aria-label={text('resources')}>
        <div className="epub-optimizer-resource-toolbar">
            <div className="epub-optimizer-resource-heading">
                <h3>{text('resources')}</h3>
                <span className="epub-optimizer-resource-count" role="status">{text('resourceShowing', { shown: resources.length, total: file.analysis.resources.length })}</span>
            </div>
            <div className="epub-optimizer-resource-filters">
                <label className="epub-optimizer-search">
                    <UiIcon name="Search" size={15} />
                    <input type="search" value={query} placeholder={text('resourceSearch')} aria-label={text('resourceSearch')}
                        onChange={event => { setQuery(event.target.value); setPage(0); }} disabled={disabled} />
                </label>
                <select value={filter} aria-label={text('resourceFilter')} onChange={event => { setFilter(event.target.value); setPage(0); }} disabled={disabled}>
                    <option value="all">{text('allResources')}</option>
                    <option value="convert">{text('convertingResources')}</option>
                    <option value="remove">{text('removingResources')}</option>
                    <option value="unused">{text('unusedResources')}</option>
                    {Object.entries(resourceKindKey).map(([kind, key]) => <option key={kind} value={kind}>{text(key)}</option>)}
                </select>
                <select value={order} aria-label={text('resourceSort')} onChange={event => { setOrder(event.target.value); setPage(0); }} disabled={disabled}>
                    <option value="size">{text('sortSize')}</option>
                    <option value="name">{text('sortName')}</option>
                    <option value="archive">{text('sortArchive')}</option>
                </select>
                {filtered && <button type="button" className="ui-icon-button epub-optimizer-action" data-tooltip={text('resetResourceFilters')}
                    onClick={() => { setFilter('all'); setQuery(''); setPage(0); }} disabled={disabled}>
                    <UiIcon name="RotateCcw" /><span className="epub-optimizer-sr-only">{text('resetResourceFilters')}</span>
                </button>}
            </div>
            {manual ? <button type="button" className="ui-button epub-optimizer-action" data-tooltip={text('resetResourcesHint')} onClick={resetResources}
                disabled={disabled || !Object.keys(file.settings.resources || {}).length}><UiIcon name="RotateCcw" size={14} />{text('resourceReset')}</button>
                : <button type="button" className="ui-button epub-optimizer-action" data-tooltip={text('automaticResourcesHint')} onClick={enableManual} disabled={disabled}>
                    <UiIcon name="Settings2" size={15} />{text('manual')}
                </button>}
        </div>
        <div ref={tableRef} className="epub-optimizer-resource-table" tabIndex={0} aria-label={text('resources')}>
            <table>
                <caption className="epub-optimizer-sr-only">{text('resourceSizeHint')}</caption>
                <thead><tr>
                    <th scope="col" className="epub-optimizer-resource-name">{text('resourceName')}</th>
                    <th scope="col" className="epub-optimizer-resource-size" title={text('resourceStoredSizeHint')}>{text('resourceStoredSize')}</th>
                    <th scope="col" className="epub-optimizer-resource-size" title={text('resourceUnpackedSizeHint')}>{text('resourceUnpackedSize')}</th>
                    <th scope="col" className="epub-optimizer-resource-options">{text(manual ? 'manual' : 'resourceColumnPlan')}</th>
                </tr></thead>
                <tbody>{resources.slice(currentPage * resourcePageSize, (currentPage + 1) * resourcePageSize).map(resource => {
                    const options = resourceSettings(resource, file.settings, file.analysis);
                    const removing = resourceRemovalSelected(resource, file.settings);
                    const removable = resource.canRemove === true && !resource.isCover && !resource.encrypted && !resource.name.startsWith('META-INF/');
                    const categoryEnabled = resource.kind === 'image' ? file.settings.images : resource.kind === 'font' ? file.settings.fonts : false;
                    const coverExcluded = resource.isCover && file.settings.excludeCover;
                    const transformableKind = resource.kind === 'image' || resource.kind === 'font';
                    const reason = resource.encrypted ? text('protectedEncryptedHint') : resource.reason ? text(resource.reason) || text('conversionUnavailable')
                        : transformableKind && !resource.canOptimize ? text('conversionUnavailable')
                        : coverExcluded ? text('excludedCoverHint')
                        : transformableKind && !categoryEnabled ? text(resource.kind === 'image' ? 'imageDisabledReason' : 'fontDisabledReason')
                        : manual && file.settings.resources?.[resource.name]?.enabled === false ? text('resourceExcludedHint') : '';
                    const processing = resourceProcessing(resource, file.settings, file.analysis);
                    const usageHint = resource.isCover ? 'protectedCoverHint' : resource.encrypted ? 'protectedEncryptedHint'
                        : resource.name.startsWith('META-INF/') || resource.name === 'mimetype' ? 'protectedStructureHint'
                        : resource.usage === 'protected' ? 'protectedKindHint' : resource.usage === 'referenced' ? 'referencedHint'
                        : resource.usage === 'unused' ? 'unusedHint' : 'unknownUsageHint';
                    const conversionLabel = text(resource.kind === 'image' ? 'imageConversion' : 'fontConversion');
                    const metadata = [text(resourceKindKey[resource.kind] || 'otherResources'),
                        resource.width && resource.height ? `${resource.width} × ${resource.height} px` : '',
                        resource.isCover ? text('cover') : ''].filter(Boolean).join(' · ');
                    const showImageInputs = manual && !removing && resource.kind === 'image' && resource.canOptimize;
                    return <tr key={resource.name} data-resource={resource.name} className={removing ? 'epub-optimizer-removing' : undefined}>
                        <td><div className="epub-optimizer-resource-label">
                            <UiIcon name={resourceIcons[resource.kind] || 'File'} size={16} />
                            <div><strong title={resource.name}>{fileName(resource.name) || resource.name}</strong>
                                <small className="epub-optimizer-resource-metadata">
                                    <span className="epub-optimizer-resource-details" title={metadata}>{metadata}</span>
                                    <span className="epub-optimizer-resource-usage" title={text(usageHint)}>{text(`usage_${resource.usage || 'unknown'}`)}</span>
                                </small>
                            </div>
                        </div></td>
                        <td className="epub-optimizer-resource-bytes">{formatBytes(resource.compressedSize)}</td>
                        <td className="epub-optimizer-resource-bytes">{formatBytes(resource.originalSize)}</td>
                        <td><div className="epub-optimizer-resource-actions">
                            <div className="epub-optimizer-resource-primary">
                                {(!manual || (processing !== 'image' && processing !== 'font')) && <span className={`epub-optimizer-resource-plan is-${processing}`}
                                    title={processing === 'structure' ? text('structureHint') : text(planKeys[processing])}>{text(planKeys[processing])}</span>}
                                {manual && transformableKind && <label className="epub-optimizer-toggle" data-tooltip={reason || text('resourceConversionHint')}>
                                    <input type="checkbox" checked={options.enabled} aria-label={text('resourceConversionLabel', { name: resource.name, kind: conversionLabel })}
                                        disabled={disabled || !resource.canOptimize || !categoryEnabled || coverExcluded || removing}
                                        onChange={event => updateResource(resource.name, { enabled: event.target.checked })} />{conversionLabel}
                                </label>}
                                {manual && removable && <label className="epub-optimizer-toggle epub-optimizer-remove-resource">
                                    <input type="checkbox" checked={removing} aria-label={text('removeResource', { name: resource.name })} disabled={disabled}
                                        onChange={event => updateResource(resource.name, { remove: event.target.checked })} />{text('removeUnusedResource')}
                                </label>}
                                {manual && file.settings.resources?.[resource.name] && <button type="button" className="ui-icon-button epub-optimizer-action epub-optimizer-resource-reset" data-tooltip={text('inheritHint')} aria-label={`${resource.name} · ${text('inherit')}`}
                                    onClick={() => updateResource(resource.name, null)} disabled={disabled}><UiIcon name="RotateCcw" size={14} /></button>}
                            </div>
                            {showImageInputs && <div className="epub-optimizer-resource-inputs">
                                {resource.mediaType === 'image/jpeg' && <label>{text('jpegQuality')}
                                    <NumberSetting value={options.quality} min={40} max={100} label={`${resource.name} · ${text('jpegQuality')}`}
                                        onChange={quality => updateResource(resource.name, { quality })} disabled={disabled || !options.enabled} />
                                </label>}
                                <label data-tooltip={text('dimensionHint')}>{text('resourceEdge')}
                                    <NumberSetting value={options.maxDimension} min={256} max={8192} allowZero label={`${resource.name} · ${text('maxDimension')}`}
                                        describedBy={`${resourceId}-dimension-hint`} onChange={maxDimension => updateResource(resource.name, { maxDimension })} disabled={disabled || !options.enabled} />
                                    <span>{text('pixels')}</span>
                                </label>
                            </div>}
                            {!removing && reason && <small className={showImageInputs ? 'epub-optimizer-sr-only' : 'epub-optimizer-resource-reason'} title={reason}>{reason}</small>}
                        </div></td>
                    </tr>;
                })}</tbody>
            </table>
            {!resources.length && <p className="epub-optimizer-no-resources" role="status">
                <UiIcon name="SearchX" size={22} />{text(filtered ? 'resourceNoResults' : 'noResources')}
            </p>}
        </div>
        {manual && <span id={`${resourceId}-dimension-hint`} hidden>{text('dimensionHint')}</span>}
        <div className="epub-optimizer-pagination">
            <span className="epub-optimizer-processing-note">
                <UiIcon name="Info" size={14} />{text(manual ? 'manualResourcesHint' : 'resourceProcessingHint')}
            </span>
            <span className="epub-optimizer-resource-range">{resources.length ? text('resourceRange', { start: currentPage * resourcePageSize + 1, end: Math.min((currentPage + 1) * resourcePageSize, resources.length), total: resources.length }) : text('resourceCount', { count: 0 })}</span>
            {pageCount > 1 && <>
                <span>{text('resourcePage', { page: currentPage + 1, pages: pageCount })}</span>
                <button type="button" className="ui-button epub-optimizer-action" disabled={disabled || currentPage === 0} onClick={() => setPage(currentPage - 1)}><UiIcon name="ChevronLeft" size={14} />{text('previous')}</button>
                <button type="button" className="ui-button epub-optimizer-action" disabled={disabled || currentPage >= pageCount - 1} onClick={() => setPage(currentPage + 1)}>{text('next')}<UiIcon name="ChevronRight" size={14} /></button>
            </>}
        </div>
    </section>;
}

function OptionToggle({ label, hint, checked, onChange }) {
    const id = useId();
    return <label className="epub-optimizer-toggle" data-tooltip={hint}>
        <input type="checkbox" aria-label={label} aria-describedby={id} checked={checked} onChange={event => onChange(event.target.checked)} />
        {label}
        <UiIcon name="CircleHelp" size={14} />
        <span className="cover-editor-note" id={id} hidden>{hint}</span>
    </label>;
}

const presets = ['balanced', 'compact', 'lossless'].map(key => ({ key, settings: presetSettings(key) }));

function OptimizationSettings({ file, text, disabled, updateSettings, canCopy, copySettings }) {
    const modeId = useId();
    const { settings, analysis } = file;
    const removalGroups = useMemo(() => {
        const unused = filterResources(analysis.resources, 'unused', '');
        return removalOptions.map(({ kind, setting }) => {
            const candidates = unused.filter(resource => resource.kind === kind);
            const size = candidates.reduce((sum, resource) => sum + (Number(resource.compressedSize) || 0), 0);
            return { kind, setting, candidates, size };
        });
    }, [analysis]);
    const manual = settings.mode === 'manual';
    const fixedSize = !manual && analysis.fixedLayout;
    const hasOverrides = Object.keys(settings.resources).length > 0;
    const presetActive = preset => !hasOverrides && Object.entries(preset).every(([key, value]) =>
        key === 'mode' || key === 'resources' || settings[key] === value);
    return <section className="epub-optimizer-panel epub-optimizer-general-settings" aria-label={text('settings')}>
        <div className="epub-optimizer-settings-header">
            <h3><UiIcon name="SlidersHorizontal" />{text('settings')}</h3>
            <button type="button" className="ui-icon-button epub-optimizer-action" aria-label={text('resetSettings')} data-tooltip={text('resetSettings')}
                disabled={disabled} onClick={() => updateSettings(presetSettings('balanced'))}><UiIcon name="RotateCcw" /></button>
        </div>
        <div className="epub-optimizer-settings-content">
            <fieldset className="epub-optimizer-mode-settings" disabled={disabled}>
                <legend className="epub-optimizer-sr-only">{text('optimizationMode')}</legend>
                <div className="cover-editor-modes">
                    {['auto', 'manual'].map(mode => <label key={mode} data-tooltip={text(mode === 'auto' ? 'automaticHint' : 'manualHint')}>
                        <input type="radio" name={modeId} value={mode} checked={settings.mode === mode} onChange={() => updateSettings({ mode })} />
                        {text(mode === 'auto' ? 'automatic' : 'manual')}
                    </label>)}
                </div>
            </fieldset>
            <div className="epub-optimizer-presets" role="group" aria-label={text('presets')}>
                {presets.map(({ key, settings: preset }) => <button type="button" className="ui-button epub-optimizer-action" key={key} disabled={disabled}
                    aria-pressed={presetActive(preset)} data-tooltip={`${text(`${key}Hint`)} ${text('presetHint')}`}
                    onClick={() => updateSettings({ ...preset, mode: settings.mode })}>
                    {key === 'lossless' && <UiIcon name="ImageOutline" size={14} />}{text(key)}
                </button>)}
            </div>
            <p className="epub-optimizer-preset-note" data-modified={hasOverrides || removalOptions.some(({ setting }) => settings[setting])}>
                <UiIcon name="Info" size={14} />{text('presetHint')}
            </p>
            <fieldset className="epub-optimizer-options" disabled={disabled}>
                <legend className="epub-optimizer-sr-only">{text('automatic')}</legend>
                <div className="epub-optimizer-image-option">
                    <OptionToggle label={text('images')} checked={settings.images} hint={text(settings.images ? 'imageHint' : 'imagesOffHint')}
                        onChange={images => updateSettings({ images })} />
                    <fieldset className="epub-optimizer-image-controls" disabled={!settings.images}>
                        <legend className="epub-optimizer-sr-only">{text('images')}</legend>
                        <label data-tooltip={text('qualityHint')}>{text('jpegQuality')}
                            <input type="range" min="40" max="100" step="1" value={settings.jpegQuality} aria-label={text('jpegQuality')}
                                onChange={event => updateSettings({ jpegQuality: Number(event.target.value) })} />
                            <output>{settings.jpegQuality}%</output>
                        </label>
                        <label data-tooltip={text(fixedSize ? 'FIXED_LAYOUT' : 'dimensionHint')}>{text('maxDimension')}
                            <span className="epub-optimizer-dimension-input">
                                <small id={`${modeId}-dimension-hint`}>{text('originalDimension')}</small>
                                <NumberSetting value={fixedSize ? 0 : settings.maxDimension} min={256} max={8192} allowZero label={text('maxDimension')}
                                    describedBy={`${modeId}-dimension-hint`} disabled={fixedSize} onChange={maxDimension => updateSettings({ maxDimension })} />
                                <span>{text('pixels')}</span>
                            </span>
                        </label>
                        <label className="epub-optimizer-toggle" data-tooltip={text('excludeCoverHint')}>
                            <input type="checkbox" checked={settings.excludeCover} onChange={event => updateSettings({ excludeCover: event.target.checked })} />
                            {text('excludeCover')}
                        </label>
                    </fieldset>
                </div>
                <div className="epub-optimizer-font-option">
                    <OptionToggle label={text('fonts')} checked={settings.fonts} hint={text(settings.fonts ? 'fontHint' : 'fontOffHint')}
                        onChange={fonts => updateSettings({ fonts })} />
                </div>
                <div className="epub-optimizer-zip-option">
                    <OptionToggle label={text('recompress')} checked={settings.recompress} hint={text(settings.recompress ? 'zipHint' : 'zipOffHint')}
                        onChange={recompress => updateSettings({ recompress })} />
                </div>
                <div className="epub-optimizer-removal-categories" role="group" aria-label={text('removeUnused')}>
                    {removalGroups.map(({ kind, setting, candidates, size }) => {
                        const selected = candidates.filter(resource => resourceRemovalSelected(resource, settings));
                        const selectedSize = selected.reduce((sum, resource) => sum + (Number(resource.compressedSize) || 0), 0);
                        return <div key={kind} data-kind={kind}>
                            <label className="epub-optimizer-toggle" data-tooltip={text('removeUnusedHint')}>
                                <input type="checkbox" checked={settings[setting]} disabled={!candidates.length} aria-label={text(setting)}
                                    onChange={event => updateSettings({ [setting]: event.target.checked })} />{text(setting)}
                            </label>
                            <div className="epub-optimizer-removal-summary">
                                <span>{candidates.length ? text('removalCandidates', { count: candidates.length, size: formatBytes(size) }) : text('noRemovalCandidates')}</span>
                                {candidates.length > 0 && <span className={`epub-optimizer-removal-plan${selected.length ? ' has-selection' : ''}`}>
                                    {text('removalPlannedSummary', { count: selected.length, size: formatBytes(selectedSize) })}
                                </span>}
                            </div>
                        </div>;
                    })}
                </div>
                {manual && <p className="epub-optimizer-setting-note">{text('manualRemovalHint')}</p>}
            </fieldset>
        </div>
        <div className="epub-optimizer-copy" data-tooltip={!canCopy ? text('copyTargetHint') : undefined}>
            <button type="button" className="ui-button epub-optimizer-action" disabled={disabled || !canCopy} data-tooltip={canCopy ? text('copyHint') : undefined} onClick={copySettings}>
                <UiIcon name="CopyOutline" />{text('copySettings')}
            </button>
        </div>
    </section>;
}

function SelectedWorkspace({ file, estimate, text, disabled, updateSettings, updateResource, copySettings, canCopy, inspectAgain }) {
    if (file.error) return <section className="epub-optimizer-panel epub-optimizer-inspection-error" aria-label={text('currentFile')}>
        <UiIcon name="AlertTriangle" size={28} />
        <h3 title={file.path}>{file.name}</h3><p role="alert">{file.error}</p>
        <button type="button" className="ui-button epub-optimizer-action" onClick={inspectAgain} disabled={disabled}><UiIcon name="RefreshCw" />{text('recheck')}</button>
    </section>;
    if (!file.analysis) return null;
    return <section className="epub-optimizer-work-area" aria-label={text('currentFile')}>
        <OptimizationSettings file={file} text={text} disabled={disabled} updateSettings={updateSettings} canCopy={canCopy} copySettings={copySettings} />
        <BookResources key={file.path} file={file} estimate={estimate} text={text} disabled={disabled} inspectAgain={inspectAgain}
            updateResource={updateResource} updateSettings={updateSettings} />
    </section>;
}

function BookResources({ file, estimate, text, disabled, inspectAgain, updateResource, updateSettings }) {
    const [filter, setFilter] = useState('all');
    const [page, setPage] = useState(0);
    const groups = useMemo(() => Object.entries(resourceKindKey).map(([kind, key]) => ({ kind, label: text(key),
        size: file.analysis.resources.filter(resource => resource.kind === kind).reduce((sum, resource) => sum + resource.compressedSize, 0),
    })).filter(group => group.size > 0), [file.analysis, text]);
    const range = text('estimateRange', { min: formatBytes(estimate.minSavedBytes), max: formatBytes(estimate.maxSavedBytes) });
    return <>
        <div className="epub-optimizer-panel epub-optimizer-summary">
            <div className="epub-optimizer-work-heading">
                <h3 title={file.path}>{file.name}</h3>
                {!file.checked && <span className="epub-optimizer-unchecked">{text('unchecked')}</span>}
                <span className="epub-optimizer-version">EPUB {file.analysis.version}</span>
                <button type="button" className="ui-button epub-optimizer-action" disabled={disabled} onClick={inspectAgain}>
                    <UiIcon name="RefreshCw" size={14} />{text('recheck')}
                </button>
            </div>
            {file.analysis.fixedLayout && <p className="epub-optimizer-notice">{text('fixedLayout')}</p>}
            {file.analysis.warnings?.length > 0 && <details className="epub-optimizer-warnings"><summary><UiIcon name="AlertTriangle" size={14} />{text('warnings')} ({file.analysis.warnings.length})</summary>
                <ul>{file.analysis.warnings.map((warning, index) => <li key={index}>{typeof warning === 'string' ? text(warning) || text('unavailable') : text(warning.code) || warning.message || text('unavailable')}</li>)}</ul>
                {file.analysis.missingResources?.length > 0 && <div className="epub-optimizer-missing-resources">
                    <strong>{text('missingResources', { count: file.analysis.missingResources.length })}</strong>
                    <pre>{file.analysis.missingResources.map(resource => resource.name).join('\n')}</pre>
                </div>}
            </details>}
            <div className="epub-optimizer-estimates" aria-live="polite" aria-atomic="true" data-tooltip={text('estimateHint')}>
                <SizeComparison original={estimate.originalSize} estimate={estimate} text={text} />
            </div>
            <div className="epub-optimizer-composition">
                <span className="epub-optimizer-saving" data-tooltip={range}>{text('estimatedSaving')} <strong>{formatBytes(estimate.savedBytes)}</strong></span>
                {groups.map(group => <button type="button" key={group.kind} disabled={disabled} aria-pressed={filter === group.kind}
                    data-tooltip={filter === group.kind ? text('clearKind') : text('filterKind', { kind: group.label })}
                    onClick={() => { setFilter(filter === group.kind ? 'all' : group.kind); setPage(0); }}>
                    <i className={`is-${group.kind}`} />{group.label} {formatBytes(group.size)}
                </button>)}
            </div>
        </div>
        <ResourcePanel file={file} text={text} disabled={disabled} updateResource={updateResource}
            filter={filter} setFilter={setFilter} page={page} setPage={setPage}
            resetResources={() => updateSettings({ resources: {} })} enableManual={() => updateSettings({ mode: 'manual' })} />
    </>;
}

export default function EpubOptimizerTool({ config, t, showToast, onBack, openRequest, registerBeforeLeave }) {
    const language = config?.language || config?.lang;
    const text = useCallback((key, values) => optimizerText(key, values, language), [language]);
    const errorText = useCallback(value => optimizerError(value, language), [language]);
    const titleId = useId();
    const [files, setFiles] = useState([]);
    const [selectedPath, setSelectedPath] = useState('');
    const [expandedQueue, setExpandedQueue] = useState(false);
    const [backup, setBackup] = useState(true);
    const [task, setTask] = useState(null);
    const [resultLog, setResultLog] = useState(null);
    const [resultOpen, setResultOpen] = useState(false);
    const [dragging, setDragging] = useState(false);
    const [dropMode, setDropMode] = useState('append');
    const filesRef = useRef([]);
    const taskRef = useRef(null);
    const resultOpenRef = useRef(false);
    const mountedRef = useRef(true);
    const cancelRef = useRef(false);
    const activeOperationRef = useRef('');
    const lastOpenRequestRef = useRef(null);
    const pendingRequestsRef = useRef([]);
    const tableRef = useRef(null);
    const toolHeading = useToolHeading();
    const fileRows = useTaskViewport(tableRef, files.length, '[data-optimizer-path]', { estimate: 50, revision: expandedQueue });
    const cardList = files.length <= 4;
    const visiblePaths = useMemo(() => files.slice(fileRows.start, fileRows.end).map(file => file.path),
        [files, fileRows.start, fileRows.end]);
    const artwork = useToolArtwork(visiblePaths);
    const busy = Boolean(task);
    const locked = busy || resultOpen;
    const selectedIndex = Math.max(0, files.findIndex(file => file.path === selectedPath));
    const selectedFile = files[selectedIndex];
    const previousExpanded = useRef(expandedQueue);
    useLayoutEffect(() => {
        if (previousExpanded.current && !expandedQueue && !cardList) fileRows.revealIndex(selectedIndex);
        previousExpanded.current = expandedQueue;
    }, [expandedQueue, cardList, fileRows.revealIndex, selectedIndex]);
    const estimateBook = useMemo(createBookEstimator, []);
    const estimates = useMemo(() => new Map(files.map(file => [file.path, estimateBook(file)])), [files, estimateBook]);
    const totalEstimate = useMemo(() => checkedEstimate(files, estimates), [files, estimates]);
    const checkedCount = files.filter(file => file.checked).length;
    const allChecked = files.length > 0 && checkedCount === files.length;

    const commitFiles = useCallback(update => {
        if (!mountedRef.current) return;
        const next = typeof update === 'function' ? update(filesRef.current) : update;
        if (next.length <= 4) setExpandedQueue(false);
        filesRef.current = next;
        setFiles(next);
    }, []);

    const updateTask = useCallback(value => {
        taskRef.current = value;
        if (mountedRef.current) setTask(value);
    }, []);

    const showResults = useCallback(open => {
        resultOpenRef.current = open;
        setResultOpen(open);
    }, []);

    const requestCancel = useCallback(() => {
        if (taskRef.current?.kind !== 'executing' || cancelRef.current) return;
        cancelRef.current = true;
        updateTask({ ...taskRef.current, cancelling: true });
        if (activeOperationRef.current) void window.electronAPI.epubOptimizer({ action: 'cancel', operationId: activeOperationRef.current }).catch(() => {});
    }, [updateTask]);

    useEffect(() => {
        mountedRef.current = true;
        const beforeUnload = event => {
            if (!taskRef.current) return;
            event.preventDefault();
            event.returnValue = '';
        };
        window.addEventListener('beforeunload', beforeUnload);
        return () => {
            mountedRef.current = false;
            cancelRef.current = true;
            if (activeOperationRef.current) void window.electronAPI.epubOptimizer({ action: 'cancel', operationId: activeOperationRef.current }).catch(() => {});
            window.removeEventListener('beforeunload', beforeUnload);
            emitToolbarState('tools', { ...createToolbarState(), fileActionsEnabled: false });
            emitStatusState('tools', {});
        };
    }, []);

    useEffect(() => registerBeforeLeave?.(() => !taskRef.current && !resultOpenRef.current), [registerBeforeLeave]);

    useEffect(() => {
        emitToolbarState('tools', { ...createToolbarState(files), fileActionsEnabled: true, fileActionsBusy: locked });
    }, [files, locked]);

    useEffect(() => {
        if (!task) {
            emitStatusState('tools', {});
            return;
        }
        const executing = task.kind === 'executing';
        emitStatusState('tools', {
            phase: task.cancelling ? 'cancelling' : executing ? 'executing' : 'analyzing',
            message: text(task.cancelling ? 'cancelling' : executing ? 'executing' : task.total ? 'inspecting' : 'collecting', { completed: task.completed || 0, total: task.total || 0 }),
            progress: task.total ? ((task.completed || 0) + (task.itemProgress || 0)) / task.total * 100 : 0,
            currentItem: task.currentItem || task.filePath || '',
            currentItemName: task.filePath ? fileName(task.filePath) : '',
            canCancel: executing,
        });
    }, [task, text]);

    useEffect(() => window.electronAPI?.onEpubOptimizerProgress?.(progress => {
        if (!mountedRef.current || !taskRef.current || progress.operationId !== activeOperationRef.current) return;
        updateTask({ ...taskRef.current, currentItem: progress.currentItem,
            itemProgress: Math.max(taskRef.current.itemProgress || 0, Number.isFinite(progress.percent) ? Math.max(0, Math.min(1, progress.percent / 100))
                : progress.total ? Math.max(0, Math.min(1, progress.completed / progress.total)) : 0) });
    }), [updateTask]);

    const runAddition = useCallback(async (providePaths, mode = 'append', recheck = false) => {
        if (taskRef.current || resultOpenRef.current) return;
        updateTask({ kind: 'adding', completed: 0, total: 0 });
        setDragging(false);
        try {
            const inputs = normalizeDroppedPaths(await providePaths() || []);
            if (!mountedRef.current || !inputs.length) return;
            const paths = [];
            let skipped = 0;
            for (const path of inputs) {
                const stat = await window.electronAPI.stat(path);
                if (!mountedRef.current) return;
                if (stat?.isDirectory) {
                    const collected = await collectCoverEditorFolderPaths(path, directory => window.electronAPI.readDir(directory), () => !mountedRef.current);
                    paths.push(...collected.filter(isEpub));
                } else if (stat?.isFile && isEpub(path)) paths.push(path);
                else skipped += 1;
            }
            if (!mountedRef.current) return;
            if (skipped) showToast?.(text('unsupported', { count: skipped }));
            const supported = normalizeDroppedPaths(paths);
            if (!supported.length) {
                if (!skipped) showToast?.(text('noEpub'));
                return;
            }
            const previous = new Map(filesRef.current.map(file => [file.path, file]));
            const combined = normalizeDroppedPaths([...(mode === 'replace' ? [] : filesRef.current.map(file => file.path)), ...supported]);
            const inspectPaths = supported.filter(path => recheck || !previous.get(path)?.analysis);
            const inspecting = new Set(inspectPaths);
            const pending = new Map();
            let lastCommit = performance.now();
            commitFiles(combined.map(path => {
                const file = previous.get(path) || createFile(path);
                return inspecting.has(path) ? { ...file, analysis: null, error: null, outcome: null, settingsChanged: false } : file;
            }));
            setSelectedPath(current => combined.includes(current) ? current : combined[0] || '');
            for (let index = 0; index < inspectPaths.length; index += 1) {
                if (!mountedRef.current) return;
                const filePath = inspectPaths[index];
                const operationId = newOperationId();
                activeOperationRef.current = operationId;
                updateTask({ kind: 'adding', completed: index, total: inspectPaths.length, filePath });
                let inspection;
                try {
                    inspection = await window.electronAPI.epubOptimizer({ action: 'inspect', filePath, operationId });
                } catch (error) {
                    inspection = { error: error.message };
                }
                if (!mountedRef.current) return;
                const failed = inspection?.error || !inspection?.resources;
                pending.set(filePath, { analysis: failed ? null : inspection, error: failed ? errorText(inspection) : null });
                if (index + 1 === inspectPaths.length || performance.now() - lastCommit >= 80) {
                    commitFiles(current => current.map(file => pending.has(file.path)
                        ? { ...file, ...pending.get(file.path) } : file));
                    pending.clear();
                    lastCommit = performance.now();
                }
            }
        } catch (error) {
            if (mountedRef.current) showToast?.(errorText(error));
        } finally {
            activeOperationRef.current = '';
            updateTask(null);
        }
    }, [commitFiles, errorText, showToast, text, updateTask]);

    useEffect(() => {
        if (openRequest && openRequest !== lastOpenRequestRef.current) {
            lastOpenRequestRef.current = openRequest;
            pendingRequestsRef.current.push(openRequest);
        }
        if (taskRef.current || resultOpenRef.current || !pendingRequestsRef.current.length) return;
        const request = pendingRequestsRef.current.shift();
        void runAddition(async () => request.paths || [], request.mode);
    }, [openRequest, task, resultOpen, runAddition]);

    const addFiles = useCallback(() => runAddition(() => window.electronAPI.selectFiles(text('addFiles'), [{ name: 'EPUB', extensions: ['epub'] }])), [runAddition, text]);
    const addFolder = useCallback(() => runAddition(async () => {
        const path = await window.electronAPI.selectFolder(t('add_folder'));
        return path ? [path] : [];
    }), [runAddition, t]);

    const changeList = useCallback(update => {
        if (!taskRef.current && !resultOpenRef.current) commitFiles(update);
    }, [commitFiles]);
    const toggleAll = useCallback(() => changeList(current => {
        const checked = !current.every(file => file.checked);
        return current.map(file => ({ ...file, checked }));
    }), [changeList]);

    useEffect(() => {
        const handleAction = event => {
            if (event.detail?.activeTab !== 'tools') return;
            switch (event.detail.action) {
                case 'add-folder': void addFolder(); break;
                case 'add-file': void addFiles(); break;
                case 'remove-selected': changeList(current => current.filter(file => !file.checked)); break;
                case 'clear-all': changeList([]); break;
                case 'toggle-all': toggleAll(); break;
                case 'cancel-current': requestCancel(); break;
                default: break;
            }
        };
        window.addEventListener('bookmanager:action', handleAction);
        return () => window.removeEventListener('bookmanager:action', handleAction);
    }, [addFiles, addFolder, changeList, toggleAll, requestCancel]);

    const updateSettings = updates => {
        if (!selectedFile || taskRef.current || resultOpenRef.current) return;
        commitFiles(current => current.map(file => file.path === selectedFile.path ? { ...file,
            settings: normalizeSettings({ ...file.settings, ...updates }), settingsChanged: Boolean(file.outcome),
        } : file));
    };
    const updateResource = (name, updates) => {
        const resources = { ...selectedFile.settings.resources };
        if (updates === null) delete resources[name];
        else Object.defineProperty(resources, name, { value: { ...resources[name], ...updates }, enumerable: true, configurable: true });
        updateSettings({ resources });
    };

    const execute = async () => {
        if (taskRef.current || resultOpenRef.current) return;
        const checked = filesRef.current.filter(file => file.checked);
        if (!checked.some(file => file.analysis && !file.error)) return;
        cancelRef.current = false;
        updateTask({ kind: 'executing', completed: 0, total: checked.length });
        setDragging(false);
        const outcomes = new Map();
        const inspections = new Map();
        try {
            for (let index = 0; index < checked.length; index += 1) {
                const file = checked[index];
                if (!mountedRef.current || cancelRef.current) {
                    outcomes.set(file.path, { cancelled: true });
                    continue;
                }
                if (file.error || !file.analysis) {
                    outcomes.set(file.path, { error: file.error || text('pending') });
                    continue;
                }
                const operationId = newOperationId();
                activeOperationRef.current = operationId;
                updateTask({ kind: 'executing', completed: index, total: checked.length, filePath: file.path });
                let outcome;
                try {
                    outcome = await window.electronAPI.epubOptimizer({ action: 'optimize', filePath: file.path,
                        settings: file.settings, overwrite: true, backup, expectedFingerprint: file.analysis.fingerprint, operationId });
                } catch (error) {
                    outcome = { error: error.message };
                }
                outcomes.set(file.path, outcome || { error: text('error') });
                if (outcome?.status === 'saved') {
                    const inspectionId = newOperationId();
                    activeOperationRef.current = inspectionId;
                    let inspection;
                    try {
                        inspection = await window.electronAPI.epubOptimizer({ action: 'inspect', filePath: file.path, operationId: inspectionId });
                    } catch (error) {
                        inspection = { error: error.message };
                    }
                    const valid = inspection?.resources && !inspection.error;
                    inspections.set(file.path, { analysis: valid ? inspection : null, error: valid ? null : text('savedRecheckFailed') });
                }
                activeOperationRef.current = '';
                if (isCancelled(outcome)) cancelRef.current = true;
            }
            if (!mountedRef.current) return;
            commitFiles(current => current.map(file => outcomes.has(file.path) ? { ...file, ...inspections.get(file.path), outcome: outcomes.get(file.path), settingsChanged: false } : file));
            const log = createResultLog(checked, outcomes, text, errorText);
            setResultLog(log);
            showResults(true);
            if (log.outputFiles.length) window.dispatchEvent(new CustomEvent('bookmanager:metadata-saved', { detail: { paths: log.outputFiles } }));
            if (shouldPlayCompletionSound(config || {}, log.stats.success.length, log.cancelled)) {
                void Promise.resolve().then(() => window.electronAPI?.playSound?.(config?.completion_sound || 'Default.wav')).catch(() => {});
            }
        } finally {
            activeOperationRef.current = '';
            updateTask(null);
        }
    };

    const dragOver = event => {
        if (!isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault();
        event.stopPropagation();
        const blocked = taskRef.current || resultOpenRef.current;
        event.dataTransfer.dropEffect = blocked ? 'none' : 'copy';
        setDropMode(resolveFileDropMode(event.clientY, event.currentTarget.getBoundingClientRect()));
        setDragging(!blocked);
    };
    const drop = event => {
        if (!isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault();
        event.stopPropagation();
        setDragging(false);
        const paths = droppedPathsFromDataTransfer(event.dataTransfer);
        const mode = resolveFileDropMode(event.clientY, event.currentTarget.getBoundingClientRect());
        void runAddition(async () => paths, mode);
    };

    const handleTableKey = event => {
        if (locked || event.target.closest('input, button, select, textarea') || !files.length) return;
        let next;
        if (event.key === 'ArrowDown' || (cardList && event.key === 'ArrowRight')) next = Math.min(files.length - 1, selectedIndex + 1);
        if (event.key === 'ArrowUp' || (cardList && event.key === 'ArrowLeft')) next = Math.max(0, selectedIndex - 1);
        if (event.key === 'Home') next = 0;
        if (event.key === 'End') next = files.length - 1;
        if (next !== undefined) {
            event.preventDefault();
            setSelectedPath(files[next].path);
            if (cardList) {
                tableRef.current?.querySelectorAll('[data-optimizer-path]')[next]?.scrollIntoView({ block: 'nearest' });
            } else {
                fileRows.revealIndex(next);
            }
        } else if (event.key === ' ') {
            event.preventDefault();
            changeList(current => current.map(file => file.path === selectedFile.path ? { ...file, checked: !file.checked } : file));
        }
    };

    return <section className="cover-editor-tool-container epub-optimizer-container" onDragEnter={dragOver} onDragOver={dragOver} onDrop={drop}
        onDragEnd={() => setDragging(false)} onDragLeave={event => { if (!event.currentTarget.contains(event.relatedTarget)) setDragging(false); }}>
        <div className="cover-editor-tool">
            <section className="cover-editor-dialog cover-editor-embedded epub-optimizer-tool" role="region" aria-labelledby={titleId}
                aria-busy={busy} aria-hidden={busy || resultOpen ? 'true' : undefined} inert={busy || resultOpen ? '' : undefined}>
                {toolHeading(<header className="cover-editor-header" inert={locked ? '' : undefined}><div className="cover-editor-tool-heading">
                    <button type="button" className="cover-editor-tool-back" aria-label={t('tools.back')} title={t('tools.back')} disabled={locked} onClick={() => { if (!taskRef.current && !resultOpenRef.current) onBack?.(); }}>
                        <UiIcon name="ArrowLeft" size={17} />
                    </button><h2 id={titleId}><UiIcon name="SlidersHorizontal" size={20} />{text('title')}</h2>
                </div></header>)}
                <div className="cover-editor-body epub-optimizer-body">
                    {!files.length ? <div className="renamer-empty-state epub-optimizer-panel epub-optimizer-empty">
                        <img src={dragDropImage} alt="" className="renamer-empty-image" />
                        <h3>{text('title')}</h3>
                        <p className="renamer-empty-text">{text('empty')}</p>
                        <div className="epub-optimizer-add">
                            <button type="button" className="ui-button is-primary" disabled={locked} onClick={addFiles}><UiIcon name="FilePlus2" />{t('add_file')}</button>
                            <button type="button" className="ui-button" disabled={locked} onClick={addFolder}><UiIcon name="FolderPlus" />{t('add_folder')}</button>
                        </div>
                    </div> : <section className={`cover-editor-tool-files epub-optimizer-files${cardList ? ' is-cards' : ''}`} data-expanded={expandedQueue} aria-label={text('files')}>
                        <div className="epub-optimizer-queue-header">
                            <h3><UiIcon name="ListTree" />{text('files')}<span className="epub-optimizer-count">{files.length}</span></h3>
                            {!cardList && <button type="button" className="ui-icon-button" disabled={locked} aria-expanded={expandedQueue}
                                aria-controls={`${titleId}-queue`} aria-label={text(expandedQueue ? 'collapseQueue' : 'expandQueue')}
                                data-tooltip={text(expandedQueue ? 'collapseQueue' : 'expandQueue')} onClick={() => setExpandedQueue(value => !value)}>
                                <UiIcon name={expandedQueue ? 'ChevronUp' : 'ChevronDown'} />
                            </button>}
                            <span className="epub-optimizer-queue-hint">{text('queueHint')}</span>
                            <div className="epub-optimizer-checks">
                                <label className="epub-optimizer-backup" data-tooltip={text('backupHint')}>
                                    <input type="checkbox" checked={backup} disabled={locked} onChange={event => setBackup(event.target.checked)} />
                                    {text('backup')}
                                </label>
                                <label data-tooltip={t(allChecked ? 'workspace.uncheckAll' : 'workspace.checkAll')}>
                                    <input type="checkbox" checked={allChecked} disabled={locked} onChange={toggleAll}
                                        ref={input => { if (input) input.indeterminate = checkedCount > 0 && !allChecked; }}
                                        aria-label={t(allChecked ? 'workspace.uncheckAll' : 'workspace.checkAll')} />
                                    {text('checked', { count: checkedCount })}
                                </label>
                            </div>
                        </div>
                        <div ref={tableRef} id={`${titleId}-queue`} className="renamer-table-wrapper cover-editor-file-table" tabIndex={0} aria-label={text('files')} onKeyDown={handleTableKey}>
                            <table className="renamer-table"><thead className={cardList ? 'epub-optimizer-sr-only' : undefined}><tr>
                                <th scope="col">{t('col_name')}</th><th scope="col" style={{ width: '14%' }}>{text('originalSize')}</th>
                                <th scope="col" style={{ width: '15%' }}>{text('estimatedSize')}</th><th scope="col" style={{ width: '15%' }}>{text('estimatedSaving')}</th>
                                <th scope="col" style={{ width: '15%' }}>{t('tf_col_status')}</th><th scope="col" style={{ width: '6em' }}>{t('cover_editor_tool_remove')}</th>
                            </tr></thead><tbody>
                                <TaskTableRows columns={6} items={files} rows={fileRows}>{file => {
                                    const estimate = estimates.get(file.path);
                                    const status = file.error ? 'failed' : file.settingsChanged ? 'changedSettings' : isCancelled(file.outcome) ? 'cancelled'
                                        : file.outcome?.error ? 'failed' : file.outcome?.status || (file.analysis ? 'ready' : 'pending');
                                    return <tr data-optimizer-path={file.path} key={file.path} className={selectedFile?.path === file.path ? 'selected' : ''} aria-selected={selectedFile?.path === file.path}
                                        onClick={event => {
                                            if (locked || event.target.closest('input, button, select, textarea')) return;
                                            setSelectedPath(file.path);
                                            tableRef.current?.focus({ preventScroll: true });
                                        }}>
                                        <td><div className="renamer-file-cell"><input type="checkbox" className="cover-editor-file-check" checked={file.checked} disabled={locked} aria-label={file.name}
                                            onChange={() => changeList(current => current.map(entry => entry.path === file.path ? { ...entry, checked: !entry.checked } : entry))} />
                                            <ToolArtwork src={artwork.get(file.path)?.cover} icon="BookOpen" />
                                            <span className="renamer-file-name" title={file.path}>{file.name}</span></div></td>
                                        <td className="renamer-cell-center" title={text('originalSize')}>{estimate ? formatBytes(estimate.originalSize) : '—'}</td>
                                        <td className="renamer-cell-center" title={text('estimatedSize')}>{estimate ? formatBytes(estimate.estimatedSize) : '—'}</td>
                                        <td className="renamer-cell-center" title={text('estimatedSaving')}>{estimate ? formatBytes(estimate.savedBytes) : '—'}</td>
                                        <td className="renamer-cell-center" data-file-status={status} title={file.error || (file.outcome?.error ? errorText(file.outcome) : file.outcome?.outputPath) || text(status)}>{text(status)}</td>
                                        <td className="renamer-cell-center"><button type="button" className="cover-editor-file-remove" disabled={locked}
                                            aria-label={t('cover_editor_tool_remove_file', [file.name])} data-tooltip={t('cover_editor_tool_remove_hint')}
                                            onClick={() => changeList(current => current.filter(entry => entry.path !== file.path))}><UiIcon name="Trash2Outline" size={15} /></button></td>
                                    </tr>;
                                }}</TaskTableRows>
                            </tbody></table>
                        </div>
                    </section>}
                    {selectedFile && <SelectedWorkspace file={selectedFile} estimate={estimates.get(selectedFile.path)} text={text} disabled={locked} updateSettings={updateSettings} updateResource={updateResource}
                        canCopy={checkedCount > (selectedFile.checked ? 1 : 0)} inspectAgain={() => runAddition(async () => [selectedFile.path], 'append', true)}
                        copySettings={() => { changeList(current => copyGeneralSettings(current, selectedFile.path)); showToast?.(text('settingsCopied')); }} />}
                </div>
                {files.length > 0 && <footer className="cover-editor-footer">
                    <div className="cover-editor-footer-status epub-optimizer-footer-status">
                        <div className="epub-optimizer-total" aria-live="polite">
                            {totalEstimate.count > 0 ? <>
                                {text('checkedEstimate', { count: totalEstimate.count })}
                                <strong>{formatBytes(totalEstimate.originalSize)} <UiIcon name="ArrowRight" size={14} /> {formatBytes(totalEstimate.estimatedSize)}</strong>
                                <span>{text('estimatedSaving')} {formatBytes(totalEstimate.savedBytes)}</span>
                            </> : !checkedCount && text('noChecked')}
                            {checkedCount > totalEstimate.count && <b>{text('needsReview', { count: checkedCount - totalEstimate.count })}</b>}
                        </div>
                        <small className={backup ? undefined : 'is-warning'}>
                            <UiIcon name={backup ? 'ShieldCheck' : 'AlertTriangle'} size={14} />{text(backup ? 'savedBackupHint' : 'savedHint')}
                        </small>
                    </div>
                    {resultLog && <button type="button" className="cover-editor-result-link" disabled={locked} onClick={() => showResults(true)}>
                        <UiIcon name="ClipboardList" />{text('results')}
                    </button>}
                    <button type="button" className="cover-editor-save" disabled={locked || !totalEstimate.count} onClick={execute}>
                        <UiIcon name="Play" />{text('execute')}{totalEstimate.count > 0 ? ` (${totalEstimate.count})` : ''}
                    </button>
                </footer>}
            </section>
            {resultOpen && resultLog && <div className="cover-editor-result-modal" onDragOver={event => { event.preventDefault(); event.stopPropagation(); }} onDrop={event => { event.preventDefault(); event.stopPropagation(); }}>
                <ResultLogDialog result={resultLog} t={t} title={text('resultTitle')}
                    overview={<OptimizationSummary summary={resultLog.summary} text={text} />} onClose={() => showResults(false)} />
            </div>}
        </div>
        {dragging && <FileDropHoverOverlay dropMode={dropMode} t={t} />}
    </section>;
}
