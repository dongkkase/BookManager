import React, { useId, useRef, useState } from 'react';
import { UiIcon } from '../UiIcon';
import {
    SUPERTONIC_READING_PRESETS, applySupertonicReadingPreset, normalizeSupertonicReading,
    supertonicReadingPresetId, validateSupertonicStyle,
} from '../../../electron/supertonicReading.js';

function ReadingSwitch({ label, checked, disabled, onChange }) {
    return (
        <span className="viewer-supertonic-switch">
            <input type="checkbox" role="switch" aria-label={label} checked={checked} disabled={disabled}
                onChange={event => onChange(event.target.checked)} />
            <span aria-hidden="true" />
        </span>
    );
}

export function SupertonicTtsSettings({ value, voices, baseVoice, text, onChange, onPreview, previewing, onStopPreview, onClose }) {
    const effectGroup = useId();
    const [importError, setImportError] = useState('');
    const [importing, setImporting] = useState(false);
    const valueRef = useRef(value);
    valueRef.current = value;
    const t = (key, fallback) => text(`viewer.tts.supertonic_details.${key}`, fallback);
    const defaultVoice = `${t('base_voice', '기본')} (${voices.find(voice => voice.id === baseVoice)?.label || baseVoice})`;
    const patch = changes => onChange({ ...valueRef.current, ...changes });
    const patchProfile = (name, changes) => patch({ [name]: { ...valueRef.current[name], ...changes } });
    const importStyle = async (event, name) => {
        const file = event.target.files?.[0];
        event.target.value = '';
        if (!file) return;
        setImportError('');
        setImporting(true);
        try {
            if (file.size > 1024 * 1024) throw new Error('Style file too large.');
            const data = validateSupertonicStyle(JSON.parse(await file.text()));
            patchProfile(name, { customStyle: { id: crypto.randomUUID(), name: file.name, data } });
        } catch {
            setImportError(t('import_error', '1MB 이하의 올바른 Supertonic 3 스타일 JSON 파일을 선택하세요.'));
        } finally {
            setImporting(false);
        }
    };
    const range = (label, number, min, max, step, onValue, unit = '') => (
        <label className="viewer-supertonic-range">
            <span>{label}</span>
            <input type="range" min={min} max={max} step={step} value={number}
                style={{ '--reading-progress': `${(number - min) / (max - min) * 100}%` }}
                aria-label={label} aria-valuetext={`${Number(number.toFixed(2))}${unit}`}
                onChange={event => onValue(Number(event.target.value))} />
            <output>{Number(number.toFixed(2))}{unit}</output>
        </label>
    );
    const previewButton = (name, label) => {
        const active = previewing === name;
        const sample = name === 'sample';
        const action = active ? t('stop_preview', '미리듣기 정지') : t('preview', '미리듣기');
        return (
            <button type="button" className={`viewer-supertonic-preview${active ? ' is-playing' : ''}`}
                aria-label={sample ? (active ? action : undefined) : `${label} ${action}`}
                title={sample && !active ? t('sample', '일반 문장·대사·속마음·비명 미리듣기') : undefined}
                onClick={() => active ? onStopPreview() : onPreview(name)}>
                <UiIcon name={active ? 'Square' : 'Play'} size={13} />
                {active ? t('stop', '정지') : sample ? t('preview_all', '전체 미리듣기') : action}
            </button>
        );
    };
    return (
        <section className="viewer-supertonic-settings">
            <header className="viewer-supertonic-header">
                <UiIcon name="AudioLines" size={22} />
                <div>
                    <h2>{t('title', 'Supertonic 낭독 스타일')}</h2>
                    <p>{t('description', '문장 종류에 맞춰 음성, 속도와 쉼을 조절하세요.')}</p>
                </div>
                <button type="button" onClick={onClose} aria-label={text('viewer.common.close', '닫기')}>
                    <UiIcon name="X" size={17} />
                </button>
            </header>
            <div className="viewer-supertonic-settings-body">
                <div className="viewer-supertonic-profiles">
                    {['narration', 'dialogue', 'thought'].map(name => {
                        const profile = value[name];
                        const label = name === 'narration' ? t('narration', '일반 문장')
                            : name === 'dialogue' ? t('dialogue', '대사') : t('thought', '속마음');
                        const presetId = supertonicReadingPresetId(profile);
                        const customLabel = profile.customStyle ? t('imported_style', '가져온 스타일') : t('manual_style', '직접 설정');
                        const voiceLabel = profile.customStyle?.name || voices.find(voice => voice.id === profile.voice)?.label || defaultVoice;
                        const enabledKey = name === 'narration' ? null : `${name}Enabled`;
                        const hint = name === 'narration' ? t('narration_hint', '따로 구분하지 않은 문장에 적용')
                            : name === 'dialogue' ? t('dialogue_enabled', '큰따옴표 안의 대사 자동 구분')
                            : t('thought_enabled', '작은따옴표·백틱 안의 속마음 자동 구분');
                        const enabled = !enabledKey || value[enabledKey];
                        return (
                            <fieldset key={name} disabled={importing || !enabled}>
                                <legend>
                                    <label className="viewer-supertonic-role">
                                        <UiIcon name={name === 'narration' ? 'BookOpenText' : name === 'dialogue' ? 'Quote' : 'TextQuote'} />
                                        {label}
                                        {enabledKey && (
                                            <ReadingSwitch label={hint} checked={enabled} disabled={importing}
                                                onChange={checked => patch({ [enabledKey]: checked })} />
                                        )}
                                    </label>
                                </legend>
                                <p className="viewer-supertonic-role-hint">{hint}</p>
                                <label className="viewer-supertonic-voice">
                                    <span>{t('style', '낭독 스타일')}</span>
                                    <select value={presetId} aria-label={`${label} ${t('style', '낭독 스타일')}`}
                                        title={presetId ? t(`presets.${presetId}`, presetId) : customLabel}
                                        onChange={event => {
                                            setImportError('');
                                            patch({ [name]: applySupertonicReadingPreset(valueRef.current[name], event.target.value) });
                                        }}>
                                        {SUPERTONIC_READING_PRESETS.map(preset => (
                                            <option key={preset.id} value={preset.id}>{t(`presets.${preset.id}`, preset.id)}</option>
                                        ))}
                                        {!presetId && <option value="" disabled>{customLabel}</option>}
                                    </select>
                                    <UiIcon name="ChevronDown" size={13} />
                                </label>
                                <label className="viewer-supertonic-voice">
                                    <span>{t('voice', '음성')}</span>
                                    <select value={profile.customStyle ? 'custom' : profile.voice} title={voiceLabel}
                                        aria-label={`${label} ${t('voice', '음성')}`}
                                        onChange={event => patchProfile(name, { voice: event.target.value, customStyle: null })}>
                                        <option value="">{defaultVoice}</option>
                                        {voices.map(voice => <option key={voice.id} value={voice.id}>{voice.label}</option>)}
                                        {profile.customStyle && <option value="custom">{profile.customStyle.name}</option>}
                                    </select>
                                    <UiIcon name="ChevronDown" size={13} />
                                </label>
                                <div className="viewer-supertonic-listen">
                                    <p className="viewer-supertonic-preset-summary">
                                        <UiIcon name="Clock3" size={13} />
                                        {profile.speed}× · {t('pause_short', '쉼')} {profile.pause}{t('seconds', '초')}
                                    </p>
                                    {previewButton(name, label)}
                                </div>
                                <details className="viewer-supertonic-advanced" inert={enabled && !importing ? undefined : ''}>
                                    <summary>
                                        <UiIcon name="SlidersHorizontal" size={14} />
                                        {t('advanced', '고급 설정')}
                                        <UiIcon name="ChevronDown" size={14} />
                                    </summary>
                                    {range(t('speed', '낭독 속도'), profile.speed, 0.5, 2, 0.05,
                                        speed => patchProfile(name, { speed }), '×')}
                                    {range(t('pause', '구간 사이 쉼'), profile.pause, 0, 1.5, 0.01,
                                        pause => patchProfile(name, { pause }), t('seconds', '초'))}
                                    <label className="viewer-supertonic-import">
                                        <UiIcon name="FilePlus2" size={14} />
                                        {t('import_style', '스타일 가져오기')}
                                        <input type="file" accept=".json,application/json" disabled={importing}
                                            aria-label={`${label} ${t('import_style', '스타일 가져오기')}`}
                                            onChange={event => void importStyle(event, name)} />
                                    </label>
                                    {profile.customStyle && (
                                        <div className="viewer-supertonic-custom">
                                            <span title={profile.customStyle.name}>{profile.customStyle.name}</span>
                                            <button type="button" onClick={() => patchProfile(name, { customStyle: null })}>
                                                {t('remove_style', '해제')}
                                            </button>
                                        </div>
                                    )}
                                    <p>{t('style_hint', '별도로 준비한 Supertonic 3 스타일 JSON이 있을 때만 가져오기를 사용하세요.')}</p>
                                </details>
                            </fieldset>
                        );
                    })}
                </div>
                <p className="viewer-supertonic-note">
                    <UiIcon name="Info" size={14} />
                    {t('thought_hint', '속마음은 기본적으로 조금 느리게 읽습니다. 대사 속 인용은 대사로, 자동 구분을 끈 부분은 일반 문장으로 읽습니다.')}
                </p>
                {importError && <p role="alert" className="viewer-supertonic-error">{importError}</p>}
                <div className="viewer-supertonic-mix">
                    <div className="viewer-supertonic-effects">
                        <div className="viewer-supertonic-effect-mode" role="radiogroup" aria-label={t('effects', '비명 표현')}>
                            <strong>{t('effects', '비명 표현')}</strong>
                            <div>
                                {[
                                    ['original', t('effects_original', '원문대로 읽기')],
                                    ['shorten', t('effects_shorten', '짧고 작게 읽기')],
                                    ['skip', t('effects_skip', '생략')],
                                ].map(([mode, label]) => (
                                    <label key={mode}>
                                        <input type="radio" name={effectGroup} value={mode} checked={value.effectsMode === mode}
                                            onChange={() => patch({ effectsMode: mode })} />
                                        <span>{label}</span>
                                    </label>
                                ))}
                            </div>
                        </div>
                        <p>{t('effects_hint', '아아악·으아악처럼 인식되는 비명에만 적용합니다. 웃음과 책의 원문은 유지합니다.')}</p>
                        {value.effectsMode === 'shorten' && (
                            <div className="viewer-supertonic-effects-controls">
                                {range(t('volume', '비명 음량'), value.effectsVolume * 100, 10, 100, 5,
                                    volume => patch({ effectsVolume: volume / 100 }), '%')}
                                {range(t('max_seconds', '비명 최대 길이'), value.effectsMaxSeconds, 0.5, 5, 0.5,
                                    effectsMaxSeconds => patch({ effectsMaxSeconds }), t('seconds', '초'))}
                                <label className="viewer-supertonic-soften">
                                    {t('soften', '비명 고음 완화')}
                                    <ReadingSwitch label={t('soften', '비명 고음 완화')} checked={value.effectsSoften}
                                        onChange={effectsSoften => patch({ effectsSoften })} />
                                </label>
                            </div>
                        )}
                    </div>
                    <div className="viewer-supertonic-steps">
                        {range(t('steps', '합성 단계'), value.totalStep, 2, 12, 1, totalStep => patch({ totalStep }))}
                        <p>{t('steps_hint', '단계가 높을수록 생성 시간이 늘어납니다. 기본값은 8입니다.')}</p>
                    </div>
                </div>
            </div>
            <footer className="viewer-supertonic-footer">
                <button type="button" disabled={importing} onClick={() => {
                    setImportError('');
                    onChange(normalizeSupertonicReading());
                }}>
                    <UiIcon name="RotateCcw" size={14} />
                    {t('reset', '초기화')}
                </button>
                <p>{t('playback_hint', '전체 재생 배속은 위쪽 속도 설정에서 조절합니다.')}</p>
                {previewButton('sample')}
            </footer>
        </section>
    );
}
