// Puts the package for the Microsoft Store together. It installs nothing, signs nothing and sends nothing: the Store signs it.
//   node tools/store/build.mjs path/to/ButterSmooth.exe [--store folder]
// The folder is target/store unless said otherwise and is not in git. In it:
//   identity.json   { "name", "publisher", "publisherDisplayName", "displayName" }, word for word from Partner Center, "Product identity"
//   sdk-tools       the NuGet package Microsoft.Windows.SDK.BuildTools, unpacked (makeappx, makepri)
// Without identity.json the package is only for looking at, and its name says so.
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { assets, listing } from './assets.mjs';

const here = dirname(fileURLToPath(import.meta.url)), root = resolve(here, '../..');
const args = process.argv.slice(2), s = args.indexOf('--store');
const store = resolve(s < 0 ? join(root, 'target/store') : args.splice(s, 2)[1]);
const fail = m => { console.error(m); process.exit(1); };
const exe = args[0] ?? fail('which program? node tools/store/build.mjs path/to/ButterSmooth.exe');

/** The first number of a package may not be 0, and the last one belongs to the Store: 0.1.0 is 1.1.0.0, and 1.0.0 will be 2.0.0.0. */
const [major, minor, patch] = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/^version = "(\d+)\.(\d+)\.(\d+)"/m).slice(1).map(Number);
const version = `${major + 1}.${minor}.${patch}.0`;

const file = join(store, 'identity.json'), real = existsSync(file);
const id = real ? JSON.parse(readFileSync(file, 'utf8')) : { name: 'Placeholder.ButterSmooth', publisher: 'CN=00000000-0000-0000-0000-000000000000', publisherDisplayName: 'Placeholder', displayName: 'ButterSmooth' };
const keys = ['name', 'publisher', 'publisherDisplayName', 'displayName'];
for (const k of keys) if (!id[k] || /^(TODO|\.\.\.)/.test(id[k])) fail(`${file}: ${k} is missing`);
if (!/^CN=/.test(id.publisher)) fail(`${file}: publisher begins with CN=`);
const xml = t => t.replace(/[&<>"']/g, c => `&#${c.charCodeAt()};`);
const words = { NAME: id.name, PUBLISHER: id.publisher, PUBLISHER_DISPLAY_NAME: id.publisherDisplayName, DISPLAY_NAME: id.displayName, VERSION: version };
const manifest = readFileSync(join(here, 'AppxManifest.xml'), 'utf8').replace(/\{([A-Z_]+)\}/g, (_, k) => xml(words[k] ?? fail(`nothing for {${k}}`)));

const layout = join(store, 'layout');
rmSync(layout, { recursive: true, force: true });
mkdirSync(layout, { recursive: true });
writeFileSync(join(layout, 'AppxManifest.xml'), manifest);
copyFileSync(exe, join(layout, 'ButterSmooth.exe'));
for (const f of ['LICENSE', 'NOTICE.md', 'THIRD-PARTY-LICENSES.txt']) copyFileSync(join(root, f), join(layout, f));
assets(join(layout, 'Assets'));
listing(join(store, 'listing-icon-300.png'));

const sdk = join(store, 'sdk-tools/bin');
const tool = name => existsSync(sdk) && readdirSync(sdk).map(v => join(sdk, v, 'x64', name)).find(existsSync);
const [pri, appx] = ['makepri.exe', 'makeappx.exe'].map(tool);
if (!pri || !appx) fail(`The layout is in ${layout}. For the package itself ${sdk} is missing, see README.md.`);
const run = (t, ...a) => {
  try { execFileSync(t, a, { stdio: 'pipe' }); } catch (e) { fail(`${t} ${a.join(' ')}\n${e.stdout}${e.stderr}`); }
};
// Without this index Windows finds only pictures without a size in their name.
const config = join(store, 'priconfig.xml');
run(pri, 'createconfig', '/cf', config, '/dq', 'en-US', '/pv', '10.0.0', '/o');
// Everything in one file: packages for one language or one size only exist in a bundle.
writeFileSync(config, readFileSync(config, 'utf8').replace(/<packaging>[\s\S]*?<\/packaging>/, ''));
run(pri, 'new', '/pr', layout, '/cf', config, '/of', join(layout, 'resources.pri'), '/mn', join(layout, 'AppxManifest.xml'), '/o');
const out = join(store, `ButterSmooth_${version}_x64${real ? '' : '_NOT-FOR-UPLOAD'}.msix`);
run(appx, 'pack', '/d', layout, '/p', out, '/o');
console.log(`${out}: ${statSync(out).size} bytes${real ? '' : '\nThere is no identity.json, so this one cannot be uploaded.'}`);
