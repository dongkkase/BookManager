const Module = require('node:module');

// The Electron test host uses Node 18. PDF.js resolves local CMaps via the newer built-in loader.
if (!process.getBuiltinModule) {
    process.getBuiltinModule = name => Module.isBuiltin(name) ? require(name) : undefined;
}

const electronPackageExport = require(require.resolve('electron'));
const originalLoad = Module._load;

Module._load = function loadTestModule(request, parent, isMain) {
    if (request === 'electron') return electronPackageExport;
    return Reflect.apply(originalLoad, this, [request, parent, isMain]);
};
