import { previewRegexRenames } from '../multiRenamePolicy.js';

self.onmessage = ({ data }) => {
    try {
        self.postMessage({ ok: true, result: previewRegexRenames(data.files, data.options) });
    } catch (error) {
        self.postMessage({ ok: false, code: error instanceof SyntaxError ? 'invalid_regex' : 'search_failed' });
    }
};
