import { app } from 'electron';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { shareDevelopmentConfig } from '../electron/developmentConfig.js';

const root = process.cwd();
const profile = app.commandLine.getSwitchValue('user-data-dir');
if (!profile || app.getPath('userData') !== profile || app.getPath('sessionData') !== profile) {
    throw new Error('레거시 전용 프로필을 열 수 없습니다.');
}

// 보관한 앱의 파일을 수정하지 않고 이 프로세스에서만 설정 동시 저장을 처리한다.
const pkg = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
app.setAppPath(root);
app.setVersion(pkg.version);
app.name = pkg.productName;
const { ConfigManager } = await import(pathToFileURL(path.join(root, 'electron/configManager.js')));
const initialize = ConfigManager.prototype.initialize;
ConfigManager.prototype.initialize = function (...args) {
    shareDevelopmentConfig(this);
    return initialize.apply(this, args);
};
await import(pathToFileURL(path.join(root, pkg.main)));
