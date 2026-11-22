// copy browser libraries from node_modules into src/vendor (no bundler needed)
const fs = require('fs'), path = require('path');
const root = path.join(__dirname, '..'), out = path.join(root, 'src', 'vendor');
fs.mkdirSync(out, { recursive: true });
const copy = (from, to) => fs.cpSync(path.join(root, 'node_modules', from), path.join(out, to), { recursive: true });
copy('leaflet/dist', 'leaflet');
console.log('vendor: leaflet copied to src/vendor');
