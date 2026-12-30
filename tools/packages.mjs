// The packages for winget and Chocolatey, in `packaging`. It sends nothing to anybody.
//   node tools/packages.mjs 0.1.1            writes version, address, checksum and date of that release into them
//   node tools/packages.mjs --check          says whether they agree with each other, and changes nothing
//   node tools/packages.mjs --pack           checks, and makes target/packages/buttersmooth.x.y.z.nupkg without needing choco
// The release has to be out: the program is fetched as everybody gets it, and compared with what GitHub and SHA256SUMS.txt say.
// `--from <folder>` takes ButterSmooth.exe, SHA256SUMS.txt and release.json (what GitHub answers) from there, to try it out.
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { crc32, deflateRawSync } from 'node:zlib';

const ROOT = fileURLToPath(new URL('..', import.meta.url)), IN = join(ROOT, 'packaging'), REPO = 'xammen/ButterSmooth', FILE = 'ButterSmooth.exe';
const fail = t => { console.error(t); process.exit(1); };
const files = dir => readdirSync(join(IN, dir), { recursive: true, withFileTypes: true }).filter(f => f.isFile()).map(f => join(f.parentPath, f.name).slice(IN.length + 1).replaceAll('\\', '/')).sort();
const read = f => readFileSync(join(IN, f), 'utf8').replaceAll('\r\n', '\n');
// Those that say which version it is. The licence is a text of others.
const texts = () => [...files('winget'), ...files('chocolatey')].filter(f => !f.endsWith('LICENSE.txt'));
const one = (f, pattern) => read(f).match(pattern)?.[1] ?? fail(`${f}: ${pattern} is not there`);
const INSTALLER = 'winget/xammen.ButterSmooth.installer.yaml', NUSPEC = 'chocolatey/buttersmooth.nuspec';
const now = () => ({ version: one(INSTALLER, /^PackageVersion: (.+)$/m), sum: one(INSTALLER, /InstallerSha256: (\w+)/), date: one(INSTALLER, /^ReleaseDate: (.+)$/m) });

async function release(version, from) {
  const get = async url => {
    const r = await fetch(url, { headers: { 'User-Agent': 'packages.mjs' } });
    return r.ok ? Buffer.from(await r.arrayBuffer()) : fail(`${url}: ${r.status}`);
  };
  const about = JSON.parse(from ? readFileSync(join(from, 'release.json')) : await get(`https://api.github.com/repos/${REPO}/releases/tags/v${version}`));
  if (about.tag_name !== `v${version}` || about.draft || about.prerelease) fail(`v${version} is not a published release`);
  const asset = name => about.assets.find(a => a.name === name) ?? fail(`the release has no ${name}`);
  const bytes = name => from ? readFileSync(join(from, name)) : get(asset(name).browser_download_url);
  const [exe, sums] = [await bytes(FILE), await bytes('SHA256SUMS.txt')];
  const sum = createHash('sha256').update(exe).digest('hex');
  if (asset(FILE).digest !== `sha256:${sum}`) fail(`GitHub says ${asset(FILE).digest}, and the file is ${sum}`);
  if (!new RegExp(`^${sum} [ *]${FILE}$`, 'm').test(sums.toString())) fail('SHA256SUMS.txt says something else');
  return { version, sum: sum.toUpperCase(), date: about.published_at.slice(0, 10), exe };
}

function write(next) {
  const was = now(), swap = [[`v${was.version}`, `v${next.version}`], [was.sum, next.sum], [`ReleaseDate: ${was.date}`, `ReleaseDate: ${next.date}`], [`PackageVersion: ${was.version}`, `PackageVersion: ${next.version}`], [`<version>${was.version}<`, `<version>${next.version}<`]];
  for (const f of texts()) {
    const t = read(f), n = swap.reduce((t, [a, b]) => t.replaceAll(a, b), t);
    if (n !== t) writeFileSync(join(IN, f), n);
  }
}

