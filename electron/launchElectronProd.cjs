const { spawn } = require('node:child_process');
const { prepareElectronRuntime } = require('./prepareElectronRuntime.cjs');
const { buildMacCursorCompat } = require('./buildMacCursorCompat.cjs');

buildMacCursorCompat();
const electron = prepareElectronRuntime();

const env = { ...process.env };
delete env.ELECTRON_RUN_AS_NODE;

const child = spawn(electron, ['.'], {
    stdio: 'inherit',
    env,
});

child.on('exit', (code, signal) => {
    if (signal) {
        process.kill(process.pid, signal);
        return;
    }
    process.exit(code ?? 0);
});

child.on('error', error => {
    console.error(error);
    process.exit(1);
});
