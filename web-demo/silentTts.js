import { useCallback } from 'react';

const idle = { voices: [], isPlaying: false, isPaused: false };
const noop = () => {};

// Use the same reader controls without starting browser or remote speech engines.
export function useTts({ onError }) {
    const play = useCallback(() => onError('웹 데모에서는 음성 합성을 실행하지 않습니다.'), [onError]);
    return { state: idle, play, pause: noop, stop: noop, set: noop };
}
