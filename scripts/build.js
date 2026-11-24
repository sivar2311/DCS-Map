// Assign an increasing release version, even for multiple builds on the same UTC day.
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const root = path.join(__dirname, '..');
const state = path.join(root, '.build-version');
fs.mkdirSync(state, { recursive: true });
const lock = path.join(state, 'lock');
const fd = fs.openSync(lock, 'wx');
let version;
try {
  const file = path.join(state, 'last');
  const [year, month, day] = new Date().toISOString().slice(0, 10).split('-').map(Number);
  const date = month * 100 + day;
  const [lastYear, lastDate, lastBuild] = fs.existsSync(file)
    ? fs.readFileSync(file, 'utf8').trim().split('.').map(Number)
    : [0, 0, 0];
  const newDay = year > lastYear || (year === lastYear && date > lastDate);
  const build = newDay ? 1 : lastBuild + 1;
  if (build > 65535) throw new Error('Build number exceeds the Windows version field limit');
  version = newDay ? `${year}.${date}.${build}` : `${lastYear}.${lastDate}.${build}`;
  const next = `${file}.next`;
  fs.writeFileSync(next, `${version}\n`);
  fs.renameSync(next, file);
} finally {
  fs.closeSync(fd);
  fs.unlinkSync(lock);
}

console.log(`DCS Map Viewer release ${version}`);
const cli = path.join(path.dirname(require.resolve('@tauri-apps/cli/package.json')), 'tauri.js');
const result = spawnSync(process.execPath, [
  cli, 'build', '--config', JSON.stringify({ version }), ...process.argv.slice(2),
], { cwd: root, stdio: 'inherit' });
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