/// What a reviewer or their machines would send back, as far as it can be seen from here.
function check() {
  const { version, sum } = now(), wrong = [], see = (ok, what) => ok || wrong.push(what);
  see(/^\d+\.\d+\.\d+$/.test(version), `${version} is no version`);
  see(version !== '0.1.0', '0.1.0 asks before it goes, even when nobody is there, so neither winget nor Chocolatey can take it. The first one that can is 0.1.1');
  see(/^[0-9A-F]{64}$/.test(sum) && !/^0+$/.test(sum), 'there is no checksum yet');
  for (const f of texts()) {
    const t = read(f);
    for (const [, v] of t.matchAll(/(?:\/v|@v|PackageVersion: |<version>)(\d+\.\d+\.\d+)/g)) see(v === version, `${f}: ${v} instead of ${version}`);
    for (const [s] of t.matchAll(/\b[0-9A-Fa-f]{64}\b/g)) see(s === sum, `${f}: another checksum`);
    if (f.endsWith('.ps1')) see(/^[\x00-\x7f]*$/.test(t), `${f}: PowerShell 5 reads anything but ASCII wrongly`);
    if (f.startsWith('winget/')) see(/^# yaml-language-server: \$schema=https:\/\/aka\.ms\/winget-manifest\.\w+\.1\.28\.0\.schema\.json\n/.test(t) && t.includes('\nManifestVersion: 1.28.0\n'), `${f}: the schema`);
  }
  const url = `https://github.com/${REPO}/releases/download/v${version}/${FILE}`;
  for (const f of [INSTALLER, 'chocolatey/tools/chocolateyinstall.ps1', 'chocolatey/legal/VERIFICATION.txt']) see(read(f).includes(url) && read(f).includes(sum), `${f}: address or checksum`);
  const spec = read(NUSPEC), about = one(NUSPEC, /<description><!\[CDATA\[([\s\S]*?)\]\]>/);
  see(about.length <= 4000, `the description has ${about.length} characters, and 4000 is the most`);
  see(!/[\w.]+@[\w-]+\.\w+/.test(spec.replace(/<iconUrl>.*/, '')), 'the nuspec has a mail address, which Chocolatey does not want');
  see(read('chocolatey/legal/LICENSE.txt') === readFileSync(join(ROOT, 'LICENSE'), 'utf8').replaceAll('\r\n', '\n'), 'legal/LICENSE.txt is not LICENSE');
  return wrong;
}

/// A package is a zip with two files about the others, as `choco pack` makes it.
function pack(version) {
  const xml = '<?xml version="1.0" encoding="utf-8"?>\n', inside = [...files('chocolatey/tools'), ...files('chocolatey/legal')].map(f => [f.slice('chocolatey/'.length), readFileSync(join(IN, f))]);
  const kinds = [...new Set(['rels', 'nuspec', ...inside.map(([n]) => n.split('.').pop())])];
  // As `choco pack` does: the list of files is for packing only.
  const spec = read(NUSPEC).replace(/\s*<files>[\s\S]*<\/files>/, '');
  const all = [
    ['_rels/.rels', `${xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="http://schemas.microsoft.com/packaging/2010/07/manifest" Target="/buttersmooth.nuspec" Id="R1" /></Relationships>`],
    ['buttersmooth.nuspec', spec], ...inside,
    ['[Content_Types].xml', `${xml}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">${kinds.map(k => `<Default Extension="${k}" ContentType="${k === 'rels' ? 'application/vnd.openxmlformats-package.relationships+xml' : 'application/octet-stream'}" />`).join('')}</Types>`],
  ];
  const parts = [], list = [];
  let at = 0;
  for (const [name, body] of all) {
    const b = Buffer.from(body), z = deflateRawSync(b), n = Buffer.from(name), head = Buffer.alloc(26);
    // Version 2.0, UTF-8 names, deflate, the first of January 1980.
    [20, 0x800, 8, 0, 33].forEach((v, i) => head.writeUInt16LE(v, 2 * i));
    [crc32(b), z.length, b.length].forEach((v, i) => head.writeUInt32LE(v, 10 + 4 * i));
    head.writeUInt16LE(n.length, 22);
    const place = Buffer.alloc(14);
    place.writeUInt32LE(at, 10);
    list.push(Buffer.from([0x50, 0x4b, 1, 2, 20, 0]), head, place, n);
    parts.push(Buffer.from([0x50, 0x4b, 3, 4]), head, n, z);
    at += 30 + n.length + z.length;
  }
  const directory = Buffer.concat(list), end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  [all.length, all.length].forEach((v, i) => end.writeUInt16LE(v, 8 + 2 * i));
  [directory.length, at].forEach((v, i) => end.writeUInt32LE(v, 12 + 4 * i));
  const to = join(ROOT, 'target/packages');
  mkdirSync(to, { recursive: true });
  writeFileSync(join(to, `buttersmooth.${version}.nupkg`), Buffer.concat([...parts, directory, end]));
  console.log(`target/packages/buttersmooth.${version}.nupkg`);
}

const args = process.argv.slice(2), from = args.includes('--from') ? args[args.indexOf('--from') + 1] : undefined;
const version = args.find((a, i) => !a.startsWith('-') && args[i - 1] !== '--from')?.replace(/^v/, '');
let quiet = true;
if (version) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) fail(`${version} is no version`);
  const r = await release(version, from);
  write(r);
  // Its name in the registry stands in every program that has it.
  quiet = r.exe.includes('QuietUninstallString');
  console.log(`${version}, ${r.date}, ${r.sum}`);
} else if (!args.includes('--check') && !args.includes('--pack')) fail('node tools/packages.mjs <version> | --check | --pack');
const wrong = check();
if (!quiet && version !== '0.1.0') wrong.push(`${version} does not know --quiet`);
for (const w of wrong) console.error(`wrong: ${w}`);
if (wrong.length) process.exit(1);
if (args.includes('--pack')) pack(now().version);
